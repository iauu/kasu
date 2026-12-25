use crate::error::AppError;
use std::process::{ExitStatus, Stdio};
use futures_util::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{ChildStderr, Command};
use crate::lib::api::error::Error;

pub(crate) async fn clear_stderr(mut stderr: ChildStderr) -> String {
    const MAX: usize = 8 * 1024;
    let mut captured = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stderr.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                captured.extend_from_slice(&buf[..n]);
                if captured.len() > MAX {
                    let drop = captured.len() - MAX;
                    captured.drain(..drop);
                }
            }
        }
    }
    String::from_utf8_lossy(&captured).into_owned()
}

pub async fn generate_pcm<T: futures_core::Stream<Item = Result<bytes::Bytes, reqwest::Error>>>
    (stream: T) -> Result<Vec<f32>, AppError> {
    tokio::pin!(stream);
    let mut dec = Command::new("ffmpeg")
           .args(["-v", "error",
                                "-i", "pipe:0",                 // no -nostdin: stdin IS the input
                                "-vn", "-ac", "2", "-ar", "48000",
                                "-t", "600",                    // hard cap duration (safety: expansion bomb)
                                "-f", "f32le", "-"])
           .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
           .kill_on_drop(true)
           .spawn()?;
    let mut stdin  = dec.stdin.take().ok_or(AppError::PipeMissing)?;
    let mut stdout = dec.stdout.take().ok_or(AppError::PipeMissing)?;
    let dec_stderr = dec.stderr.take().unwrap();

    tracing::info!("generate_pcm: ffmpeg spawned");
    let err_task = tokio::spawn(clear_stderr(dec_stderr));
    let max_pcm = 256 * 1024 * 1024;
    let read_pcm = tokio::spawn(async move {
        let mut pcm: Vec<f32> = Vec::with_capacity(512 * 1024);
        let mut buf = [0u8; 64 * 1024];
        let mut carry = Vec::new();
        let mut len = 0;
        loop {
            let n = stdout.read(&mut buf).await?;
            if n == 0 { break; }
            len += n;
            if len > max_pcm {
                return Err(AppError::SizeLimit(len))
            }
            carry.extend_from_slice(&buf[..n]);
            let whole = carry.len() & !3;
            pcm.reserve(whole / 4);
            for c in carry[..whole].chunks_exact(4) {
                pcm.push(f32::from_le_bytes(c.try_into().unwrap()));
            }
            carry.drain(..whole);
        }
        Ok::<Vec<f32>, AppError>(pcm)
    });

    let mut chunks = 0usize;
    let mut in_bytes = 0usize;
    while let Some(chunk) = stream.next().await {
        let chunk: Result<bytes::Bytes, Error> = chunk.map_err(Error::from);
        let chunk = chunk?;
        chunks += 1;
        in_bytes += chunk.len();
        if chunks == 1 {
            tracing::info!("generate_pcm: first chunk {} bytes", chunk.len());
        } else if in_bytes / (1024 * 1024) != (in_bytes - chunk.len()) / (1024 * 1024) {
            tracing::info!("generate_pcm: received {} KiB in {} chunks", in_bytes / 1024, chunks);
        }
        stdin.write_all(&chunk).await?;
    }
    tracing::info!("generate_pcm: input EOF ({} bytes, {} chunks)", in_bytes, chunks);

    let _ = stdin.shutdown().await;
    drop(stdin);
    tracing::info!("generate_pcm: waiting for pcm reader");

    let pcm = read_pcm.await??;
    tracing::info!("generate_pcm: decoded {} samples", pcm.len());

    let status = dec.wait().await?;
    if !status.success() {
        let stderr = err_task.await.unwrap_or_default();
        tracing::warn!("ffmpeg exited with status {status}:\n {stderr}");
    } else {
        tracing::info!("generate_pcm: ffmpeg exit ok");
    }

    Ok(pcm)
}
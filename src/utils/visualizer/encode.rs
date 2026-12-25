use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::process::Stdio;

use os_pipe::pipe;
use tempfile::TempPath;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin, Command};
use tokio::task::JoinHandle;

use crate::error::AppError;
use crate::utils::generate_pcm::clear_stderr;

const MAX_OUTPUT: u64 = 200 * 1024 * 1024;

pub struct RenderedVideo {
    path: TempPath,
    size: u64,
}

impl RenderedVideo {
    pub fn len(&self) -> u64 {
        self.size
    }

    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    pub fn bytes(&self) -> Result<Vec<u8>, AppError> {
        let path: &Path = self.path.as_ref();
        Ok(std::fs::read(path)?)
    }
}

impl AsRef<Path> for RenderedVideo {
    fn as_ref(&self) -> &Path {
        self.path.as_ref()
    }
}

pub struct VideoEncoder {
    child: Child,
    stdin: Option<ChildStdin>,
    stderr_task: JoinHandle<String>,
    pcm_task: JoinHandle<std::io::Result<()>>,
    temp_path: TempPath,
}

impl VideoEncoder {
    pub async fn spawn(
        width: u32,
        height: u32,
        fps: usize,
        pcm: Vec<f32>,
    ) -> Result<Self, AppError> {
        let (pcm_read, mut pcm_write) = pipe()?;
        let pcm_fd = pcm_read.as_raw_fd();
        let size = format!("{width}x{height}");
        let fps = fps.to_string();

        let temp_path = tempfile::Builder::new()
            .prefix("audio_vis_")
            .suffix(".mp4")
            .tempfile()
            .map_err(|e| AppError::IoError(std::io::Error::other(e)))?
            .into_temp_path();
        let output = temp_path.to_string_lossy().into_owned();

        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-v", "error", "-y",
            "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &fps, "-i", "pipe:0",
            "-f", "f32le", "-ar", "48000", "-ac", "2", "-i", "pipe:3",
            "-map", "0:v", "-map", "1:a", "-shortest",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-preset", "veryfast",
            "-c:a", "aac", "-b:a", "192k",
            "-movflags", "+faststart",
            &output,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

        unsafe {
            cmd.pre_exec(move || {
                if libc::dup2(pcm_fd, 3) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }

        let mut child = cmd.spawn()?;
        drop(pcm_read);

        let stdin = child.stdin.take().ok_or(AppError::PipeMissing)?;
        let stderr = child.stderr.take().ok_or(AppError::PipeMissing)?;
        let stderr_task = tokio::spawn(clear_stderr(stderr));

        let pcm_task = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
            let mut buf = Vec::with_capacity(8192 * 4);
            for chunk in pcm.chunks(8192) {
                buf.clear();
                for sample in chunk {
                    buf.extend_from_slice(&sample.to_le_bytes());
                }
                pcm_write.write_all(&buf)?;
            }
            pcm_write.flush()?;
            Ok(())
        });

        Ok(Self {
            child,
            stdin: Some(stdin),
            stderr_task,
            pcm_task,
            temp_path,
        })
    }

    pub async fn push_frame(&mut self, rgba: &[u8]) -> Result<(), AppError> {
        let stdin = self.stdin.as_mut().ok_or(AppError::PipeMissing)?;
        stdin.write_all(rgba).await?;
        Ok(())
    }

    pub async fn finish(mut self) -> Result<RenderedVideo, AppError> {
        if let Some(mut stdin) = self.stdin.take() {
            stdin.shutdown().await?;
        }
        self.pcm_task.await??;
        let status = self.child.wait().await?;
        let stderr = self.stderr_task.await?;
        if !status.success() {
            return Err(AppError::FfmpegFailed(format!("{status}: {stderr}")));
        }

        let path: &Path = self.temp_path.as_ref();
        let size = tokio::fs::metadata(path).await?.len();
        if size > MAX_OUTPUT {
            return Err(AppError::SizeLimit(size as usize));
        }
        Ok(RenderedVideo {
            path: self.temp_path,
            size,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn encodes_small_video() {
        if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let pcm = vec![0.0f32; 48_000 * 2];
        let mut enc = VideoEncoder::spawn(64, 64, 60, pcm).await.unwrap();
        let frame = vec![0u8; 64 * 64 * 4];
        for _ in 0..60 {
            enc.push_frame(&frame).await.unwrap();
        }
        let video = enc.finish().await.unwrap();
        assert!(video.len() > 0);
        assert!(video.as_ref().exists());
        let bytes = video.bytes().unwrap();
        assert!(bytes.windows(4).any(|w| w == b"moov"));
    }
}

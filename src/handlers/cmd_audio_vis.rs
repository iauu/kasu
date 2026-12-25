#![cfg(feature = "audio_vis")]

use std::f32::consts::PI;
use nom::Parser;
use slack_morphism::SlackChannelId;
use tracing::instrument;
use crate::lib::callback::Middleware;
use crate::lib::callback_impl::reply_in_thread::ReplyInThread;
use crate::lib::client::PartialClient;
use crate::lib::cmd::CmdEvent;
use crate::lib::cmd::event::CmdParsedEvent;
use crate::lib::context::State;
use crate::lib::ctx_item::{HasChannelManager, Messageable, PartialUser};
use crate::state::BotState;
use crate::utils::generate_pcm::generate_pcm;
use crate::utils::visualizer::fft::{FftAnalyzer, Smoother, SpectrumConfig};
use crate::utils::visualizer::pcm;
use crate::utils::visualizer::encode::VideoEncoder;
use crate::utils::visualizer::render::{hsl_to_rgb, RenderStyle, Renderer};

fn remove_small(vec: &mut Vec<f32>) {
    vec.retain(|x| !x.is_nan() && *x > 0.01f32);
}

fn transform_mag(x: f32) -> f32 {
    let b1 = 0.75;
    if x > b1 {
        let diff = (1.0 - x) / b1;
        let log = -diff.log2();
        let result = (b1 + 0.02 * log).min(1.0);
        return make_greater_than_half(result);
    }
    let b2 = 0.25;
    if x < b2 {
        let diff = x / b2;
        let log = -diff.log2();
        let result = (b2 - 0.02 * log).max(0.0);
        return make_greater_than_half(result);
    }
    make_greater_than_half(x)
}

fn make_greater_than_half(v: f32) -> f32 {
    v / 2.0 + 0.5
}

fn mag_remap(vec: &mut Vec<f32>) {
    for x in vec.iter_mut() {
        *x = transform_mag(*x);
    }
}

fn remap(mags: &[f32]) -> Vec<(f32, f32)> {
    let span = mags.len().max(1) as f32;
    let mut points: Vec<(f32, f32)> = mags
        .iter()
        .enumerate()
        .map(|(j, &magnitude)| ((j as f32 / span).powf(0.6), magnitude))
        .collect();

    if points.len() > 1 {
        let start = points[0].1;
        let end = points[points.len() - 1].1;
        let ratio = if start > 0.0 { end / start } else { 1.0 };

        for point in points.iter_mut() {
            let t = (point.0 / 0.5).min(1.0);
            let multiplier = 1.0 + (ratio - 1.0) * (1.0 - t);
            point.1 = (point.1 * multiplier).min(1.0);
        }
    }

    points
}

const P2: f32 = 2.0 * PI;

fn translate_to_points(width: usize, height: usize, points: Vec<(f32, f32)>, rotation: f32) -> Vec<(f32, f32)> {
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let max_radius = cx.min(cy) - 50.0;
    points.iter().map(|&(interval, magnitude)| {
        let angle = interval * P2 + rotation;
        let radius = magnitude * max_radius;
        (cx + angle.sin() * radius, cy + angle.cos() * radius)
    }).collect()
}

#[instrument(level = "info", fields(module = module_path!()), target = "audio_vis")]
pub(crate) async fn init_channel(
    event: CmdEvent,
    messageable: Messageable,
    user: Option<PartialUser>,
    State::State(state): State<BotState>,
    partial_client: PartialClient,
) -> Middleware<Option<String>, ReplyInThread, BotState> {
    let Some(files) = event.raw_event.files else {
        return Some("Require 1 file upload to visualize".to_string()).into()
    };
    let file = if files.len() == 1 {
        files.first().unwrap()
    } else {
        return Some("Require only one audio file".to_string()).into()
    };
    let api = partial_client.read().await.api_client.clone();
    let start = std::time::Instant::now();
    tracing::info!("audio_vis: start file={}", file.id.0);
    let file_stream = api.slack_file_download(
        (file.url_private.as_ref()).or(file.url_private_download.as_ref()).unwrap().to_string()
    )
    .await.unwrap();
    tracing::info!("audio_vis: download stream opened, generating pcm");
    let pcm = generate_pcm(file_stream).await.unwrap();
    tracing::info!("audio_vis: pcm samples={}, decode_elapsed={:?}", pcm.len(), start.elapsed());

    let mono = pcm::downmix_to_mono(&pcm);

    let fps = 30usize;
    let style = RenderStyle::default();
    let (width, height) = (style.width, style.height);
    let mut encoder = VideoEncoder::spawn(width, height, fps, pcm).await.unwrap();
    tracing::info!("audio_vis: encoder spawned");

    let mut analyzer = FftAnalyzer::new(SpectrumConfig::default()).unwrap();
    let mut smoother = Smoother::new(analyzer.bins());
    let mut windows = pcm::WindowIter::new(&mono, analyzer.fft_size(), pcm::hop_for_fps(fps));
    let mut rotation = 0.0f32;
    let rot_step = 0.05 / fps as f32;
    let mut renderer = Renderer::new(style).unwrap();
    let mut last = vec![0.0f32; analyzer.bins()];

    let mut frame_count = 0usize;
    let mut render_time = std::time::Duration::ZERO;
    let mut push_time = std::time::Duration::ZERO;
    while let Some(window) = windows.next_window() {
        frame_count += 1;
        let frame_start = std::time::Instant::now();
        let raw = analyzer.analyze(window).unwrap();
        let smoothed = smoother.apply(raw, 0.8).unwrap();
        let delta: f32 = smoothed.iter().zip(&last).map(|(a, b)| (a - b).abs()).sum();
        last.copy_from_slice(smoothed);

        let mut vec = smoothed.to_vec();
        remove_small(&mut vec);
        mag_remap(&mut vec);
        let frame_points = translate_to_points(540, 540, remap(&vec), rotation);
        rotation += rot_step;

        let hue = (delta * 60.0) % 360.0;
        renderer.push_frame(&frame_points, hsl_to_rgb(hue, 1.0, 0.5));
        render_time += frame_start.elapsed();
        let push_start = std::time::Instant::now();
        encoder.push_frame(renderer.frame_data()).await.unwrap();
        push_time += push_start.elapsed();
    }
    tracing::info!("audio_vis: rendered {frame_count} frames, total_elapsed={:?}, render_elapsed={:?}, push_elapsed={:?}, finishing encode", start.elapsed(), render_time, push_time);
    let finish_start = std::time::Instant::now();
    let video = encoder.finish().await.unwrap();
    tracing::info!("audio_vis: encoded {} bytes, finish_elapsed={:?}, uploading", video.len(), finish_start.elapsed());
    let path: &std::path::Path = video.as_ref();
    let thread_ts = messageable.thread_ts.clone().or(Some(messageable.message_ts.clone()));
    let upload_start = std::time::Instant::now();
    let uploaded = api.upload_file(path, Some(messageable.channel_id.clone()), thread_ts).await.unwrap();
    tracing::info!("audio_vis: uploaded file {}, upload_elapsed={:?}, total_elapsed={:?}", uploaded.file.0, upload_start.elapsed(), start.elapsed());

    api.file_share(uploaded.file.clone(), messageable.channel_id.clone(), Some(messageable.thread_send_ts())).await.unwrap();

    Some(format!("Rendered video ({} bytes), file {}", video.len(), uploaded.file.0)).into()
}
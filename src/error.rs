use thiserror::Error;
use tokio::task::JoinError;
use crate::lib::api::error::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    LibError(#[from] Error),
    #[error(transparent)]
    IoError(#[from] std::io::Error),
    #[error("IO pipe missing")]
    PipeMissing,
    #[error("Exceed size limit, currently at: {0}")]
    SizeLimit(usize),
    #[error("FFmpeg failed: {0}")]
    FfmpegFailed(String),
    #[error(transparent)]
    TaskError(#[from] JoinError)
}
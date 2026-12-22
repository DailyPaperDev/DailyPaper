pub mod config;

pub use config::{
    AppConfig, AppearanceConfig, COLLECTOR_SOURCE_IDS, CollectorPreferences, ConfigCenter,
    ConfigError, GeneralConfig,
};

use std::io;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O operation failed")]
    Io(#[from] io::Error),
    #[error("application service is unavailable")]
    Unavailable,
    #[error("invalid application input")]
    InvalidInput,
}

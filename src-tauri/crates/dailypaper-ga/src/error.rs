use dailypaper_storage::StorageError;

#[derive(Debug, thiserror::Error)]
pub enum GaError {
    #[error("{0}")]
    Validation(String),
    #[error("Analytics 回环服务启动失败：{0}")]
    Server(String),
    #[error("Google tag 加载超时")]
    ReadyTimeout,
    #[error("Google tag 加载失败")]
    LoadFailed,
    #[error("Google tag 事件处理超时")]
    AckTimeout,
    #[error("Analytics 回环服务提前停止")]
    ServerStopped,
    #[error("Analytics 页面返回了无效状态")]
    InvalidStatus,
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Url(#[from] url::ParseError),
}

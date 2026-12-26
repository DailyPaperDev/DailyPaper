use dailypaper_ai::AiError;
use dailypaper_pdf::{PdfError, PdfServiceError};
use dailypaper_storage::{AnnotationError, StorageError};

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Cancelled(String),
    #[error("{0}")]
    Internal(String),
    #[error(transparent)]
    Ai(#[from] AiError),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Annotation(#[from] AnnotationError),
    #[error(transparent)]
    Pdf(#[from] PdfServiceError),
    #[error(transparent)]
    PdfIndex(#[from] PdfError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl AgentError {
    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    pub fn cancelled(message: impl Into<String>) -> Self {
        Self::Cancelled(message.into())
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }

    pub fn category(&self) -> &'static str {
        match self {
            Self::Validation(_) | Self::Json(_) => "input",
            Self::NotFound(_) => "notFound",
            Self::Cancelled(_) => "cancelled",
            Self::Ai(error) => match error.category {
                dailypaper_ai::AiErrorCategory::Key => "key",
                dailypaper_ai::AiErrorCategory::Config => "config",
                dailypaper_ai::AiErrorCategory::Length => "length",
                dailypaper_ai::AiErrorCategory::Model => "model",
                dailypaper_ai::AiErrorCategory::Rate => "rate",
                dailypaper_ai::AiErrorCategory::Connection => "connection",
                dailypaper_ai::AiErrorCategory::Format => "format",
                dailypaper_ai::AiErrorCategory::Empty => "empty",
                dailypaper_ai::AiErrorCategory::Input => "input",
                dailypaper_ai::AiErrorCategory::Cancelled => "cancelled",
                dailypaper_ai::AiErrorCategory::Unknown => "unknown",
            },
            Self::Storage(_) | Self::Io(_) => "storage",
            Self::Annotation(AnnotationError::Validation(_)) => "input",
            Self::Annotation(AnnotationError::NotFound(_)) => "notFound",
            Self::Annotation(AnnotationError::Storage(_)) => "storage",
            Self::Pdf(_) | Self::PdfIndex(_) => "pdf",
            Self::Internal(_) => "internal",
        }
    }
}

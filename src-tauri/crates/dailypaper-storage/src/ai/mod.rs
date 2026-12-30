//! Local AI provider credentials, feature switches and generated-content caches.

mod providers;
mod records;

pub use providers::{
    AiProviderModelSpec, AiProviderPatch, AiProviderPublic, AiProviderSecret, AiProvidersState,
    DEFAULT_AI_BASE_URL, DEFAULT_AI_MODEL, LEGACY_AI_PROVIDER_NAME, LegacyAiSettings,
};
pub use records::{
    AiFeaturesUpdateError, GeneratedInsightRecord, PaperAbstractSource, PaperInsightSource,
    PaperTitleSource, PaperTitleTranslationRecord, PaperTranslationRecord,
};

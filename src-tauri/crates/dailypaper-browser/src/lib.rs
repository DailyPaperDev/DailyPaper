//! Pure browser-collector policy, rate limiting, caching, challenge detection
//! and publisher-aware page extraction.

mod cache;
mod challenge;
mod error;
mod extract;
mod html;
mod js_value;
mod model;
mod nuxt;
mod publishers;
mod rate_limit;

pub use cache::{CacheLimits, CachedPage, PageCache, cache_key};
pub use challenge::{ChallengeDetection, ChallengeInput, detect_challenge};
pub use error::{BrowserError, ChallengeKind};
pub use extract::{extract_page, extract_page_with_access};
pub use model::{ArticleLink, ArticleMetadata, JournalMetadata, PageExtraction, PageMode};
pub use publishers::{
    AUTHORIZED_HOSTS_ENV, AutomatedAccess, BrowserAccessConfig, PublisherId, PublisherPolicy,
    ROBOTS_MODE_ENV, RobotsMode, all_publisher_policies, publisher_policy, validate_publisher_url,
};
pub use rate_limit::{DomainThrottle, FailureKind, random_jitter};

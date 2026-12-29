//! GA4 loopback WebView transport foundation.
//!
//! A per-session loopback HTTP server serves a tiny isolated page and embeds
//! the GA4 tag loader, while [`GaConfig`] and the protocol validators keep
//! inputs bounded. `client_id` persistence lives beside other private data so
//! repeated launches keep the same GA identity instead of reporting a new
//! `first_visit` every time.

mod client_id;
mod config;
mod error;
mod protocol;
mod server;
mod transport;
mod util;

pub use client_id::{
    CLIENT_ID_PATH, generate_client_id, load_client_id, load_or_create_client_id,
    validate_client_id,
};
pub use config::{GaConfig, validate_measurement_id};
pub use error::GaError;
pub use protocol::{
    GaBatch, GaEvent, GaTrackRequest, MAX_BATCH_BYTES, MAX_EVENT_NAME_LEN, MAX_EVENT_PARAMS,
    MAX_EVENTS_PER_BATCH, validate_batch, validate_track_request,
};
pub use server::{ANALYTICS_CONTENT_SECURITY_POLICY, LoopbackServer, ServerEvent};
pub use transport::{
    EVENT_ACK_TIMEOUT, GaRateLimiter, REQUEST_DRAIN_DELAY, TAG_READY_TIMEOUT, wait_for_ack,
    wait_for_ack_with_timeout, wait_for_ready, wait_for_ready_with_timeout,
};
pub use util::{new_request_id, to_js_json};

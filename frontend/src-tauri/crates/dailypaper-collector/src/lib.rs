//! Public paper-source collection domain: validated models, normalization
//! helpers and (in later modules) Europe PMC / PubMed providers.
//!
//! Network I/O belongs to provider modules and uses async `reqwest`; pure
//! metadata normalization and de-duplication stay in `normalize`/`text`.

mod models;
mod normalize;
mod text;

pub use models::{CollectedPaper, PaperLink, ProviderReport, TagRule};
pub use normalize::{
    auto_tags, dedup_keys, make_paper_id, normalize_doi, normalize_title, parse_date,
    require_abstract,
};
pub use text::{clean_text, html_to_text};

use std::sync::Arc;

use dailypaper_pdf::PdfService;
use dailypaper_recommend as recommend;
use dailypaper_storage::Storage;
use tauri::State;

#[tauri::command]
#[allow(clippy::too_many_arguments)] // Mirrors the flat Tauri IPC argument shape.
pub async fn get_pool_page(
    service: State<'_, Arc<PdfService>>,
    date: Option<String>,
    query: Option<String>,
    keyword: Option<String>,
    keywords: Option<Vec<String>>,
    journal: Option<String>,
    published: Option<String>,
    sort: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
) -> Result<recommend::PoolPageResponse, String> {
    let local_pdfs = service
        .local_pdfs_state()
        .await
        .map_err(|error| error.to_string())?;
    recommend::get_pool_page_with_keywords(
        service.storage().as_ref(),
        &local_pdfs,
        date,
        query.as_deref().unwrap_or(""),
        keyword.as_deref().unwrap_or(""),
        keywords.as_deref().unwrap_or(&[]),
        journal.as_deref().unwrap_or("all"),
        sort.as_deref().unwrap_or(recommend::DEFAULT_POOL_SORT),
        page.unwrap_or(1),
        page_size.unwrap_or(recommend::DEFAULT_PAGE_SIZE as i64),
        published.as_deref().unwrap_or(""),
    )
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_recommendations_page(
    service: State<'_, Arc<PdfService>>,
    date: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
    show_hidden: Option<bool>,
) -> Result<recommend::RecommendationPageResponse, String> {
    let local_pdfs = service
        .local_pdfs_state()
        .await
        .map_err(|error| error.to_string())?;
    recommend::get_recommendations_page(
        service.storage().as_ref(),
        &local_pdfs,
        date,
        page.unwrap_or(1),
        page_size.unwrap_or(recommend::DEFAULT_PAGE_SIZE as i64),
        show_hidden.unwrap_or(false),
    )
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_preferences(
    storage: State<'_, Storage>,
) -> Result<recommend::PreferencesResponse, String> {
    recommend::get_preferences(&storage)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn ensure_daily_recommendation(
    storage: State<'_, Storage>,
    date: String,
    size: Option<i64>,
) -> Result<recommend::DailyMutationResponse, String> {
    recommend::ensure_daily_recommendation(&storage, &date, size)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn rebuild_daily_recommendation(
    storage: State<'_, Storage>,
    date: String,
    size: Option<i64>,
) -> Result<recommend::DailyMutationResponse, String> {
    recommend::rebuild_daily_recommendation(&storage, &date, size)
        .await
        .map_err(|error| error.to_string())
}

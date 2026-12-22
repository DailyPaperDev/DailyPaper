//! Background favorite PDF acquisition jobs and progress events.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use dailypaper_pdf::{FavoritePdfAutoOutcome, FavoritePdfProgress, PdfService};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

pub const FAVORITE_PDF_EVENT: &str = "favorite-pdf-progress";
const AUTO_RETRY_DELAY: Duration = Duration::from_secs(2);

#[derive(Default)]
struct JobEntry {
    id: u64,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct FavoritePdfJobs {
    inner: Mutex<HashMap<String, JobEntry>>,
    next_id: AtomicU64,
}

impl FavoritePdfJobs {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, JobEntry>> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Cancel any running auto job for this paper. Called when unfavoriting.
    pub fn cancel(&self, paper_id: &str) {
        if let Some(entry) = self.lock().remove(paper_id) {
            entry.cancelled.store(true, Ordering::SeqCst);
        }
    }

    fn start(self: &Arc<Self>, app: AppHandle, service: Arc<PdfService>, paper_id: String) -> bool {
        let cancelled = Arc::new(AtomicBool::new(false));
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        {
            let mut jobs = self.lock();
            if jobs.contains_key(&paper_id) {
                return false;
            }
            jobs.insert(
                paper_id.clone(),
                JobEntry {
                    id,
                    cancelled: Arc::clone(&cancelled),
                },
            );
        }
        let guard = JobGuard {
            jobs: Arc::clone(self),
            paper_id: paper_id.clone(),
            id,
        };
        tauri::async_runtime::spawn(async move {
            let _guard = guard;
            let emitted = Arc::new(AtomicBool::new(false));
            let emitted_for_progress = Arc::clone(&emitted);
            let emit_handle = app.clone();
            let cancel_flag = Arc::clone(&cancelled);
            let outcome = service
                .auto_fetch_favorite_pdf(
                    &paper_id,
                    AUTO_RETRY_DELAY,
                    move || cancel_flag.load(Ordering::SeqCst),
                    move |progress: FavoritePdfProgress| {
                        emitted_for_progress.store(true, Ordering::SeqCst);
                        let _ = emit_handle.emit(FAVORITE_PDF_EVENT, &progress);
                    },
                )
                .await;
            match outcome {
                Ok(FavoritePdfAutoOutcome::Downloaded(_))
                | Ok(FavoritePdfAutoOutcome::Exhausted(_))
                | Ok(FavoritePdfAutoOutcome::Cancelled)
                | Ok(FavoritePdfAutoOutcome::AutoDisabled) => {
                    if !emitted.load(Ordering::SeqCst)
                        && let Ok(state) = service
                            .storage()
                            .favorite_pdf_attempt_state(&paper_id)
                            .await
                    {
                        let _ = app.emit(
                            FAVORITE_PDF_EVENT,
                            &FavoritePdfProgress {
                                paper_id: paper_id.clone(),
                                phase: "cancelled".to_owned(),
                                attempt: state.attempts,
                                max_attempts: state.max_attempts,
                                message: "已停止自动获取 PDF".to_owned(),
                                response: None,
                                state,
                            },
                        );
                    }
                }
                Err(error) => {
                    eprintln!("favorite PDF auto job failed for {paper_id}: {error}");
                    if let Ok(state) = service
                        .storage()
                        .favorite_pdf_attempt_state(&paper_id)
                        .await
                    {
                        let _ = app.emit(
                            FAVORITE_PDF_EVENT,
                            &FavoritePdfProgress {
                                paper_id: paper_id.clone(),
                                phase: "failed".to_owned(),
                                attempt: state.attempts,
                                max_attempts: state.max_attempts,
                                message: format!("自动获取 PDF 失败：{error}"),
                                response: None,
                                state,
                            },
                        );
                    }
                }
            }
        });
        true
    }
}

struct JobGuard {
    jobs: Arc<FavoritePdfJobs>,
    paper_id: String,
    id: u64,
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        let mut jobs = self.jobs.lock();
        if jobs
            .get(&self.paper_id)
            .is_some_and(|entry| entry.id == self.id)
        {
            jobs.remove(&self.paper_id);
        }
    }
}

/// Start an automatic favorite PDF job when the feature is enabled, no local
/// PDF exists and the three automatic attempts are not exhausted yet.
pub async fn start_favorite_pdf_job_if_needed(
    app: AppHandle,
    service: &Arc<PdfService>,
    jobs: &Arc<FavoritePdfJobs>,
    paper_id: &str,
) -> Result<bool, String> {
    if !service
        .storage()
        .pdf_auto_download_enabled()
        .await
        .map_err(|error| error.to_string())?
    {
        return Ok(false);
    }
    if service
        .local_pdf_for(paper_id)
        .await
        .map_err(|error| error.to_string())?
        .is_some()
    {
        return Ok(false);
    }
    let state = service
        .storage()
        .favorite_pdf_attempt_state(paper_id)
        .await
        .map_err(|error| error.to_string())?;
    if state.auto_exhausted {
        return Ok(false);
    }
    Ok(jobs.start(app, Arc::clone(service), paper_id.to_owned()))
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResumeFavoritePdfResponse {
    pub ok: bool,
    pub started: usize,
}

#[tauri::command]
pub async fn resume_favorite_pdf_downloads(
    app: AppHandle,
    service: State<'_, Arc<PdfService>>,
    jobs: State<'_, Arc<FavoritePdfJobs>>,
) -> Result<ResumeFavoritePdfResponse, String> {
    let favorites = service
        .storage()
        .list_favorites()
        .await
        .map_err(|error| error.to_string())?;
    let mut started = 0usize;
    for favorite in favorites {
        if start_favorite_pdf_job_if_needed(
            app.clone(),
            service.inner(),
            jobs.inner(),
            &favorite.paper_id,
        )
        .await?
        {
            started += 1;
        }
    }
    Ok(ResumeFavoritePdfResponse { ok: true, started })
}

use dailypaper_ga::{
    GaBatch, GaConfig, GaTrackRequest, LoopbackServer, REQUEST_DRAIN_DELAY,
    load_or_create_client_id, new_request_id, to_js_json, validate_batch, validate_track_request,
    wait_for_ack, wait_for_ready,
};
use dailypaper_storage::Storage;
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, webview::NewWindowResponse,
};

pub const GA_MEASUREMENT_ID_ENV: &str = "DAILYPAPER_GA_MEASUREMENT_ID";
pub const GA_DEBUG_ENV: &str = "DAILYPAPER_GA_DEBUG";
pub const DEFAULT_GA_MEASUREMENT_ID: &str = "G-HF70VPS5VB";
const ANALYTICS_WINDOW_LABEL: &str = "analytics-transport";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GaTrackResponse {
    pub ok: bool,
    pub status: String,
}

pub struct GaRuntimeState {
    config: Option<GaConfig>,
    operation: tokio::sync::Mutex<()>,
}

impl GaRuntimeState {
    pub fn new(config: Option<GaConfig>) -> Self {
        Self {
            config,
            operation: tokio::sync::Mutex::new(()),
        }
    }

    pub fn from_env() -> Self {
        let measurement_id = match std::env::var(GA_MEASUREMENT_ID_ENV) {
            Ok(value) => {
                let value = value.trim().to_owned();
                if value.is_empty()
                    || value.eq_ignore_ascii_case("off")
                    || value.eq_ignore_ascii_case("disabled")
                {
                    None
                } else {
                    Some(value)
                }
            }
            Err(std::env::VarError::NotPresent) => Some(DEFAULT_GA_MEASUREMENT_ID.to_owned()),
            Err(std::env::VarError::NotUnicode(_)) => {
                eprintln!("invalid analytics measurement id: environment variable is not unicode");
                None
            }
        };
        let debug_mode = matches!(
            std::env::var(GA_DEBUG_ENV).as_deref().map(str::trim),
            Ok("1") | Ok("true") | Ok("TRUE")
        );
        let config = measurement_id.and_then(|value| match GaConfig::new(value) {
            Ok(config) => Some(config.with_debug_mode(debug_mode)),
            Err(error) => {
                eprintln!("invalid analytics measurement id: {error}");
                None
            }
        });
        Self::new(config)
    }

    pub fn is_enabled(&self) -> bool {
        self.config.is_some()
    }
}

struct WindowCleanup {
    app: AppHandle,
}

impl Drop for WindowCleanup {
    fn drop(&mut self) {
        if let Some(window) = self.app.get_webview_window(ANALYTICS_WINDOW_LABEL) {
            let _ = window.destroy();
        }
    }
}

#[tauri::command]
pub async fn ga_track_events(
    app: AppHandle,
    storage: State<'_, Storage>,
    state: State<'_, GaRuntimeState>,
    request: GaTrackRequest,
) -> Result<GaTrackResponse, String> {
    let Some(config) = state.config.clone() else {
        return Ok(GaTrackResponse {
            ok: true,
            status: "disabled".to_owned(),
        });
    };
    validate_track_request(&request).map_err(|error| error.to_string())?;
    let _operation = state.operation.lock().await;

    if let Some(existing) = app.get_webview_window(ANALYTICS_WINDOW_LABEL) {
        let _ = existing.destroy();
    }

    let client_id = load_or_create_client_id(storage.inner())
        .await
        .map_err(|error| error.to_string())?;
    let mut server = LoopbackServer::start(&config)
        .await
        .map_err(|error| error.to_string())?;
    let page_url = server
        .page_url_for_client(&client_id)
        .map_err(|error| error.to_string())?;
    let allowed_url = page_url.clone();
    let request_id = new_request_id();
    let batch = GaBatch {
        client_id,
        events: request.events,
    };
    validate_batch(&batch).map_err(|error| error.to_string())?;
    let batch_json = to_js_json(&batch).map_err(|error| error.to_string())?;
    let request_id_json = to_js_json(&request_id).map_err(|error| error.to_string())?;

    let _cleanup = WindowCleanup { app: app.clone() };
    let window =
        WebviewWindowBuilder::new(&app, ANALYTICS_WINDOW_LABEL, WebviewUrl::External(page_url))
            .title("DailyPaper Analytics")
            .inner_size(1.0, 1.0)
            .visible(false)
            .focused(false)
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .incognito(true)
            .on_navigation(move |url| url == &allowed_url)
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .on_download(|_, _| false)
            .build()
            .map_err(|error| format!("无法创建 Analytics 隔离窗口：{error}"))?;

    let result = async {
        wait_for_ready(server.events_mut())
            .await
            .map_err(|error| error.to_string())?;
        window
            .eval(format!(
                "window.__DAILYPAPER_GA__.sendBatch({batch_json}, {request_id_json});"
            ))
            .map_err(|error| format!("无法提交 Analytics 事件：{error}"))?;
        wait_for_ack(server.events_mut(), &request_id)
            .await
            .map_err(|error| error.to_string())?;
        tokio::time::sleep(REQUEST_DRAIN_DELAY).await;
        Ok::<(), String>(())
    }
    .await;
    drop(server);
    result?;

    Ok(GaTrackResponse {
        ok: true,
        status: "processed".to_owned(),
    })
}

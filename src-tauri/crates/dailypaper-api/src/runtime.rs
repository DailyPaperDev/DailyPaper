use dailypaper_runtime::{
    ExternalUrl, RuntimeContext, RuntimeInfo, open_external_url as launch_external_url,
};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenExternalUrlResponse {
    pub ok: bool,
}

#[tauri::command]
pub async fn get_runtime_info(runtime: State<'_, RuntimeContext>) -> Result<RuntimeInfo, String> {
    Ok(runtime.info().clone())
}

#[tauri::command]
pub async fn open_external_url(url: String) -> Result<OpenExternalUrlResponse, String> {
    let parsed = ExternalUrl::parse(&url).map_err(|_| "仅支持打开 http/https 外链".to_owned())?;
    launch_external_url(&parsed).map_err(|_| "无法打开系统浏览器".to_owned())?;
    Ok(OpenExternalUrlResponse { ok: true })
}

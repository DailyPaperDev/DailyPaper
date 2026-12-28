use std::path::Path;

use dailypaper_runtime::{
    ExternalUrl, RuntimeContext, RuntimeInfo, open_external_url as launch_external_url,
};
use serde::{Deserialize, Serialize};
use tauri::State;

const MAX_AGENT_ARTIFACT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenExternalUrlResponse {
    pub ok: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SaveAgentArtifactResponse {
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

#[tauri::command]
pub async fn save_agent_artifact(
    path: String,
    content: String,
) -> Result<SaveAgentArtifactResponse, String> {
    if path.trim().is_empty() {
        return Err("保存路径不能为空".to_owned());
    }
    if path.contains('\0') || content.contains('\0') {
        return Err("保存内容包含非法字符".to_owned());
    }
    if content.len() > MAX_AGENT_ARTIFACT_BYTES {
        return Err("文件内容过大，无法保存".to_owned());
    }
    let target = Path::new(&path);
    if !target.is_absolute() {
        return Err("保存路径必须为绝对路径".to_owned());
    }
    let parent = target
        .parent()
        .filter(|directory| !directory.as_os_str().is_empty())
        .ok_or_else(|| "保存路径缺少目标文件夹".to_owned())?;
    let parent_metadata = tokio::fs::metadata(parent)
        .await
        .map_err(|_| "目标文件夹不存在".to_owned())?;
    if !parent_metadata.is_dir() {
        return Err("目标路径不是文件夹".to_owned());
    }
    if let Ok(metadata) = tokio::fs::metadata(target).await
        && metadata.is_dir()
    {
        return Err("保存路径不能是文件夹".to_owned());
    }
    tokio::fs::write(target, content.as_bytes())
        .await
        .map_err(|error| format!("保存文件失败：{error}"))?;
    Ok(SaveAgentArtifactResponse { ok: true })
}

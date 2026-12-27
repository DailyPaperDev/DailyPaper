use std::path::{Path, PathBuf};

use dailypaper_paths::{set_private_directory_permissions, set_private_file_permissions};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::{
    error::AgentError,
    util::{
        image_extension, is_sha1_hex, media_type_from_extension, normalize_image_media_type,
        safe_component, sha1_hex, unique_id,
    },
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentArtifact {
    pub artifact_id: String,
    pub file_name: String,
    pub media_type: String,
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct ArtifactStore {
    root: PathBuf,
}

impl ArtifactStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn conversation_dir(&self, conversation_id: &str) -> PathBuf {
        self.root.join(safe_component(conversation_id, 96))
    }

    pub async fn delete_conversation(&self, conversation_id: &str) -> Result<(), AgentError> {
        if conversation_id.trim().is_empty() {
            return Err(AgentError::validation("会话 ID 不能为空"));
        }
        let directory = self.conversation_dir(conversation_id);
        match tokio::fs::remove_dir_all(&directory).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(AgentError::Io(error)),
        }
    }

    pub async fn save_bytes(
        &self,
        conversation_id: &str,
        bytes: &[u8],
        media_type: &str,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<AgentArtifact, AgentError> {
        if conversation_id.trim().is_empty() {
            return Err(AgentError::validation("会话 ID 不能为空"));
        }
        if bytes.is_empty() {
            return Err(AgentError::validation("artifact 内容为空"));
        }
        let media_type = normalize_image_media_type(media_type);
        let artifact_id = sha1_hex(bytes);
        let file_name = format!("{artifact_id}.{}", image_extension(&media_type));
        let directory = self.conversation_dir(conversation_id);
        ensure_private_dir(&directory)?;
        let target = directory.join(&file_name);
        if !target.exists() {
            let staging = directory.join(format!(".{file_name}.{}.tmp", unique_id("artifact")));
            let mut file = tokio::fs::File::create(&staging).await?;
            file.write_all(bytes).await?;
            file.sync_all().await?;
            drop(file);
            set_private_file_permissions(&staging)?;
            match tokio::fs::rename(&staging, &target).await {
                Ok(()) => {}
                Err(error) if target.exists() => {
                    let _ = tokio::fs::remove_file(&staging).await;
                    let _ = error;
                }
                Err(error) => {
                    let _ = tokio::fs::remove_file(&staging).await;
                    return Err(AgentError::Io(error));
                }
            }
        }
        Ok(AgentArtifact {
            artifact_id,
            file_name,
            media_type,
            size_bytes: bytes.len() as u64,
            width,
            height,
        })
    }

    pub async fn read(
        &self,
        conversation_id: &str,
        artifact_id: &str,
        file_name_hint: Option<&str>,
    ) -> Result<(Vec<u8>, String), AgentError> {
        if !is_sha1_hex(artifact_id) {
            return Err(AgentError::validation("artifact ID 无效"));
        }
        let directory = self.conversation_dir(conversation_id);
        let mut candidates = Vec::new();
        if let Some(hint) = file_name_hint
            .map(str::trim)
            .filter(|value| !value.is_empty())
            && !hint.contains('/')
            && !hint.contains('\\')
            && !hint.contains("..")
        {
            candidates.push(directory.join(hint));
        }
        for extension in ["png", "jpg", "jpeg", "webp", "gif", "svg", "bin"] {
            candidates.push(directory.join(format!("{artifact_id}.{extension}")));
        }
        for path in candidates {
            if let Ok(bytes) = tokio::fs::read(&path).await {
                let extension = path
                    .extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or("png");
                return Ok((bytes, media_type_from_extension(extension).to_owned()));
            }
        }
        Err(AgentError::not_found("快照或图片 artifact 不存在"))
    }
}

fn ensure_private_dir(path: &Path) -> Result<(), AgentError> {
    std::fs::create_dir_all(path)?;
    set_private_directory_permissions(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn saves_content_addressed_images_and_reads_them_back() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().join("artifacts"));
        let bytes = [137_u8, 80, 78, 71];
        let first = store
            .save_bytes("conv-1", &bytes, "image/png", Some(100), Some(200))
            .await
            .expect("save");
        let second = store
            .save_bytes("conv-1", &bytes, "image/png", None, None)
            .await
            .expect("save duplicate");
        assert_eq!(first.artifact_id, second.artifact_id);
        assert_eq!(first.file_name, second.file_name);
        assert!(first.file_name.ends_with(".png"));
        let (bytes, media_type) = store
            .read("conv-1", &first.artifact_id, Some(&first.file_name))
            .await
            .expect("read");
        assert_eq!(bytes, vec![137, 80, 78, 71]);
        assert_eq!(media_type, "image/png");
    }

    #[tokio::test]
    async fn rejects_empty_artifact_payloads() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().join("artifacts"));
        let error = store
            .save_bytes("conv-1", &[], "image/png", None, None)
            .await
            .expect_err("empty payload");
        assert!(matches!(error, AgentError::Validation(_)));
    }

    #[tokio::test]
    async fn saves_and_reads_svg_artifacts() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().join("artifacts"));
        let bytes = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"4\"/></svg>";
        let artifact = store
            .save_bytes("conv-svg", bytes, "image/svg+xml", None, None)
            .await
            .expect("save svg");
        assert_eq!(artifact.media_type, "image/svg+xml");
        assert!(artifact.file_name.ends_with(".svg"));
        let (stored, media_type) = store
            .read("conv-svg", &artifact.artifact_id, Some(&artifact.file_name))
            .await
            .expect("read svg");
        assert_eq!(stored, bytes);
        assert_eq!(media_type, "image/svg+xml");
    }

    #[test]
    fn rejects_invalid_artifact_ids() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().to_path_buf());
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let error = runtime
            .block_on(store.read("conv", "../bad", None))
            .expect_err("invalid id");
        assert!(matches!(error, AgentError::Validation(_)));
    }

    #[tokio::test]
    async fn deletes_conversation_artifacts_and_ignores_missing_directory() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().join("artifacts"));
        store
            .save_bytes("conv-1", &[137, 80, 78, 71], "image/png", None, None)
            .await
            .expect("save");
        let directory = store.conversation_dir("conv-1");
        assert!(directory.exists());
        store.delete_conversation("conv-1").await.expect("delete");
        assert!(!directory.exists());
        store
            .delete_conversation("conv-1")
            .await
            .expect("delete missing");
        assert!(store.delete_conversation("   ").await.is_err());
    }
}

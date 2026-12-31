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
pub struct SavedTextArtifact {
    pub file_id: String,
    pub character_count: usize,
    pub line_count: usize,
    pub size_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct TextSlice {
    pub file_id: String,
    pub character_count: usize,
    pub line_count: usize,
    pub size_bytes: u64,
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub returned_line_count: usize,
    pub content: String,
    pub content_character_count: usize,
    pub truncated: bool,
    pub line_truncated: bool,
    pub next_start_line: Option<usize>,
    pub next_start_column: Option<usize>,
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

    pub async fn save_text(
        &self,
        conversation_id: &str,
        content: &str,
    ) -> Result<SavedTextArtifact, AgentError> {
        if conversation_id.trim().is_empty() {
            return Err(AgentError::validation("会话 ID 不能为空"));
        }
        if content.is_empty() {
            return Err(AgentError::validation("临时文本内容不能为空"));
        }
        let directory = self.text_dir(conversation_id);
        ensure_private_dir(&directory)?;
        let file_id = sha1_hex(content.as_bytes());
        let file_name = format!("{file_id}.txt");
        let target = directory.join(&file_name);
        if !target.exists() {
            let staging = directory.join(format!(".{file_name}.{}.tmp", unique_id("text")));
            let mut file = tokio::fs::File::create(&staging).await?;
            file.write_all(content.as_bytes()).await?;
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
        Ok(SavedTextArtifact {
            file_id,
            character_count: content.chars().count(),
            line_count: count_lines(content),
            size_bytes: content.len() as u64,
        })
    }

    pub async fn read_text(
        &self,
        conversation_id: &str,
        file_id: &str,
        start_line: usize,
        start_column: usize,
        max_lines: usize,
        max_chars: usize,
    ) -> Result<TextSlice, AgentError> {
        if conversation_id.trim().is_empty() {
            return Err(AgentError::validation("会话 ID 不能为空"));
        }
        let file_id = normalize_text_file_id(file_id)?;
        let file_path = self.text_file_path(conversation_id, &file_id);
        let metadata = match std::fs::symlink_metadata(&file_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(AgentError::not_found("临时文本文件不存在或已过期"));
            }
            Err(error) => return Err(AgentError::Io(error)),
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(AgentError::validation("临时文本文件无效"));
        }
        let content = tokio::fs::read_to_string(&file_path)
            .await
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    AgentError::not_found("临时文本文件不存在或已过期")
                } else {
                    AgentError::Io(error)
                }
            })?;
        let character_count = content.chars().count();
        let lines = content.lines().collect::<Vec<_>>();
        let line_count = lines.len();
        let start_line = start_line.max(1);
        let start_column = start_column.max(1);
        let start_index = start_line.saturating_sub(1);
        let max_lines = max_lines.max(1);
        let max_chars = max_chars.max(1);
        let mut selected: Vec<String> = Vec::new();
        let mut used_chars = 0usize;
        let mut line_truncated = false;
        let mut next_line = start_line;
        let mut next_column = start_column;
        let mut end_column = start_column.saturating_sub(1);
        for (offset, line) in lines.iter().skip(start_index).take(max_lines).enumerate() {
            let line_index = start_index + offset;
            let line_chars = line.chars().count();
            let take_from = if offset == 0 {
                (start_column - 1).min(line_chars)
            } else {
                0
            };
            let available = line_chars.saturating_sub(take_from);
            let separator_chars = usize::from(!selected.is_empty());
            let remaining = max_chars
                .saturating_sub(used_chars)
                .saturating_sub(separator_chars);
            if remaining == 0 && !selected.is_empty() {
                break;
            }
            if available <= remaining {
                let fragment = if take_from == 0 {
                    (*line).to_owned()
                } else {
                    line.chars().skip(take_from).collect::<String>()
                };
                used_chars += separator_chars + available;
                selected.push(fragment);
                end_column = line_chars;
                next_line = line_index + 2;
                next_column = 1;
                continue;
            }
            let take = remaining.min(available);
            if take > 0 {
                let fragment = line.chars().skip(take_from).take(take).collect::<String>();
                selected.push(fragment);
                end_column = take_from + take;
                next_line = line_index + 1;
                next_column = take_from + take + 1;
                line_truncated = true;
            }
            break;
        }
        let returned_line_count = selected.len();
        let end_line = if returned_line_count == 0 {
            start_line.saturating_sub(1)
        } else {
            start_line + returned_line_count - 1
        };
        let has_more_lines = returned_line_count > 0 && next_line <= line_count;
        let truncated = line_truncated || has_more_lines;
        let next_start_line = truncated.then_some(next_line);
        let next_start_column = truncated.then_some(next_column);
        let selected_content = selected.join("\n");
        let content_character_count = selected_content.chars().count();
        Ok(TextSlice {
            file_id,
            character_count,
            line_count,
            size_bytes: metadata.len(),
            start_line,
            start_column,
            end_line,
            end_column,
            returned_line_count,
            content: selected_content,
            content_character_count,
            truncated,
            line_truncated,
            next_start_line,
            next_start_column,
        })
    }

    fn text_dir(&self, conversation_id: &str) -> PathBuf {
        self.conversation_dir(conversation_id).join("text")
    }

    fn text_file_path(&self, conversation_id: &str, file_id: &str) -> PathBuf {
        let current = self
            .text_dir(conversation_id)
            .join(format!("{file_id}.txt"));
        if current.exists() {
            return current;
        }
        let legacy = self
            .conversation_dir(conversation_id)
            .join("browser-search")
            .join(format!("{file_id}.html"));
        if legacy.exists() { legacy } else { current }
    }
}

fn count_lines(content: &str) -> usize {
    content.lines().count()
}

fn normalize_text_file_id(file_id: &str) -> Result<String, AgentError> {
    let file_id = file_id.trim();
    if file_id.is_empty() {
        return Err(AgentError::validation("缺少 fileId"));
    }
    if file_id.len() != 40 || !file_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AgentError::validation("临时文本 fileId 无效"));
    }
    Ok(file_id.to_ascii_lowercase())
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

    #[tokio::test]
    async fn saves_text_with_totals_and_reads_by_line() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().join("artifacts"));
        let html = "<html>\n<body>\nhello\n</body>\n</html>";
        let saved = store
            .save_text("conv-search", html)
            .await
            .expect("save text");
        assert_eq!(saved.character_count, html.chars().count());
        assert_eq!(saved.line_count, 5);
        assert_eq!(saved.size_bytes, html.len() as u64);
        let slice = store
            .read_text("conv-search", &saved.file_id, 2, 1, 2, 500)
            .await
            .expect("read slice");
        assert_eq!(slice.content, "<body>\nhello");
        assert_eq!(slice.returned_line_count, 2);
        assert_eq!(slice.start_line, 2);
        assert_eq!(slice.end_line, 3);
        assert!(slice.truncated);
        assert_eq!(slice.next_start_line, Some(4));
        assert_eq!(slice.next_start_column, Some(1));

        let remaining = store
            .read_text("conv-search", &saved.file_id, 4, 1, 10, 500)
            .await
            .expect("read remaining lines");
        assert_eq!(remaining.content, "</body>\n</html>");
        assert!(!remaining.truncated);
        assert_eq!(remaining.next_start_line, None);
    }

    #[tokio::test]
    async fn long_text_lines_continue_by_character_column() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().join("artifacts"));
        let html = "一二三四五六";
        let saved = store.save_text("conv-long", html).await.expect("save text");

        let first = store
            .read_text("conv-long", &saved.file_id, 1, 1, 1, 2)
            .await
            .expect("first chunk");
        assert_eq!(first.content, "一二");
        assert!(first.line_truncated);
        assert!(first.truncated);
        assert_eq!(first.next_start_line, Some(1));
        assert_eq!(first.next_start_column, Some(3));

        let second = store
            .read_text("conv-long", &saved.file_id, 1, 3, 1, 2)
            .await
            .expect("second chunk");
        assert_eq!(second.content, "三四");
        assert_eq!(second.start_column, 3);
        assert_eq!(second.end_column, 4);
        assert_eq!(second.next_start_line, Some(1));
        assert_eq!(second.next_start_column, Some(5));

        let last = store
            .read_text("conv-long", &saved.file_id, 1, 5, 1, 2)
            .await
            .expect("last chunk");
        assert_eq!(last.content, "五六");
        assert!(!last.truncated);
        assert_eq!(last.next_start_line, None);
    }

    #[tokio::test]
    async fn rejects_text_paths_and_missing_files() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().join("artifacts"));
        let saved = store
            .save_text("conv-safe", "<html>ok</html>")
            .await
            .expect("save text");
        assert!(matches!(
            store
                .read_text("conv-safe", "/tmp/rendered.txt", 1, 1, 80, 500)
                .await,
            Err(AgentError::Validation(_))
        ));
        assert!(matches!(
            store
                .read_text("conv-safe", "../secret.txt", 1, 1, 80, 500)
                .await,
            Err(AgentError::Validation(_))
        ));
        assert!(matches!(
            store
                .read_text(
                    "conv-safe",
                    &format!("{}.txt", saved.file_id),
                    1,
                    1,
                    80,
                    500
                )
                .await,
            Err(AgentError::Validation(_))
        ));
        assert!(matches!(
            store
                .read_text("conv-other", &saved.file_id, 1, 1, 80, 500)
                .await,
            Err(AgentError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn reads_legacy_search_text_artifacts_by_file_id() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ArtifactStore::new(root.path().join("artifacts"));
        let directory = store.conversation_dir("conv-legacy").join("browser-search");
        std::fs::create_dir_all(&directory).expect("legacy dir");
        let file_id = "0123456789abcdef0123456789abcdef01234567";
        std::fs::write(directory.join(format!("{file_id}.html")), "legacy\nhtml")
            .expect("legacy file");
        let slice = store
            .read_text("conv-legacy", file_id, 1, 1, 10, 500)
            .await
            .expect("legacy read");
        assert_eq!(slice.content, "legacy\nhtml");
    }
}

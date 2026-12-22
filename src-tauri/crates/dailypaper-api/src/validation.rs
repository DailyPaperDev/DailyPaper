//! Shared IPC argument validation helpers.

pub(crate) fn clean_paper_id(paper_id: &str) -> Result<String, String> {
    let cleaned = paper_id.trim();
    if cleaned.is_empty() {
        return Err("paperId 必须是非空字符串".to_owned());
    }
    Ok(cleaned.to_owned())
}

pub(crate) fn clean_annotation_id(annotation_id: &str) -> Result<String, String> {
    let cleaned = annotation_id.trim();
    if cleaned.is_empty() {
        return Err("标注 ID 不能为空".to_owned());
    }
    Ok(cleaned.to_owned())
}

mod support;

use std::fs;

use dailypaper_agent::{AgentError, AgentRunContext, resolve_active_pdf};
use dailypaper_pdf::PdfServiceError;

use support::{add_attachment, create_paper, minimal_text_pdf, test_context};

#[tokio::test]
async fn resolve_active_pdf_tries_every_library_attachment() {
    let context = test_context().await;
    let paper_id = create_paper(&context.storage, "10.1000/attachments", "Attachment Paper").await;
    add_attachment(
        &context.storage,
        &context.pdf_dir,
        &paper_id,
        "att-invalid",
        "111111111111111111111111.pdf",
        b"not a pdf",
    )
    .await;
    add_attachment(
        &context.storage,
        &context.pdf_dir,
        &paper_id,
        "att-valid",
        "222222222222222222222222.pdf",
        &minimal_text_pdf("Second attachment is valid"),
    )
    .await;

    let indexed = resolve_active_pdf(
        &context.pdf,
        &context.storage,
        &AgentRunContext {
            paper_id: Some(paper_id.clone()),
            ..Default::default()
        },
    )
    .await
    .expect("second attachment indexes");
    assert_eq!(indexed.attachment_id.as_deref(), Some("att-valid"));
    assert_eq!(indexed.source_id, "attachment:att-valid");
    assert_eq!(indexed.paper_id.as_deref(), Some(paper_id.as_str()));
    assert_eq!(indexed.page_count(), 1);
}

#[tokio::test]
async fn resolve_active_pdf_preserves_the_most_informative_attachment_error() {
    let context = test_context().await;
    let paper_id = create_paper(&context.storage, "10.1000/errors", "Error Paper").await;
    add_attachment(
        &context.storage,
        &context.pdf_dir,
        &paper_id,
        "att-missing",
        "333333333333333333333333.pdf",
        &minimal_text_pdf("removed"),
    )
    .await;
    fs::remove_file(
        context
            .pdf_dir
            .join("library")
            .join("333333333333333333333333.pdf"),
    )
    .expect("remove pdf");
    add_attachment(
        &context.storage,
        &context.pdf_dir,
        &paper_id,
        "att-invalid",
        "444444444444444444444444.pdf",
        b"not a pdf",
    )
    .await;

    let error = resolve_active_pdf(
        &context.pdf,
        &context.storage,
        &AgentRunContext {
            paper_id: Some(paper_id),
            ..Default::default()
        },
    )
    .await
    .expect_err("all attachments fail");
    assert!(
        matches!(
            &error,
            AgentError::Pdf(PdfServiceError::Validation(message))
                if message == "附件不是有效 PDF"
        ),
        "unexpected error: {error:?}"
    );
}

#[tokio::test]
async fn resolve_active_pdf_rejects_attachment_from_another_paper() {
    let context = test_context().await;
    let first_paper = create_paper(&context.storage, "10.1000/first", "First Paper").await;
    let second_paper = create_paper(&context.storage, "10.1000/second", "Second Paper").await;
    add_attachment(
        &context.storage,
        &context.pdf_dir,
        &first_paper,
        "att-first",
        "555555555555555555555555.pdf",
        &minimal_text_pdf("First paper"),
    )
    .await;

    let error = resolve_active_pdf(
        &context.pdf,
        &context.storage,
        &AgentRunContext {
            paper_id: Some(second_paper),
            attachment_id: Some("att-first".to_owned()),
            ..Default::default()
        },
    )
    .await
    .expect_err("wrong paper");
    assert!(
        matches!(&error, AgentError::Validation(message) if message == "PDF 附件不属于当前论文"),
        "unexpected error: {error:?}"
    );
}

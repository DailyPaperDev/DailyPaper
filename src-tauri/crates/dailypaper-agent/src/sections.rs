use std::collections::HashSet;

use dailypaper_pdf::{PdfPageDocument, PdfPageIndex};

use crate::{error::AgentError, pdf_context::IndexedPdf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaperSection {
    pub id: String,
    pub name: String,
    pub start_page_index: usize,
    pub end_page_index: usize,
    pub start_line: Option<usize>,
    pub end_line: Option<usize>,
    pub character_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum StandardSection {
    Abstract,
    Introduction,
    Background,
    Methods,
    Results,
    Discussion,
    ResultsDiscussion,
    Conclusion,
    References,
    Acknowledgements,
    Supplementary,
    Funding,
    DataAvailability,
    AuthorContributions,
    Conflicts,
    Ethics,
}

impl StandardSection {
    fn id(self) -> &'static str {
        match self {
            Self::Abstract => "abstract",
            Self::Introduction => "introduction",
            Self::Background => "background",
            Self::Methods => "methods",
            Self::Results => "results",
            Self::Discussion => "discussion",
            Self::ResultsDiscussion => "results-discussion",
            Self::Conclusion => "conclusion",
            Self::References => "references",
            Self::Acknowledgements => "acknowledgements",
            Self::Supplementary => "supplementary",
            Self::Funding => "funding",
            Self::DataAvailability => "data-availability",
            Self::AuthorContributions => "author-contributions",
            Self::Conflicts => "conflicts",
            Self::Ethics => "ethics",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Abstract => "Abstract",
            Self::Introduction => "Introduction",
            Self::Background => "Background",
            Self::Methods => "Methods",
            Self::Results => "Results",
            Self::Discussion => "Discussion",
            Self::ResultsDiscussion => "Results and Discussion",
            Self::Conclusion => "Conclusion",
            Self::References => "References",
            Self::Acknowledgements => "Acknowledgements",
            Self::Supplementary => "Supplementary Material",
            Self::Funding => "Funding",
            Self::DataAvailability => "Data Availability",
            Self::AuthorContributions => "Author Contributions",
            Self::Conflicts => "Conflicts of Interest",
            Self::Ethics => "Ethics",
        }
    }
}

#[derive(Clone, Debug)]
struct HeadingCandidate {
    page_index: usize,
    line_index: Option<usize>,
    name: String,
    standard: Option<StandardSection>,
    order: usize,
}

impl HeadingCandidate {
    fn identity(&self) -> String {
        self.standard
            .map(|section| format!("std:{}", section.id()))
            .unwrap_or_else(|| format!("name:{}", heading_key(&self.name)))
    }
}

pub fn detect_paper_sections(pdf: &IndexedPdf) -> Result<Vec<PaperSection>, AgentError> {
    let mut pages = Vec::with_capacity(pdf.page_count());
    for page_index in 0..pdf.page_count() {
        pages.push(pdf.page_document(page_index)?);
    }
    Ok(detect_sections_from_pages(&pages))
}

pub fn detect_sections_from_pages(pages: &[PdfPageDocument]) -> Vec<PaperSection> {
    if pages.is_empty() {
        return Vec::new();
    }

    let mut accepted: Vec<HeadingCandidate> = Vec::new();
    let mut seen = HashSet::new();
    for (page_index, document) in pages.iter().enumerate() {
        let lines = document.markdown.lines().collect::<Vec<_>>();
        let mut page_candidates = Vec::new();

        for (line_index, line) in lines.iter().enumerate() {
            let Some(heading_text) = markdown_heading_text(line) else {
                continue;
            };
            let (top_level, clean) = clean_heading_text(heading_text);
            if !top_level {
                continue;
            }
            if let Some(standard) = match_standard_heading(&clean) {
                page_candidates.push(HeadingCandidate {
                    page_index,
                    line_index: Some(line_index),
                    name: standard.name().to_owned(),
                    standard: Some(standard),
                    order: line_index.saturating_mul(4),
                });
            }
        }

        for (line_index, line) in lines.iter().enumerate() {
            if markdown_heading_text(line).is_some() {
                continue;
            }
            let trimmed = line.trim();
            if !is_standalone_heading_line(trimmed) {
                continue;
            }
            let (top_level, clean) = clean_heading_text(trimmed);
            if !top_level {
                continue;
            }
            if let Some(standard) = match_standard_heading(&clean) {
                page_candidates.push(HeadingCandidate {
                    page_index,
                    line_index: Some(line_index),
                    name: standard.name().to_owned(),
                    standard: Some(standard),
                    order: line_index.saturating_mul(4),
                });
            }
        }

        let body_font = body_font_size(&document.page);
        let page_height = document.page.height.max(1.0);
        let mut spans = document.page.spans.iter().collect::<Vec<_>>();
        spans.sort_by_key(|span| span.reading_order);
        for span in spans {
            let (top_level, clean) = clean_heading_text(&span.text);
            if !top_level || clean.is_empty() || clean.chars().count() > 100 {
                continue;
            }
            if span.bbox[1] < page_height * 0.045 || span.bbox[3] > page_height * 0.955 {
                continue;
            }
            if let Some(standard) = match_standard_heading(&clean) {
                page_candidates.push(HeadingCandidate {
                    page_index,
                    line_index: find_heading_line(&lines, &clean),
                    name: standard.name().to_owned(),
                    standard: Some(standard),
                    order: 10_000 + span.reading_order,
                });
                continue;
            }
            if body_font > 0.0
                && span.font_size >= body_font * 1.20
                && looks_like_title_heading(&clean)
                && !is_noise_heading(&clean)
            {
                page_candidates.push(HeadingCandidate {
                    page_index,
                    line_index: find_heading_line(&lines, &clean),
                    name: clean,
                    standard: None,
                    order: 10_000 + span.reading_order,
                });
            }
        }

        page_candidates
            .sort_by_key(|candidate| (candidate.line_index.unwrap_or(usize::MAX), candidate.order));
        let mut page_seen = HashSet::new();
        for candidate in page_candidates {
            let identity = candidate.identity();
            if !page_seen.insert(identity.clone()) || !seen.insert(identity) {
                continue;
            }
            accepted.push(candidate);
        }
    }

    if accepted.is_empty() {
        let last_page = pages.len() - 1;
        return vec![PaperSection {
            id: "full-text".to_owned(),
            name: "Full Text".to_owned(),
            start_page_index: 0,
            end_page_index: last_page,
            start_line: None,
            end_line: None,
            character_count: section_character_count(pages, 0, None, last_page, None),
        }];
    }

    accepted.sort_by_key(|candidate| {
        (
            candidate.page_index,
            candidate.line_index.unwrap_or(usize::MAX),
            candidate.order,
        )
    });

    let mut sections = Vec::new();
    if let Some(first) = accepted.first() {
        let has_content_before = first.page_index > 0 || first.line_index.unwrap_or(0) > 0;
        if has_content_before
            && first.standard != Some(StandardSection::Abstract)
            && let Some((end_page, end_line)) = end_before(first.page_index, first.line_index)
        {
            let character_count = section_character_count(pages, 0, Some(0), end_page, end_line);
            if character_count > 0 {
                sections.push(PaperSection {
                    id: "abstract".to_owned(),
                    name: "Abstract".to_owned(),
                    start_page_index: 0,
                    end_page_index: end_page,
                    start_line: Some(0),
                    end_line,
                    character_count,
                });
            }
        }
    }

    for (index, candidate) in accepted.iter().enumerate() {
        let (end_page_index, end_line) = match accepted.get(index + 1) {
            Some(next) => end_before_or_shared_page(candidate, next),
            None => (pages.len() - 1, None),
        };
        if end_page_index < candidate.page_index {
            continue;
        }
        let character_count = section_character_count(
            pages,
            candidate.page_index,
            candidate.line_index,
            end_page_index,
            end_line,
        );
        if character_count == 0 {
            continue;
        }
        let id = candidate
            .standard
            .map(|section| section.id().to_owned())
            .unwrap_or_else(|| slugify_heading(&candidate.name, index));
        let name = candidate
            .standard
            .map(|section| section.name().to_owned())
            .unwrap_or_else(|| candidate.name.clone());
        sections.push(PaperSection {
            id,
            name,
            start_page_index: candidate.page_index,
            end_page_index,
            start_line: candidate.line_index,
            end_line,
            character_count,
        });
    }

    if sections.is_empty() {
        let last_page = pages.len() - 1;
        vec![PaperSection {
            id: "full-text".to_owned(),
            name: "Full Text".to_owned(),
            start_page_index: 0,
            end_page_index: last_page,
            start_line: None,
            end_line: None,
            character_count: section_character_count(pages, 0, None, last_page, None),
        }]
    } else {
        sections
    }
}

pub fn find_paper_section<'a>(
    sections: &'a [PaperSection],
    requested: &str,
) -> Option<&'a PaperSection> {
    let requested_key = heading_key(requested);
    let requested_standard = match_standard_heading(requested);
    sections.iter().find(|section| {
        section.id.eq_ignore_ascii_case(requested.trim())
            || section.name.eq_ignore_ascii_case(requested.trim())
            || heading_key(&section.name) == requested_key
            || requested_standard.is_some_and(|standard| standard.id() == section.id)
    })
}

pub fn section_for_page(sections: &[PaperSection], page_index: usize) -> Option<&PaperSection> {
    sections
        .iter()
        .find(|section| section.start_page_index == page_index)
        .or_else(|| {
            sections.iter().find(|section| {
                section.start_page_index <= page_index && page_index <= section.end_page_index
            })
        })
}

pub fn section_page_content(
    pdf: &IndexedPdf,
    section: &PaperSection,
    page_index: usize,
) -> Result<String, AgentError> {
    let document = pdf.page_document(page_index)?;
    Ok(section_page_content_from_document(
        section, page_index, &document,
    ))
}

pub fn section_full_text(pdf: &IndexedPdf, section: &PaperSection) -> Result<String, AgentError> {
    if section.start_page_index > section.end_page_index {
        return Ok(String::new());
    }
    let mut pages = Vec::new();
    for page_index in section.start_page_index..=section.end_page_index {
        let content = section_page_content(pdf, section, page_index)?;
        if !content.is_empty() {
            pages.push(content);
        }
    }
    Ok(pages.join("\n"))
}

pub fn slice_section_text(text: &str, start_offset: usize, max_chars: usize) -> (String, bool) {
    let total_chars = text.chars().count();
    if start_offset >= total_chars || max_chars == 0 {
        return (String::new(), start_offset < total_chars);
    }
    let content = text
        .chars()
        .skip(start_offset)
        .take(max_chars)
        .collect::<String>();
    let returned = content.chars().count();
    let truncated = start_offset.saturating_add(returned) < total_chars;
    (content, truncated)
}

fn section_page_content_from_document(
    section: &PaperSection,
    page_index: usize,
    document: &PdfPageDocument,
) -> String {
    if page_index < section.start_page_index || page_index > section.end_page_index {
        return String::new();
    }
    let lines = document.markdown.lines().collect::<Vec<_>>();
    let start = if page_index == section.start_page_index {
        section.start_line.unwrap_or(0).min(lines.len())
    } else {
        0
    };
    let end = if page_index == section.end_page_index {
        section.end_line.unwrap_or(lines.len()).min(lines.len())
    } else {
        lines.len()
    };
    if start >= end {
        return String::new();
    }
    lines[start..end].join("\n")
}

fn section_character_count(
    pages: &[PdfPageDocument],
    start_page: usize,
    start_line: Option<usize>,
    end_page: usize,
    end_line: Option<usize>,
) -> usize {
    if start_page > end_page || end_page >= pages.len() {
        return 0;
    }
    let section = PaperSection {
        id: String::new(),
        name: String::new(),
        start_page_index: start_page,
        end_page_index: end_page,
        start_line,
        end_line,
        character_count: 0,
    };
    let mut parts = Vec::new();
    for (page_index, page) in pages
        .iter()
        .enumerate()
        .skip(start_page)
        .take(end_page.saturating_sub(start_page).saturating_add(1))
    {
        let content = section_page_content_from_document(&section, page_index, page);
        if !content.is_empty() {
            parts.push(content);
        }
    }
    parts.join("\n").chars().count()
}

fn end_before(page_index: usize, line_index: Option<usize>) -> Option<(usize, Option<usize>)> {
    if page_index == 0 {
        return match line_index {
            Some(line) if line > 0 => Some((0, Some(line))),
            _ => None,
        };
    }
    match line_index {
        Some(0) | None => Some((page_index - 1, None)),
        Some(line) => Some((page_index, Some(line))),
    }
}

fn end_before_or_shared_page(
    current: &HeadingCandidate,
    next: &HeadingCandidate,
) -> (usize, Option<usize>) {
    if next.page_index == current.page_index {
        return (current.page_index, next.line_index);
    }
    match end_before(next.page_index, next.line_index) {
        Some((page, line)) if page >= current.page_index => (page, line),
        _ => (current.page_index, None),
    }
}

fn markdown_heading_text(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let hashes = trimmed
        .chars()
        .take_while(|character| *character == '#')
        .count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some(rest.trim())
}

fn clean_heading_text(text: &str) -> (bool, String) {
    let mut value = text.trim();
    while let Some(stripped) = value.strip_prefix('#') {
        value = stripped.trim_start();
    }
    value = value.trim_matches(|character| matches!(character, '*' | '_' | '`'));
    let (top_level, without_number) = strip_heading_numbering(value);
    let collapsed = without_number
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let clean = collapsed
        .trim_end_matches([':', '：', '.', '。'])
        .trim()
        .to_owned();
    (top_level, clean)
}

fn strip_heading_numbering(text: &str) -> (bool, &str) {
    let Some((first, rest)) = text.split_once(char::is_whitespace) else {
        return (true, text);
    };
    let token = first.trim_end_matches(['.', ')', '、']);
    if token.is_empty() {
        return (true, text);
    }
    let trailing_punctuation =
        first.ends_with('.') || first.ends_with(')') || first.ends_with('、');
    if token
        .chars()
        .all(|character| character.is_ascii_digit() || character == '.')
    {
        let top_level = !token.contains('.');
        return (top_level, rest.trim_start());
    }
    if is_roman_numeral(token) && (token.len() > 1 || trailing_punctuation) {
        return (true, rest.trim_start());
    }
    if trailing_punctuation
        && token.len() == 1
        && token
            .chars()
            .all(|character| character.is_ascii_alphabetic())
    {
        return (true, rest.trim_start());
    }
    (true, text)
}

fn is_roman_numeral(token: &str) -> bool {
    !token.is_empty()
        && token.chars().all(|character| {
            matches!(
                character.to_ascii_uppercase(),
                'I' | 'V' | 'X' | 'L' | 'C' | 'D' | 'M'
            )
        })
}

fn heading_key(text: &str) -> String {
    let (_, clean) = clean_heading_text(text);
    clean
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn match_standard_heading(text: &str) -> Option<StandardSection> {
    let (top_level, clean) = clean_heading_text(text);
    if !top_level {
        return None;
    }
    let key = clean
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    if key.is_empty() {
        return None;
    }
    if matches!(
        key.as_str(),
        "resultsanddiscussion"
            | "resultanddiscussion"
            | "resultsdiscussion"
            | "resultsanddiscussions"
    ) {
        return Some(StandardSection::ResultsDiscussion);
    }
    if matches!(key.as_str(), "abstract" | "summary" | "structuredabstract") {
        return Some(StandardSection::Abstract);
    }
    if matches!(key.as_str(), "introduction" | "intro") || key.starts_with("introduction") {
        return Some(StandardSection::Introduction);
    }
    if matches!(key.as_str(), "background" | "backgroundinformation")
        || key.starts_with("backgroundand")
    {
        return Some(StandardSection::Background);
    }
    if matches!(
        key.as_str(),
        "method"
            | "methods"
            | "methodology"
            | "materialsandmethods"
            | "materialandmethods"
            | "methodsandmaterials"
            | "methodsmaterials"
            | "experimentalprocedures"
            | "experimentalsection"
            | "experimentalmethods"
            | "methodsandstudy"
    ) || key.starts_with("materialsandmethods")
        || key.starts_with("methodsand")
    {
        return Some(StandardSection::Methods);
    }
    if matches!(
        key.as_str(),
        "result" | "results" | "resultsandanalysis" | "resultsection"
    ) {
        return Some(StandardSection::Results);
    }
    if matches!(
        key.as_str(),
        "discussion" | "discussions" | "generaldiscussion"
    ) {
        return Some(StandardSection::Discussion);
    }
    if matches!(
        key.as_str(),
        "conclusion" | "conclusions" | "concludingremarks"
    ) || key.starts_with("conclusion")
    {
        return Some(StandardSection::Conclusion);
    }
    if matches!(
        key.as_str(),
        "reference" | "references" | "bibliography" | "literaturecited" | "workscited"
    ) || key.starts_with("references")
    {
        return Some(StandardSection::References);
    }
    if matches!(
        key.as_str(),
        "acknowledgement"
            | "acknowledgements"
            | "acknowledgment"
            | "acknowledgments"
            | "acknowledgementstatement"
            | "acknowledgmentstatement"
    ) {
        return Some(StandardSection::Acknowledgements);
    }
    if matches!(
        key.as_str(),
        "supplementary"
            | "supplementarymaterial"
            | "supplementarymaterials"
            | "supplementaryinformation"
            | "supportinginformation"
            | "supplementalinformation"
            | "supplementarydata"
            | "appendix"
            | "appendices"
    ) || key.starts_with("supplementary")
        || key.starts_with("supportinginformation")
        || key.starts_with("appendix")
    {
        return Some(StandardSection::Supplementary);
    }
    if matches!(
        key.as_str(),
        "funding"
            | "fundingstatement"
            | "fundinginformation"
            | "financialsupport"
            | "grantinformation"
            | "fundingacknowledgements"
    ) {
        return Some(StandardSection::Funding);
    }
    if matches!(
        key.as_str(),
        "dataavailability"
            | "dataavailabilitystatement"
            | "availabilityofdata"
            | "dataandcodeavailability"
            | "dataavailabilityandaccess"
    ) || key.starts_with("dataavailability")
    {
        return Some(StandardSection::DataAvailability);
    }
    if matches!(
        key.as_str(),
        "authorcontributions"
            | "authorscontributions"
            | "authorcontribution"
            | "contributions"
            | "authorcontributionsstatement"
    ) {
        return Some(StandardSection::AuthorContributions);
    }
    if matches!(
        key.as_str(),
        "conflictofinterest"
            | "conflictsofinterest"
            | "competinginterests"
            | "declarationofcompetinginterest"
            | "declarationofcompetinginterests"
            | "declarationofinterests"
            | "declarationofconflictofinterest"
            | "disclosurestatement"
    ) {
        return Some(StandardSection::Conflicts);
    }
    if matches!(
        key.as_str(),
        "ethics" | "ethicsstatement" | "ethicalapproval" | "institutionalreviewboardstatement"
    ) {
        return Some(StandardSection::Ethics);
    }
    None
}

fn is_standalone_heading_line(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 120 {
        return false;
    }
    if trimmed.starts_with(['-', '*', '•', '·']) {
        return false;
    }
    let words = trimmed.split_whitespace().count();
    if words == 0 || words > 14 {
        return false;
    }
    !trimmed.ends_with([',', ';', '?', '!'])
}

fn looks_like_title_heading(text: &str) -> bool {
    if !is_standalone_heading_line(text) {
        return false;
    }
    let first_alphanumeric = text.chars().find(|character| character.is_alphanumeric());
    first_alphanumeric.is_some_and(|character| character.is_uppercase()) && !text.ends_with('.')
}

fn is_noise_heading(text: &str) -> bool {
    let key = heading_key(text);
    matches!(
        key.as_str(),
        "keywords" | "keyword" | "highlights" | "authorsummary" | "runningtitle" | "shorttitle"
    )
}

fn find_heading_line(lines: &[&str], heading: &str) -> Option<usize> {
    let target = heading_key(heading);
    if target.is_empty() {
        return None;
    }
    lines
        .iter()
        .position(|line| heading_key(markdown_heading_text(line).unwrap_or(line)) == target)
}

fn body_font_size(page: &PdfPageIndex) -> f64 {
    let mut sizes = page
        .spans
        .iter()
        .filter(|span| span.text.chars().count() >= 20)
        .map(|span| span.font_size)
        .filter(|size| size.is_finite() && *size > 1.0)
        .collect::<Vec<_>>();
    if sizes.is_empty() {
        sizes = page
            .spans
            .iter()
            .map(|span| span.font_size)
            .filter(|size| size.is_finite() && *size > 1.0)
            .collect();
    }
    if sizes.is_empty() {
        return 0.0;
    }
    sizes.sort_by(f64::total_cmp);
    sizes[sizes.len() / 2]
}

fn slugify_heading(name: &str, index: usize) -> String {
    let mut slug = String::new();
    let mut previous_dash = false;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
            previous_dash = false;
        } else if !previous_dash && !slug.is_empty() {
            slug.push('-');
            previous_dash = true;
        }
    }
    let slug = slug.trim_matches('-').chars().take(48).collect::<String>();
    if slug.is_empty() {
        format!("section-{}", index + 1)
    } else {
        slug
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dailypaper_pdf::{PdfPageIndex, PdfTextSpan};

    fn document(page_index: usize, markdown: &str, headings: &[(&str, f64)]) -> PdfPageDocument {
        let spans = headings
            .iter()
            .enumerate()
            .map(|(index, (text, font_size))| PdfTextSpan {
                id: format!("p{page_index}-s{index}"),
                text: (*text).to_owned(),
                bbox: [
                    72.0,
                    72.0 + index as f64 * 20.0,
                    320.0,
                    88.0 + index as f64 * 20.0,
                ],
                font_name: "Helvetica".to_owned(),
                font_size: *font_size,
                rotation_degrees: 0.0,
                reading_order: index,
            })
            .collect::<Vec<_>>();
        PdfPageDocument {
            page: PdfPageIndex {
                page_index,
                width: 612.0,
                height: 792.0,
                rotation: 0,
                visible_box: [0.0, 0.0, 612.0, 792.0],
                media_box: [0.0, 0.0, 612.0, 792.0],
                spans,
                images: Vec::new(),
                reading_order: Vec::new(),
                markdown_file: String::new(),
            },
            markdown: markdown.to_owned(),
        }
    }

    #[test]
    fn detects_standard_sections_and_splits_shared_pages() {
        let pages = vec![
            document(0, "# Abstract\nWe study a method.", &[("Abstract", 18.0)]),
            document(
                1,
                "# 1 Introduction\nIntro text.\n# 2 Methods\nMethods text.",
                &[("Introduction", 18.0), ("Methods", 18.0)],
            ),
            document(
                2,
                "# Results\nResults text.\n# Discussion\nDiscussion text.",
                &[("Results", 18.0), ("Discussion", 18.0)],
            ),
            document(3, "# References\n[1] Reference", &[("References", 18.0)]),
        ];
        let sections = detect_sections_from_pages(&pages);
        assert_eq!(
            sections
                .iter()
                .map(|section| section.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Abstract",
                "Introduction",
                "Methods",
                "Results",
                "Discussion",
                "References"
            ]
        );
        let introduction = &sections[1];
        assert_eq!(introduction.start_page_index, 1);
        assert_eq!(introduction.end_page_index, 1);
        assert_eq!(
            section_page_content_from_document(introduction, 1, &pages[1]),
            "# 1 Introduction\nIntro text."
        );
        let methods = &sections[2];
        assert_eq!(methods.start_page_index, 1);
        assert_eq!(methods.end_page_index, 1);
        assert_eq!(
            section_page_content_from_document(methods, 1, &pages[1]),
            "# 2 Methods\nMethods text."
        );
        assert_eq!(
            section_page_content_from_document(methods, 2, &pages[2]),
            ""
        );
        assert_eq!(
            section_page_content_from_document(&sections[3], 2, &pages[2]),
            "# Results\nResults text."
        );
        let discussion = &sections[4];
        assert_eq!(
            section_page_content_from_document(discussion, 2, &pages[2]),
            "# Discussion\nDiscussion text."
        );
        assert_eq!(
            section_page_content_from_document(&sections[5], 3, &pages[3]),
            "# References\n[1] Reference"
        );
    }

    #[test]
    fn detects_plain_numbered_headings_without_markdown_markers() {
        let pages = vec![document(
            0,
            "Title line\nAbstract\nSummary text\n1. Introduction\nBody text",
            &[("1. Introduction", 12.0)],
        )];
        let sections = detect_sections_from_pages(&pages);
        assert_eq!(
            sections
                .iter()
                .map(|section| section.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Abstract", "Introduction"]
        );
        assert_eq!(
            section_page_content_from_document(&sections[0], 0, &pages[0]),
            "Abstract\nSummary text"
        );
        assert_eq!(
            section_page_content_from_document(&sections[1], 0, &pages[0]),
            "1. Introduction\nBody text"
        );
    }

    #[test]
    fn uses_larger_span_headings_and_falls_back_to_full_text() {
        let pages = vec![
            document(
                0,
                "Paper title\nBody paragraph",
                &[
                    ("Study Design", 18.0),
                    (
                        "Body paragraph with enough characters for font detection",
                        12.0,
                    ),
                ],
            ),
            document(1, "Methods details", &[("Methods", 18.0)]),
        ];
        let sections = detect_sections_from_pages(&pages);
        assert_eq!(
            sections
                .iter()
                .map(|section| section.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Study Design", "Methods"]
        );
        assert_eq!(sections[0].start_page_index, 0);
        assert_eq!(sections[1].start_page_index, 1);

        let fallback =
            detect_sections_from_pages(&[document(0, "Only body text", &[("Body", 12.0)])]);
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].id, "full-text");
    }

    #[test]
    fn resolves_section_aliases_and_pages() {
        let sections = detect_sections_from_pages(&[document(
            0,
            "# Introduction\nIntro\n# Materials and Methods\nMethods\n# Results\nRes\n# Discussion\nDisc\n# References\nRefs",
            &[],
        )]);
        assert_eq!(
            find_paper_section(&sections, "intro").unwrap().id,
            "introduction"
        );
        assert_eq!(
            find_paper_section(&sections, "materials and methods")
                .unwrap()
                .id,
            "methods"
        );
        assert_eq!(section_for_page(&sections, 0).unwrap().id, "introduction");
    }

    #[test]
    fn slices_section_text_by_character_offset() {
        let text = "一二三四五六";
        let (first, truncated) = slice_section_text(text, 0, 2);
        assert_eq!(first, "一二");
        assert!(truncated);
        let (second, truncated) = slice_section_text(text, 2, 2);
        assert_eq!(second, "三四");
        assert!(truncated);
        let (last, truncated) = slice_section_text(text, 4, 2);
        assert_eq!(last, "五六");
        assert!(!truncated);
        let (empty, truncated) = slice_section_text(text, 6, 2);
        assert!(empty.is_empty());
        assert!(!truncated);
    }
}

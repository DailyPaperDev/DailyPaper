"""Retrieve and extract the full text of a paper for on-demand AI insights.

Insights must not be generated from the abstract alone. Sources are tried in
this order: a locally downloaded open-access PDF, a cached or newly discovered
open-access PDF, and Europe PMC full-text XML. If no real full text can be
extracted, ``FullTextError`` is raised so the caller can tell the reader that
generation is unavailable instead of silently falling back to the abstract.
"""

from __future__ import annotations

import json
import re
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from xml.etree import ElementTree as ET

from pypdf import PdfReader

from dailypaper import pdf as pdf_lookup
from dailypaper import pdfstore, store

USER_AGENT = "DailyPaper/0.5.0 (full-text retrieval)"
FETCH_TIMEOUT = 20
EUROPE_PMC_SEARCH = "https://www.ebi.ac.uk/europepmc/webservices/rest/search"
EUROPE_PMC_XML = "https://www.ebi.ac.uk/europepmc/webservices/rest/{pmcid}/fullTextXML"
MIN_FULL_TEXT_CHARS = 200
FULL_TEXT_UNAVAILABLE_MESSAGE = (
    "无法获取论文全文，暂时无法生成方法与贡献解读。"
    "请在收藏夹中下载开放获取 PDF 或稍后重试。"
)


class FullTextError(RuntimeError):
    """A safe, user-facing full-text failure. Never contains credentials or raw URLs."""

    def __init__(self, message: str, category: str = "unavailable") -> None:
        super().__init__(message)
        self.message = message
        self.category = category


@dataclass(frozen=True)
class FullTextResult:
    text: str
    source: str
    local_pdf: dict[str, Any] | None = None


def _clean_text(value: str) -> str:
    """Normalize extracted text while keeping paragraph/line boundaries."""
    lines = []
    for line in value.replace("\x00", " ").splitlines():
        cleaned = " ".join(line.split())
        if cleaned:
            lines.append(cleaned)
    return "\n".join(lines).strip()


def extract_pdf_text(path: str | Path) -> str:
    """Extract readable text from a local PDF with pypdf."""
    pdf_path = Path(path)
    if not pdf_path.is_file():
        raise FullTextError("本地 PDF 文件不存在，无法获取论文全文", "extract")
    try:
        reader = PdfReader(str(pdf_path))
        if getattr(reader, "is_encrypted", False):
            try:
                decrypted = reader.decrypt("")
            except Exception:  # noqa: BLE001 - classify as a safe extraction failure
                decrypted = 0
            if not decrypted:
                raise FullTextError("本地 PDF 已加密，无法提取论文全文", "extract")
        chunks: list[str] = []
        for page in reader.pages:
            try:
                extracted = page.extract_text() or ""
            except Exception:  # noqa: BLE001 - keep other readable pages usable
                continue
            cleaned = _clean_text(extracted)
            if cleaned:
                chunks.append(cleaned)
    except FullTextError:
        raise
    except Exception:  # noqa: BLE001 - pypdf errors are not safe to expose directly
        raise FullTextError("无法读取本地 PDF 的论文全文", "extract") from None
    text = "\n\n".join(chunks).strip()
    if len(text) < MIN_FULL_TEXT_CHARS:
        raise FullTextError("本地 PDF 未提取到足够的正文文本，可能是扫描版", "extract")
    return text


def _local_name(tag: Any) -> str:
    return str(tag).rsplit("}", 1)[-1] if isinstance(tag, str) else ""


def extract_jats_text(xml: bytes | str) -> str:
    """Extract body paragraphs, headings, captions and table cells from JATS XML."""
    try:
        root = ET.fromstring(xml)
    except (ET.ParseError, ValueError):
        return ""
    body = next((node for node in root.iter() if _local_name(node.tag) == "body"), None)
    if body is None:
        return ""
    block_tags = {
        "p", "title", "subtitle", "caption", "label", "list-item",
        "disp-quote", "speech", "td", "th",
    }
    chunks: list[str] = []

    def walk(node: ET.Element) -> None:
        if _local_name(node.tag) in block_tags:
            text = " ".join("".join(node.itertext()).split())
            if text:
                chunks.append(text)
            return
        for child in list(node):
            walk(child)

    walk(body)
    if not chunks:
        return " ".join("".join(body.itertext()).split()).strip()
    return "\n".join(chunks).strip()


def _http_get_bytes(url: str, timeout: int = FETCH_TIMEOUT) -> bytes:
    request = urllib.request.Request(
        url,
        headers={
            "User-Agent": USER_AGENT,
            "Accept": "application/json, application/xml, text/xml, */*",
        },
    )
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return response.read()


def fetch_europepmc_full_text(doi: str, timeout: int = FETCH_TIMEOUT) -> str | None:
    """Best-effort Europe PMC full-text XML lookup by DOI. Returns None on any failure."""
    doi = (doi or "").strip()
    if not doi:
        return None
    try:
        query = urllib.parse.urlencode({
            "query": f'DOI:"{doi}"',
            "format": "json",
            "resultType": "core",
            "pageSize": 1,
        })
        payload = json.loads(_http_get_bytes(f"{EUROPE_PMC_SEARCH}?{query}", timeout).decode("utf-8"))
        results = (payload.get("resultList") or {}).get("result") or []
        pmcid = ""
        for item in results:
            if isinstance(item, dict) and item.get("pmcid"):
                pmcid = str(item["pmcid"]).strip()
                break
        if not re.fullmatch(r"PMC\d+", pmcid):
            return None
        xml = _http_get_bytes(EUROPE_PMC_XML.format(pmcid=pmcid), timeout)
        text = extract_jats_text(xml)
        return text if len(text) >= MIN_FULL_TEXT_CHARS else None
    except Exception:  # noqa: BLE001 - fallback source: any failure means unavailable
        return None


def _local_pdf_text(paper_id: str, db_path: str | Path | None = None) -> tuple[str | None, dict[str, Any] | None]:
    record = pdfstore.local_pdf_for(paper_id, db_path)
    if not record:
        return None, None
    try:
        path = pdfstore.resolve_pdf_path(str(record.get("fileName") or ""))
        text = extract_pdf_text(path)
    except (pdfstore.PdfDownloadError, FullTextError):
        return None, record
    return text, record


def load_full_text(
    paper_id: str,
    db_path: str | Path | None = None,
    *,
    opener: Any | None = None,
    timeout: int = FETCH_TIMEOUT,
) -> FullTextResult:
    """Load full article text for a paper or raise ``FullTextError``.

    There is deliberately no abstract fallback here: the caller must surface the
    failure instead of generating a method/contribution interpretation from it.
    """
    text, local_record = _local_pdf_text(paper_id, db_path)
    if text:
        return FullTextResult(text=text, source="local_pdf", local_pdf=local_record)
    try:
        info = store.get_paper_pdf_info(paper_id, db_path)
    except ValueError:
        raise FullTextError("论文不存在", "not-found") from None
    doi = str(info.get("doi") or "").strip()
    pdf_url = info.get("pdfUrl") if isinstance(info.get("pdfUrl"), str) else None
    if pdf_url and not pdfstore.is_safe_url(pdf_url):
        pdf_url = None
    if not pdf_url and doi:
        try:
            found = pdf_lookup.lookup_open_access(doi)
        except Exception:  # noqa: BLE001 - lookup is best effort
            found = {}
        if isinstance(found, dict) and found.get("ok"):
            new_pdf = found.get("pdfUrl") if isinstance(found.get("pdfUrl"), str) else None
            new_oa = found.get("oaUrl") if isinstance(found.get("oaUrl"), str) else None
            try:
                store.set_pdf_cache(paper_id, new_pdf, new_oa, db_path, full_state=False)
            except ValueError:
                pass
            pdf_url = new_pdf or pdf_url
    if pdf_url:
        try:
            downloaded = pdfstore.ensure_download(paper_id, pdf_url, db_path, opener=opener)
        except pdfstore.PdfDownloadError:
            downloaded = None
        if downloaded is not None:
            text, local_record = _local_pdf_text(paper_id, db_path)
            if text:
                return FullTextResult(text=text, source="open_access_pdf", local_pdf=local_record)
    xml_text = fetch_europepmc_full_text(doi, timeout=timeout)
    if xml_text:
        return FullTextResult(text=xml_text, source="europepmc_xml", local_pdf=None)
    raise FullTextError(FULL_TEXT_UNAVAILABLE_MESSAGE, "unavailable")

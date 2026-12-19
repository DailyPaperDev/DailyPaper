"""Retrieve and extract the full text of a paper for on-demand AI insights.

Insights must not be generated from the abstract alone. Sources are tried in
this order: a locally downloaded open-access PDF, a cached or newly discovered
open-access PDF, and Europe PMC full-text XML. If no real full text can be
extracted, ``FullTextError`` is raised so the caller can tell the reader that
generation is unavailable instead of silently falling back to the abstract.

PDF parsing uses the guttersnipe Python API. Its Markdown, extracted images and
cache metadata are persisted under ``<data-dir>/fulltext-cache/<paper-key>/`` and
reused while the source PDF fingerprint and parser version stay unchanged.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import tempfile
import threading
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from xml.etree import ElementTree as ET

# guttersnipe can optionally call a vision LLM when its environment is set up
# for it. DailyPaper only asks the configured insight provider to summarize the
# parsed full text, so force guttersnipe's local-only mode for the whole process.
os.environ["PDF_NO_LLM"] = "1"

import guttersnipe  # noqa: E402

from dailypaper import pdf as pdf_lookup  # noqa: E402
from dailypaper import paths, pdfstore, store  # noqa: E402
from dailypaper.db import utc_now  # noqa: E402

USER_AGENT = "DailyPaper/0.5.0 (full-text retrieval)"
FETCH_TIMEOUT = 20
EUROPE_PMC_SEARCH = "https://www.ebi.ac.uk/europepmc/webservices/rest/search"
EUROPE_PMC_XML = "https://www.ebi.ac.uk/europepmc/webservices/rest/{pmcid}/fullTextXML"
MIN_FULL_TEXT_CHARS = 200
FULLTEXT_CACHE_DIRNAME = "fulltext-cache"
CACHE_SCHEMA_VERSION = 1
GUTTERSNIPE_WORKERS = 1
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
class CachedMarkdown:
    text: str
    images: tuple[str, ...]
    cache_hit: bool


@dataclass(frozen=True)
class FullTextResult:
    text: str
    source: str
    local_pdf: dict[str, Any] | None = None
    cache_hit: bool = False


_LOCK_GUARD = threading.Lock()
_MARKDOWN_LOCKS: dict[str, threading.Lock] = {}


def _markdown_lock(paper_id: str) -> threading.Lock:
    with _LOCK_GUARD:
        return _MARKDOWN_LOCKS.setdefault(paper_id, threading.Lock())


def cache_dir_for(paper_id: str) -> Path:
    """Deterministic per-paper cache directory under the configured data directory."""
    key = hashlib.sha1(paper_id.encode("utf-8")).hexdigest()[:24]
    return (paths.resolve_data_dir() / FULLTEXT_CACHE_DIRNAME / key).resolve()


def _safe_cache_child(cache_dir: Path, relative: str) -> Path | None:
    if not relative or Path(relative).is_absolute():
        return None
    try:
        candidate = (cache_dir / relative).resolve()
        candidate.relative_to(cache_dir.resolve())
    except (OSError, ValueError):
        return None
    return candidate


def _read_markdown_cache(cache_dir: Path, pdf_path: Path) -> CachedMarkdown | None:
    """Return cached Markdown only when it matches the source PDF and parser version."""
    try:
        stat = pdf_path.stat()
        meta = json.loads((cache_dir / "meta.json").read_text(encoding="utf-8"))
    except (OSError, ValueError, TypeError):
        return None
    if not isinstance(meta, dict):
        return None
    parser_version = str(getattr(guttersnipe, "__version__", ""))
    if meta.get("schemaVersion") != CACHE_SCHEMA_VERSION:
        return None
    if meta.get("parser") != "guttersnipe" or meta.get("parserVersion") != parser_version:
        return None
    if meta.get("pdfSize") != stat.st_size or meta.get("pdfMtimeNs") != stat.st_mtime_ns:
        return None
    markdown_file = f"{pdf_path.stem}.md"
    if meta.get("markdownFile") != markdown_file:
        return None
    markdown_path = cache_dir / markdown_file
    try:
        text = markdown_path.read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        return None
    if len(text.strip()) < MIN_FULL_TEXT_CHARS:
        return None
    images = meta.get("images")
    if not isinstance(images, list):
        return None
    checked_images: list[str] = []
    for item in images:
        if not isinstance(item, str):
            return None
        image_path = _safe_cache_child(cache_dir, item)
        if image_path is None or not image_path.is_file():
            return None
        try:
            if image_path.stat().st_size <= 0:
                return None
        except OSError:
            return None
        checked_images.append(item)
    return CachedMarkdown(text=text, images=tuple(checked_images), cache_hit=True)


def _rebuild_markdown_cache(paper_id: str, pdf_path: Path, cache_dir: Path) -> CachedMarkdown:
    """Parse with guttersnipe into a staging dir, then atomically publish the cache."""
    cache_dir.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix=f".{cache_dir.name}-", dir=str(cache_dir.parent)))
    try:
        try:
            result = guttersnipe.parse(
                str(pdf_path),
                output_dir=str(staging),
                workers=GUTTERSNIPE_WORKERS,
                plain=False,
                write_files=True,
                include_blocks=False,
                image_summary=False,
            )
        except Exception:  # noqa: BLE001 - never expose parser internals or paths
            raise FullTextError("PDF 全文解析失败，无法获取论文全文", "extract") from None
        if int(getattr(result, "failures", 0) or 0):
            raise FullTextError("PDF 全文解析不完整，无法获取论文全文", "extract")
        markdown_file = f"{pdf_path.stem}.md"
        markdown_path = staging / markdown_file
        try:
            text = markdown_path.read_text(encoding="utf-8")
        except (OSError, UnicodeError):
            raise FullTextError("PDF 全文解析失败，未生成可读的 Markdown", "extract") from None
        if len(text.strip()) < MIN_FULL_TEXT_CHARS:
            raise FullTextError("本地 PDF 未提取到足够的正文文本，可能是扫描版", "extract")
        images: list[str] = []
        assets_dir = staging / "extracted_assets"
        if assets_dir.is_dir():
            for image_path in sorted(assets_dir.rglob("*")):
                if image_path.is_file() and image_path.stat().st_size > 0:
                    images.append(image_path.relative_to(staging).as_posix())
        pdf_stat = pdf_path.stat()
        meta = {
            "schemaVersion": CACHE_SCHEMA_VERSION,
            "paperId": paper_id,
            "parser": "guttersnipe",
            "parserVersion": str(getattr(guttersnipe, "__version__", "")),
            "pdfFile": pdf_path.name,
            "pdfSize": pdf_stat.st_size,
            "pdfMtimeNs": pdf_stat.st_mtime_ns,
            "markdownFile": markdown_file,
            "markdownChars": len(text),
            "images": images,
            "imageCount": len(images),
            "createdAt": utc_now(),
        }
        (staging / "meta.json").write_text(
            json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8",
        )
        if cache_dir.exists():
            if cache_dir.is_dir():
                shutil.rmtree(cache_dir)
            else:
                cache_dir.unlink()
        os.replace(staging, cache_dir)
        return CachedMarkdown(text=text, images=tuple(images), cache_hit=False)
    finally:
        if staging.exists():
            shutil.rmtree(staging, ignore_errors=True)


def load_pdf_markdown(paper_id: str, pdf_path: str | Path) -> CachedMarkdown:
    """Return cached Markdown/images for a PDF, parsing it with guttersnipe on a miss."""
    path = Path(pdf_path).resolve()
    with _markdown_lock(paper_id):
        cache_dir = cache_dir_for(paper_id)
        cached = _read_markdown_cache(cache_dir, path)
        if cached is not None:
            return cached
        return _rebuild_markdown_cache(paper_id, path, cache_dir)


def extract_pdf_text(path: str | Path) -> str:
    """Compatibility helper: parse a PDF via guttersnipe without a persistent paper cache."""
    pdf_path = Path(path)
    if not pdf_path.is_file():
        raise FullTextError("本地 PDF 文件不存在，无法获取论文全文", "extract")
    try:
        result = guttersnipe.parse(
            str(pdf_path), workers=GUTTERSNIPE_WORKERS, plain=True, write_files=False,
            include_blocks=False, image_summary=False,
        )
        if int(getattr(result, "failures", 0) or 0):
            raise FullTextError("PDF 全文解析不完整，无法获取论文全文", "extract")
        text = str(getattr(result, "markdown", "") or "")
    except FullTextError:
        raise
    except Exception:  # noqa: BLE001 - classify as a safe extraction failure
        raise FullTextError("PDF 全文解析失败，无法获取论文全文", "extract") from None
    if len(text.strip()) < MIN_FULL_TEXT_CHARS:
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


def _local_pdf_markdown(
    paper_id: str, db_path: str | Path | None = None
) -> tuple[CachedMarkdown, dict[str, Any]] | None:
    record = pdfstore.local_pdf_for(paper_id, db_path)
    if not record:
        return None
    try:
        pdf_path = pdfstore.resolve_pdf_path(str(record.get("fileName") or ""))
        cached = load_pdf_markdown(paper_id, pdf_path)
    except (pdfstore.PdfDownloadError, FullTextError, OSError):
        return None
    return cached, record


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
    local = _local_pdf_markdown(paper_id, db_path)
    if local is not None:
        cached, record = local
        return FullTextResult(
            text=cached.text, source="local_pdf", local_pdf=record, cache_hit=cached.cache_hit,
        )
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
            local = _local_pdf_markdown(paper_id, db_path)
            if local is not None:
                cached, record = local
                return FullTextResult(
                    text=cached.text, source="open_access_pdf", local_pdf=record,
                    cache_hit=cached.cache_hit,
                )
    xml_text = fetch_europepmc_full_text(doi, timeout=timeout)
    if xml_text:
        return FullTextResult(text=xml_text, source="europepmc_xml", local_pdf=None)
    raise FullTextError(FULL_TEXT_UNAVAILABLE_MESSAGE, "unavailable")

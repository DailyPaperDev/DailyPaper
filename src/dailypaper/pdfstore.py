"""Download legally open-access PDFs into a private local directory.

Only http(s) open-access URLs are accepted. Downloads are size/timeout/redirect
limited, validated as PDF, written to a temporary file and atomically replaced
so a failed attempt never damages an existing local PDF.
"""

from __future__ import annotations

import hashlib
import os
import re
import socket
import tempfile
import threading
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

from sqlalchemy import select

from dailypaper.config import RUNTIME_DIR
from dailypaper.db import AppSetting, LocalPdf, Paper, open_session, utc_now

MAX_PDF_BYTES = 30 * 1024 * 1024
DOWNLOAD_TIMEOUT = 12
MAX_REDIRECTS = 3
CHUNK_SIZE = 64 * 1024
AUTO_DOWNLOAD_SETTING = "pdf_auto_download"
DEFAULT_AUTO_DOWNLOAD = True
FILE_NAME_RE = re.compile(r"^[a-f0-9]{24}\.pdf$")
USER_AGENT = "DailyPaper/0.5.0 (open-access PDF downloader)"


class PdfDownloadError(Exception):
    """Safe, user-facing download failure. Never contains credentials."""

    def __init__(self, message: str, category: str = "unknown") -> None:
        super().__init__(message)
        self.message = message
        self.category = category


def pdf_dir() -> Path:
    """Local PDF root. DP-005 replaces this with the shared path resolver."""
    raw = os.environ.get("DAILYPAPER_PDF_DIR", "")
    return Path(raw).expanduser().resolve() if raw.strip() else (RUNTIME_DIR / "pdfs").resolve()


def safe_file_name(paper_id: str) -> str:
    """Derive a stable, path-safe file name from a paper id (no user input in paths)."""
    return hashlib.sha1(paper_id.encode("utf-8")).hexdigest()[:24] + ".pdf"


def resolve_pdf_path(file_name: str) -> Path:
    """Resolve a stored file name inside the PDF root, rejecting traversal."""
    if not FILE_NAME_RE.fullmatch(file_name or ""):
        raise PdfDownloadError("非法的 PDF 文件名", "path")
    base = pdf_dir()
    path = (base / file_name).resolve()
    if path.parent != base:
        raise PdfDownloadError("PDF 路径越界", "path")
    return path


def is_safe_url(value: Any) -> bool:
    """Reject non-http(s), credential-bearing and obviously local/private URLs."""
    if not isinstance(value, str) or len(value) > 2000:
        return False
    parsed = urllib.parse.urlparse(value.strip())
    if parsed.scheme not in ("http", "https") or not parsed.netloc:
        return False
    if parsed.username or parsed.password:
        return False
    host = (parsed.hostname or "").lower()
    if not host or host in ("localhost", "127.0.0.1", "::1", "0.0.0.0"):
        return False
    if host.startswith(("10.", "192.168.", "169.254.")) or host.endswith(".local"):
        return False
    if re.fullmatch(r"172\.(1[6-9]|2\d|3[01])\..*", host):
        return False
    return True


class LimitedRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Follow at most MAX_REDIRECTS redirects, re-validating each target."""

    def __init__(self) -> None:
        super().__init__()
        self.count = 0

    def redirect_request(self, req: Any, fp: Any, code: int, msg: str, headers: Any, newurl: str) -> Any:
        self.count += 1
        if self.count > MAX_REDIRECTS:
            raise PdfDownloadError("重定向次数过多", "redirect")
        if not is_safe_url(newurl):
            raise PdfDownloadError("重定向目标不安全", "redirect")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def _default_opener() -> urllib.request.OpenerDirector:
    return urllib.request.build_opener(LimitedRedirectHandler())


def _response_header(response: Any, name: str) -> str:
    headers = getattr(response, "headers", None)
    if headers is None:
        return ""
    try:
        return str(headers.get(name, "") or "")
    except (AttributeError, TypeError):
        return ""


def download_pdf(
    url: str,
    dest: Path,
    *,
    opener: Any | None = None,
    max_bytes: int = MAX_PDF_BYTES,
    timeout: int = DOWNLOAD_TIMEOUT,
) -> dict[str, Any]:
    """Stream one URL into ``dest`` atomically; ``opener`` is injectable for offline tests."""
    if not is_safe_url(url):
        raise PdfDownloadError("仅支持 http/https 的开放获取链接", "url")
    client = opener or _default_opener()
    request = urllib.request.Request(url.strip(), headers={"User-Agent": USER_AGENT, "Accept": "application/pdf,*/*"})
    dest.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(prefix=".download-", suffix=".part", dir=dest.parent)
    try:
        total = 0
        content_type = ""
        with os.fdopen(fd, "wb") as handle:
            with client.open(request, timeout=timeout) as response:
                content_type = _response_header(response, "Content-Type").lower()
                if content_type and not any(
                    token in content_type for token in ("pdf", "octet-stream", "binary")
                ):
                    raise PdfDownloadError("响应不是 PDF 文件", "content-type")
                while True:
                    chunk = response.read(CHUNK_SIZE)
                    if not chunk:
                        break
                    total += len(chunk)
                    if total > max_bytes:
                        raise PdfDownloadError("PDF 超过大小限制", "size")
                    handle.write(chunk)
        if total == 0:
            raise PdfDownloadError("下载内容为空", "content")
        with open(tmp_name, "rb") as handle:
            if handle.read(5) != b"%PDF-":
                raise PdfDownloadError("下载内容不是有效 PDF", "content")
        os.replace(tmp_name, dest)
        return {"size": total, "contentType": content_type, "path": str(dest)}
    except PdfDownloadError:
        _remove_temp(tmp_name)
        raise
    except (TimeoutError, socket.timeout, urllib.error.URLError) as exc:
        _remove_temp(tmp_name)
        raise PdfDownloadError("下载超时或网络不可用", "timeout") from exc
    except OSError as exc:
        _remove_temp(tmp_name)
        raise PdfDownloadError("本地写入失败", "io") from exc
    except Exception as exc:  # noqa: BLE001 - never leak transport details
        _remove_temp(tmp_name)
        raise PdfDownloadError("下载失败，请稍后重试", "unknown") from exc


def _remove_temp(path: str) -> None:
    try:
        os.remove(path)
    except OSError:
        pass


_LOCK_GUARD = threading.Lock()
_LOCKS: dict[str, threading.Lock] = {}


def _paper_lock(paper_id: str) -> threading.Lock:
    with _LOCK_GUARD:
        return _LOCKS.setdefault(paper_id, threading.Lock())


def _public(row: LocalPdf) -> dict[str, Any]:
    item: dict[str, Any] = {
        "paperId": row.paper_id,
        "fileName": row.file_name,
        "sourceUrl": row.source_url,
        "downloadedAt": row.downloaded_at,
        "sizeBytes": int(row.size_bytes or 0),
        "status": row.status,
    }
    if row.error:
        item["error"] = row.error
    return item


def _record(
    paper_id: str,
    file_name: str,
    source_url: str,
    size: int,
    status: str,
    error: str | None,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    with open_session(db_path) as session:
        row = session.get(LocalPdf, paper_id)
        if row is None:
            row = LocalPdf(paper_id=paper_id)
            session.add(row)
        row.file_name = file_name
        row.source_url = source_url
        row.downloaded_at = utc_now()
        row.size_bytes = int(size)
        row.status = status
        row.error = error
        session.commit()
        return _public(row)


def auto_download_enabled(db_path: str | Path | None = None) -> bool:
    with open_session(db_path) as session:
        row = session.get(AppSetting, AUTO_DOWNLOAD_SETTING)
    return DEFAULT_AUTO_DOWNLOAD if row is None else row.value == "true"


def set_auto_download(enabled: bool, db_path: str | Path | None = None) -> bool:
    value = "true" if enabled else "false"
    with open_session(db_path) as session:
        row = session.get(AppSetting, AUTO_DOWNLOAD_SETTING)
        if row is None:
            session.add(AppSetting(key=AUTO_DOWNLOAD_SETTING, value=value))
        else:
            row.value = value
        session.commit()
    return enabled


def local_pdfs_state(db_path: str | Path | None = None) -> dict[str, dict[str, Any]]:
    """Ready local PDFs whose files still exist, keyed by paper id (no absolute paths)."""
    with open_session(db_path) as session:
        rows = session.scalars(select(LocalPdf)).all()
        snapshots = [_public(row) for row in rows if row.status == "ready"]
    result: dict[str, dict[str, Any]] = {}
    for item in snapshots:
        try:
            path = resolve_pdf_path(item["fileName"])
        except PdfDownloadError:
            continue
        try:
            if path.is_file() and path.stat().st_size > 0:
                result[item["paperId"]] = item
        except OSError:
            continue
    return result


def local_pdf_for(paper_id: str, db_path: str | Path | None = None) -> dict[str, Any] | None:
    return local_pdfs_state(db_path).get(paper_id)


def ensure_download(
    paper_id: str,
    url: str,
    db_path: str | Path | None = None,
    *,
    opener: Any | None = None,
    force: bool = False,
) -> dict[str, Any]:
    """Download once per paper. A failure never removes an existing local PDF."""
    with _paper_lock(paper_id):
        with open_session(db_path) as session:
            if session.get(Paper, paper_id) is None:
                raise PdfDownloadError("论文不存在", "not-found")
        existing = local_pdf_for(paper_id, db_path)
        if existing and not force:
            return {"ok": True, "cached": True, "localPdf": existing}
        file_name = safe_file_name(paper_id)
        dest = resolve_pdf_path(file_name)
        try:
            result = download_pdf(url, dest, opener=opener)
        except PdfDownloadError as exc:
            # Keep a previously successful record intact; a failure is retryable
            # and must never become a permanent negative cache.
            if existing is None:
                _record(paper_id, file_name, url, 0, "failed", exc.message, db_path)
            raise
        record = _record(paper_id, file_name, url, result["size"], "ready", None, db_path)
        return {"ok": True, "cached": False, "localPdf": record}

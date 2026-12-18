"""按 DOI 查询公开的开放获取 PDF / 全文落地页（OpenAlex，Unpaywall 兜底）。"""

from __future__ import annotations

import json
import urllib.error
import urllib.parse
import urllib.request
from typing import Any


USER_AGENT = "DailyPaper/0.4.0 (mailto:research@example.org)"


def _is_http_url(value: Any) -> bool:
    return isinstance(value, str) and value.startswith(("https://", "http://"))


def _fetch_json(url: str, timeout: int = 12) -> Any:
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Accept": "application/json"})
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return json.load(response)


def _from_openalex(doi: str) -> dict[str, Any] | None:
    url = "https://api.openalex.org/works/https://doi.org/" + urllib.parse.quote(doi, safe="/:") + "?mailto=research@example.org"
    try:
        work = _fetch_json(url)
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            return {"ok": True, "isOa": False, "pdfUrl": None, "oaUrl": None, "source": "OpenAlex"}
        return None
    except Exception:
        return None
    if not isinstance(work, dict):
        return None
    locations = work.get("locations") or []
    best = work.get("best_oa_location") or {}
    pdf_url = best.get("pdf_url") if _is_http_url(best.get("pdf_url")) else None
    if not pdf_url:
        for location in locations:
            if isinstance(location, dict) and _is_http_url(location.get("pdf_url")):
                pdf_url = location["pdf_url"]
                break
    oa_url = None
    if _is_http_url(best.get("landing_page_url")):
        oa_url = best["landing_page_url"]
    elif best or work.get("open_access", {}).get("is_oa"):
        for location in locations:
            if isinstance(location, dict) and _is_http_url(location.get("landing_page_url")):
                oa_url = location["landing_page_url"]
                break
    is_oa = bool(work.get("open_access", {}).get("is_oa") or best)
    return {"ok": True, "isOa": is_oa, "pdfUrl": pdf_url, "oaUrl": oa_url, "source": "OpenAlex"}


def _from_unpaywall(doi: str) -> dict[str, Any] | None:
    url = "https://api.unpaywall.org/v2/" + urllib.parse.quote(doi, safe="/:") + "?email=research@example.org"
    try:
        work = _fetch_json(url)
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            return {"ok": True, "isOa": False, "pdfUrl": None, "oaUrl": None, "source": "Unpaywall"}
        return None
    except Exception:
        return None
    if not isinstance(work, dict):
        return None
    best = work.get("best_oa_location") or {}
    pdf_url = best.get("url_for_pdf") if _is_http_url(best.get("url_for_pdf")) else None
    oa_url = best.get("url_for_landing_page") if _is_http_url(best.get("url_for_landing_page")) else None
    if not oa_url and _is_http_url(best.get("url")):
        oa_url = best["url"]
    return {"ok": True, "isOa": bool(work.get("is_oa")), "pdfUrl": pdf_url, "oaUrl": oa_url, "source": "Unpaywall"}


def lookup_open_access(doi: str) -> dict[str, Any]:
    """返回 ok=False 表示网络/服务暂时不可用，不应写入永久否定缓存。"""
    primary = _from_openalex(doi)
    if primary and (primary.get("pdfUrl") or primary.get("oaUrl")):
        return primary
    fallback = _from_unpaywall(doi)
    if fallback and (fallback.get("pdfUrl") or fallback.get("oaUrl")):
        return fallback
    if primary and primary.get("ok"):
        return primary
    if fallback and fallback.get("ok"):
        return fallback
    return {"ok": False, "isOa": False, "pdfUrl": None, "oaUrl": None, "source": None,
            "error": "开放获取服务暂时不可用，请稍后重试"}

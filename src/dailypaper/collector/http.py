"""Small HTTP client with timeout, bounded retries and rate limiting.

The transport is injectable so tests can exercise pagination, retry and failure
paths with offline fixtures.  Only http(s) URLs are ever requested.  Both JSON
and raw-text fetchers share the same retry policy.
"""

from __future__ import annotations

import json
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Callable

Transport = Callable[[urllib.request.Request, int], Any]


def default_transport(request: urllib.request.Request, timeout: int) -> Any:
    return urllib.request.urlopen(request, timeout=timeout)


def is_http_url(value: Any) -> bool:
    return isinstance(value, str) and value.startswith(("https://", "http://"))


def build_url(base: str, params: dict[str, Any]) -> str:
    query = urllib.parse.urlencode({key: value for key, value in params.items() if value is not None})
    return f"{base}?{query}" if query else base


def fetch_raw(
    url: str,
    *,
    timeout: int = 15,
    retries: int = 2,
    backoff: float = 0.5,
    user_agent: str = "DailyPaper-collector",
    transport: Transport | None = None,
    sleep: Callable[[float], None] = time.sleep,
    data: dict[str, Any] | None = None,
) -> bytes:
    """Fetch raw bytes with timeout and bounded retries on transient errors.

    ``data`` switches the request to a form-encoded POST body, which avoids
    URL-length limits on public literature endpoints.  Raises
    ``CollectorHTTPError`` after all attempts fail so the caller can isolate a
    single provider without aborting the whole run.  Non-retryable HTTP errors
    (4xx except 429) fail immediately.
    """
    if not is_http_url(url):
        raise CollectorHTTPError(f"拒绝非 http(s) URL：{url!r}")
    opener = transport or default_transport
    body: bytes | None = None
    headers = {"User-Agent": user_agent, "Accept": "*/*"}
    if data is not None:
        body = urllib.parse.urlencode(
            {key: value for key, value in data.items() if value is not None}
        ).encode("utf-8")
        headers["Content-Type"] = "application/x-www-form-urlencoded"
    last_error = "unknown error"
    retryable = False
    for attempt in range(retries + 1):
        request = urllib.request.Request(
            url,
            data=body,
            headers=headers,
            method="POST" if body is not None else "GET",
        )
        try:
            with opener(request, timeout) as response:
                return response.read()
        except urllib.error.HTTPError as exc:
            last_error = f"HTTP {exc.code}"
            retryable = exc.code in (408, 425, 429) or 500 <= exc.code < 600
            if not retryable:
                raise CollectorHTTPError(last_error) from exc
        except (urllib.error.URLError, TimeoutError, OSError) as exc:
            last_error = f"network error: {exc}"
            retryable = True
        if attempt < retries:
            sleep(backoff * (2**attempt))
    raise CollectorHTTPError(f"{last_error}（重试 {retries} 次后失败）")


def fetch_json(url: str, *, data: dict[str, Any] | None = None, **kwargs: Any) -> Any:
    """Fetch and decode JSON, using the shared retry policy."""
    payload = fetch_raw(url, data=data, **kwargs)
    try:
        return json.loads(payload.decode("utf-8"))
    except (ValueError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise CollectorHTTPError(f"invalid JSON response: {exc}") from exc


def fetch_text(url: str, *, data: dict[str, Any] | None = None, **kwargs: Any) -> str:
    """Fetch raw text (e.g. XML), using the shared retry policy."""
    payload = fetch_raw(url, data=data, **kwargs)
    return payload.decode("utf-8", errors="replace")


class Fetcher:
    """Injected HTTP boundary with a shared retry/rate-limit configuration.

    ``transport`` can be replaced in tests to return offline fixtures.  It is
    called as ``transport(request, timeout)`` and must return a context manager
    whose ``read()`` yields bytes.
    """

    def __init__(
        self,
        *,
        timeout: int = 15,
        retries: int = 2,
        backoff: float = 0.5,
        user_agent: str = "DailyPaper-collector",
        transport: Transport | None = None,
        sleep: Callable[[float], None] = time.sleep,
        rate_limit: float = 0.0,
    ) -> None:
        self.timeout = timeout
        self.retries = retries
        self.backoff = backoff
        self.user_agent = user_agent
        self.transport = transport
        self.sleep = sleep or time.sleep
        self.rate_limit = rate_limit
        self._last_request = 0.0
        self._throttle_lock = threading.Lock()

    def _common(self) -> dict[str, Any]:
        return {
            "timeout": self.timeout,
            "retries": self.retries,
            "backoff": self.backoff,
            "user_agent": self.user_agent,
            "transport": self.transport,
            "sleep": self.sleep,
        }

    def _throttle(self) -> None:
        if self.rate_limit <= 0:
            return
        # Shared fetchers are used by parallel providers; serialize request starts.
        with self._throttle_lock:
            now = time.monotonic()
            wait = self.rate_limit - (now - self._last_request)
            if wait > 0:
                self.sleep(wait)
            self._last_request = time.monotonic()

    def json(self, url: str) -> Any:
        self._throttle()
        return fetch_json(url, **self._common())

    def text(self, url: str) -> str:
        self._throttle()
        return fetch_text(url, **self._common())

    def post_json(self, url: str, data: dict[str, Any]) -> Any:
        self._throttle()
        return fetch_json(url, data=data, **self._common())

    def post_text(self, url: str, data: dict[str, Any]) -> str:
        self._throttle()
        return fetch_text(url, data=data, **self._common())


class CollectorHTTPError(RuntimeError):
    """A provider request failed after applying the retry policy."""

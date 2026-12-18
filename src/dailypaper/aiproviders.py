"""AI provider configuration stored locally in SQLite.

Provider API keys are private reader data: only masked hints are ever returned
to the API.  The legacy single-key setting (``opencode_go_api_key``) is migrated
into a default provider in place; the old row is retained so a failed migration
can be retried without losing the original key.
"""

from __future__ import annotations

import re
import uuid
from typing import Any
from urllib.parse import urlparse

from sqlalchemy import select

from dailypaper import config
from dailypaper.db import AiProvider, AppSetting, open_session, utc_now

PROVIDER_TYPES = ("openai-compatible", "anthropic", "gemini")
MAX_FIELD = 300
MAX_URL = 2000
# Must match store.AI_SETTING_KEY; duplicated here to avoid a circular import.
LEGACY_KEY = "opencode_go_api_key"


class ProviderError(ValueError):
    """A user-facing provider validation error (safe to show in the API)."""


def _public_id() -> str:
    return "prov-" + uuid.uuid4().hex[:12]


def mask_key(key: str) -> str:
    """Never expose more than a short tail of a key."""
    if not key:
        return ""
    if len(key) <= 4:
        return "已配置"
    return "…" + key[-4:]


def validate_url(value: str) -> str:
    """Allow only http/https URLs with a host; reject empty/illegal/oversized values."""
    url = (value or "").strip()
    if not url:
        raise ProviderError("Base URL 不能为空")
    if len(url) > MAX_URL:
        raise ProviderError("Base URL 过长")
    parsed = urlparse(url)
    if parsed.scheme not in ("http", "https") or not parsed.netloc:
        raise ProviderError("Base URL 必须是合法的 http(s) 地址")
    return url.rstrip("/")


def validate_field(value: str, label: str, *, required: bool = True) -> str:
    text = (value or "").strip()
    if required and not text:
        raise ProviderError(f"{label} 不能为空")
    if len(text) > MAX_FIELD:
        raise ProviderError(f"{label} 过长")
    return text


def validate_provider_type(value: str) -> str:
    kind = (value or "").strip()
    if kind not in PROVIDER_TYPES:
        raise ProviderError(f"不支持的 provider 类型：{kind}")
    return kind


def _row_to_public(row: AiProvider) -> dict[str, Any]:
    return {
        "id": row.id,
        "name": row.name,
        "providerType": row.provider_type,
        "baseUrl": row.base_url,
        "model": row.model,
        "apiKeyHint": mask_key(row.api_key),
        "configured": bool(row.api_key),
        "isDefault": row.is_default,
        "createdAt": row.created_at,
        "updatedAt": row.updated_at,
    }


def _legacy_key(session: Any) -> str:
    row = session.get(AppSetting, LEGACY_KEY)
    return (row.value if row else "").strip()


def _sync_legacy(session: Any) -> None:
    """Mirror the default provider key into the legacy row for old readers."""
    default = session.scalars(
        select(AiProvider).where(AiProvider.is_default.is_(True)).limit(1)
    ).first()
    key = default.api_key if default else ""
    row = session.get(AppSetting, LEGACY_KEY)
    if key:
        if row is None:
            session.add(AppSetting(key=LEGACY_KEY, value=key))
        else:
            row.value = key
    elif row is not None:
        session.delete(row)


def migrate_legacy(db_path: str | None = None) -> bool:
    """Create the default provider from the legacy single-key setting.

    Returns True when a provider was created.  The legacy row is left intact so
    the migration is idempotent and recoverable.
    """
    with open_session(db_path) as session:
        if session.scalars(select(AiProvider).limit(1)).first() is not None:
            return False
        legacy = _legacy_key(session)
        now = utc_now()
        session.add(AiProvider(
            id=_public_id(),
            name="OpenCode Go",
            provider_type="openai-compatible",
            base_url=config.AI_BASE_URL,
            model=config.AI_MODEL,
            api_key=legacy,
            is_default=True,
            created_at=now,
            updated_at=now,
        ))
        session.commit()
        return True


def ensure_default(db_path: str | None = None) -> AiProvider | None:
    """Run migration if needed and return the default provider row."""
    migrate_legacy(db_path)
    with open_session(db_path) as session:
        row = session.scalars(
            select(AiProvider).where(AiProvider.is_default.is_(True)).limit(1)
        ).first()
        return row


def list_providers(db_path: str | None = None) -> dict[str, Any]:
    migrate_legacy(db_path)
    with open_session(db_path) as session:
        rows = session.scalars(select(AiProvider).order_by(AiProvider.created_at.asc())).all()
        providers = [_row_to_public(row) for row in rows]
    default = next((p for p in providers if p["isDefault"]), None)
    return {
        "providers": providers,
        "defaultId": default["id"] if default else None,
        "configured": bool(default and default["configured"]),
    }


def get_active(db_path: str | None = None) -> dict[str, Any] | None:
    """Return private active provider data for translation (never sent to API)."""
    row = ensure_default(db_path)
    if row is None:
        return None
    return {
        "id": row.id,
        "name": row.name,
        "providerType": row.provider_type,
        "baseUrl": row.base_url,
        "model": row.model,
        "apiKey": row.api_key,
    }


def get_provider(provider_id: str, db_path: str | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        row = session.get(AiProvider, provider_id)
        if row is None:
            raise ProviderError("provider 不存在")
        return _row_to_public(row)


def get_private(provider_id: str, db_path: str | None = None) -> dict[str, Any]:
    """Return private config for a specific provider (used by connection test)."""
    with open_session(db_path) as session:
        row = session.get(AiProvider, provider_id)
        if row is None:
            raise ProviderError("provider 不存在")
        return {
            "id": row.id, "name": row.name, "providerType": row.provider_type,
            "baseUrl": row.base_url, "model": row.model, "apiKey": row.api_key,
        }


def create_provider(payload: dict[str, Any], db_path: str | None = None) -> dict[str, Any]:
    name = validate_field(payload.get("name", ""), "名称")
    kind = validate_provider_type(payload.get("providerType", "openai-compatible"))
    base_url = validate_url(payload.get("baseUrl", ""))
    model = validate_field(payload.get("model", ""), "模型")
    api_key = validate_field(payload.get("apiKey", ""), "API Key", required=False)
    is_default = bool(payload.get("isDefault", False))
    now = utc_now()
    with open_session(db_path) as session:
        if is_default:
            for row in session.scalars(select(AiProvider)).all():
                row.is_default = False
        elif session.scalars(select(AiProvider).limit(1)).first() is None:
            is_default = True
        row = AiProvider(
            id=_public_id(), name=name, provider_type=kind, base_url=base_url,
            model=model, api_key=api_key, is_default=is_default,
            created_at=now, updated_at=now,
        )
        session.add(row)
        session.flush()
        _sync_legacy(session)
        session.commit()
        return _row_to_public(row)


def update_provider(provider_id: str, payload: dict[str, Any], db_path: str | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        row = session.get(AiProvider, provider_id)
        if row is None:
            raise ProviderError("provider 不存在")
        if "name" in payload:
            row.name = validate_field(payload.get("name", ""), "名称")
        if "providerType" in payload:
            row.provider_type = validate_provider_type(payload.get("providerType", ""))
        if "baseUrl" in payload:
            row.base_url = validate_url(payload.get("baseUrl", ""))
        if "model" in payload:
            row.model = validate_field(payload.get("model", ""), "模型")
        if "apiKey" in payload:
            # An empty apiKey keeps the existing key; use clearApiKey to remove.
            key = validate_field(payload.get("apiKey", ""), "API Key", required=False)
            if key:
                row.api_key = key
        if payload.get("clearApiKey"):
            row.api_key = ""
        if bool(payload.get("isDefault")):
            for other in session.scalars(select(AiProvider)).all():
                other.is_default = False
            row.is_default = True
        row.updated_at = utc_now()
        session.flush()
        _sync_legacy(session)
        session.commit()
        return _row_to_public(row)


def set_default_provider(provider_id: str, db_path: str | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        row = session.get(AiProvider, provider_id)
        if row is None:
            raise ProviderError("provider 不存在")
        for other in session.scalars(select(AiProvider)).all():
            other.is_default = other.id == provider_id
            if other.id == provider_id:
                other.updated_at = utc_now()
        _sync_legacy(session)
        session.commit()
    return list_providers(db_path)


def delete_provider(provider_id: str, db_path: str | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        row = session.get(AiProvider, provider_id)
        if row is None:
            raise ProviderError("provider 不存在")
        was_default = row.is_default
        session.delete(row)
        remaining = session.scalars(select(AiProvider)).all()
        if was_default and remaining:
            fallback = min(remaining, key=lambda item: item.created_at)
            fallback.is_default = True
        _sync_legacy(session)
        session.commit()
    return list_providers(db_path)


def legacy_settings(db_path: str | None = None) -> dict[str, Any]:
    """Public view of the legacy setting for the compatibility API."""
    migrate_legacy(db_path)
    active = get_active(db_path)
    if active is None:
        return {"configured": False, "apiKeyHint": "", "baseUrl": config.AI_BASE_URL, "model": config.AI_MODEL}
    return {
        "configured": bool(active["apiKey"]),
        "apiKeyHint": mask_key(active["apiKey"]),
        "baseUrl": active["baseUrl"],
        "model": active["model"],
    }

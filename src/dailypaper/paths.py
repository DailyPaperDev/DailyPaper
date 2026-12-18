"""Unified local path configuration.

All application-owned state lives under one local data directory by default.
Per-resource CLI/environment overrides and the local paths file remain
available for users who need to separate storage.
"""

from __future__ import annotations

import json
import os
import stat
from pathlib import Path
from typing import Any

from dailypaper.config import DEFAULT_DB_PATH, RUNTIME_DIR

ENV_DB_PATH = "DAILYPAPER_DB_PATH"
ENV_PDF_DIR = "DAILYPAPER_PDF_DIR"
ENV_DATA_DIR = "DAILYPAPER_DATA_DIR"
ENV_CONFIG = "DAILYPAPER_PATHS_CONFIG"


class PathConfigError(Exception):
    """Safe, user-facing path configuration error."""


def _base_data_dir() -> Path:
    """Data directory from explicit environment/default only (no config recursion)."""
    env = os.environ.get(ENV_DATA_DIR, "").strip()
    return Path(env).expanduser().resolve() if env else RUNTIME_DIR.resolve()


def resolve_data_dir(explicit: str | Path | None = None) -> Path:
    if explicit:
        return Path(explicit).expanduser().resolve()
    env = os.environ.get(ENV_DATA_DIR, "").strip()
    if env:
        return Path(env).expanduser().resolve()
    configured = load_config().get("dataDir")
    if configured:
        return Path(configured).expanduser().resolve()
    return RUNTIME_DIR.resolve()


def ensure_data_dir() -> Path:
    directory = resolve_data_dir()
    directory.mkdir(parents=True, exist_ok=True, mode=0o700)
    if os.name == "posix":
        directory.chmod(stat.S_IRWXU)
    return directory


def config_path() -> Path:
    raw = os.environ.get(ENV_CONFIG, "").strip()
    return Path(raw).expanduser().resolve() if raw else (_base_data_dir() / "paths.json")


def load_config() -> dict[str, str]:
    path = config_path()
    if not path.is_file():
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise PathConfigError(f"路径配置读取失败：{path}") from exc
    if not isinstance(data, dict):
        raise PathConfigError(f"路径配置必须是 JSON 对象：{path}")
    result: dict[str, str] = {}
    for key in ("dataDir", "dbPath", "pdfDir"):
        value = data.get(key)
        if value is None or value == "":
            continue
        if not isinstance(value, str) or not value.strip():
            raise PathConfigError(f"路径配置 {key} 必须是非空字符串")
        result[key] = value.strip()
    return result


def resolve_db_path(
    explicit: str | Path | None = None,
    data_dir: str | Path | None = None,
) -> Path:
    if explicit:
        return Path(explicit).expanduser().resolve()
    env = os.environ.get(ENV_DB_PATH, "").strip()
    if env:
        return Path(env).expanduser().resolve()
    configured = load_config()
    if configured.get("dbPath"):
        return Path(configured["dbPath"]).expanduser().resolve()
    return (resolve_data_dir(data_dir) / DEFAULT_DB_PATH.name).resolve()


def resolve_pdf_dir(data_dir: str | Path | None = None) -> Path:
    env = os.environ.get(ENV_PDF_DIR, "").strip()
    if env:
        return Path(env).expanduser().resolve()
    configured = load_config()
    if configured.get("pdfDir"):
        return Path(configured["pdfDir"]).expanduser().resolve()
    return (resolve_data_dir(data_dir) / "pdfs").resolve()


def _db_source() -> str:
    if os.environ.get(ENV_DB_PATH, "").strip():
        return "environment"
    return "config" if load_config().get("dbPath") else "default"


def _pdf_source() -> str:
    if os.environ.get(ENV_PDF_DIR, "").strip():
        return "environment"
    return "config" if load_config().get("pdfDir") else "default"


def describe() -> dict[str, Any]:
    return {
        "dataDir": str(resolve_data_dir()),
        "dbPath": str(resolve_db_path()),
        "pdfDir": str(resolve_pdf_dir()),
        "dataSource": "environment" if os.environ.get(ENV_DATA_DIR, "").strip() else "default",
        "dbSource": _db_source(),
        "pdfSource": _pdf_source(),
        "configPath": str(config_path()),
        "configExists": config_path().is_file(),
    }


def write_config_file(path: str | Path, data: dict[str, str]) -> None:
    """Atomically write a path configuration object to an explicit file."""
    target = Path(path).expanduser().resolve()
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp = target.with_name(target.name + ".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    os.replace(tmp, target)


def write_config(
    *,
    db_to: str | Path | None = None,
    pdf_to: str | Path | None = None,
    data_dir: str | Path | None = None,
) -> dict[str, str]:
    """Atomically update the local config. Only called by explicit setup/migration."""
    data = load_config()
    if db_to:
        data["dbPath"] = str(Path(db_to).expanduser().resolve())
    if pdf_to:
        data["pdfDir"] = str(Path(pdf_to).expanduser().resolve())
    if data_dir:
        data["dataDir"] = str(Path(data_dir).expanduser().resolve())
    write_config_file(config_path(), data)
    return data

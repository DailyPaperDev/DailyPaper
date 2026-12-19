"""First-run onboarding status, empty data-directory selection and completion."""

from __future__ import annotations

import os
import stat
from pathlib import Path
from typing import Any

from sqlalchemy import func, select

from dailypaper import aiproviders, paths, store
from dailypaper.collector.config import CollectorConfig, ensure_user_config
from dailypaper.collector.state import load_journal_selection, save_journal_selection
from dailypaper.db import (
    DailyRecommendation,
    Favorite,
    Feedback,
    LocalPdf,
    Meta,
    Paper,
    RatingArchive,
    RecommendationProfile,
    Run,
    init_db,
    open_session,
    utc_now,
)

ONBOARDING_KEY = "onboardingCompleted"
ONBOARDING_AT_KEY = "onboardingCompletedAt"
ONBOARDING_SKIPPED_KEY = "onboardingSkipped"


class SetupError(ValueError):
    """User-facing onboarding configuration error (safe to display)."""


def _has_user_data(db_path: Path) -> bool:
    with open_session(db_path) as session:
        for model in (
            Paper, Feedback, Favorite, Run, DailyRecommendation, LocalPdf,
            RatingArchive, RecommendationProfile,
        ):
            if session.scalar(select(func.count()).select_from(model)):
                return True
    providers = aiproviders.list_providers(db_path)["providers"]
    if len(providers) > 1 or any(provider["configured"] for provider in providers):
        return True
    return False


def status(db_path: Path, config: CollectorConfig) -> dict[str, Any]:
    """Describe whether the app needs first-run onboarding and current choices."""
    with open_session(db_path) as session:
        meta = {row.key: row.value for row in session.scalars(select(Meta)).all()}
        paper_count = int(session.scalar(select(func.count()).select_from(Paper)) or 0)
    info = paths.describe()
    providers = aiproviders.list_providers(db_path)
    has_papers = paper_count > 0
    completed = meta.get(ONBOARDING_KEY) == "1"
    selection = load_journal_selection()
    selected = selection if selection is not None else list(config.all_journals)
    return {
        "ok": True,
        "firstRun": not completed and not has_papers,
        "onboardingCompleted": completed,
        "onboardingSkipped": meta.get(ONBOARDING_SKIPPED_KEY) == "1",
        "hasPapers": has_papers,
        "paperCount": paper_count,
        "dataDir": info["dataDir"],
        "defaultDataDir": str(paths.RUNTIME_DIR.resolve()),
        "dbPath": info["dbPath"],
        "pdfDir": info["pdfDir"],
        "journals": {
            "available": list(config.all_journals),
            "groups": {
                "core": list(config.journals.get("core", [])),
                "extended": list(config.journals.get("extended", [])),
            },
            "selected": selected,
            "configured": selection is not None,
        },
        "aiConfigured": bool(providers["configured"]),
        "providerCount": len(providers["providers"]),
    }


def mark_completed(db_path: Path, *, skipped: bool = False) -> None:
    """Persist onboarding completion in the local private database."""
    now = utc_now()
    with open_session(db_path) as session:
        row = session.get(Meta, ONBOARDING_KEY)
        if row is None:
            session.add(Meta(key=ONBOARDING_KEY, value="1"))
        else:
            row.value = "1"
        at_row = session.get(Meta, ONBOARDING_AT_KEY)
        if at_row is None:
            session.add(Meta(key=ONBOARDING_AT_KEY, value=now))
        else:
            at_row.value = now
        skipped_row = session.get(Meta, ONBOARDING_SKIPPED_KEY)
        if skipped_row is None:
            session.add(Meta(key=ONBOARDING_SKIPPED_KEY, value="1" if skipped else "0"))
        else:
            skipped_row.value = "1" if skipped else "0"
        session.commit()


def change_data_dir(value: str, current_db_path: Path) -> dict[str, Any]:
    """Safely switch the active data directory for a fresh empty installation.

    Existing papers/reader state or configured API keys are never moved or
    discarded implicitly; those installations must use ``dailypaper migrate``.
    """
    raw = (value or "").strip()
    if not raw:
        raise SetupError("请输入数据目录")
    if os.environ.get(paths.ENV_DB_PATH, "").strip() or os.environ.get(paths.ENV_PDF_DIR, "").strip():
        raise SetupError("检测到环境变量覆盖数据库/PDF 路径，请先移除 DAILYPAPER_DB_PATH / DAILYPAPER_PDF_DIR")
    target = Path(raw).expanduser()
    if not target.is_absolute():
        raise SetupError("请填写绝对路径")
    target = target.resolve()
    current_dir = paths.resolve_data_dir().resolve()
    if target == current_dir:
        return {
            "changed": False,
            "dataDir": str(target),
            "dbPath": str(paths.resolve_db_path()),
            "pdfDir": str(paths.resolve_pdf_dir()),
        }
    if _has_user_data(current_db_path):
        raise SetupError("当前数据库已有论文或个人配置，请使用 dailypaper migrate 显式迁移数据目录")
    if target.exists() and not target.is_dir():
        raise SetupError("目标路径不是文件夹")

    target_db = target / "radar.db"
    target_pdfs = target / "pdfs"
    if target_db.exists():
        raise SetupError("目标目录已存在数据库文件，请选择空目录")
    if target_pdfs.exists() and any(target_pdfs.iterdir()):
        raise SetupError("目标目录已存在 PDF 文件，请选择空目录")
    try:
        target.mkdir(parents=True, exist_ok=True, mode=0o700)
        if os.name == "posix":
            target.chmod(stat.S_IRWXU)
        probe = target / ".write-test"
        probe.write_text("ok", encoding="utf-8")
        probe.unlink()
        init_db(target_db)
        ensure_user_config(target)
        selected = load_journal_selection()
        if selected is not None:
            save_journal_selection(selected, target / "collector-journals.json")
        if os.name == "posix":
            target.chmod(stat.S_IRWXU)
        config_data = paths.write_config(db_to=target_db, pdf_to=target_pdfs, data_dir=target)
        paths.write_config_file(target / "paths.json", config_data)
    except SetupError:
        raise
    except (OSError, ValueError) as exc:
        raise SetupError(f"无法使用该数据目录：{exc}") from exc
    return {
        "changed": True,
        "dataDir": str(target),
        "dbPath": str(target_db),
        "pdfDir": str(target_pdfs),
    }

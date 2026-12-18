"""Public, offline-testable paper collection pipeline.

The collector discovers candidate papers from public literature sources,
normalizes them into a common shape, de-duplicates them and writes them to a
local, git-ignored staging area.  ``--apply`` may promote staged candidates
into the public content pool as ``poolOnly`` entries; it never fabricates
method/contribution text and never touches reader-owned database rows.
"""

from __future__ import annotations

from dailypaper.collector.models import (
    CollectedPaper,
    ProviderReport,
    RunReport,
)
from dailypaper.collector.service import collect, run_collection
from dailypaper.collector.state import load_state

__all__ = [
    "CollectedPaper",
    "ProviderReport",
    "RunReport",
    "collect",
    "run_collection",
    "load_state",
]

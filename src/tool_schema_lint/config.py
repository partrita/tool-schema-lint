"""Thresholds and switches for a lint run."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class LintConfig:
    """All limits are overridable from the CLI; defaults keep the report readable."""

    fail_on: str = "high"
    max_tool_desc_chars: int = 600
    max_param_desc_chars: int = 300
    max_tool_tokens: int = 1500
    max_depth: int = 5
    max_enum_values: int = 50
    min_vague_words: int = 3
    chars_per_token: int = 4
    ignore: tuple[str, ...] = ()

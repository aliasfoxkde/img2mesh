#!/usr/bin/env python3
"""Validate relative Markdown links without network access."""

from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
LINK_RE = re.compile(r"(?<!)\[[^\]]*\]\(([^)]+)\)")
FENCE_RE = re.compile(r"^\s*(~~~+|(?:\x60){3,})")


def markdown_files() -> list[Path]:
    return [
        p for p in ROOT.rglob("*.md")
        if not any(part in {".git", "target", "node_modules"} for part in p.parts)
    ]


def strip_fences(source: str) -> str:
    kept: list[str] = []
    fence_char: str | None = None
    fence_len = 0
    for line in source.splitlines():
        match = FENCE_RE.match(line)
        if match:
            marker = match.group(1)
            if fence_char is None:
                fence_char, fence_len = marker[0], len(marker)
            elif marker[0] == fence_char and len(marker) >= fence_len:
                fence_char, fence_len = None, 0
            continue
        if fence_char is None:
            kept.append(line)
    return "\n".join(kept)


def check() -> int:
    errors: list[str] = []
    paths = markdown_files()
    for file_path in paths:
        source = strip_fences(file_path.read_text(encoding="utf-8"))
        for match in LINK_RE.finditer(source):
            target = match.group(1).strip().split()[0].strip("<>")
            parsed = urlsplit(target)
            if parsed.scheme or target.startswith("//") or not parsed.path:
                continue
            candidate = (file_path.parent / unquote(parsed.path)).resolve()
            if not candidate.exists() and not candidate.suffix:
                candidate = candidate.with_suffix(".md")
            try:
                candidate.relative_to(ROOT)
            except ValueError:
                errors.append(f"{file_path.relative_to(ROOT)}: link escapes repository: {target}")
                continue
            if not candidate.exists():
                errors.append(f"{file_path.relative_to(ROOT)}: missing {target}")
    if errors:
        print("\n".join(errors), file=sys.stderr)
        print(f"Found {len(errors)} broken local link(s).", file=sys.stderr)
        return 1
    print(f"Validated local Markdown links in {len(paths)} files.")
    return 0


if __name__ == "__main__":
    raise SystemExit(check())

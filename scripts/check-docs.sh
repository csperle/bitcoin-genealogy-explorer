#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
exec python3 - "$@" <<'PY'
import re
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path.cwd()
DEFAULT_FILES = [ROOT / "README.md", ROOT / "AGENTS.md", *sorted((ROOT / "docs").glob("*.md"))]


def mask_code(text: str) -> str:
    lines = []
    fenced = False
    for line in text.splitlines(keepends=True):
        stripped = line.lstrip()
        if stripped.startswith("```") or stripped.startswith("~~~"):
            fenced = not fenced
            lines.append("\n" if line.endswith("\n") else "")
            continue
        if fenced:
            lines.append("\n" if line.endswith("\n") else "")
            continue
        line = re.sub(r"`+[^`]*`+", lambda match: " " * len(match.group(0)), line)
        lines.append(line)
    return "".join(lines)


def slug(text: str) -> str:
    text = re.sub(r"`([^`]*)`", r"\1", text)
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    text = text.strip().lower()
    kept = []
    for char in text:
        if char.isalnum() or char in " -_":
            kept.append(char)
    return "".join(kept).replace(" ", "-")


def anchors(text: str) -> set[str]:
    found: set[str] = set()
    counts: dict[str, int] = {}
    fenced = False
    for line in text.splitlines():
        stripped = line.lstrip()
        if stripped.startswith("```") or stripped.startswith("~~~"):
            fenced = not fenced
            continue
        if fenced:
            continue
        match = re.match(r"^#{1,6}\s+(.*?)\s*#*\s*$", line)
        if match:
            base = slug(match.group(1))
        else:
            html = re.search(r'<a\s+(?:[^>]*\s)?(?:id|name)="([^"]+)"', line)
            if not html:
                continue
            base = html.group(1)
        count = counts.get(base, 0)
        counts[base] = count + 1
        found.add(base if count == 0 else f"{base}-{count}")
    return found


def error(message: str) -> None:
    print(f"FAIL {message}", file=sys.stderr)
    failures.append(message)


def check(path: Path) -> int:
    if not path.is_file():
        error(f"{display(path)}: file not found")
        return 0
    text = path.read_text(encoding="utf-8")
    visible = mask_code(text)
    targets: list[tuple[int, str]] = []
    for match in re.finditer(r"!?\[[^\]]*\]\(([^)]+)\)", visible):
        target = match.group(1).strip()
        if target.startswith("<") and ">" in target:
            target = target[1 : target.index(">")]
        else:
            target = target.split()[0]
        targets.append((visible.count("\n", 0, match.start()) + 1, target))
    for match in re.finditer(r"^[ \t]*\[[^\]]+\]:[ \t]*(\S+)", visible, re.MULTILINE):
        targets.append((visible.count("\n", 0, match.start()) + 1, match.group(1)))

    checked = 0
    for line, target in targets:
        if re.match(r"^[a-zA-Z][a-zA-Z0-9+.-]*:", target) or target.startswith("//"):
            continue
        path_part, _, fragment = target.partition("#")
        path_part = unquote(path_part)
        fragment = unquote(fragment)
        destination = path if not path_part else (path.parent / path_part).resolve()
        if not destination.exists():
            error(f"{display(path)}:{line}: missing link target {target}")
            continue
        if fragment:
            if not destination.is_file() or destination.suffix.lower() != ".md":
                error(f"{display(path)}:{line}: anchor target is not Markdown: {target}")
                continue
            target_text = destination.read_text(encoding="utf-8")
            if fragment not in anchors(target_text):
                error(f"{display(path)}:{line}: missing anchor {target}")
                continue
        checked += 1
    return checked


def display(path: Path) -> str:
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)


failures: list[str] = []
files = [Path(arg).resolve() for arg in sys.argv[1:]] or DEFAULT_FILES
checked = sum(check(path) for path in files)
if failures:
    print(f"{len(failures)} broken link(s)")
    sys.exit(1)
print(f"OK {len(files)} files, {checked} links and anchors")
PY

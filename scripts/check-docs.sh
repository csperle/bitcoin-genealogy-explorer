#!/usr/bin/env bash
set -eu
export CALLER_DIR=$PWD
cd "$(dirname "$0")/.."
exec python3 - "$@" <<'PY'
import os
import re
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path.cwd()
CALLER_DIR = Path(os.environ["CALLER_DIR"])
DEFAULT_FILES = [ROOT / "README.md", ROOT / "AGENTS.md", *sorted((ROOT / "docs").glob("*.md"))]

CODE_SPAN = re.compile(r"(?<!`)(`+)(?!`)(?:(?!\n[ \t]*\n).)+?(?<!`)\1(?!`)", re.DOTALL)
COMMENT = re.compile(r"<!--.*?-->", re.DOTALL)
# Matching from "](" also covers the outer target of a linked image.
INLINE_LINK = re.compile(
    r"""\]\(\s*(<[^<>\n]*>|(?:\\.|[^\s()\\]|\((?:\\.|[^\s()\\])*\))+)"""
    r"""(?:\s+(?:"[^"]*"|'[^']*'|\([^)]*\)))?\s*\)"""
)
HTML_LINK = re.compile(r"""<(?:a|img)\b[^>]*?\s(?:href|src)\s*=\s*["']([^"']+)["']""", re.IGNORECASE)
HTML_ANCHOR = re.compile(r"""<[a-z][^>]*?\s(?:id|name)\s*=\s*["']([^"']+)["']""", re.IGNORECASE)
DEFINITION = re.compile(r"^ {0,3}\[(?!\^)([^\]]+)\]:[ \t]*(<[^<>\n]*>|\S+)", re.MULTILINE)
FULL_REFERENCE = re.compile(r"\]\[(?!\^)([^\[\]]+)\]")
COLLAPSED_REFERENCE = re.compile(r"\[(?!\^)([^\[\]]+)\]\[\]")


def blank(match: re.Match[str]) -> str:
    return re.sub(r"[^\n]", " ", match.group(0))


def mask_fences(text: str) -> str:
    lines = []
    fence = ""
    for line in text.split("\n"):
        marker = re.match(r"\s*(?:>\s*)*(?:[-*+]\s+|\d+[.)]\s+)?(`{3,}|~{3,})(.*)$", line)
        if fence:
            if marker and marker[1].startswith(fence) and not marker[2].strip():
                fence = ""
            lines.append("")
        elif marker and not (marker[1][0] == "`" and "`" in marker[2]):
            fence = marker[1]
            lines.append("")
        else:
            lines.append(line)
    return "\n".join(lines)


def mask_code(text: str) -> str:
    return COMMENT.sub(blank, CODE_SPAN.sub(blank, mask_fences(text)))


def slug(text: str) -> str:
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"(?<![\w`])_([^_`]+)_(?![\w`])", r"\1", text)
    kept = [char for char in text.strip().lower() if char.isalnum() or char in " -_"]
    return "".join(kept).replace(" ", "-")


def headings(text: str) -> list[str]:
    found = []
    # Masked lines locate headings, the original lines keep their code spans.
    original = mask_fences(text).split("\n")
    visible = mask_code(text).split("\n")
    for index, line in enumerate(visible):
        if re.match(r" {0,3}#{1,6}(\s|$)", line):
            found.append(re.sub(r"^\s*#+\s*|\s+#+\s*$", "", original[index]))
        elif (
            index + 1 < len(visible)
            and re.fullmatch(r" {0,3}(=+|-+)\s*", visible[index + 1])
            and original[index].strip()
            and not re.match(r"\s*([-*+>|]|\d+[.)]\s)", line)
        ):
            found.append(original[index])
    return found


def anchors(text: str) -> set[str]:
    counts: dict[str, int] = {}
    for heading in headings(text):
        base = candidate = slug(heading)
        while candidate in counts:
            counts[base] += 1
            candidate = f"{base}-{counts[base]}"
        counts[candidate] = 0
    return set(counts) | set(HTML_ANCHOR.findall(mask_code(text)))


def label(text: str) -> str:
    return " ".join(text.split()).casefold()


def error(message: str) -> None:
    print(f"FAIL {message}", file=sys.stderr)
    failures.append(message)


def display(path: Path) -> str:
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)


def check(path: Path) -> int:
    if not path.is_file():
        error(f"{display(path)}: file not found")
        return 0
    text = path.read_text(encoding="utf-8")
    visible = mask_code(text)

    def line_of(match: re.Match[str]) -> int:
        return visible.count("\n", 0, match.start()) + 1

    targets = [
        (line_of(match), match.group(match.lastindex or 0))
        for pattern in (INLINE_LINK, HTML_LINK, DEFINITION)
        for match in pattern.finditer(visible)
    ]
    # Labels may contain code spans, so they are compared in their original form.
    original = mask_fences(text)
    defined = {label(original[slice(*match.span(1))]) for match in DEFINITION.finditer(visible)}
    for pattern in (FULL_REFERENCE, COLLAPSED_REFERENCE):
        for match in pattern.finditer(visible):
            name = original[slice(*match.span(1))]
            if label(name) not in defined:
                error(f"{display(path)}:{line_of(match)}: undefined reference [{name}]")

    checked = 0
    for line, target in sorted(targets):
        target = re.sub(r"\\([^\w\s])", r"\1", target.removeprefix("<").removesuffix(">"))
        if re.match(r"^[a-zA-Z][a-zA-Z0-9+.-]*:", target) or target.startswith("//"):
            continue
        path_part, _, fragment = target.partition("#")
        path_part = unquote(path_part)
        fragment = unquote(fragment)
        if not path_part:
            destination = path
        elif path_part.startswith("/"):
            destination = ROOT / path_part.lstrip("/")
        else:
            destination = (path.parent / path_part).resolve()
        if not destination.exists():
            error(f"{display(path)}:{line}: missing link target {target}")
            continue
        if fragment:
            if not destination.is_file() or destination.suffix.lower() != ".md":
                error(f"{display(path)}:{line}: anchor target is not Markdown: {target}")
                continue
            if fragment not in anchors(destination.read_text(encoding="utf-8")):
                error(f"{display(path)}:{line}: missing anchor {target}")
                continue
        checked += 1
    return checked


failures: list[str] = []
files = [(CALLER_DIR / arg).resolve() for arg in sys.argv[1:]] or DEFAULT_FILES
checked = sum(check(path) for path in files)
if failures:
    print(f"{len(failures)} problem(s)")
    sys.exit(1)
print(f"OK {len(files)} files, {checked} links and anchors")
PY

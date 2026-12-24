#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
exec python3 - <<'PY'
import difflib
import json
import re
import sys
import tomllib
from pathlib import Path

CODEX = Path(".codex/agents")
OPENCODE = Path(".opencode/agents")


def codex_role(path: Path) -> tuple[str, str]:
    role = tomllib.loads(path.read_text(encoding="utf-8"))
    return role["description"], role["developer_instructions"].strip()


def opencode_role(path: Path) -> tuple[str, str]:
    match = re.match(r"---\n(.*?)\n---\n(.*)", path.read_text(encoding="utf-8"), re.DOTALL)
    if not match:
        sys.exit(f"FAIL {path}: missing front matter")
    description = re.search(r"^description:\s*(.+)$", match[1], re.MULTILINE)
    value = description[1].strip() if description else ""
    return json.loads(value) if value.startswith('"') else value, match[2].strip()


codex = {path.stem for path in CODEX.glob("*.toml")}
opencode = {path.stem for path in OPENCODE.glob("*.md")}
if not codex | opencode:
    sys.exit("FAIL no agents found")
failed = False
for name in sorted(codex | opencode):
    left, right = CODEX / f"{name}.toml", OPENCODE / f"{name}.md"
    if name not in codex or name not in opencode:
        print(f"FAIL {name}: missing {left if name not in codex else right}", file=sys.stderr)
        failed = True
        continue
    old, new = codex_role(left), opencode_role(right)
    if old != new:
        failed = True
        print(f"FAIL {name}", file=sys.stderr)
        diff = difflib.unified_diff(
            "\n".join(old).splitlines(), "\n".join(new).splitlines(), str(left), str(right), lineterm="", n=0
        )
        print("\n".join(diff), file=sys.stderr)
if failed:
    sys.exit(1)
print(f"OK {len(codex)} agents")
PY

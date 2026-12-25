#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
exec python3 - <<'PY'
import difflib
import fnmatch
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

CODEX = Path(".codex/agents")
OPENCODE = Path(".opencode/agents")
AGENTS = Path("AGENTS.md")
MODEL = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:#[A-Za-z0-9_-]+)?$")
ROLE_LINK = re.compile(r"\(\.(?:codex|opencode)/agents/([a-z0-9_]+)\.(?:toml|md)\)")
EDIT_ROLES = {"documentation_maintainer", "refactoring_worker", "test_writer"}

failures: list[str] = []
failed = False


def fail(message: str) -> None:
    print(f"FAIL {message}", file=sys.stderr)
    failures.append(message)


def yaml_scalar(raw: str) -> str:
    raw = raw.strip()
    if raw.startswith('"'):
        try:
            return json.loads(raw)
        except json.JSONDecodeError:
            return raw.strip('"')
    return raw


def codex_role(path: Path) -> tuple[str, str]:
    role = tomllib.loads(path.read_text(encoding="utf-8"))
    if role.get("name") != path.stem:
        fail(f"{path}: name must match file stem {path.stem!r}")
    description = str(role.get("description", "")).strip()
    instructions = str(role.get("developer_instructions", "")).strip()
    model = str(role.get("model", "")).strip()
    if not description:
        fail(f"{path}: missing description")
    if not instructions:
        fail(f"{path}: missing developer_instructions")
    if not model:
        fail(f"{path}: missing model")
    effort = role.get("model_reasoning_effort")
    if effort is not None and not str(effort).strip():
        fail(f"{path}: empty model_reasoning_effort")
    sandbox = role.get("sandbox_mode")
    if sandbox is not None and sandbox not in {"read-only", "workspace-write", "danger-full-access"}:
        fail(f"{path}: unknown sandbox_mode {sandbox!r}")
    return description, instructions


def opencode_front(path: Path) -> tuple[str, str]:
    match = re.match(r"---\n(.*?)\n---\n(.*)", path.read_text(encoding="utf-8"), re.DOTALL)
    if not match:
        sys.exit(f"FAIL {path}: missing front matter")
    return match[1], match[2].strip()


def opencode_scalar(front: str, key: str) -> str | None:
    match = re.search(rf"^{key}:\s*(.+)$", front, re.MULTILINE)
    return yaml_scalar(match[1]) if match else None


def opencode_role(path: Path) -> tuple[str, str]:
    front, body = opencode_front(path)
    description = opencode_scalar(front, "description") or ""
    return description, body


def permission_rules(front: str) -> list[dict[str, str]]:
    rules: list[dict[str, str]] = []
    current: dict[str, str] | None = None
    in_permissions = False
    for line in front.splitlines():
        if re.fullmatch(r"permissions:\s*", line):
            in_permissions = True
            continue
        if not in_permissions:
            continue
        if line and not line[0].isspace():
            break
        action = re.match(r"\s*-\s+action:\s*(.+)$", line)
        if action:
            current = {"action": yaml_scalar(action[1])}
            rules.append(current)
            continue
        field = re.match(r"\s+(resource|effect):\s*(.+)$", line)
        if field and current is not None:
            current[field[1]] = yaml_scalar(field[2])
    return rules


def matches(rule: dict[str, str], action: str, resource: str) -> bool:
    return fnmatch.fnmatchcase(action, rule.get("action", "")) and fnmatch.fnmatchcase(
        resource, rule.get("resource", "")
    )


def final_effect(rules: list[dict[str, str]], action: str, resource: str) -> str | None:
    effect = None
    for rule in rules:
        if matches(rule, action, resource):
            effect = rule.get("effect")
    return effect


def model_catalog() -> dict[str, set[str]] | None:
    """Maps provider/model to its variants, or returns None without a usable OpenCode CLI."""
    try:
        result = subprocess.run(
            ["opencode", "api", "get", "/api/model"], capture_output=True, text=True, timeout=30, check=True
        )
        return {
            f"{model['providerID']}/{model['id']}": {variant["id"] for variant in model.get("variants", [])}
            for model in json.loads(result.stdout)["data"]
        } or None
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError):
        return None


def check_model(path: Path, selector: str, catalog: dict[str, set[str]]) -> None:
    model, _, variant = selector.partition("#")
    if model not in catalog:
        fail(f"{path}: model {model!r} is not available")
    elif variant and variant not in catalog[model]:
        fail(f"{path}: {model} has no variant {variant!r}, available: {', '.join(sorted(catalog[model])) or 'none'}")


def check_opencode_metadata(path: Path, front: str, catalog: dict[str, set[str]] | None) -> None:
    if opencode_scalar(front, "mode") != "subagent":
        fail(f"{path}: mode must be subagent")
    model = opencode_scalar(front, "model") or ""
    if not MODEL.fullmatch(model):
        fail(f"{path}: model must use provider/model[#variant], got {model!r}")
    elif catalog is not None:
        check_model(path, model, catalog)
    steps = opencode_scalar(front, "steps")
    if steps is not None and not re.fullmatch(r"[1-9][0-9]*", steps):
        fail(f"{path}: steps must be a positive integer, got {steps!r}")
    rules = permission_rules(front)
    if not rules:
        fail(f"{path}: missing permissions")
        return
    for index, rule in enumerate(rules, start=1):
        missing = [key for key in ("action", "resource", "effect") if not rule.get(key)]
        if missing:
            fail(f"{path}: permission rule {index} misses {', '.join(missing)}")
    if final_effect(rules, "subagent", "*") != "deny":
        fail(f"{path}: must deny the subagent tool")
    if path.stem not in EDIT_ROLES and final_effect(rules, "edit", "unexpected.txt") != "deny":
        fail(f"{path}: must deny edit access outside allowed roles")
    if path.stem != "test_runner" and final_effect(rules, "shell", "unexpected-command") != "deny":
        fail(f"{path}: must deny shell commands outside explicit allow rules")


codex = {path.stem for path in CODEX.glob("*.toml")}
opencode = {path.stem for path in OPENCODE.glob("*.md")}
if not codex | opencode:
    sys.exit("FAIL no agents found")
for path in sorted(CODEX.glob("*.toml")):
    codex_role(path)
catalog = model_catalog()
if catalog is None:
    print("SKIP model availability: OpenCode catalog unavailable", file=sys.stderr)
for path in sorted(OPENCODE.glob("*.md")):
    front, _ = opencode_front(path)
    check_opencode_metadata(path, front, catalog)

linked = set(ROLE_LINK.findall(AGENTS.read_text(encoding="utf-8")))
for name in sorted(linked):
    if name not in codex or name not in opencode:
        fail(f"{AGENTS}: links unknown role {name!r}")
for name in sorted(codex | opencode):
    if name not in linked:
        fail(f"{AGENTS}: role {name!r} is not referenced")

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
if failures or failed:
    sys.exit(1)
print(f"OK {len(codex)} agents" + (" (models not checked)" if catalog is None else ""))
PY

#!/usr/bin/env python3
"""Checks the API's docs against the game: every function the game gives a
creation is named in creations/AGENTS.md and the types, and both carry the
module versions the game has (MODULES in script.rs).

    python3 tools/apidoc-check.py
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
src = "".join(p.read_text() for p in sorted((ROOT / "crates/potluck/src").rglob("*.rs")))
docs = {p: (ROOT / p).read_text() for p in ("creations/AGENTS.md", "creations/types/potluck.d.luau")}
agents, types = docs.values()
bad = []

names = set(re.findall(r'\b[a-z_]+\.set\("([a-z][a-z_0-9]*)",\s*(?:s|lua|l|scope)\.create', src))
for path, text in docs.items():
    bad += [f"{path}: no mention of `{n}`" for n in sorted(names) if not re.search(rf"\b{n}\b", text)]

table = re.search(r"pub const MODULES.*?=\s*&\[(.*?)\];", src, re.S).group(1)
header = types.split("\n\n")[0]
for name, major, minor in re.findall(r'\("(\w+)", (\d+), (\d+)\)', table):
    want = f"@potluck/{name}` {major}.{minor}"
    if not re.search(rf"^##.*{re.escape(want)}", agents, re.M):
        bad.append(f"creations/AGENTS.md: no heading for `{want}")
    if f"@potluck/{name} {major}.{minor}" not in header:
        bad.append(f"creations/types/potluck.d.luau: header doesn't say @potluck/{name} {major}.{minor}")

print("\n".join(bad) or "the API's docs match the game")
import subprocess
if subprocess.run([sys.executable, ROOT / "tools/api-reference.py", "--check"]).returncode:
    bad.append("docs/api-reference.md is out of date")
sys.exit(1 if bad else 0)

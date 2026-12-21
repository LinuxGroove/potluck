#!/usr/bin/env python3
"""Writes docs/api-reference.md, the index of every function in the creation
API with its signature, from creations/types/potluck.d.luau.

    python3 tools/api-reference.py          # writes it
    python3 tools/api-reference.py --check  # fails if it's out of date
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
types = (ROOT / "creations/types/potluck.d.luau").read_text()
src = (ROOT / "crates/potluck/src/script.rs").read_text()
check = (ROOT / "crates/potluck/src/check.rs").read_text()
versions = {n: f"{a}.{b}" for n, a, b in re.findall(r'\("(\w+)", (\d+), (\d+)\)', re.search(r"pub const MODULES.*?=\s*&\[(.*?)\];", src, re.S).group(1))}
module_types = re.findall(r'\("(\w+)", "(\w+)"\)', re.search(r"const MODULE_TYPES.*?=\s*&\[(.*?)\];", check, re.S).group(1))


def block(name):
    """The lines inside `export type NAME = { ... }`."""
    m = re.search(rf"^export type {name} = \{{\n(.*?)^\}}", types, re.S | re.M)
    return m.group(1).split("\n") if m else None


def members(name):
    """(name, signature, note) for every field of a type."""
    out, note, cur, depth = [], [], None, 0
    for line in block(name) or []:
        s = line.strip()
        if cur is None:
            if s.startswith("--"):
                note.append(s.lstrip("- "))
                continue
            m = re.match(r"(\w+)\??:\s*(.*)", s)
            if not m or line[:1] != "\t" or line[1:2] == "\t":
                note = []
                continue
            cur = [m.group(1), [m.group(2)]]
        elif s:
            cur[1].append(s)
        code = re.sub(r"--.*", "", s)
        depth += sum(code.count(c) for c in "({[") - sum(code.count(c) for c in ")}]")
        following_continues = s.endswith(("&", "|", ":", "="))
        if depth <= 0 and not following_continues:
            sig = " ".join(cur[1])
            after = re.search(r"--\s*(.*)$", sig)
            if after:
                note.append(after.group(1))
            sig = re.sub(r"\s*--.*$", "", sig).rstrip(",")
            out.append((cur[0], sig, " ".join(note)))
            note, cur, depth = [], None, 0
    return out


lines = [
    "# API quick reference",
    "",
    "Every module of the creation API and every function in it, with its signature. A `?` marks what you may leave out. For what each does and examples, see [The creation API](../creations/AGENTS.md); for what stays working across versions, [the API's promise](api.md).",
    "",
    "This page is made from `creations/types/potluck.d.luau` by `tools/api-reference.py`.",
    "",
    "## The smallest creation",
    "",
    "`potluck.toml`:",
    "",
    "```toml",
    'name = "Hello"',
    'by = "You"',
    'kind = "thing"',
    'main = "main.luau"',
    "version = 1",
    'license = "CC-BY-4.0"',
    "",
    "[needs]",
    'world = "0.2"',
    "```",
    "",
    "`main.luau`:",
    "",
    "```luau",
    'local world = require("@potluck/world@0.2")',
    'world.on("player_joined", function(player)',
    '\tworld.say("Hello, " .. player.name)',
    "end)",
    "```",
    "",
    "## Modules",
    "",
    "| Module | Version | Functions |",
    "|---|---|---|",
]
sections = []
for mod, ty in module_types:
    if mod == "tweak":
        rows = [("tweak", "(spec: { [string]: Knob }) -> { [string]: any }", "The module is itself the function.")]
    else:
        rows = members(ty)
    if not rows:
        sys.exit(f"no functions found for {mod} ({ty})")
    lines.append(f"| [`@potluck/{mod}`](#{mod}) | {versions[mod]} | {len(rows)} |")
    sec = ["", f"## {mod}", "", f'`local {mod} = require("@potluck/{mod}@{versions[mod]}")`', "", "```luau"]
    for name, sig, note in rows:
        if note:
            sec.append(f"-- {note}")
        sec.append(f"{mod}: {sig}" if mod == "tweak" else f"{mod}.{name}: {sig}")
    sec.append("```")
    sections += sec

sections += ["", "## A creature", "", "What a creature's handlers get as `self`, and what `test.creature` returns. Call the methods with a colon: `self:say(\"Hi\")`.", "", "```luau"]
for name, sig, note in members("Creature"):
    if note:
        sections.append(f"-- {note}")
    sections.append(f"creature.{name}: {sig}")
sections.append("```")
page = "\n".join(lines + sections) + "\n"
out = ROOT / "docs/api-reference.md"
if "--check" in sys.argv:
    if not out.exists() or out.read_text() != page:
        sys.exit("docs/api-reference.md is out of date: run python3 tools/api-reference.py")
    print("docs/api-reference.md is up to date")
else:
    out.write_text(page)
    print(f"wrote {out.relative_to(ROOT)}")

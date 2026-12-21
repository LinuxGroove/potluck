#!/usr/bin/env python3
"""Follows the tutorials in docs/tutorials as a reader would, and checks the result.

Every fenced block whose first line says `title=PATH` is a file the reader
makes (PATH is under their creations folder). A later block with the same
path replaces the earlier one, as it does for the reader. This script writes
them out, one clean folder per tutorial, then runs on each creation folder:

  potluck-server --typecheck=DIR     always
  potluck-server --test=DIR          if it has a test.luau
  potluck-share check DIR            always (the market's own checks)

    python3 tools/tutorial-check.py [--bin target/release] [tutorial.md ...]

Exits 1 if anything fails. `--keep DIR` leaves the folders there to look at.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FENCE = re.compile(r"^```(\S*)\s*(.*)$")


def files_in(md: Path):
    """(path, text) for every titled fence, in the order the reader meets them."""
    out, lines, i = [], md.read_text().split("\n"), 0
    while i < len(lines):
        m = FENCE.match(lines[i])
        if not m:
            i += 1
            continue
        title = re.search(r"title=(\S+)", m.group(2))
        body = []
        i += 1
        while i < len(lines) and not lines[i].startswith("```"):
            body.append(lines[i])
            i += 1
        i += 1
        if title:
            out.append((title.group(1), "\n".join(body) + "\n"))
    return out


def run(cmd, env):
    r = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=600)
    return r.returncode, (r.stdout + r.stderr).strip()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default=str(ROOT / "target" / "release"))
    ap.add_argument("--keep")
    ap.add_argument("pages", nargs="*")
    a = ap.parse_args()
    pages = [Path(p) for p in a.pages] or sorted((ROOT / "docs" / "tutorials").glob("[0-9][0-9]-*.md")) + sorted((ROOT / "docs" / "tutorials" / "editor").glob("[0-9][0-9]-*.md"))
    server = Path(a.bin) / "potluck-server"
    share = Path(a.bin) / "potluck-share"
    home = tempfile.mkdtemp(prefix="tutorial-home-")
    env = dict(os.environ, POTLUCK_HOME=home)
    bad = 0
    for md in pages:
        work = Path(a.keep or tempfile.mkdtemp(prefix="tutorial-")) / md.parent.name / md.stem
        work.mkdir(parents=True, exist_ok=True)
        made = files_in(md)
        folders = sorted({path.split("/")[0] for path, _ in made})
        print(f"== {md.name}: {len(made)} files in {len(folders)} creations")

        def check(name, cmd, folder):
            nonlocal bad
            code, text = run([str(c) for c in cmd], env)
            if name == "market check" and re.search(r"^fail", text, re.M):
                code = 1
            last = text.splitlines()[-1] if text else ""
            print(f"  {'ok  ' if code == 0 else 'FAIL'} {folder}: {name}: {last}")
            if code != 0:
                print("\n".join("      " + l for l in text.splitlines()[-12:]))
                bad += 1

        # as the reader goes: after each file, the creation so far must load
        # and type check; after its tests are written, they must pass
        for path, text in made:
            p = work / path
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(text)
            folder = path.split("/")[0]
            d = work / folder
            # a mini game carries Zone Rush's round.luau, which readers get by remixing it
            if (d / "potluck.toml").exists() and "minigame = true" in (d / "potluck.toml").read_text() and not (d / "round.luau").exists():
                (d / "round.luau").write_text((ROOT / "creations" / "zone-rush" / "round.luau").read_text())
            if (d / "potluck.toml").exists() and (d / "main.luau").exists():
                check(f"after {path.split('/', 1)[1]}: typecheck", [server, f"--typecheck={d}"], folder)
                if path.endswith("test.luau"):
                    check("tests", [server, f"--test={d}"], folder)
                elif not (d / "test.luau").exists():
                    # no tests yet: a case that does nothing still starts the creation
                    # in a world, which is where bad sounds, pictures and recipes show
                    (d / "test.luau").write_text('local test = require("@potluck/test")\ntest.case("it starts", function() end)\n')
                    check(f"after {path.split('/', 1)[1]}: it starts", [server, f"--test={d}"], folder)
                    (d / "test.luau").unlink()
        for f in folders:
            if share.exists():
                check("market check", [share, "check", str(work / f)], f)
    sys.exit(1 if bad else 0)


main()

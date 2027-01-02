#!/usr/bin/env python3
"""Builds Potluck's website into build/site.

    POTLUCK_SITE_DATA=$PWD/build/site-data cargo test -p potluck site::    # what the game holds
    python3 tools/website.py                          # build/site from site/ and build/site-data
    python3 tools/website.py --shots DIR              # first make site/img/shots from tools/site-shots.sh's pictures
    python3 -m http.server -d build/site           # look at it

The hand-written pages are site/pages/*.html, with {{ slots }} filled from
the catalog the game writes (counts, tables of recipes and ores, pictures
of creatures). The field guide (every block, item, creature, recipe and
base creation, with its code) and the creation API (creations/AGENTS.md,
docs/api.md) are made whole from the game's own files, so they change when
the game does. site/site.json says what's live yet (the market, the Snap
Store, releases). Needs Python 3.12+, Pillow and numpy.
"""

import argparse
import html
import json
import re
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from sitelib import markup, pictures  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
REPO = "https://github.com/LinuxGroove/potluck"
SOURCE = REPO + "/blob/main/"

esc = html.escape


def slug(s):
    return re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-")


def squash(s):
    return re.sub(r"[\s_-]+", "", s.lower())


def plural(n, one, many=None):
    return f"{n} {one if n == 1 else (many or one + 's')}"


def bridge_tools():
    """The dev bridge's tools, (name, title, what it does), from bridge.rs."""
    src = (ROOT / "crates" / "potluck" / "src" / "bridge.rs").read_text()
    table = src[src.index("const TOOLS"):]
    table = table[: table.index("\n];")]
    found = re.findall(r'\(\s*"([^"]+)",\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)",', table)
    return [(n, t, d.replace('\\"', '"')) for n, t, d in found]


# Creations whose bodies are things you ride in, not animals: the field guide lists them apart
VEHICLES = {"balloon", "boats", "rails"}


class Site:
    def __init__(self, data, out, config):
        self.data = data
        self.out = out
        self.config = config
        self.cat = json.loads((data / "catalog.json").read_text())
        self.creations = {c["id"]: c for c in self.cat["creations"]}
        self.things = {}  # squashed name -> (page, anchor, icon, name)
        self.pages = []
        self.ROOT, self.SITE, self.source = ROOT, SITE, SOURCE
        self.bridge_tools = bridge_tools()

    # ---------- paths ----------
    def rel(self, page, target):
        """A link from one page (a path under the site) to another."""
        depth = page.count("/")
        return "../" * depth + target

    # ---------- pictures ----------
    def pictures(self):
        img = self.out / "img"
        tiles = self.data / "tiles"
        made = self.data / "made"
        for b in self.cat["blocks"]:
            name = slug(b["name"])
            dest = img / "blocks" / f"{name}.png"
            if b.get("made_by"):
                d = made / b["made_by"]
                top, side = d / f"{b['key']}-top.png", d / f"{b['key']}-side.png"
            else:
                top, side = tiles / f"{b['faces'][0]}.png", tiles / f"{b['faces'][1]}.png"
            if not side.exists():
                continue
            pictures.block_icon(top if top.exists() else side, side, dest, shape=b["shape"])
            b["icon"] = f"img/blocks/{name}.png"
            self.things[squash(b["name"])] = ("field-guide/blocks.html", "block-" + name, b["icon"], b["name"])
        for it in self.cat["items"]:
            name = slug(it["name"])
            src = made / it["made_by"] / f"{it['key']}-item.png" if it.get("made_by") else tiles / f"{it['icon']}.png"
            if src.exists():
                pictures.flat_icon(src, img / "items" / f"{name}.png")
                it["picture"] = f"img/items/{name}.png"
            self.things.setdefault(squash(it["name"]), ("field-guide/items.html", "item-" + name, it.get("picture"), it["name"]))
        for i, c in enumerate(self.cat["creatures"]):
            name = f"{c['creation']}-{slug(c['name'])}"
            if pictures.creature(c["parts"], img / "creatures" / f"{name}.png", seed=i):
                c["picture"] = f"img/creatures/{name}.png"
            c["anchor"] = "creature-" + name
            c["vehicle"] = c["creation"] in VEHICLES
            c["page"] = "field-guide/vehicles.html" if c["vehicle"] else "field-guide/creatures.html"
        shutil.copy(tiles / "grass_side.png", self.out / "static" / "grass_side.png")

    def thing(self, page, name, count=None):
        """A thing's name with its icon, linked to its card."""
        t = self.things.get(squash(name))
        n = f"{count} × " if count not in (None, 1) else ""
        if not t:
            return f'<span class="thing">{n}{esc(name)}</span>'
        target, anchor, icon, real = t
        pic = f'<img src="{self.rel(page, icon)}" alt="" loading="lazy">' if icon else ""
        return f'<a class="thing" href="{self.rel(page, target)}#{anchor}">{pic}{n}{esc(real)}</a>'

    def wants(self, page, want):
        """What a recipe takes: {name: count} as icons and counts."""
        items = list(want.items()) if isinstance(want, dict) else want
        return ", ".join(self.thing(page, k, v) for k, v in sorted(items, key=lambda kv: str(kv[0])))

    # ---------- the frame round every page ----------
    NAV = [
        ("guide.html", "How to play"),
        ("field-guide/index.html", "Field guide"),
        ("minigames.html", "Mini games"),
        ("market/index.html", "Market"),
        ("docs/index.html", "Docs"),
        ("make/index.html", "Make"),
        ("share.html", "Share"),
    ]

    def frame(self, page, title, description, body, section=None, extra_head="", image=None):
        r = lambda t: self.rel(page, t)
        nav = []
        for target, label in self.NAV:
            here = ' aria-current="page"' if section == target.split("/")[0] else ""
            nav.append(f'<a href="{r(target)}"{here}>{label}</a>')
        nav.append(f'<a class="get" href="{r("get.html")}">Get Potluck</a>')
        full_title = "Potluck" if page == "index.html" else f"{title} · Potluck"
        base = self.config.get("url", "").rstrip("/")
        og = f'<meta property="og:image" content="{esc(image) if image else base + "/static/og.jpg"}">' if (base or image) else ""
        return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="claude:viewport-fit-sides" content="cover">
<title>{esc(full_title)}</title>
<meta name="description" content="{esc(description)}">
<meta name="theme-color" content="#140f2b">
<meta property="og:type" content="website">
<meta property="og:title" content="{esc(full_title)}">
<meta property="og:description" content="{esc(description)}">
{og}
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="{r('static/favicon.ico')}" sizes="48x48">
<link rel="icon" type="image/png" href="{r('static/icon-192.png')}" sizes="192x192">
<link rel="apple-touch-icon" href="{r('static/icon-180.png')}">
<link rel="preload" href="{r('static/fonts/Bungee-Regular.woff2')}" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="{r('static/theme.css')}">
<link rel="stylesheet" href="{r('static/site.css')}">
{extra_head}</head>
<body>
<a class="skip" href="#main">Skip to the page</a>
<header class="bar"><div class="wrap">
  <a class="brand" href="{r('index.html')}" aria-label="Potluck, the front page"><img src="{r('static/logo-400.webp')}" alt="Potluck" width="120" height="46"><span>a LinuxGroove game</span></a>
  <nav aria-label="Pages">{''.join(nav)}</nav>
</div></header>
<main id="main">
{body}
</main>
<div class="lip" aria-hidden="true"></div>
<footer class="foot"><div class="wrap">
  <div><b>Potluck</b><p>A block sandbox where everything is made by someone you know. Free and open source: the code is under the GNU AGPL, the base game's creations CC-BY-4.0, and the music and fonts keep their own licenses (see About in the game).</p><p style="margin-top:.6rem">© The LinuxGroove team</p></div>
  <div><b>Play</b><a href="{r('get.html')}">Get Potluck</a><a href="{r('guide.html')}">How to play</a><a href="{r('field-guide/index.html')}">Field guide</a><a href="{r('minigames.html')}">Mini games</a><a href="{r('play/index.html')}">Player guides</a></div>
  <div><b>Make</b><a href="{r('make/index.html')}">Make with a coding helper</a><a href="{r('make/tutorials/index.html')}">Make, step by step</a><a href="{r('make/api.html')}">The creation API</a><a href="{r('make/promise.html')}">The API's promise</a><a href="{r('share.html')}">Share</a></div>
  <div><b>Docs</b><a href="{r('docs/index.html')}">All docs</a><a href="{r('docs/hosting.html')}">Hosting</a><a href="{r('docs/parents.html')}">Parents</a><a href="{r('docs/contributing.html')}">Contributing</a><a href="{r('community.html')}">Community</a></div>
  <div><b>LinuxGroove</b><a href="https://linuxgroove.com/">LinuxGroove Games</a><a href="{REPO}">Source on GitHub</a><a href="{REPO}/issues">Report a problem</a><a href="{r('terms.html')}">Terms of service</a></div>
  <div><b>Market</b><a href="{r('market/index.html')}">Browse the market</a>{self.market_link()}</div>
</div></footer>
<script src="{r('static/site.js')}" defer></script>
</body>
</html>
"""

    def market_link(self):
        """The live market, in a new tab, from every page's footer."""
        live = self.config.get("market", "").rstrip("/")
        return f'<a href="{esc(live)}" target="_blank" rel="noopener">Open the full market (new tab)</a>' if live else ""

    def write(self, page, title, description, body, section=None, extra_head="", image=None):
        path = self.out / page
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(self.frame(page, title, description, body, section, extra_head, image))
        self.pages.append(page)

    def rail(self, page, groups, on=None):
        out = ['<nav class="rail" aria-label="On this page">']
        for label, links in groups:
            if label:
                out.append(f"<b>{esc(label)}</b>")
            for href, text, *cls in links:
                c = " ".join(filter(None, [cls[0] if cls else "", "on" if href == on else ""]))
                c = f' class="{c}"' if c else ""
                out.append(f'<a href="{href}"{c}>{text}</a>')
        out.append("</nav>")
        return "".join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data", default=str(ROOT / "build" / "site-data"), help="what POTLUCK_SITE_DATA wrote")
    ap.add_argument("--out", default=str(ROOT / "build" / "site"))
    ap.add_argument("--market-data", default=str(ROOT / "build" / "market-data"), help="what tools/market_snapshot.py wrote")
    ap.add_argument("--shots", help="tools/site-shots.sh's pictures, to make site/img/shots from first")
    args = ap.parse_args()
    data, out = Path(args.data), Path(args.out)
    if not (data / "catalog.json").exists():
        sys.exit(f"No catalog in {data}: run POTLUCK_SITE_DATA={data} cargo test -p potluck site:: first")
    if args.shots:
        from sitelib import shots
        shots.import_shots(Path(args.shots), SITE / "img" / "shots")
    config = json.loads((SITE / "site.json").read_text())
    if out.exists():
        shutil.rmtree(out)
    shutil.copytree(SITE / "static", out / "static")
    if (SITE / "img").exists():
        shutil.copytree(SITE / "img", out / "img")
    # Potluck's own games' covers, the same ones the game and the market show
    if (ROOT / "assets" / "covers").exists():
        shutil.copytree(ROOT / "assets" / "covers", out / "img" / "covers")
    site = Site(data, out, config)
    site.pictures()
    site.market_data = Path(args.market_data)
    from sitelib import pages
    pages.build(site)
    from sitelib import market
    snap = Path(args.market_data)
    market.build(site, snap if snap.exists() else None)
    market.sitemap(site)
    print(f"{len(site.pages)} pages in {out}")


if __name__ == "__main__":
    main()

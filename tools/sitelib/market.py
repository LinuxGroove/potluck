"""The market's pages on the website: what `tools/market_snapshot.py` took,
built into pages that need nothing from the market to load.

Only creations checked for all ages are here (the market's public API sends
no others), and every page says how to open the live market in a new tab.
A few lines of JavaScript (static/market.js) fetch the market's servers and
its list of what was taken down since, so a page built hours ago still
hides itself when it should. Without a snapshot the pages say the market
isn't open yet.
"""

import html
import json
import re
import shutil
import time
from pathlib import Path

esc = html.escape

KINDS = {
    "creature": ("Creatures", "Animals, monsters and folk that live in a world."),
    "game": ("Mini games", "Rounds to play with others."),
    "mod": ("Ways to play", "Changes to how the game plays."),
    "world": ("Worlds", "Places to visit, made by players."),
    "block": ("Blocks", "New blocks to build with."),
    "item": ("Things", "Tools, materials and gear."),
    "food": ("Food", "Things to eat and cook."),
    "vehicle": ("Vehicles", "Boats, carts, sleighs and other things to ride."),
    "building": ("Buildings", "Structures, ruins and decorations to find or build."),
    "music": ("Music", "Songs, sounds and instruments."),
    "npc": ("Folk", "Villagers and traders to meet, talk to and trade with."),
    "sky": ("Skies", "Weather and light."),
}
PER_PAGE = 48
COVER_WIDTH = 640


# crates/catalog's genres whose names aren't their keys
GENRES = {"coop": "Co-op", "racing": "Racing and parkour", "building": "Building and contests", "roleplay": "Roleplay and social",
          "minigames": "Mini game collection", "showcase": "Creative and showcase"}


def kind_label(kind):
    return KINDS.get(kind, (kind.title() + "s", ""))[0]


def popularity(c):
    return c["stars"] * 3 + c["plays"] + c["remixes"] * 5


def words(text):
    return [w for w in re.split(r"[^a-z0-9]+", text.lower()) if w]


def when(ts):
    return time.strftime("%B %-d at %H:%M UTC", time.gmtime(ts))


class Market:
    def __init__(self, site, data):
        self.site = site
        self.data = data
        self.config = site.config
        self.live = self.config.get("market", "").rstrip("/")
        self.snap = {}
        self.creations = []
        if data and (data / "snapshot.json").exists():
            self.snap = json.loads((data / "snapshot.json").read_text())
            self.creations = json.loads((data / "creations.json").read_text())
        self.by_code = {c["code"]: c for c in self.creations}
        self.kinds = {}
        for c in sorted(self.creations, key=lambda c: (-popularity(c), c["name"].lower())):
            self.kinds.setdefault(c["kind"], []).append(c)

    def load(self, name, default):
        try:
            return json.loads((self.data / name).read_text())
        except (OSError, ValueError, TypeError):
            return default

    # ---------- pieces ----------
    def full(self, path="", text="Open the full market", cls="btn"):
        """A link to the live market that opens in a new tab."""
        href = self.live + path
        return f'<a class="{cls}" href="{esc(href)}" target="_blank" rel="noopener">{text}</a>'

    def head(self, page, title, lead, crumbs=""):
        r = lambda t: self.site.rel(page, t)
        links = "".join(f'<a href="{r(t)}">{esc(label)}</a>' for t, label in [
            ("market/index.html", "Market home"), ("market/boards.html", "Boards"), ("market/servers.html", "Servers")])
        return (f'<header class="market-head"><p class="kicker">{crumbs or "Market"}</p><h1>{esc(title)}</h1><p class="lead">{lead}</p>'
                f'<p class="market-bar">{links}{self.full("", "Open the full market", "btn go")}'
                f'<span class="muted">Opens in a new tab.</span></p></header>')

    def cover(self, page, c, cls="cover"):
        if c.get("cover") and (self.site.out / "market" / "covers" / f"{c['code']}.jpg").exists():
            return f'<img class="{cls}" src="{self.site.rel(page, "market/covers/" + c["code"] + ".jpg")}" alt="" loading="lazy" width="320" height="180">'
        return f'<span class="{cls} blank" aria-hidden="true"></span>'

    def card(self, page, c):
        link = self.site.rel(page, f"market/c/{c['code']}.html")
        about = c["about"] if len(c["about"]) < 110 else c["about"][:107].rstrip() + "..."
        return (f'<a class="mcard" href="{link}" data-code="{esc(c["code"])}">{self.cover(page, c)}'
                f'<h3>{esc(c["name"])}</h3><p class="by">{esc(kind_label(c["kind"]).rstrip("s"))} by {esc(c["by"])}</p><p>{esc(about)}</p>'
                f'<p class="stats"><span>{c["stars"]} stars</span><span>{c["plays"]} plays</span><span>{c["remixes"]} {"remix" if c["remixes"] == 1 else "remixes"}</span></p></a>')

    def shell(self, page, title, description, body, extra_head="", image=None):
        wrap = f'<section class="band market" data-market="{esc(self.live)}" data-live="{esc(self.live)}"><div class="wrap">{body}</div></section>'
        script = f'<script src="{self.site.rel(page, "static/market.js")}" defer></script>\n'
        self.site.write(page, title, description, wrap, "market", extra_head + script, image=image)

    # ---------- pages ----------
    def build(self):
        out = self.site.out / "market"
        out.mkdir(parents=True, exist_ok=True)
        if not self.creations:
            self.unavailable()
            return
        self.covers()
        self.landing()
        for kind, items in self.kinds.items():
            self.kind_pages(kind, items)
        for c in self.creations:
            self.creation_page(c)
        self.boards_page()
        self.servers_page()
        self.search_shards()

    def unavailable(self):
        page = "market/index.html"
        body = (self.head(page, "The market", "Creations, worlds and mini games that players made and shared.") +
                '<div class="note"><p><b>The market pages are on their way.</b> The first copy of the market hasn\'t been taken yet. '
                + (f'The market itself is at <code>{esc(self.live.replace("https://", ""))}</code>.' if self.live else "") + "</p></div>")
        self.shell(page, "The market", "Creations, worlds and mini games that players made and shared in Potluck.", body)

    def covers(self):
        src = self.data / "covers"
        dest = self.site.out / "market" / "covers"
        dest.mkdir(parents=True, exist_ok=True)
        if not src.exists():
            return
        try:
            from PIL import Image
        except ImportError:
            Image = None
        for f in src.glob("*.jpg"):
            if Image is None:
                shutil.copy2(f, dest / f.name)
                continue
            with Image.open(f) as im:
                im = im.convert("RGB")
                if im.width > COVER_WIDTH:
                    im = im.resize((COVER_WIDTH, round(im.height * COVER_WIDTH / im.width)))
                im.save(dest / f.name, "JPEG", quality=80)

    def landing(self):
        page = "market/index.html"
        r = lambda t: self.site.rel(page, t)
        total = len(self.creations)
        kinds = "".join(
            f'<a class="chip" href="{r("market/" + k + "/index.html")}">{esc(kind_label(k))} <b>{len(v)}</b></a>' for k, v in self.kinds.items())
        popular = sorted(self.creations, key=lambda c: (-popularity(c), c["name"].lower()))[:12]
        newest = sorted(self.creations, key=lambda c: -c["created"])[:12]
        search = (f'<form class="market-search" role="search" data-shards="{r("market/s/")}" data-pages="{r("market/c/")}">'
                  '<input type="search" name="q" placeholder="Search by name or maker" aria-label="Search the market" autocomplete="off">'
                  '<div class="market-found" aria-live="polite"></div></form>')
        official = self.load("servers.json", {}).get("official", [])
        play = ""
        if official:
            rows = "".join(f'<li><b>{esc(w["name"])}</b> <span class="muted">{esc(w.get("about") or "")}</span></li>' for w in official[:8])
            play = f'<h2>Play with others</h2><p>In Potluck, choose Play: each of these is there, and the Lobby has a gate to each.</p><ul class="rows">{rows}</ul><p><a href="{r("market/servers.html")}">All servers and mini games</a></p>'
        # the market's own rows, of what has a page here
        shelves, on_rows = "", set()
        for tab in ("play", "make"):
            for row in self.load(f"discover-{tab}.json", {}).get("rows", []):
                items = [self.by_code[i["code"]] for i in row.get("items", []) if i.get("code") in self.by_code and i["code"] not in on_rows][:8]
                if len(items) >= 4 and row.get("id") not in ("new", "all", "everything"):
                    on_rows.update(i["code"] for i in items)
                    shelves += f'<h2>{esc(row["title"])}</h2><div class="mgrid">{"".join(self.card(page, c) for c in items)}</div>'
        jam = self.load("jams.json", {}).get("current")
        jamband = ""
        if jam:
            jamband = f'<div class="note"><p><b>This week\'s jam: {esc(jam["theme"])}.</b> {esc(jam.get("about") or "")} {self.full("/jams/" + jam["slug"], "See the jam on the market", "ext")}</p></div>'
        body = (self.head(page, "The market", f'{total} creations that players shared and a moderator checked for players of every age. Open one to see what it is, then load it in Potluck with its code.') +
                f'{search}<p class="chips">{kinds}</p>{jamband}{shelves}<h2>Popular</h2><div class="mgrid">{"".join(self.card(page, c) for c in popular)}</div>'
                f'<h2>New</h2><div class="mgrid">{"".join(self.card(page, c) for c in newest)}</div>{play}'
                f'<p class="muted fine">Updated {when(self.snap["taken"])}. This is a copy of the market made twice a day, and shows only what is checked for all ages. The full market has everything, and where you star, remix and share.</p>')
        self.shell(page, "The market", "Creatures, worlds and mini games that players made and shared in Potluck.", body)

    def kind_pages(self, kind, items):
        label, blurb = KINDS.get(kind, (kind_label(kind), ""))
        pages = max(1, -(-len(items) // PER_PAGE))
        for n in range(1, pages + 1):
            page = f"market/{kind}/index.html" if n == 1 else f"market/{kind}/{n}.html"
            chunk = items[(n - 1) * PER_PAGE:n * PER_PAGE]
            nav = ""
            if pages > 1:
                links = []
                for i in range(1, pages + 1):
                    target = "index.html" if i == 1 else f"{i}.html"
                    links.append(f'<a href="{target}"{" aria-current=\"page\"" if i == n else ""}>{i}</a>')
                nav = f'<nav class="pager" aria-label="Pages">{"".join(links)}</nav>'
            crumbs = f'<a href="{self.site.rel(page, "market/index.html")}">Market</a>'
            body = (self.head(page, label + (f", page {n}" if n > 1 else ""), f"{esc(blurb)} {len(items)} to try, most popular first.", crumbs) +
                    f'<div class="mgrid">{"".join(self.card(page, c) for c in chunk)}</div>{nav}')
            self.shell(page, label + (f", page {n}" if n > 1 else ""), f"{label} from the Potluck market: {blurb}", body)

    def creation_page(self, c):
        page = f"market/c/{c['code']}.html"
        r = lambda t: self.site.rel(page, t)
        base = self.site.config.get("url", "").rstrip("/")
        image = f"{base}/market/covers/{c['code']}.jpg" if c.get("cover") and base else None
        parent = self.by_code.get(c.get("from") or "")
        facts = [("Made by", esc(c["by"])), ("Kind", esc(kind_label(c["kind"]).rstrip("s"))), ("Version", str(c["version"])), ("License", esc(c["license"] or "see its page"))]
        if c.get("genres"):
            facts.append(("Genres", esc(", ".join(GENRES.get(g, g.capitalize()) for g in c["genres"]))))
        if (c.get("players") or [0, 0])[1] > 0:
            facts.append(("Players", f'{c["players"][0]} to {c["players"][1]}'))
        if parent:
            facts.append(("Remix of", f'<a href="{c["from"]}.html">{esc(parent["name"])}</a>'))
        dl = "".join(f"<dt>{k}</dt><dd>{v}</dd>" for k, v in facts)
        files = "".join(f'<li><code>{esc(f["path"])}</code> <span class="muted">{f["size"]} bytes</span></li>' for f in c.get("files", []))
        deep = ""
        if self.site.config.get("deep_links"):
            deep = f'<a class="btn go" href="potluck://c/{esc(c["code"])}">Open in Potluck</a> '
        body = (f'<header class="market-head"><p class="kicker"><a href="{r("market/index.html")}">Market</a> / <a href="{r("market/" + c["kind"] + "/index.html")}">{esc(kind_label(c["kind"]))}</a></p>'
                f'<h1>{esc(c["name"])}</h1><p class="lead">{esc(c["about"]) or "A creation for Potluck."}</p></header>'
                f'<div class="mdetail">{self.cover(page, c, "cover big")}<div>'
                f'<p class="stats"><span>{c["stars"]} stars</span><span>{c["plays"]} plays</span><span>{c["remixes"]} {"remix" if c["remixes"] == 1 else "remixes"}</span></p><dl>{dl}</dl>'
                f'<div class="codebox"><p>Its code</p><b class="code" id="code">{esc(c["pretty"])}</b>'
                f'<button type="button" class="btn" data-copy="{esc(c["pretty"])}">Copy the code</button></div>'
                f'<p>{deep}{self.full("/c/" + c["code"], "See it on the market")} <span class="muted">Opens in a new tab: star it, remix it or report a problem there.</span></p>'
                f'<p class="muted">To use it, open Potluck and enter this code where the game takes share codes. <a href="{r("get.html")}">Get Potluck</a> if you don\'t have it yet.</p></div></div>'
                + (f'<h2>What\'s inside</h2><ul class="rows">{files}</ul>' if files else "") +
                f'<p class="muted fine">Copied from the market on {when(self.snap["taken"])}. Everything on this page is checked for players of every age.</p>')
        ld = {"@context": "https://schema.org", "@type": "CreativeWork", "name": c["name"], "description": c["about"],
              "author": {"@type": "Person", "name": c["by"]}, "dateCreated": time.strftime("%Y-%m-%d", time.gmtime(c["created"])),
              "dateModified": time.strftime("%Y-%m-%d", time.gmtime(c["updated"])), "genre": c["kind"], "isFamilyFriendly": True,
              "license": c["license"] or None}
        ld = {k: v for k, v in ld.items() if v}
        head = f'<script type="application/ld+json">{json.dumps(ld).replace("<", "\\u003c")}</script>'
        self.shell(page, c["name"], (c["about"] or f'{c["name"]}, a Potluck {c["kind"]} by {c["by"]}.')[:180], body.replace('class="market-head"', f'class="market-head" data-code="{esc(c["code"])}"', 1), head, image)

    def boards_page(self):
        page = "market/boards.html"
        sections = []
        for group, label in (("creations", "Creations"), ("worlds", "Worlds"), ("games", "Mini games")):
            data = self.load(f"boards-{group}.json", {})
            lists = []
            for b in data.get("boards", []):
                if not b["rows"]:
                    continue
                rows = "".join(
                    f'<li><span class="n">{i}</span>' + (f'<a href="{self.site.rel(page, "market/c/" + row["code"] + ".html")}">{esc(row["name"])}</a>' if row["code"] in self.by_code else esc(row["name"])) +
                    f' <span class="muted">by {esc(row["by"])}</span><b>{row["value"]}</b></li>' for i, row in enumerate(b["rows"], 1))
                lists.append(f'<div class="board"><h3>{esc(b["title"])}</h3><ol class="rows">{rows}</ol></div>')
            if lists:
                sections.append(f'<h2>{label}</h2><div class="boards">{"".join(lists)}</div>')
        body = (self.head(page, "Boards", "What players are playing, starring and remixing this week.") +
                ("".join(sections) or '<p class="muted">No boards yet.</p>') +
                f'<p class="muted fine">Taken {when(self.snap["taken"])}; only creations checked for all ages are ranked here.</p>')
        self.shell(page, "Boards", "Most played, starred and remixed creations in Potluck this week.", body)

    def servers_page(self):
        page = "market/servers.html"
        data = self.load("servers.json", {})
        official = data.get("official", [])
        listed = data.get("servers", [])
        worlds = [w for w in official if not w.get("game")]
        games = [w for w in official if w.get("game")]

        def rows(items, kind):
            if not items:
                return '<p class="muted">None right now.</p>'
            out = []
            for w in items:
                if kind == "official":
                    state = {"open": "open", "full": "full", "asleep": "asleep, wakes when someone goes"}.get(w.get("state"), w.get("state") or "")
                    out.append(f'<li data-id="{esc(str(w.get("id", "")))}"><b>{esc(w["name"])}</b> <span class="muted">{esc(w.get("about") or "")}</span> <span class="live">{w.get("players", 0)} playing, {esc(state)}</span></li>')
                else:
                    join = f' <a class="btn" href="potluck://join/{esc(w["address"].replace("ws://", "").replace("wss://", ""))}">Join in Potluck</a>' if self.site.config.get("deep_links") else ""
                    out.append(f'<li><b>{esc(w["name"])}</b> <span class="muted">{esc(w.get("about") or "")}</span> <span class="live">{w.get("players", 0)} of {w.get("max_players", 0)} playing</span> <code>{esc(w["address"])}</code>{join}</li>')
            return f'<ul class="rows servers">{"".join(out)}</ul>'

        body = (self.head(page, "Servers", "Official worlds and mini games, and servers players listed. These numbers refresh while this page is open.") +
                f'<div data-servers><h2>Official worlds</h2><p>In Potluck, choose Play: each of these is there, and the Lobby has a gate to each.</p>{rows(worlds, "official")}'
                f'<h2>Mini games</h2>{rows(games, "official")}<h2>Servers players run</h2>{rows(listed, "listed")}</div>'
                f'<p class="muted fine">Taken {when(self.snap["taken"])}. Only servers that say they are for all ages are here.</p>')
        self.shell(page, "Servers", "Official worlds, mini games and community servers for Potluck.", body)

    def search_shards(self):
        """name and maker words, by their first two letters, so a search loads one small file."""
        shards = {}
        for c in self.creations:
            row = [c["code"], c["name"], c["kind"], c["by"]]
            for key in {w[:2] for w in words(c["name"] + " " + c["by"])}:
                shards.setdefault(key, []).append(row)
        folder = self.site.out / "market" / "s"
        folder.mkdir(parents=True, exist_ok=True)
        for key, rows in shards.items():
            (folder / f"{key}.json").write_text(json.dumps(rows, separators=(",", ":")))



def sitemap(site):
    """sitemap.xml (an index of files of 45,000 pages when there are many) and robots.txt."""
    base = site.config.get("url", "").rstrip("/")
    if not base:
        return
    urls = [f"{base}/{p}" for p in site.pages if p.endswith(".html")]
    size = 45000
    chunks = [urls[i:i + size] for i in range(0, len(urls), size)] or [[]]

    def urlset(items):
        body = "".join(f"<url><loc>{esc(u)}</loc></url>" for u in items)
        return f'<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{body}</urlset>'

    if len(chunks) == 1:
        (site.out / "sitemap.xml").write_text(urlset(chunks[0]))
    else:
        names = []
        for i, chunk in enumerate(chunks, 1):
            (site.out / f"sitemap-{i}.xml").write_text(urlset(chunk))
            names.append(f"<sitemap><loc>{base}/sitemap-{i}.xml</loc></sitemap>")
        (site.out / "sitemap.xml").write_text(f'<?xml version="1.0" encoding="UTF-8"?><sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{"".join(names)}</sitemapindex>')
    (site.out / "robots.txt").write_text(f"User-agent: *\nAllow: /\nSitemap: {base}/sitemap.xml\n")


def build(site, data):
    Market(site, data).build()

"""Every page of the website (tools/website.py): the hand-written ones in
site/pages with their {{ slots }} filled, and the field guide and the
creation API made whole from the game's own files.
"""

import html
import json
import re
import shlex
import shutil
from pathlib import Path

from . import markup

esc = html.escape


def slug(s):
    return re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-")


def seq(v):
    """A Luau list as the catalog keeps it ({"#1": a, "#2": b}) as a list."""
    if isinstance(v, dict) and v and all(re.fullmatch(r"#\d+", k) for k in v):
        return [v[k] for k in sorted(v, key=lambda k: int(k[1:]))]
    return v


def first_sentence(s, most=150):
    """A creation's about, to its first full stop, and cut at a comma if
    that's still long."""
    m = re.match(r"(.+?[.!?])(\s|$)", s or "")
    s = m.group(1) if m else (s or "")
    if len(s) > most:
        cut = s.rfind(", ", 0, most)
        s = (s[:cut] if cut > 40 else s[:most].rsplit(" ", 1)[0]) + "…"
    return s


def article(t):
    """a shovel, an axe, shears"""
    if t.endswith("s"):
        return t
    return ("an " if t[0] in "aeiou" else "a ") + t


def own_files(c):
    """A creation's own files: not the API's guide and types every one carries."""
    return [f for f in c["files"] if f["name"] != "AGENTS.md" and not f["name"].startswith("types/")]


def plural(n, one, many=None):
    return f"{n} {one if n == 1 else (many or one + 's')}"


def number(x):
    if isinstance(x, float):
        return f"{x:g}" if abs(x - round(x)) > 1e-6 else str(int(round(x)))
    return str(x)


# what stands for a creation with no creature of its own
ICONS = {
    "mining": "Raw iron", "tools": "Iron pickaxe", "furnace": "Furnace", "farming": "Wheat", "hunger": "Bread",
    "armor": "Iron helmet", "ranged": "Bow", "fire": "Flint and steel", "circuits": "Copper lamp", "rails": "Rail",
    "storage": "Crate", "charms": "Charm table", "water": "Fishing rod", "brickworks": "Red bricks", "workbench": "Table",
    "weather": "Snow", "music-boxes": "Brass music box", "crystal-grottos": "Singing crystal", "deep-kitchen": "Feast pie",
    "diggings": "Gnome crate", "gloom-hollow": "Gloom pearl", "lost-workshop": "Clockwork bird", "moonsilver-vault": "Moon crown",
    "mole-runs": "Lost ring", "old-greens": "Brazier", "lost-packs": "Lost pack", "rainbows": "Rainbow glass",
}

LEVEL_TOOL = {1: "a wooden pickaxe", 2: "a stone pickaxe", 3: "a copper pickaxe", 4: "an iron pickaxe", 5: "a moonsilver pickaxe"}
DIG_WORDS = {"soft": "earth and sand", "hard": "stone", "wood": "wood", "plant": "plants", "glass": "glass"}


class Pages:
    def __init__(self, site):
        self.site = site
        self.cat = site.cat
        self.cr = site.creations
        self.const = {cid: c.get("constants") or {} for cid, c in self.cr.items()}
        self.items = {it["name"]: it for it in self.cat["items"]}
        self.blocks = {b["name"]: b for b in self.cat["blocks"]}
        self.sources = {}  # thing name -> [html saying where it comes from]
        self.uses = {}  # thing name -> [html saying what it goes into]
        self._recipes()

    # ---------- small pieces ----------
    def c(self, cid, name, default=None):
        return seq(self.const.get(cid, {}).get(name, default))

    def creation_link(self, page, cid, text=None):
        c = self.cr.get(cid)
        if not c:
            return esc(text or cid)
        return f'<a href="{self.site.rel(page, "field-guide/creations/" + cid + ".html")}">{esc(text or c["name"])}</a>'

    def shot(self, page, name, alt, cls="", sizes="100vw", eager=False):
        img = self.site.out / "img" / "shots"
        rel = lambda w: self.site.rel(page, f"img/shots/{name}-{w}.jpg")
        load = "eager" if eager else "lazy"
        c = f' class="{cls}"' if cls else ""
        if not (img / f"{name}-1600.jpg").exists():
            return f'<div{c} role="img" aria-label="{esc(alt)}" style="aspect-ratio:16/9;background:var(--raise);display:grid;place-items:center;color:var(--muted)">{esc(alt)}</div>'
        return (f'<img{c} src="{rel(1600)}" srcset="{rel(800)} 800w, {rel(1600)} 1600w" sizes="{sizes}" '
                f'alt="{esc(alt)}" loading="{load}" decoding="async" width="1600" height="900">')

    def creature_pic(self, page, cr, size=160):
        if not cr.get("picture"):
            return ""
        return f'<img src="{self.site.rel(page, cr["picture"])}" alt="" width="{size}" height="{size}" loading="lazy">'

    # ---------- what makes what ----------
    def _recipes(self):
        """Every recipe the base creations keep, as tables for the recipes
        page, and who makes and uses each thing, for the cards."""
        self.recipe_groups = []  # (title, creation, intro, rows[(gives, n, wants: {name: n}, note)])

        def add(group, gives, n, wants, note=""):
            group[3].append((gives, n, wants, note))
            self.sources.setdefault(gives, []).append(group[0])
            for w in wants:
                self.uses.setdefault(w, []).append(gives)

        recipes = self.c("workbench", "RECIPES") or {}
        for kind in seq(self.c("workbench", "KINDS") or {}) or []:
            g = (f"Workbench: {kind.lower()}", "workbench", "", [])
            for r in seq(recipes.get(kind, {})) or []:
                add(g, r["give"], r.get("n", 1), r.get("want", {}), self.pattern(r))
            # made items with a recipe go in their kind's list
            made_kinds = self.c("workbench", "MADE_KINDS") or {}
            for it in self.cat["items"]:
                t = it.get("table") or {}
                if t.get("recipe") and made_kinds.get(t.get("kind")) == kind:
                    add(g, it["name"], t.get("makes", 1), t["recipe"], "made by " + self.cr[it["made_by"]]["name"])
            if g[3]:
                self.recipe_groups.append(g)
        metals = seq(self.c("tools", "ANVIL_METALS") or {}) or []
        makes = self.c("tools", "ANVIL_MAKES") or {}
        g = ("Anvil", "tools", "Iron and moonsilver tools and armor. The anvil also mends the tool in your hand with one more of what it's made of.", [])
        for metal in metals:
            for kind in seq(self.c("tools", "ANVIL_KINDS") or {}) or []:
                for m in seq(makes.get(kind, {})) or []:
                    name = f"{metal} {m['tool']}"
                    if name not in self.items:
                        continue
                    wants = {f"{metal} ingot": m["metal"]}
                    if m.get("planks"):
                        wants["Planks"] = m["planks"]
                    add(g, name, 1, wants)
        if g[3]:
            self.recipe_groups.append(g)
        g = ("Furnace: smelting", "furnace", "Burns fuel from your pockets.", [])
        for r in seq(self.c("furnace", "SMELTS") or {}) or []:
            add(g, r["gives"], r.get("n", 1), {r["from"]: r.get("count", 1)})
        self.recipe_groups.append(g)
        g = ("Furnace and campfire: cooking", "furnace", "A campfire cooks with no fuel.", [])
        for r in seq(self.c("furnace", "COOKS") or {}) or []:
            add(g, r["gives"], r.get("n", 1), {r["from"]: r.get("count", 1)})
        self.recipe_groups.append(g)
        g = ("Cooking pot", "furnace", "Set over a campfire, a fire or a lit furnace.", [])
        for r in seq(self.c("furnace", "DISHES") or {}) or []:
            add(g, r["give"], r.get("n", 1), r.get("want", {}), f"gives the {r['back'].lower()} back" if r.get("back") else "")
        for it in self.cat["items"]:
            t = it.get("table") or {}
            if t.get("cook"):
                note = f"needs the {t['card']} in your pockets" if t.get("card") else ""
                add(g, it["name"], t.get("makes", 1), t["cook"], note)
        self.recipe_groups.append(g)
        g = ("Kiln", "brickworks", "", [])
        for r in seq(self.c("brickworks", "FIRINGS") or {}) or []:
            add(g, r["give"], r.get("n", 1), r.get("want", {}))
        self.recipe_groups.append(g)
        names = self.c("villagers", "NAMES") or {}
        for trade, rows in (self.c("villagers", "TRADES") or {}).items():
            who = names.get(trade)
            g = (f"Trading with {who}, the {trade.lower()}" if who else f"Trading with the {trade.lower()}", "villagers", "In survival, on the Green.", [])
            for r in seq(rows) or []:
                add(g, r["give"], r.get("n", 1), r.get("want", {}))
            self.recipe_groups.append(g)
        self.fuels = seq(self.c("furnace", "FUELS") or {}) or []
        self.charms = seq(self.c("charms", "CHARMS") or {}) or []
        # where things are found
        self.found = {}

        def found(thing, text):
            self.found.setdefault(thing, []).append(text)

        for p in seq(self.c("mining", "PRIZES") or {}) or []:
            found(p["thing"], "old chests" + (f" below y {p['below']}" if "below" in p else ""))
        for cid, label in (("diggings", "gnome crates"), ("gloom-hollow", "gloom nests"), ("lost-workshop", "the tinker's vault"),
                           ("moonsilver-vault", "the moonsilver coffer"), ("mole-runs", "the moles' hoard")):
            prizes = self.c(cid, "PRIZES")
            for p in self._prize_things(prizes):
                found(p, label)
        for p in seq(self.c("water", "CATCHES") or {}) or []:
            found(p["thing"], "fishing")
        for b in self.cat["blocks"]:
            d = b.get("drop")
            if d and d.get("gives") and d["gives"] != b["name"]:
                found(d["gives"], f"breaking {b['name'].lower()}")

    def _prize_things(self, prizes):
        out = []

        def walk(v):
            if isinstance(v, dict):
                for k in ("thing", "give", "gives", "name"):
                    if isinstance(v.get(k), str) and (v[k] in self.items or v[k] in self.blocks):
                        out.append(v[k])
                for x in v.values():
                    walk(x)
            elif isinstance(v, list):
                for x in v:
                    walk(x)
            elif isinstance(v, str) and (v in self.items or v in self.blocks):
                out.append(v)
        walk(prizes)
        return list(dict.fromkeys(out))

    # ---------- slots in hand-written pages ----------
    def fill(self, page, text):
        def one(m):
            args = shlex.split(m.group(1))
            name, rest = args[0], args[1:]
            f = getattr(self, "slot_" + name.replace("-", "_"), None)
            if not f:
                raise SystemExit(f"{page}: no slot called {name}")
            return f(page, *rest)
        return re.sub(r"\{\{\s*(.+?)\s*\}\}", one, text)

    MARKET_COUNTS_FROM = 10  # show numbers only once they are worth showing

    def slot_market_counts(self, page):
        """Creations, plays and remixes from the market copy, or nothing while it's small."""
        import json
        path = getattr(self.site, "market_data", None)
        try:
            creations = json.loads((path / "creations.json").read_text())
        except (OSError, ValueError, TypeError, AttributeError):
            return ""
        if len(creations) < self.MARKET_COUNTS_FROM:
            return ""
        total = lambda k: sum(int(c.get(k) or 0) for c in creations)
        cells = [(len(creations), "creations shared"), (total("remixes"), "remixes"), (total("plays"), "plays"), (total("stars"), "stars given")]
        link = self.site.rel(page, "market/index.html")
        tiles = "".join(f"<a href=\"{link}\"><b>{n:,}</b><span>{label}</span></a>" for n, label in cells if n)
        return (f'<div class="counts market-counts">{tiles}</div>'
                '<p class="muted fine">From the market, counting what is checked for all ages.</p>')

    def slot_count(self, page, what):
        cat = self.cat
        n = {
            "blocks": len([b for b in cat["blocks"] if b["shape"] != "air" and "Unknown" not in b["name"]]),
            "items": len(cat["items"]),
            "creatures": len({c["creation"] + c["name"].split(" (")[0] for c in cat["creatures"] if not c["vehicle"]}),
            "vehicles": len({c["creation"] + c["name"].split(" (")[0] for c in cat["creatures"] if c["vehicle"]}),
            "creations": len(cat["creations"]),
            "recipes": sum(len(g[3]) for g in self.recipe_groups),
            "relics": len([i for i in cat["items"] if (i.get("table") or {}).get("relic")]),
            "modules": len(cat["modules"]),
            "made-blocks": len([b for b in cat["blocks"] if b.get("made_by")]),
            "made-items": len([i for i in cat["items"] if i.get("made_by")]),
            "pockets": cat["pockets"]["all"],
            "commands": len(cat["commands"]),
            "lines": sum(f["lines"] for c in cat["creations"] for f in own_files(c) if f["name"].endswith(".luau")),
        }[what]
        return f"{n:,}"

    def slot_schedule(self, page):
        """What's open and what opens next, from the live market in the
        reader's browser (never twelve hours old); mystery rows read ???.
        Without scripts, or with the market down, it says where to look."""
        live = self.site.config.get("market", "").rstrip("/")
        if not live:
            return ""
        return (f'<div class="schedule" data-schedule="{live}/api/public/schedule">'
                '<h3>Open now</h3><ul class="sched-live"><li class="muted">Checking the schedule…</li></ul>'
                '<h3>Coming up</h3><ul class="sched-next"><li class="muted">Checking the schedule…</li></ul>'
                '<p class="muted">Times are in your time zone. A game shown as ??? is a surprise until it opens.</p></div>'
                '<script src="' + self.site.rel(page, "static/schedule.js") + '" defer></script>')

    def slot_cover(self, page, game, alt):
        """The cover of one of Potluck's own games, from assets/covers."""
        if not (self.site.out / "img" / "covers" / f"{game}.jpg").exists():
            return ""
        return f'<img class="cover" src="{self.site.rel(page, f"img/covers/{game}.jpg")}" alt="{esc(alt)}" loading="lazy" decoding="async" width="1280" height="720">'

    def slot_shot(self, page, name, alt, cls="", sizes="100vw"):
        return self.shot(page, name, alt, cls, sizes, eager=cls == "bg")

    def slot_link(self, page, target):
        return self.site.rel(page, target)

    def slot_creation(self, page, cid, text=None):
        return self.creation_link(page, cid, text)

    def slot_thing(self, page, name):
        return self.site.thing(page, name)

    def slot_module(self, page, name):
        v = {m["name"]: m["version"] for m in self.cat["modules"]}[name]
        return f"<code>@potluck/{esc(name)}@{esc(v)}</code>"

    def slot_lines(self, page, cid, name):
        text = (self.site.ROOT / "creations" / cid / name).read_text()
        return str(text.rstrip("\n").count("\n") + 1)

    def slot_code(self, page, cid, name):
        text = (self.site.ROOT / "creations" / cid / name).read_text()
        lang = "toml" if name.endswith(".toml") else "luau"
        return self.numbered(text, lang)

    def slot_status(self, page, what, short=None):
        cfg = self.site.config
        if what == "market" and not cfg.get("market_live") and short:
            return '<p class="muted">The market, jams and worlds shared from home open when the market goes up.</p>'
        if what == "market" and not cfg.get("market_live"):
            return ('<div class="note"><p><b>The market isn\'t open yet.</b> Everything on this page is in the game today, '
                    'and sharing to Everyone, jams, friends and worlds shared from home wait on the market going up at '
                    f'<code>{esc(cfg.get("market", "").replace("https://", ""))}</code>. Hosting a world on your network and '
                    '<code>potluck-server</code> work now.</p></div>')
        return ""

    # what the terms of service still need, as a reader sees the gap
    TERMS = {"date": "the date these terms start", "company": "the legal name of who runs Potluck", "address": "postal address",
             "contact": "email and phone for private questions", "law": "the state or country"}

    def slot_terms(self, page, what):
        """The terms' facts from site.json. A gap shows as one while they're a draft, and stops the build after."""
        cfg = self.site.config.get("terms", {})
        draft = cfg.get("draft", True)
        if what == "draft":
            return ('<div class="note"><p><b>This is a draft, and nobody has agreed to it yet.</b> A lawyer reads it before it counts. '
                    "Parts in [brackets] are still to be filled in, and some of what it says about chat is on its way into the game.</p></div>") if draft else ""
        if cfg.get(what):
            return esc(cfg[what])
        if not draft:
            raise SystemExit(f'{page}: fill in "{what}" under "terms" in site/site.json, or keep "draft" on')
        return f"<b>[{esc(self.TERMS[what])}]</b>"

    def slot_get(self, page):
        cfg = self.site.config
        repo = "https://github.com/LinuxGroove/potluck"
        if cfg.get("snap_published"):
            linux = ('<p>From the Snap Store, on any Linux that has snaps:</p><pre class="code"><code>sudo snap install potluck</code></pre>'
                     '<p><a class="btn go" href="https://snapcraft.io/potluck" rel="noopener">Potluck in the Snap Store</a></p>')
        else:
            linux = ('<p>Potluck is coming to the Snap Store as <code>potluck</code>, with <code>potluck-server</code> beside it. '
                     "Until it's there, build it from source (below): it takes one command.</p>")
        if cfg.get("releases"):
            desk = f'<p><a class="btn go" href="{repo}/releases/latest" rel="noopener">The latest release</a></p>'
        else:
            desk = (f"<p>There's no release yet. Every change to the game builds both, and the newest are kept for five days on "
                    f'<a href="{repo}/actions/workflows/desktop.yml" rel="noopener">the Windows and macOS workflow</a> '
                    '(open its latest run, signed in to GitHub, and download the zip).</p>')
        win = desk + '<p class="muted">A single folder: unzip it and run <code>potluck.exe</code>. It isn\'t signed by Microsoft, so Windows asks before the first run.</p>'
        mac = desk + '<p class="muted">A universal app for Apple silicon and Intel. It isn\'t signed by Apple, so the first time, allow it in System Settings, Privacy and Security.</p>'
        tile = lambda h, b: f'<div class="tile"><div><h3>{h}</h3>{b}</div></div>'
        return '<div class="tiles get">' + tile("Linux", linux) + tile("Windows", win) + tile("macOS", mac) + "</div>"

    def slot_modules(self, page):
        about = {
            "world": "blocks, creatures, items, players, healing, digging, XP: the world itself",
            "tweak": "knobs anyone can turn in Tweak, no code needed",
            "game": "mini games: rounds, boards, sending players to other servers",
            "store": "what a creation keeps between visits, saved with the world",
            "input": "buttons of its own, which players can move",
            "ui": "pieces on the screen, meters and questions",
            "sound": "sounds made from numbers, its own too",
            "net": "talking to its client half on each player's game",
            "test": "its own tests, each in a world of their own",
            "sky": "weather and seasons",
            "command": "commands from code, and answering commands of its own",
        }
        rows = "".join(f"<tr><td><code>@potluck/{esc(m['name'])}</code></td><td class=num>{esc(m['version'])}</td><td>{esc(about.get(m['name'], ''))}</td></tr>" for m in self.cat["modules"])
        return f'<div class="table"><table><thead><tr><th>Module</th><th class=num>Version</th><th>What it is for</th></tr></thead><tbody>{rows}</tbody></table></div>'

    def slot_bridge_tools(self, page):
        rows = "".join(f"<tr><td><code>{esc(n)}</code></td><td>{esc(d)}</td></tr>" for n, _t, d in self.site.bridge_tools)
        return f'<div class="table"><table><thead><tr><th>Tool</th><th>What it does</th></tr></thead><tbody>{rows}</tbody></table></div>'

    def slot_tile(self, page, cid, thing):
        c = self.cr[cid]
        t = self.site.things.get(re.sub(r"[\s_-]+", "", thing.lower()))
        icon = f'<img src="{self.site.rel(page, t[2])}" alt="" width="48" height="48" loading="lazy">' if t and t[2] else ""
        return (f'<a class="tile" href="{self.site.rel(page, "field-guide/creations/" + cid + ".html")}">{icon}'
                f'<div><h3>{esc(c["name"])}</h3><p>{esc(first_sentence(c["about"]))}</p></div></a>')

    def slot_parade(self, page, limit="18"):
        seen, out = set(), []
        for cr in self.cat["creatures"]:
            if cr["creation"] in seen or not cr.get("picture") or cr["vehicle"]:
                continue
            seen.add(cr["creation"])
            name = cr["name"].split(" (")[0]
            out.append(f'<a href="{self.site.rel(page, cr["page"])}#{cr["anchor"]}" title="{esc(name)}">{self.creature_pic(page, cr, 120)}<span>{esc(name)}</span></a>')
            if len(out) >= int(limit):
                break
        return '<div class="parade">' + "".join(out) + "</div>"

    def slot_tweak(self, page):
        """The front page's Mossback, drawn from its real body, with its real knobs."""
        moss = next(c for c in self.cat["creatures"] if c["creation"] == "mossback")
        knobs = {k["key"]: k for k in self.cr["mossback"]["knobs"]}
        data = {"parts": [{k: p[k] for k in ("name", "size", "at", "color", "leg", "head", "glow")} for p in moss["parts"]], "paint": ["shell"]}
        speed, buck, shell = knobs["speed"], knobs["buck"], knobs["shell"]
        swatches = "".join(f'<button type="button" data-color="{c}" aria-label="Shell color {c}"></button>' for c in (shell["value"], "#3a6f8f", "#b5523b", "#7b5aa6", "#d9a441", "#e8e2d0"))
        code = (
            '<pre class="code" data-lang="luau" data-knob-code><code>'
            '<span class="k">local</span> knobs = tweak {\n'
            f'\tspeed = {{ <span class="n" data-value="knob-speed">{number(speed["value"])}</span>, min = <span class="n">{number(speed["min"])}</span>, max = <span class="n">{number(speed["max"])}</span>, label = <span class="s">"{esc(speed["label"])}"</span> }},\n'
            f'\tbuck = {{ <span class="n" data-value="knob-buck">{number(buck["value"])}</span>, min = <span class="n">{number(buck["min"])}</span>, max = <span class="n">{number(buck["max"])}</span>, label = <span class="s">"{esc(buck["label"])}"</span> }},\n'
            f'\tshell = {{ <span class="s" data-value="knob-shell">"{esc(shell["value"])}"</span>, label = <span class="s">"{esc(shell["label"])}"</span> }},\n'
            '}</code></pre>'
        )
        return f"""<div class="tweak" data-tweak="mossback-body">
  <canvas width="640" height="480" tabindex="0" aria-label="The Mossback, drawn from its creation's own body. Drag or use the arrow keys to turn it."></canvas>
  <div class="knobs">
    <h3>Tweak: Mossback</h3>
    <div class="knob"><label for="knob-speed">{esc(speed["label"])}</label>
      <input type="range" id="knob-speed" min="{number(speed["min"])}" max="{number(speed["max"])}" step="0.1" value="{number(speed["value"])}"><output for="knob-speed"></output></div>
    <div class="knob"><label for="knob-buck">{esc(buck["label"])}</label>
      <input type="range" id="knob-buck" min="{number(buck["min"])}" max="{number(buck["max"])}" step="1" value="{number(buck["value"])}"><output for="knob-buck"></output></div>
    <div class="knob"><label for="knob-shell">{esc(shell["label"])}</label>
      <div class="swatches">{swatches}<input type="color" id="knob-shell" value="{esc(shell["value"])}" aria-label="Any color"></div></div>
    <div class="buttons"><button type="button" class="btn go" data-buck>Make it buck</button></div>
    {code}
    <p class="muted">These are the Mossback's real knobs and the boxes of its real body, read from <a href="{self.site.rel(page, "field-guide/creations/mossback.html")}">its creation</a>. In the game, whoever is riding one feels the buck.</p>
  </div>
  <script type="application/json" id="mossback-body">{json.dumps(data)}</script>
</div>"""

    # tables for the guide
    def table(self, head, rows, nums=()):
        h = "".join(f'<th{" class=num" if i in nums else ""}>{x}</th>' for i, x in enumerate(head))
        b = "".join("<tr>" + "".join(f'<td{" class=num" if i in nums else ""}>{x}</td>' for i, x in enumerate(r)) + "</tr>" for r in rows)
        return f'<div class="table"><table><thead><tr>{h}</tr></thead><tbody>{b}</tbody></table></div>'

    def slot_tool_levels(self, page):
        rows = []
        for m in seq(self.c("tools", "MATERIALS") or {}) or []:
            breaks = [b for b in self.cat["blocks"] if (b.get("drop") or {}).get("level") == m["level"] and b["name"].endswith(" ore")]
            rows.append([
                f'{m["level"]}',
                esc(m["name"]),
                self.site.thing(page, m["made"]),
                number(m["speed"]) + "×",
                str(m["uses"]),
                ", ".join(self.site.thing(page, b["name"]) for b in breaks) or "",
            ])
        return self.table(["Level", "Tools", "Made from", "Speed", "Uses", "Lets you mine"], rows, nums=(0, 3, 4))

    def slot_ores(self, page):
        ores = self.c("mining", "ORES") or {}
        heights = {o["block"]: o for o in self.cat.get("ores", [])}
        rows = []
        for name, o in sorted(ores.items(), key=lambda kv: (kv[1]["level"], -heights.get(kv[0], {}).get("to", 0))):
            h = heights.get(name)
            rows.append([
                self.site.thing(page, name),
                f'y {h["from"]} to {h["to"]}' if h else "",
                LEVEL_TOOL.get(o["level"], f'level {o["level"]}'),
                self.site.thing(page, o["gives"], f'{o["least"]}–{o["most"]}' if o["most"] != o["least"] else o["least"]),
                str(o.get("xp", "")),
            ])
        return self.table(["Ore", "Found between", "Needs", "Breaks into", "XP"], rows, nums=(4,))

    def slot_goals(self, page):
        goals = self.cat.get("goals", [])
        groups = []
        for g in goals:
            if g["group"] not in groups:
                groups.append(g["group"])
        titles = {g["key"]: g["title"] for g in goals}
        out = []
        for grp in groups:
            rows = []
            for g in goals:
                if g["group"] != grp:
                    continue
                after = titles.get(g["after"], "") if g["after"] else ""
                rows.append([esc(g["title"]), esc(g["text"]), esc(after), str(g["xp"] or "")])
            out.append(f"<h3>{esc(grp)} <small>({len(rows)})</small></h3>" + self.table(["Goal", "What to do", "After", "XP"], rows, nums=(3,)))
        return "\n".join(out)

    def slot_foods(self, page):
        foods = seq(self.c("hunger", "FOODS") or {}) or []
        made = [{"name": i["name"], "fills": i["table"]["food"]} for i in self.cat["items"] if (i.get("table") or {}).get("food")]
        rows = sorted(foods + made, key=lambda f: -f["fills"])
        rows = list({f["name"]: f for f in rows}.values())
        return self.table(["Food", "Fills"], [[self.site.thing(page, f["name"]), str(f["fills"])] for f in rows], nums=(1,))

    def slot_armor(self, page):
        armor = self.c("armor", "ARMOR") or {}
        for i in self.cat["items"]:
            t = i.get("table") or {}
            if t.get("slot"):
                armor[i["name"]] = {"guard": t.get("guard", 0), "slot": t["slot"], "warm": t.get("warm")}
        order = {"head": 0, "body": 1, "legs": 2, "feet": 3, "arm": 4}
        rows = sorted(armor.items(), key=lambda kv: (-kv[1]["guard"], order.get(kv[1]["slot"], 9), kv[0]))
        return self.table(["Piece", "Worn on", "Guard"], [[self.site.thing(page, k), esc(v["slot"]), str(v["guard"])] for k, v in rows], nums=(2,))

    def slot_weapons(self, page):
        rows = []
        for name, w in (self.c("ranged", "WEAPONS") or {}).items():
            rows.append([self.site.thing(page, name), self.site.thing(page, w["ammo"]) if w.get("ammo") else "comes back", str(w["power"]), number(w["wait"]) + " s"])
        return self.table(["Weapon", "Shoots", "Power", "Between shots"], rows, nums=(2, 3))

    def slot_charms(self, page):
        rows = []
        for ch in self.charms:
            fits = ", ".join(f.strip() + ("s" if f.startswith(" ") else "") for f in seq(ch["fits"]))
            rows.append([f'<b>{esc(ch["name"])}</b>', esc(ch["does"]), esc(fits), self.site.wants(page, ch["wants"]), str(ch["xp"])])
        return self.table(["Charm", "Does", "Goes on", "Takes", "XP"], rows, nums=(4,))

    def slot_fuels(self, page):
        return self.table(["Fuel", "Smelts"], [[self.site.thing(page, f["name"]), str(f["lots"])] for f in self.fuels], nums=(1,))

    def slot_crops(self, page):
        rows = []
        for crop, c in (self.c("farming", "CROPS") or {}).items():
            rows.append([self.site.thing(page, crop), self.site.thing(page, c["seed"]), self.site.thing(page, c["shoot"])])
        return self.table(["Crop", "Plant", "Grows as"], rows)

    def slot_relics(self, page, limit=None):
        out = []
        for it in self.cat["items"]:
            t = it.get("table") or {}
            if not t.get("relic"):
                continue
            pic = f'<img src="{self.site.rel(page, it["picture"])}" alt="" width="64" height="64" loading="lazy">' if it.get("picture") else ""
            out.append(f'<figure class="relic">{pic}<figcaption><b>{esc(it["name"])}</b> <span class="muted">from {self.creation_link(page, it["made_by"])}</span><p>{esc(t["relic"])}</p></figcaption></figure>')
        return "".join(out[: int(limit)] if limit else out)

    def slot_sea(self, page):
        return str(self.cat["world"]["sea"])

    def slot_bottom(self, page):
        return str(self.cat["world"]["bottom"])

    def slot_seasons(self, page):
        return ", ".join(esc(s) for s in seq(self.c("weather", "SEASONS") or {}) or [])

    def slot_dangers(self, page):
        return "Peaceful, Gentle, Normal and Hard"

    # ---------- the frame's pages ----------
    def hand_written(self):
        for src in sorted((self.site.SITE / "pages").glob("**/*.html")):
            page = src.relative_to(self.site.SITE / "pages").as_posix()
            text = src.read_text()
            m = re.match(r"\s*<!--(.*?)-->\s*", text, re.S)
            meta = {}
            if m:
                for line in m.group(1).strip().splitlines():
                    k, _, v = line.partition(":")
                    meta[k.strip()] = v.strip()
                text = text[m.end():]
            body = self.fill(page, text)
            self.site.write(page, meta.get("title", "Potluck"), meta.get("description", ""), body, meta.get("section"))

    # ---------- the field guide ----------
    def field_guide(self):
        P = "field-guide/index.html"
        cards = [
            ("blocks.html", "Blocks", f'{self.slot_count(P, "blocks")} blocks: what breaks them, what they give, which creation made them.', "Grass"),
            ("items.html", "Things to carry", f'{self.slot_count(P, "items")} tools, weapons, armor, food, materials and relics, and where each comes from.', "Iron pickaxe"),
            ("creatures.html", "Creatures", f'{self.slot_count(P, "creatures")} creatures, drawn from the boxes their creations give them.', None),
            ("vehicles.html", "Vehicles", f'{self.slot_count(P, "vehicles")} ways to get about: boats for every wood, the hot air balloon and rail carts.', None),
            ("recipes.html", "Recipes", f'{self.slot_count(P, "recipes")} recipes: the workbench, the anvil, the furnace, the cooking pot, the kiln and the villagers\' trades.', "Furnace"),
            ("commands.html", "Commands", f'{self.slot_count(P, "commands")} commands to type in chat: how to write each one, what it does and who may use it.', "Sign"),
            ("creations/index.html", "Creations", f'All {self.slot_count(P, "creations")} creations of the base game, with every line of their code.', "Crate"),
        ]
        out = []
        for href, title, text, icon in cards:
            pic = ""
            if icon:
                t = self.site.things.get(re.sub(r"[\s_-]+", "", icon.lower()))
                if t and t[2]:
                    pic = f'<img src="{self.site.rel(P, t[2])}" alt="" width="64" height="64">'
            else:
                moss = next(c for c in self.cat["creatures"] if c["creation"] == "mossback")
                pic = self.creature_pic(P, moss, 64)
            out.append(f'<a class="tile" href="{href}">{pic}<div><h3>{esc(title)}</h3><p>{text}</p></div></a>')
        body = f"""<section class="band"><div class="wrap">
<header><p class="kicker">Field guide</p><h1>Everything on the island</h1>
<p class="lead">Every block, thing, creature and recipe in the base game, made from the game's own files each time it changes, so nothing here is out of date or made up. Everything in it is a creation you can read, down to the last line.</p></header>
<div class="tiles">{''.join(out)}</div>
</div></section>"""
        self.site.write(P, "Field guide", "Every block, item, creature, recipe and creation in Potluck, made from the game's own files.", body, "field-guide")
        self.blocks_page()
        self.items_page()
        self.creatures_page()
        self.creatures_page(True)
        self.recipes_page()
        self.commands_page()
        self.creations_pages()

    def guide_head(self, page, kicker, title, lead, filter_id=None, tags=()):
        f = ""
        if filter_id:
            buttons = "".join(f'<button type="button" data-tag="{esc(t)}" aria-pressed="false">{esc(label)}</button>' for t, label in tags)
            f = f'<div class="filter" data-filter="{filter_id}"><input type="search" placeholder="Search {esc(title.lower())}" aria-label="Search {esc(title.lower())}">{buttons}<span class="found" aria-live="polite"></span></div>'
        crumbs = f'<a href="{self.site.rel(page, "field-guide/index.html")}">Field guide</a>'
        return f'<header><p class="kicker">{crumbs}</p><h1>{esc(title)}</h1><p class="lead">{lead}</p>{f}</header>'

    def fastest(self):
        """Which tools speed each kind of digging, from the game's digging rules."""
        out = {}
        for d in self.cat["digging"]:
            base = d["thing"].split(" ")[-1].lower() if d["thing"].split(" ")[0] in ("Wooden", "Stone", "Copper", "Iron", "Moonsilver") else d["thing"].lower()
            for kind, s in d["speeds"].items():
                if s > 1.0:
                    out.setdefault(kind, [])
                    if base not in out[kind]:
                        out[kind].append(base)
        return out

    def blocks_page(self):
        P = "field-guide/blocks.html"
        fast = self.fastest()
        cards = []
        for b in self.cat["blocks"]:
            if b["shape"] == "air" or "Unknown" in b["name"] or b["name"].endswith((">1", ">2", ">3")):
                continue
            tags = [b["shape"]]
            if b["name"].endswith(" ore"):
                tags.append("ore")
            if b["light"]:
                tags.append("light")
            if b.get("made_by"):
                tags.append("made")
            pic = f'<div class="pic"><img src="{self.site.rel(P, b["icon"])}" alt="" width="96" height="96" loading="lazy"></div>' if b.get("icon") else '<div class="pic soft"></div>'
            dl = []
            if b["dig"] and b["solid"] or b["shape"] in ("plant", "model", "cutout"):
                tools = fast.get(b["dig"], [])
                dl.append(("Fastest with", esc(" or ".join(article(t) for t in tools[:3])) if tools else "your hand"))
            dl.append(("Hardness", number(round(b["hardness"], 2))))
            d = b.get("drop")
            if d:
                if d.get("level"):
                    dl.append(("Needs", LEVEL_TOOL.get(d["level"], f'level {d["level"]}')))
                if d.get("gives") and d["gives"] != b["name"]:
                    n = f'{d["least"]}–{d["most"]}' if d["most"] != d["least"] else d["least"]
                    dl.append(("Breaks into", self.site.thing(P, d["gives"], n) if d["gives"] else "nothing"))
                elif not d.get("gives"):
                    dl.append(("Breaks into", "nothing"))
            if b["light"]:
                dl.append(("Light", "gives light"))
            if b.get("turns"):
                dl.append(("Turns", "faces away from you as you put it down"))
            if b.get("made_by"):
                dl.append(("Made by", self.creation_link(P, b["made_by"])))
            where = self.sources.get(b["name"])
            if where:
                dl.append(("Made at", esc(", ".join(dict.fromkeys(w.split(":")[0] for w in where)))))
            dls = "".join(f"<dt>{k}</dt><dd>{v}</dd>" for k, v in dl)
            search = " ".join([b["name"], b.get("made_by") or "", " ".join(tags)])
            cards.append(f'<article class="card" id="block-{slug(b["name"])}" data-tags="{" ".join(tags)}" data-search="{esc(search.lower())}">{pic}<h3>{esc(b["name"])}</h3><p class="tags"><span class="chip">#{b["id"]}</span></p><dl>{dls}</dl></article>')
        lead = (f"Every block in the game, {len(cards)} of them. Blocks from {self.cat['first']['made_block']} up are made by creations, "
                "drawn in letters in their <code>potluck.toml</code>, and work like the game's own.")
        head = self.guide_head(P, "Field guide", "Blocks", lead, "block-grid", [("ore", "Ores"), ("light", "Lights"), ("plant", "Plants"), ("model", "Models"), ("made", "Made by creations")])
        body = f'<section class="band"><div class="wrap">{head}<div class="grid" id="block-grid">{"".join(cards)}</div></div></section>'
        self.site.write(P, "Blocks", "Every block in Potluck: what breaks it, what it gives and which creation made it.", body, "field-guide")

    def item_kind(self, it):
        t = it.get("table") or {}
        n = it["name"]
        if t.get("relic"):
            return "relic"
        if t.get("kind") in ("tool", "weapon", "armor", "food"):
            return t["kind"]
        if n in (self.c("armor", "ARMOR") or {}):
            return "armor"
        if n in (self.c("ranged", "WEAPONS") or {}) or n.endswith("sword") or n == "Arrow":
            return "weapon"
        if any(d["thing"] == n for d in self.cat["digging"]) or n in (self.c("tools", "TOOLS") or {}):
            return "tool"
        foods = {f["name"] for f in seq(self.c("hunger", "FOODS") or {}) or []}
        if n in foods:
            return "food"
        return "material"

    def items_page(self):
        P = "field-guide/items.html"
        armor = self.c("armor", "ARMOR") or {}
        foods = {f["name"]: f for f in seq(self.c("hunger", "FOODS") or {}) or []}
        weapons = self.c("ranged", "WEAPONS") or {}
        tools = self.c("tools", "TOOLS") or {}
        digs = {d["thing"]: d for d in self.cat["digging"]}
        cards = []
        for it in self.cat["items"]:
            kind = self.item_kind(it)
            t = it.get("table") or {}
            pic = f'<div class="pic"><img src="{self.site.rel(P, it["picture"])}" alt="" width="96" height="96" loading="lazy"></div>' if it.get("picture") else '<div class="pic soft"></div>'
            dl = []
            n = it["name"]
            d = digs.get(n)
            if d:
                fast = [f"{DIG_WORDS.get(k, k)} {number(s)}×" for k, s in d["speeds"].items() if s > 1.0]
                if fast:
                    dl.append(("Digs", esc(", ".join(fast))))
                if d["level"]:
                    dl.append(("Level", str(d["level"])))
            if n in tools:
                dl.append(("Uses", str(tools[n]["uses"])))
            if n in armor or t.get("slot"):
                a = armor.get(n) or t
                dl.append(("Guard", f'{a["guard"]} ({esc(a["slot"])})'))
            if n in weapons:
                dl.append(("Power", str(weapons[n]["power"])))
            if t.get("power"):
                dl.append(("Power", str(t["power"])))
            if n in foods or t.get("food"):
                dl.append(("Fills", str(foods[n]["fills"] if n in foods else t["food"])))
            dl.append(("Stacks", str(it["stack"])))
            if self.sources.get(n):
                dl.append(("Made at", esc(", ".join(dict.fromkeys(self.sources[n])))))
            if self.found.get(n):
                dl.append(("Found in", esc(", ".join(dict.fromkeys(self.found[n]))[:160])))
            uses = list(dict.fromkeys(self.uses.get(n, [])))
            if uses:
                more = f" and {len(uses) - 6} more" if len(uses) > 6 else ""
                dl.append(("Goes into", ", ".join(self.site.thing(P, u) for u in uses[:6]) + more))
            if it.get("made_by"):
                dl.append(("Made by", self.creation_link(P, it["made_by"])))
            story = f'<p>{esc(t["relic"])}</p>' if t.get("relic") else (f'<p class="muted">“{esc(t["says"])}”</p>' if t.get("says") else "")
            dls = "".join(f"<dt>{k}</dt><dd>{v}</dd>" for k, v in dl)
            cards.append(f'<article class="card" id="item-{slug(n)}" data-tags="{kind}{" made" if it.get("made_by") else ""}" data-search="{esc((n + " " + kind + " " + (it.get("made_by") or "")).lower())}">{pic}<h3>{esc(n)}</h3><p class="tags"><span class="chip">{esc(kind)}</span><span class="chip">#{it["id"]}</span></p>{story}<dl>{dls}</dl></article>')
        lead = (f"Everything you can carry that isn't a block: {len(cards)} things. The game's own start at {self.cat['first']['item']}; "
                f"creations' own start at {self.cat['first']['made_item']}. Your pockets hold {self.cat['pockets']['all']} slots, the hotbar's {self.cat['pockets']['hotbar']} first.")
        head = self.guide_head(P, "Field guide", "Things to carry", lead, "item-grid",
                               [("tool", "Tools"), ("weapon", "Weapons"), ("armor", "Armor"), ("food", "Food"), ("material", "Materials"), ("relic", "Relics"), ("made", "Made by creations")])
        body = f'<section class="band"><div class="wrap">{head}<div class="grid" id="item-grid">{"".join(cards)}</div></div></section>'
        self.site.write(P, "Things to carry", "Every tool, weapon, piece of armor, food, material and relic in Potluck, and where each comes from.", body, "field-guide")

    def creatures_page(self, vehicles=False):
        P = "field-guide/vehicles.html" if vehicles else "field-guide/creatures.html"
        cards = []
        words = {"wander": "wanders", "follow_food": "follows food", "follow_when_used": "follows you when used", "flee_when_hit": "runs when hit", "hop_when_hit": "hops when hit", "chatter": "chatters"}
        for cr in self.cat["creatures"]:
            if cr["vehicle"] != vehicles:
                continue
            c = self.cr[cr["creation"]]
            pic = f'<div class="pic">{self.creature_pic(P, cr, 200)}</div>'
            dl = [("Creation", self.creation_link(P, cr["creation"])), ("Speed", number(round(cr["speed"], 2)))]
            if cr.get("count"):
                dl.append(("On a new world", str(cr["count"])))
            does = []
            if cr["rideable"]:
                does.append("you can ride it")
            if cr["flies"]:
                does.append("flies")
            if cr.get("swims"):
                does.append("swims")
            b = cr.get("behaviors") or {}
            for k, v in b.items():
                if not v or k == "sound":
                    continue
                if k == "follow_food" and isinstance(v, (list, dict)):
                    does.append("follows " + ", ".join(seq(v) if isinstance(v, dict) else v).lower())
                elif k in words:
                    does.append(words[k])
            if does:
                dl.append(("Does", esc(", ".join(does))))
            dl.append(("Body", f'{len(cr["parts"])} boxes'))
            dls = "".join(f"<dt>{k}</dt><dd>{v}</dd>" for k, v in dl)
            tags = [c["kind"]] + (["ride"] if cr["rideable"] else []) + (["flies"] if cr["flies"] else []) + (["swims"] if cr.get("swims") else [])
            if any(w in (c.get("about") or "").lower() for w in ("nip", "hurt", "charge", "sting", "hits hard", "bite", "snap", "spores")) and c["kind"] == "creature":
                tags.append("wild")
            cards.append(f'<article class="card big" id="{cr["anchor"]}" data-tags="{" ".join(tags)}" data-search="{esc((cr["name"] + " " + c["name"]).lower())}">{pic}<h3>{esc(cr["name"])}</h3><p>{esc(first_sentence(c["about"]))}</p><dl>{dls}</dl></article>')
        lead = ("Boats, the balloon and rail carts are boxes and a little Luau too: you climb in and steer. These pictures are drawn by this website straight from the boxes in each creation's code." if vehicles else "Every creature is boxes and a little Luau. These pictures are drawn by this website straight from the boxes in each creation's code, "
                "so a remix with a bigger shell would show a bigger shell.")
        head = self.guide_head(P, "Field guide", "Vehicles" if vehicles else "Creatures", lead, "creature-grid", [("ride", "You can ride"), ("flies", "Fly"), ("swims", "Swim")] if vehicles else [("ride", "You can ride"), ("flies", "Fly"), ("swims", "Swim"), ("wild", "Wild"), ("game", "Mini games")])
        body = f'<section class="band"><div class="wrap">{head}<div class="grid" id="creature-grid">{"".join(cards)}</div></div></section>'
        self.site.write(P, "Vehicles" if vehicles else "Creatures", "Every boat, balloon and cart in Potluck, drawn from its creation's own body." if vehicles else "Every creature in Potluck, drawn from its creation's own body.", body, "field-guide")

    def pattern(self, r):
        """A recipe's layout: rows of thing names (None for an empty square), or text for any layout."""
        shape, key = seq(r.get("shape")) or [], r.get("key") or {}
        if not shape:
            return "Any layout"
        return [[(key.get(ch) if ch.strip() and ch != "." else None) for ch in row] for row in shape]

    def pattern_html(self, P, pat):
        """The layout as a little grid of icons, like the game's crafting grid."""
        if isinstance(pat, str):
            return esc(pat)
        w = max(len(row) for row in pat)
        cells = []
        for row in pat:
            for k in range(w):
                name = row[k] if k < len(row) else None
                t = self.site.things.get(re.sub(r"[\s_-]+", "", name.lower())) if name else None
                if name and t and t[2]:
                    cells.append(f'<span class="sq" title="{esc(t[3])}"><img src="{self.site.rel(P, t[2])}" alt="{esc(t[3])}" loading="lazy"></span>')
                elif name:
                    cells.append(f'<span class="sq" title="{esc(name)}">{esc(name[:2])}</span>')
                else:
                    cells.append('<span class="sq"></span>')
        return f'<span class="mini" style="--cols:{w}">{"".join(cells)}</span>'

    def recipes_page(self):
        P = "field-guide/recipes.html"
        sections, rail = [], []
        for title, cid, intro, rows in self.recipe_groups:
            hid = slug(title)
            rail.append((f"#{hid}", esc(title)))
            trs = [[self.site.thing(P, g, n), self.site.wants(P, w), self.pattern_html(P, note) if isinstance(note, (list, str)) and (isinstance(note, list) or note == "Any layout") else esc(note)] for g, n, w, note in rows]
            has_note = any(r[2] for r in trs)
            table = self.table(["Makes", "Takes"] + (["Note"] if has_note else []), [r if has_note else r[:2] for r in trs])
            sections.append(f'<h2 id="{hid}">{esc(title)}</h2><p class="muted">From {self.creation_link(P, cid)}. {esc(intro)}</p>{table}')
        rail.append(("#fuel", "Fuel"))
        sections.append(f'<h2 id="fuel">Fuel</h2><p class="muted">What a furnace burns from your pockets, and how many things each smelts.</p>{self.slot_fuels(P)}')
        rail.append(("#charms", "Charms"))
        sections.append(f'<h2 id="charms">Charms</h2><p class="muted">From {self.creation_link(P, "charms")}, at a charm table.</p>{self.slot_charms(P)}')
        head = self.guide_head(P, "Field guide", "Recipes", f"Every recipe the base game's creations know, {self.slot_count(P, 'recipes')} of them, read from their code. Remix the Workbench and add a line, and it makes something new.")
        body = f'<section class="band top"><div class="wrap">{head}</div></section><div class="page wrap">{self.site.rail(P, [("Recipes", rail)])}<div class="prose">{"".join(sections)}</div></div>'
        self.site.write(P, "Recipes", "Every recipe in Potluck: workbench, anvil, furnace, cooking pot, kiln and trades.", body, "field-guide")

    def commands_page(self):
        P = "field-guide/commands.html"
        rows = {False: [], True: []}
        staff = []
        for c in self.cat["commands"]:
            for ops in (False, True):
                lines = [l for l in c["lines"] if l["ops"] == ops]
                if not lines:
                    continue
                how = "<br>".join(f"<code>{esc(w)}</code>" for l in lines for w in l["how"].split("  or  "))
                what = "<br>".join(esc(l["what"][:1].upper() + l["what"][1:] + ".") for l in lines if l["what"])
                also = ", ".join(f"<code>/{esc(a)}</code>" for a in c["also"])
                anchor = f'<span id="{esc(c["name"])}{"-ops" if ops and not c["ops"] else ""}"></span>'
                (staff if c["staff"] else rows[ops]).append([anchor + how, what, also, "Yes" if c["cheat"] else ""])
        head = ["Type", "What it does", "Also", "Needs cheats"]
        words = [
            ("<code>NAME</code>", "A player in the world. Capitals don't matter, and Tab finishes the name."),
            ("<code>@a</code>", "For ops, in place of a <code>NAME</code>: <code>@a</code> is everyone, <code>@p</code> the nearest player, <code>@r</code> one at random and <code>@s</code> you. Most commands take several players at once. For <code>/kill</code> and <code>/execute</code>, <code>@e</code> is every player and creature, and <code>@n</code> the nearest of those."),
            ("<code>@a[...]</code>", "Only some of them: <code>@a[distance=..10]</code> is everyone within 10 blocks. Filters are <code>type</code> (<code>type=woolly</code>, or <code>type=!player</code> for creatures only), <code>distance</code>, <code>name</code>, <code>gamemode</code>, <code>level</code>, <code>tag</code> and <code>team</code> (<code>tag=!it</code> hasn't the tag, <code>team=</code> has no team), <code>scores</code> (<code>scores={kills=5..,lives=1}</code>), <code>limit</code>, <code>sort</code> (<code>nearest</code>, <code>furthest</code>, <code>random</code>), a place to measure from (<code>x</code>, <code>y</code>, <code>z</code>) and a box from there (<code>dx</code>, <code>dy</code>, <code>dz</code>). A range is <code>5</code>, <code>..10</code>, <code>3..</code> or <code>1..5</code> (for <code>distance</code>, write <code>..5</code>: a plain <code>5</code> is exactly 5 blocks, which nobody ever quite is), and <code>!</code> means not: <code>name=!Ken</code>. Commas go between them."),
            ("<code>ITEM</code>", "A block or an item by its name, as in <a href=\"blocks.html\">Blocks</a> and <a href=\"items.html\">Things to carry</a>: <code>Iron pickaxe</code> or <code>iron_pickaxe</code>."),
            ("<code>HANDLE</code>, <code>WHO</code>", "Someone's name on the market, like <code>@ada</code>, for people who aren't here. <code>/pardon</code> takes the name they went by too."),
            ("<code>HOLDER</code>", "Whoever has a score: a <code>NAME</code>, a selector (creatures too), or a name of your own after a <code>#</code>, like <code>#round</code>, for numbers that are about nobody."),
            ("<code>OBJECTIVE</code>, <code>TAG</code>, <code>TEAM</code>", "A name you make up for what's counted, for a label or for a team: one word of letters, digits, <code>_</code>, <code>-</code>, <code>.</code> or <code>+</code>, 32 at most. Big and small letters are different here. One that a creation's functions keep is written with the creation's name first, like <code>bedwars:points</code>, and works once the creation keeps something in this world."),
            ("<code>deaths|player_kills|level</code>", "For <code>/scoreboard objectives add</code>, what it counts by itself: each player's falls in survival, the players each one beats (who fall within 10 seconds of their hit, where players can hurt each other), or the level their XP comes to, which nothing else can set. Left out, its scores change only as commands say."),
            ("<code>COLOR</code>", "For <code>/team</code>, the color of its players' names: mint, gold, red, violet, blue, pink, green or white."),
            ("<code>result|success</code>", "For <code>/execute store</code>: <code>result</code> keeps how much the command came to (how many it gave, tagged or found, or the number <code>/scoreboard players get</code>, <code>/data get</code>, <code>/xp query</code> or <code>/time query</code> says), and <code>success</code> keeps 1 if it worked and 0 if it didn't. So <code>/execute store result score #sheep n if entity @e[type=woolly]</code> counts the woollies. What <code>/fill</code>, <code>/clone</code> and functions come to isn't known at once, so only <code>success</code> works with them."),
            ("<code>SCORE</code>", "A whole number, up to 2147483647 either side of 0."),
            ("<code>SIGN</code>", "For <code>/scoreboard players operation</code>, what the second score does to the first: <code>=</code> copies it, <code>+=</code>, <code>-=</code>, <code>*=</code> and <code>/=</code> work with it, <code>%=</code> leaves the rest after dividing by it, <code>&lt;</code> keeps the lower of the two, <code>&gt;</code> the higher, and <code>&gt;&lt;</code> swaps them."),
            ("<code>COMPARE</code>, <code>RANGE</code>", "For <code>/execute if score</code>: <code>=</code>, <code>&lt;</code>, <code>&lt;=</code>, <code>&gt;</code> or <code>&gt;=</code> and another score, or <code>matches</code> and a range (<code>5</code>, <code>..10</code>, <code>3..</code> or <code>1..5</code>). A score nobody set is in no range."),
            ("<code>STORAGE</code>", "For <code>/data</code>: a name you make up for what's stored, as <code>TAG</code> is, or two with a <code>:</code> between, like <code>myquest:doors</code>."),
            ("<code>PATH</code>", "Where in stored data: <code>doors.north</code> is what's under <code>north</code> under <code>doors</code>, <code>found[0]</code> the first in a list and <code>found[-1]</code> the last. Of a player or a creature you can read <code>name</code> or <code>kind</code>, <code>pos</code>, <code>mode</code>, <code>level</code>, <code>tags</code>, <code>team</code> and <code>scores</code>, and change what's under <code>data</code>. Of a block you can read <code>block</code>, <code>lines</code> (a sign's) and <code>things</code> (a pot's, a frame's or a shelf's)."),
            ("<code>VALUE</code>", "For <code>/data</code>, written as JSON is: <code>5</code>, <code>true</code>, <code>\"red key\"</code>, a list <code>[1, 2]</code> or a map <code>{\"open\": true}</code>. Plain words do without quotes, but for the whole of a map or a list."),
            ("<code>FUNCTION</code>", "A file of commands, one a line, with <code>#</code> before a note. <code>start</code> is <code>functions/start.txt</code> in the world's own folder, and <code>bedwars:start</code> the same file in that creation's. Creations and worlds can have commands of their own that run one: <code>/bedwars start</code> is a creation's, and <code>/here start</code> the world's. <code>/help</code> in a world lists those it has. A function can't use <code>/op</code>, <code>/deop</code>, <code>/staff</code>, <code>/kick</code>, <code>/ban</code>, <code>/pardon</code>, <code>/allow</code>, <code>/log</code>, <code>/undo</code>, <code>/msg</code>, <code>/r</code>, <code>/p</code>, <code>/help</code>, <code>/find</code>, <code>/home</code>, <code>/worlds</code>, <code>/spectate</code>, <code>/ai</code>, <code>/trigger</code> or <code>/reload</code>."),
            ("<code>COMMAND</code>", "Any other command, with or without its slash."),
            ("<code>...</code>", "Another part of the same command goes here: for <code>/execute</code>, another step, or <code>run</code> and what to run."),
            ("<code>BLOCK</code>", "A block by its name, as in <a href=\"blocks.html\">Blocks</a>."),
            ("<code>X2 Y2 Z2</code>, <code>OLD</code>", "For <code>/fill</code> and <code>/clone</code>: the opposite corner of the box, written as <code>X Y Z</code> is, and the block that's replaced."),
            ("<code>CREATURE</code>", "A kind of creature, like <code>woolly</code> or <code>bramble_boar</code>, from any creation running in the world. Tab lists them. Where two creations have one by the same name, say whose: <code>creation:woolly</code>. One you summon is one more of its kind: a creation that keeps a single one, like the Phoenix, doesn't count it as that one."),
            ("<code>AMOUNT</code>", "For <code>/xp</code>: how many points, or levels if you say so after it. Under 0 takes some away."),
            ("<code>EFFECT</code>", "For <code>/effect</code>: <code>night_sight</code>, <code>leap</code>, <code>gills</code>, <code>feather</code>, <code>fireproof</code>, <code>luck</code>, <code>stride</code>, <code>warm</code>, <code>haste</code>, <code>strength</code>, <code>healing</code> or <code>guard</code>."),
            ("<code>SECONDS</code>, <code>POWER</code>", "For <code>/effect</code>: how long it lasts, 30 seconds if you don't say, and how strong it is, from 1 to 4."),
            ("<code>X3 Y3 Z3</code>", "For <code>/clone</code>: where the copy goes, by its lowest corner on every side, written as <code>X Y Z</code> is."),
            ("<code>RULE</code>", "One of the world's rules: <code>fire_spreads</code>, <code>mob_griefing</code>, <code>pvp</code> or <code>keep_inventory</code>."),
            ("<code>LEVEL</code>", "<code>peaceful</code>, <code>gentle</code>, <code>normal</code> or <code>hard</code>."),
            ("<code>ID</code>, <code>BY</code>", "For <code>/undo</code>: a command's number, as <code>/log</code> and the command itself say it, or <code>by=Drew since=1h</code> for all of someone's, with <code>force</code> to put back what's changed since too."),
            ("<code>YAW PITCH</code>", "Which way to look, in degrees: <code>0</code> is south, <code>90</code> west, <code>180</code> north and <code>-90</code> east, then <code>90</code> for straight down and <code>-90</code> for straight up. <code>~</code> turns on from now."),
            ("<code>AXES</code>", "Any of <code>x</code>, <code>y</code> and <code>z</code>: <code>xz</code>."),
            ("<code>SOUND</code>", "One of the game's sounds, like <code>chime</code>. Tab lists them."),
            ("<code>REASON</code>, <code>WHY</code>", "Why, in your own words."),
            ("<code>N</code>", "How many, as a whole number."),
            ("<code>X Y Z</code>", "A place: <code>X</code> is east, <code>Y</code> up and <code>Z</code> south. <code>~</code> is where you are, and <code>~5</code> five blocks on from there. <code>^</code> goes by the way you're turned, all three together: <code>^ ^ ^5</code> is five blocks ahead, and the first two are left and up. With <code>X Z</code> alone you land on the ground."),
            ("<code>TIME</code>, <code>TICKS</code>", "A length of time: ticks (20 a second) as a plain number, <code>30s</code> for seconds or <code>0.5d</code> for days."),
            ("<code>FILTERS</code>", "For <code>/log</code>, any of these: <code>by=Drew</code>, <code>command=give</code>, <code>since=2h</code> (or <code>30m</code>, <code>3d</code>), <code>near=20</code> (blocks from you), <code>failed</code>, <code>before=40</code> (older than that command), and <code>id=12</code> for all of one."),
            ("<code>[N]</code>", "Anything in square brackets can be left out."),
            ("<code>on|off</code>", "One of these words."),
            ("<code>\"Ken V\"</code>", "Quotes keep a name of several words together, when it isn't clear where it ends."),
        ]
        sections = [
            f'<h2 id="everyone">For everyone</h2>{self.table(head, rows[False])}',
            f'<h2 id="ops">For whoever runs the world</h2><p>These need you to be an op: the player whose world it is, anyone named in a server\'s <code>ops</code>, or someone the world\'s owner made one with <code>/op</code>.</p>{self.table(head, rows[True])}',
            '<h2 id="makers">For a creation\'s maker</h2><p>If you made a creation and shared it on the market, you can use some of these in any world that runs it, on what belongs to it: <code>/summon</code> and <code>/kill</code> for its creatures, <code>/give</code> and <code>/clear</code> for its blocks and items, <code>/setblock</code>, <code>/fill</code> and <code>/clone</code> inside its own areas, <code>/tellraw</code>, <code>/title</code> and <code>/playsound</code> for players in those areas, and <code>/undo</code> for what you did. Selectors find only its creatures and the players in its areas. The world has to have cheats on, and whoever runs it can turn this off: <b>Commands for creations\' makers</b> on its Change page, or <code>creation_developers</code> in <code>server.toml</code>. It\'s all in the world\'s log.</p>',
            f'<h2 id="developers">For Potluck developers</h2><p>The few people who make Potluck can use every command in every world, cheats or not, to help and to put things right. The market says who they are, for that world and for a few minutes at a time, so no name, op or server setting can make someone one. They have to turn it on and say why, it ends by itself, and everything they do with it is in the world\'s log. It works in worlds with an address the market knows and in worlds shared from home. It doesn\'t reach younger players\' screens or their private messages: only the world\'s host writes on the first, and only their friends write the second.</p>{self.table(head, staff)}',
            f'<h2 id="writing">How to write them</h2>{self.table(["You see", "You type"], [list(w) for w in words])}',
            '<h2 id="steps">Execute</h2><p><code>/execute</code> runs another command as someone else, from somewhere else, or only when something is so. Its parts go in any order, each starting from where the one before left off, and <code>run</code> comes last.</p><ul><li><code>/execute as @a at @s run tp ~ ~5 ~</code> lifts everyone five blocks from where they are.</li><li><code>/execute as @a at @s if block ~ ~-1 ~ Sandstone run give @s Bread</code> gives bread to whoever stands on sandstone.</li><li><code>/execute positioned 0 40 0 if entity @a[distance=..10]</code> only says whether someone is near there.</li><li><code>/execute as @a if score @s kills matches 10.. run team join winners</code> puts everyone with 10 or more in a team.</li><li><code>/execute if data storage quest doors.north run fill 10 20 5 12 23 5 Air</code> opens a door once something has set <code>doors.north</code>.</li></ul><p>Other players count as looking level, however far up or down they look. It never lends anyone rights: a command run as someone else is still yours, and does only what you may do. Nothing can be tested or looked for from where someone incognito is, except by the world\'s host. Private messages, <code>/p</code>, <code>/home</code> and <code>/find</code> are only ever your own.</p>',
            '<h2 id="cheats">Cheats</h2><p>Commands that change the game itself need the world\'s <b>Cheats</b> on (its Change page, or <code>cheats</code> in a server\'s <code>server.toml</code>). No command gets round a world\'s other rules: <code>/tp</code> and <code>/home</code> go only where the map would let you. A mini game\'s round that one of these changed, or a player in it, doesn\'t count for the boards; the next one does.</p>',
            '<h2 id="out">Sending players off</h2><p><code>/kick</code> sends someone out, and they may come back. <code>/ban</code> keeps them out of that world, by their market account. Someone who isn\'t signed in to the market can only be banned by name, so another name gets them back in; a server that takes only signed-in players has no such gap. An op can\'t send off another op or the player whose world it is, or ban an op who isn\'t there. These work with cheats off, and so do <code>/say</code>, <code>/tellraw</code> and <code>/title</code>, whose words go through chat\'s filter. Only the player whose world it is can put words in front of a younger player that way.</p>', '<h2 id="undoing">Undoing</h2><p><code>/undo last</code>, <code>/undo</code> with a command\'s number, or <code>/undo by=Drew since=1h</code> says what it would put back, and <code>/undo confirm</code> does it. Signs come back with their words, and shelves and frames with what was on them. A block or a rule that somebody has changed since stays as it is, unless you add <code>force</code>. Things and XP go back as far as they can: what a player has used or put in a chest since isn\'t chased. An undo is a command too, so it can be undone. It works for 30 days, and for what commands do to blocks, to what players carry, their XP, effects and spawn points, to creatures, to who may come in, and to the time, the weather, the season, the world\'s rules and the difficulty. A mode, flying and being an op last until a player leaves, so they can be undone until then, and only the player whose world it is can undo who\'s an op. It doesn\'t reach what someone builds or breaks by hand.</p>', '<h2 id="the-log">The command log</h2><p>Every world keeps a log of the commands used in it, for 90 days, and whoever runs the world can look through it with <code>/log</code>, or with Command log in the pause menu: the latest ones, whose and which to show, everything kept about each, and an Undo button that says what it would put back before it does. For the commands only they may use, it keeps the whole line, where it was typed, who it was about and what came of it. For the ones everyone has, it keeps who, when and which, and who was named, so it shows who sent a private message to whom: never the words of it, nor where you were.</p><p>In a world kept on somebody\'s own computer the log isn\'t proof, since whoever has the files can change them. On a server, <code>potluck-server --log</code> prints it and says if a line was changed or taken out.</p>',
        ]
        rail = [("#everyone", "For everyone"), ("#ops", "For whoever runs the world"), ("#makers", "For a creation's maker"), ("#developers", "For Potluck developers"), ("#writing", "How to write them"), ("#steps", "Execute"), ("#cheats", "Cheats"), ("#out", "Sending players off"), ("#undoing", "Undoing"), ("#the-log", "The command log")]
        lead = f"Every command in the game, {self.slot_count(P, 'commands')} of them, from the list the game itself reads them by. Open chat (<kbd>T</kbd>), type a slash, and Tab offers what fits. <code>/help</code> lists the ones you may use."
        top = self.guide_head(P, "Field guide", "Commands", lead)
        body = f'<section class="band top"><div class="wrap">{top}</div></section><div class="page wrap">{self.site.rail(P, [("Commands", rail)])}<div class="prose">{"".join(sections)}</div></div>'
        self.site.write(P, "Commands", "Every chat command in Potluck: how to type it, what it does and who may use it.", body, "field-guide")

    # ---------- every creation, with its code ----------
    def creations_pages(self):
        P = "field-guide/creations/index.html"
        kinds = {"creature": "Creatures", "game": "Mini games", "mod": "Ways to play", "world": "Places to find", "vehicle": "Vehicles", "item": "Things", "food": "Food", "block": "Blocks", "building": "Buildings", "music": "Music", "npc": "Folk", "sky": "Skies"}
        groups = {}
        for c in self.cat["creations"]:
            groups.setdefault(c["kind"], []).append(c)
        out = []
        for kind, label in kinds.items():
            if kind not in groups:
                continue
            tiles = []
            for c in sorted(groups[kind], key=lambda c: c["name"]):
                cr = next((x for x in self.cat["creatures"] if x["creation"] == c["id"] and x.get("picture")), None)
                pic = self.creature_pic(P, cr, 64) if cr else self._creation_icon(P, c)
                lines = sum(f["lines"] for f in own_files(c) if f["name"].endswith(".luau"))
                tiles.append(f'<a class="tile" href="{c["id"]}.html">{pic}<div><h3>{esc(c["name"])}</h3><p>{esc(first_sentence(c["about"]))} <span class="muted">{plural(lines, "line")} of Luau.</span></p></div></a>')
            out.append(f'<h2>{label}</h2><div class="tiles">{"".join(tiles)}</div>')
        head = self.guide_head(P, "Field guide", "Creations", f'The base game is {self.slot_count(P, "creations")} creations and {self.slot_count(P, "lines")} lines of Luau, the same as anyone could write. Every one is here whole. In the game, Look inside shows the same code, and Remix gives you your own copy.')
        body = f'<section class="band"><div class="wrap">{head}{"".join(out)}</div></section>'
        self.site.write(P, "Creations", "All of Potluck's base creations, with every line of their code.", body, "field-guide")
        for c in self.cat["creations"]:
            self.creation_page(c)

    def _creation_icon(self, page, c):
        for name in ([ICONS[c["id"]]] if c["id"] in ICONS else []) + [b["name"] for b in self.cat["blocks"] if b.get("made_by") == c["id"]] + [i["name"] for i in self.cat["items"] if i.get("made_by") == c["id"]]:
            t = self.site.things.get(re.sub(r"[\s_-]+", "", name.lower()))
            if t and t[2]:
                return f'<img src="{self.site.rel(page, t[2])}" alt="" width="64" height="64" loading="lazy">'
        return ""

    def creation_page(self, c):
        cid = c["id"]
        P = f"field-guide/creations/{cid}.html"
        folder = self.site.ROOT / "creations" / cid
        crs = [x for x in self.cat["creatures"] if x["creation"] == cid]
        pic = self.creature_pic(P, crs[0], 200) if crs and crs[0].get("picture") else self._creation_icon(P, c)
        needs = ", ".join(f'<code>@potluck/{esc(k)}@{esc(v)}</code>' for k, v in sorted((c.get("needs") or {}).items()))
        facts = [("By", esc(c["by"])), ("Kind", esc(c["kind"])), ("Version", str(c["version"])), ("License", esc(c["license"]))]
        if needs:
            facts.append(("Needs", needs))
        dl = "".join(f"<dt>{k}</dt><dd>{v}</dd>" for k, v in facts)
        parts = [f'<div class="creation-head">{pic}<div><p class="kicker"><a href="index.html">Creations</a></p><h1>{esc(c["name"])}</h1><p class="lead">{esc(c["about"])}</p><dl>{dl}</dl></div></div>']
        if (self.site.out / "img" / "shots" / f"creature-{cid}-1600.jpg").exists():
            parts.append(f'<figure class="creation-shot">{self.shot(P, f"creature-{cid}", f"{c['name']} in the game", "", "(max-width: 900px) 100vw, 760px")}<figcaption>In the game, on the Ultra lighting tier.</figcaption></figure>')
        rail = []
        # knobs
        if c.get("knobs"):
            rows = [[esc(k["label"]), f'<code>{esc(k["key"])}</code>', esc(json.dumps(k["value"]) if isinstance(k["value"], str) else number(k["value"])),
                     (f'{number(k["min"])} to {number(k["max"])}' if not isinstance(k["value"], (str, bool)) and k.get("min") is not None and k.get("max") is not None and k["min"] != k["max"] else "")] for k in sorted(c["knobs"], key=lambda k: (k.get("order") or 99, k["key"]))]
            parts.append('<h2 id="knobs">Knobs</h2><p>What Tweak can turn, with no code.</p>' + self.table(["Knob", "Key", "Starts at", "Goes"], rows))
            rail.append(("#knobs", "Knobs"))
        if c.get("actions"):
            rows = [[esc(a.get("name", k)), esc(a.get("keys", "")), esc(a.get("pad", ""))] for k, a in c["actions"].items()]
            parts.append('<h2 id="buttons">Buttons</h2><p>Players can move them in Settings, Creations\' buttons.</p>' + self.table(["Action", "Keys", "Pad"], rows))
            rail.append(("#buttons", "Buttons"))
        if crs:
            tiles = "".join(f'<a class="tile" href="../{x["page"].split("/")[-1]}#{x["anchor"]}">{self.creature_pic(P, x, 64)}<div><h3>{esc(x["name"])}</h3><p>{plural(len(x["parts"]), "box", "boxes")}, speed {number(round(x["speed"], 2))}{", rideable" if x["rideable"] else ""}{", flies" if x["flies"] else ""}</p></div></a>' for x in crs)
            parts.append(f'<h2 id="creatures">{"Vehicles" if all(x["vehicle"] for x in crs) else "Creatures"}</h2><div class="tiles">{tiles}</div>')
            rail.append(("#creatures", "Creatures"))
        made_b = [b for b in self.cat["blocks"] if b.get("made_by") == cid and not b["name"].endswith((">1", ">2", ">3"))]
        made_i = [i for i in self.cat["items"] if i.get("made_by") == cid]
        if made_b or made_i:
            things = " ".join(self.site.thing(P, x["name"]) for x in made_b + made_i)
            parts.append(f'<h2 id="makes">Blocks and things it makes</h2><p class="strip-things">{things}</p>')
            rail.append(("#makes", "What it makes"))
        if c.get("sounds"):
            parts.append(f'<h2 id="sounds">Sounds of its own</h2><p>{", ".join("<code>" + esc(s) + "</code>" for s in c["sounds"])}: made from numbers in its <code>potluck.toml</code>, like every sound in the game.</p>')
            rail.append(("#sounds", "Sounds"))
        # the files
        files = []
        for f in own_files(c):
            name = f["name"]
            path = folder / name
            if not path.exists():
                continue
            fid = "file-" + slug(name)
            rail.append((f"#{fid}", esc(name), "sub"))
            if name.endswith(".bbmodel"):
                try:
                    model = json.loads(path.read_text())
                    n = len(model.get("elements", []))
                except ValueError:
                    n = 0
                files.append(f'<h3 id="{fid}">{esc(name)}</h3><p>A <a href="https://www.blockbench.net" rel="noopener">Blockbench</a> model, {plural(n, "cube")}, its picture inside it. <a href="{self.site.source}creations/{cid}/{esc(name)}" rel="noopener">The file on GitHub</a>.</p>')
                continue
            text = path.read_text(errors="replace")
            lang = "toml" if name.endswith(".toml") else "luau" if name.endswith(".luau") else ""
            files.append(f'<h3 id="{fid}">{esc(name)} <span class="muted">{plural(text.count(chr(10)) + 1, "line")}</span></h3>{self.numbered(text, lang)}')
        if files:
            parts.append(f'<h2 id="files">Its files</h2><p>Every file, as the game embeds it. In the game, Look inside shows the same, and Remix copies them into a folder of your own, with <a href="{self.site.rel(P, "make/api.html")}">AGENTS.md</a> and the API\'s types beside them. <a href="{self.site.source}creations/{cid}" rel="noopener">On GitHub</a>.</p><div class="files">{"".join(files)}</div>')
            rail.insert(len(rail) - len(files), ("#files", "Its files"))
        body = f'<div class="page wrap">{self.site.rail(P, [(c["name"], rail)])}<div class="prose">{"".join(parts)}</div></div>'
        self.site.write(P, c["name"], first_sentence(c["about"]) + " A Potluck creation, with all its code.", body, "field-guide")

    def numbered(self, text, lang):
        """A file as code with its line numbers, which copying leaves out."""
        block = markup.code_block(text.rstrip("\n"), lang)
        head, body = block.split("<code>", 1)
        body, tail = body.rsplit("</code>", 1)
        lines = body.split("\n")
        body = "\n".join(f'<span class="ln" aria-hidden="true">{i}</span>{line}' for i, line in enumerate(lines, 1))
        return head.replace('<pre class="code"', '<pre class="code lines"', 1) + "<code>" + body + "</code>" + tail

    # ---------- the tutorials ----------
    def tutorial_pages(self, sub="", name="Make, step by step"):
        """docs/tutorials/*.md as pages under make/tutorials/ (and editor/
        under it): the same files read on GitHub. tools/tutorial-check.py
        follows them step by step."""
        root = self.site.ROOT
        src = root / "docs" / "tutorials" / sub
        out = "make/tutorials/" + (sub + "/" if sub else "")
        if not src.exists():
            return
        base = (self.site.config.get("url") or "").rstrip("/") + "/"
        docs = sorted(src.glob("[0-9][0-9]-*.md"))
        series = []
        for md in docs:
            title = re.match(r"#\s+(?:Tutorial \d+:\s*)?(.*)", md.read_text()).group(1).strip()
            series.append((md, md.stem + ".html", title))
        if (src / "img").exists():
            shutil.copytree(src / "img", self.site.out / out / "img", dirs_exist_ok=True)

        def render(md, page, title):
            def link(url):
                if url.startswith(base):
                    return self.site.rel(page, url[len(base):])
                if re.match(r"(?:\.\./|editor/)?(?:[0-9][0-9]-[\w-]+|README)\.md", url):
                    return url.replace("README.md", "index.html").replace(".md", ".html")
                if re.match(r"[0-9][0-9]-[\w-]+\.md", url):
                    return url.replace(".md", ".html")
                if url == "README.md":
                    return "index.html"
                return url
            toc = []
            text = re.sub(r"\A#\s+.*\n", "", md.read_text())
            prose = markup.markdown(text, link=link, toc=toc)
            rail = [(f"#{hid}", content, "") for level, hid, content in toc if level == 2]
            groups = [(title, rail), ("The series", [(f, f"{i}. {t}", "") for i, (_, f, t) in enumerate(series, 1)])]
            head = f'<p class="kicker"><a href="index.html">{name}</a></p><h1>{esc(title)}</h1>'
            body = f'<div class="page wrap">{self.site.rail(page, groups, on=page.rsplit("/", 1)[-1])}<div class="prose">{head}{prose}</div></div>'
            first = re.search(r"\*\*You'll end up with:\*\*\s*(.+)", md.read_text())
            desc = re.sub(r"[*`]", "", first.group(1)) if first else title
            self.site.write(page, title, desc, body, "make")

        for i, (md, f, title) in enumerate(series, 1):
            render(md, out + f, f"Tutorial {i}: {title}")
        if (src / "README.md").exists():
            render(src / "README.md", out + "index.html", name)
        if not sub:
            self.tutorial_pages("editor", "Make, in your own editor")

    # ---------- links between documents ----------
    DOC_PAGES = {
        "creations/AGENTS.md": "make/api.html",
        "docs/api.md": "make/promise.html",
        "docs/api-reference.md": "make/reference.html",
        "docs/hosting.md": "docs/hosting.html",
        "docs/portals.md": "docs/portals.html",
    }

    def doc_link(self, src, page):
        """A Markdown document's relative links, as the site has them: its
        own pages where there is one, the source on GitHub otherwise."""
        def link(url):
            if url.startswith("#") or re.match(r"[a-z][a-z0-9+.-]*:", url):
                return url
            path, _, frag = url.partition("#")
            root = self.site.ROOT.resolve()
            target = (src.parent / path).resolve()
            if not target.is_relative_to(root):
                return url
            name = target.relative_to(root).as_posix()
            tail = "#" + frag if frag else ""
            if name in self.DOC_PAGES:
                return self.site.rel(page, self.DOC_PAGES[name]) + tail
            return self.site.source + name + tail
        return link

    # ---------- the guides for people who host ----------
    def host_pages(self):
        root = self.site.ROOT
        for src, page, title, desc in (
            (root / "docs" / "hosting.md", "docs/hosting.html", "Hosting Potluck", "Running Potluck online: a world for friends, always-on servers and the market."),
            (root / "docs" / "portals.md", "docs/portals.html", "Gates and titles", "The glowing gates and big titles Potluck draws, and the portals between worlds."),
        ):
            toc = []
            text = re.sub(r"\A#\s+.*\n", "", src.read_text())
            prose = markup.markdown(text, link=self.doc_link(src, page), toc=toc)
            rail = [(f"#{hid}", content, "" if level <= 2 else "sub") for level, hid, content in toc if level <= 3]
            head = f'<p class="kicker"><a href="index.html">Docs</a></p><h1>{esc(title)}</h1>'
            body = f'<div class="page wrap">{self.site.rail(page, [(title, rail)])}<div class="prose">{head}{prose}</div></div>'
            self.site.write(page, title, desc, body, "docs")

    # ---------- the creation API ----------
    def api_pages(self):
        root = self.site.ROOT
        for src, page, title, desc, kicker in (
            (root / "creations" / "AGENTS.md", "make/api.html", "The creation API", "Every module of Potluck's creation API, as the game gives it to you and your coding helper, there in short pages.", "AGENTS.md"),
            (root / "docs" / "api-reference.md", "make/reference.html", "API quick reference", "Every function of Potluck's creation API with its signature, module by module.", "docs/api-reference.md"),
            (root / "docs" / "api.md", "make/promise.html", "The API's promise", "What stays working in Potluck's creation API as it grows, and the sandbox's limits.", "docs/api.md"),
        ):
            toc = []
            # the marks that cut the guide into the game's pages
            text = re.sub(r"^<!-- page: .*-->\n", "", src.read_text(), flags=re.M)
            # the document's own title is the page's
            text = re.sub(r"\A#\s+.*\n", "", text)
            prose = markup.markdown(text, link=self.doc_link(src, page), toc=toc)
            rail = [(f"#{hid}", content, "" if level <= 2 else "sub") for level, hid, content in toc if level <= 3]
            head = (f'<p class="kicker"><a href="index.html">Make</a></p><h1>{esc(title)}</h1>'
                    f'<p class="lead">This page is <a href="{self.site.source}{src.relative_to(root).as_posix()}" rel="noopener">{kicker}</a> from the game, whole. '
                    + ("Every remix gets a copy of it, and the dev bridge hands it to your coding helper, so you and Claude read the same thing." if page == "make/api.html" else "It changes with every module that does.")
                    + "</p>")
            body = f'<div class="page wrap">{self.site.rail(page, [(title, rail)])}<div class="prose">{head}{prose}</div></div>'
            self.site.write(page, title, desc, body, "make")


def build(site):
    p = Pages(site)
    p.hand_written()
    p.field_guide()
    p.api_pages()
    p.host_pages()
    p.tutorial_pages()

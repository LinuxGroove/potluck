# Potluck's website

The website is made from the game itself, so it changes when the game does. The field guide (every block, item, creature, recipe and base creation, with its code), the creation API (`creations/AGENTS.md`) and the API's promise (`docs/api.md`) are made whole from the game's own files; the pages players read first are written by hand here, with `{{ slots }}` filled from the same data.

```sh
POTLUCK_SITE_DATA=$PWD/build/site-data cargo test -p potluck site::   # what the game holds, as catalogue.json and pictures
python3 tools/website.py                                         # build/site from site/ and build/site-data
python3 -m http.server -d build/site                             # look at it on http://localhost:8000
```

`tools/website.py` needs Python 3.12+, Pillow and numpy. The **Website** workflow (`.github/workflows/site.yml`) does the same on every pull request, and from `main` publishes `build/site` with GitHub Pages (Settings, Pages, Source: GitHub Actions).

## What's where

| Path | What |
|---|---|
| `crates/potluck/src/site.rs` | The test that writes `catalogue.json`: blocks, items, digging rules, creatures' bodies, every base creation's files, knobs and the `ALL_CAPS` tables in its code (recipes, ores, foods...), the API's modules, and the tiles and pictures blocks and items are drawn with |
| `tools/website.py` | The frame round every page (bar, footer, rail), the pictures (block and item icons, creatures drawn from their boxes) and the order of the build |
| `tools/sitelib/pages.py` | Every page: the hand-written ones' slots, the field guide, each creation's page, the API pages |
| `tools/sitelib/markup.py`, `pictures.py`, `shots.py` | Markdown and Luau to HTML; icons and creature pictures; screenshots made into JPEGs |
| `site/pages/` | The hand-written pages: `index.html`, `guide.html`, `make/index.html`, `share.html`, `get.html` |
| `site/static/` | `site.css`, `site.js` (the field guide's filters and the front page's Tweak), the fonts (Bungee and Barlow, OFL) |
| `site/img/shots/` | Screenshots from the game, at 1600 and 800 pixels wide |
| `site/site.json` | What's live: `url` (for link previews), `snap_published`, `releases`, `market_live`. Change these as each goes live, and the Get and Share pages follow |

A hand-written page starts with a comment giving its `title`, `description` and `section` (which item of the bar it lights). Slots are `{{ name args }}`: `shot`, `count`, `link`, `creation`, `thing`, `module`, `modules`, `bridge-tools`, `tile`, `parade`, `tweak`, `tool-levels`, `ores`, `foods`, `armor`, `weapons`, `charms`, `fuels`, `crops`, `relics`, `seasons`, `sea`, `bottom`, `lines`, `code`, `status` and `get` (see `Pages.slot_*`). Links between pages stay relative, so the site works from any folder.

## Screenshots

Shoot them on a real graphics card (lavapipe looks different), with a release build that has ray tracing:

```sh
cargo build --release --bin potluck --features raytracing
tools/site-shots.sh /tmp/potluck-site-shots 2560x1440      # every scene, creature and screen, in a scratch POTLUCK_HOME
python3 tools/website.py --shots /tmp/potluck-site-shots    # into site/img/shots, then the site
```

`tools/site-shots.sh` lists each shot's place, time, weather, season and lighting tier, and takes a lock (`/tmp/potluck-capture.lock`, or `POTLUCK_SHOT_LOCK`) while each game runs, so two runs on one machine take turns. `--clean` leaves the HUD and what's in hand out of a picture, `--hand` keeps the hand (a torch lights a cave), and `--at=creature:NAME` stands on the side of that creature that's least hidden, with anyone on its spot stepping aside. A page whose shot is missing shows a gray box with the shot's words, so a new shot can go in the page before it's taken.

## Keeping it true

Everything the field guide says comes from the game, so it can't drift. The hand-written pages can: when a feature changes, check `guide.html`, `share.html` and `make/index.html` say what the game does on `main`, and never what it might do later.

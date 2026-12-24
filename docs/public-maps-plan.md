# Public maps for the worlds we host

A web page for every official world that shows it from above, like MineBounds' World Map (a map with a layer panel and counts: mines, camps, bosses, shops, spawn). Anyone can open it with no account and no game. Plan only; nothing is built.

About the reference: the link opens `minebounds.com/worldmap`. What I could read of it is a "Map layers" panel (Hide all, a checkbox and a count per kind of marker) over a map with a compass. I could not see pan, zoom, popups or live players, so none of those are copied from it; the mockups below are our own take.

## What players get

- `/map/<world>` on the market's site, linked from the Servers page, the Lobby's portals, a world's status page and the website. Pan, zoom, coordinates under the cursor, a scale and a compass.
- A layer panel with counts: Spawn and the Green, Arches and portals, Villages, Ruins found, Places, Players, Biomes, Busy areas.
- Click a marker for a card (name, kind, position, how many players found it). **Copy position** and **Open in Potluck** (`potluck://join/ADDRESS`, which only fills in the Join screen, as today).
- A world picker for every public world, and search over places.
- Phone layout: the panel becomes a sheet at the bottom.

Mockups (one self-contained HTML file with made-up terrain in the game's own map colors, `docs/public-maps/mockup.html`):

| | |
|---|---|
| ![Desktop](public-maps/webmap-desktop.png) | ![Phone](public-maps/webmap-phone.png) |
| ![Zoomed out, with fog and a grid](public-maps/webmap-zoomed-out.png) | ![Busy areas](public-maps/webmap-busy.png) |

## What it shows, and what it never shows

The map is the surface seen from above, drawn by the same code as the in-game map (`map::surface` and `map::shade`: slopes lit from the north, water bluer when deeper, the default `Palette` that servers and tests already use). So there is nothing new to decide about looks.

Never shown, on any layer:

- **Underground, caves, ores, vaults, workings.** Surface only. No level view, no x-ray, no way to find where a Diggings or a Gloom Hollow is. (A world's `hide_ores` exists to stop x-ray packs; a surface map must not undo it.)
- **Signs, frames, shelves, chests, anything written.** Blocks only, never `Voxels::notes`.
- **Creatures and creation state.** No store, boards or boss state.
- **Ruins nobody found.** The Ruins layer lists only what at least one player has reached, so the map can't be a treasure map for the Old Greens, Far Ruins or the Long Dusk's courts.
- **Unexplored land.** Past the island the land is made from the seed. The map draws only columns a player has loaded; the rest is dark (the mockup's zoomed-out view). That also bounds the cost.

Players and younger players (the part the game's rules decide):

- **Younger players never appear.** Not as dots, not in the count's names, not in chat. Their builds appear as blocks like anyone's (they're blocks, not people).
- **Adults are off the map by default.** A signed-in player chooses "Show me on world maps" in Settings, You (a new setting, off, and absent from the Hello for younger players). The market already hides what someone hides (`live.rs`: hidden and offline look the same), so this follows that rule. Their dot shows five minutes late, rounded to 8 blocks, so the map can't be used to find or chase someone live. Handles only, never a real name.
- **The count of players online is public** (it already is on the Servers page), names are not.
- **Whole worlds**: all-ages worlds are public. A world that isn't all ages is shown only to signed-in adults (a login wall, no tiles on the public API), as the market treats listed servers today.
- **Moderation.** Builds can be rude from above. Staff get a "Hide map" and "Hide this area" at `/fleet` (the console already audits staff actions), and the map is re-rendered from the world, so a removed build leaves the map on the next update. Reports go through the existing report path.
- **Account safety.** Nothing on the page needs a cookie or sign-in. No analytics beyond the market's own request counts.

## Which worlds

1. **First: official public worlds** (the Lobby, public islands on pot1 and pot2). Worlds whose `seed = "void"` (mini games, the Arcade) get no map; there's no land.
2. **Later: a world an owner chooses to share** (Share the map, a toggle on the world's page), for worlds we host for players. Worlds shared from home (iroh) have no node, so no map; later, if the host's game uploads tiles, it needs its own plan.

## How it works

```
 potluck-server (on a node)                         market (potluck-share)                    visitor
 world in memory ── dirty columns ──▶ renderer ──▶  /api/fleet/maptiles  ──▶ tile store ──▶  /api/public/map/<world>/<z>/<x>/<y>.png
                  (Voxels::map_dirty)  256² PNGs     (node token, as backups)  (by hash)       /map/<world>  (page + viewer)
                  ── markers.json ─────────────────▶ heartbeat ─────────────▶ db              /api/public/map/<world>/markers.json
```

**Render on the node, not the market.** The world is already in memory there, and the market never holds a world's blocks (backups are files by hash, in `PW3`/`W5` form). A render from backups would need the market to decode every world format and run the generator for every wild column. The node already has `Voxels`, the generator and `map::surface`.

1. **Renderer** (`crates/potluck/src/webmap.rs`, public repo, headless: no Bevy windows, no GPU). It takes a `Voxels` and a list of dirty columns and writes 256 x 256 PNG tiles: zoom 0 is one pixel a block (a tile is 8 x 8 columns), each zoom out halves it down to one tile for the whole island. Tiles are `<z>/<x>/<y>.png`; only explored columns are drawn (`Voxels` knows which columns it has made or changed). `potluck-server --map=OUT_DIR` renders a world folder once, which is also how it is tested and how a local server can make its own map.
2. **Schedule.** Every five minutes (a server setting, `map_every`), re-render only the tiles with changed columns (`Voxels::map_dirty`, `serial`), nothing when nobody is in the world, and a full re-render once a night. Rendering runs on `AsyncComputeTaskPool`, one job at a time, never inside a tick.
3. **Upload.** Changed tiles go to the market with the same file call backups use (`/api/fleet/files/<sha>`) plus a small `maptiles` manifest per world (tile path to hash, version number). Hash-named files mean unchanged tiles are never sent twice, and the market serves them with `Cache-Control: immutable` behind its CDN.
4. **Markers** are rebuilt with each render and sent in the heartbeat's world status: the Green, arches (`portals.rs`), villages and ruins found (from the creations' own stores, behind `exists`), Places (the world's waypoints that staff or the owner marked public), and opted-in players. Creations never see the map; the base ones that have places to show expose them through one small function the server reads.
5. **Serving.** The market serves tiles and markers under `/api/public/map/…` (open to any origin, cached, anonymous, same rules as `/api/public/*`: the all-ages filter is in one place, `PUBLIC` in `public.rs`) and the page under `/map/<world>`.
6. **Viewer** (`site/static/map.js`, public repo, no libraries, like `market/piece.js`): a tile layer on a canvas, pointer and touch pan and zoom, keyboard arrows and +/- (and a text list of places, so it works without a mouse), markers as DOM elements. The website serves the same file for an embed (`<iframe src=…/map/<world>?embed=1>`), so the website, Servers page and portals share one viewer.

### The market side, file by file

Read from `LinuxGroove/potluck-market` at `91c6f7d`. Nothing here is built.

| File | Change |
|---|---|
| `crates/share-service/src/store.rs` | A third area beside the files and `backups/`: `maptiles/`, with `put_tile` and `get_tile` (same folder or S3 code as `put_backup`/`get_backup`). Tiles get their own area because `thin_backups` in `fleet.rs` deletes any `fleet_files` row nothing in `fleet_backups` points at; a map's tiles would be swept away after the retention window. |
| `crates/share-service/src/fleet.rs` | Table `fleet_maps (world, path, sha, rev, updated)` in the schema block, next to `fleet_backups`. Two node routes under `/api/fleet/`, in the same router and with the same node-token check (`node_of`) as `files`: `POST map/missing` (which tile hashes the store lacks), `PUT map/files/{sha}` (hash checked as `put_file` does), and `POST map/manifest` (`{world, rev, tiles: {"z/x/y": sha}}`, accepted only from the node that holds the world's lease, as `manifest` checks `fleet_worlds.node`). A node that stops being the lease holder can't overwrite a map. Markers ride in the existing heartbeat: `BeatWorld.status` is already a JSON value kept in `fleet_worlds.status`, so `status.map = {rev, markers: [...], players: n}` needs no new field. |
| `crates/share-service/src/public.rs` | Routes beside `servers` and `games`: `GET /api/public/map/{world}/{z}/{x}/{y}.png` (looks up the sha, streams the tile, `Cache-Control: public, max-age=31536000, immutable` for the hash-named route, 60 s for the world's `index.json` that says the current revision), `GET /api/public/map/{world}` (bounds, zoom range, revision, layer counts) and `GET /api/public/map/{world}/markers`. Same `open()` headers (open to any origin). The all-ages rule goes in one place next to `PUBLIC`: a `MAP_PUBLIC` filter over `fleet_worlds` (`all_ages`, not `hidden`, not `removed`, not a game, and the world's map not hidden by staff). A world that fails it answers 404, the same as one that doesn't exist. |
| `crates/share-service/src/web.rs` | `/map/{world}`: a page (maud, as `/servers`) that loads `map.js` and the world's index. A link per row on `servers_page` and in `official_list`. `crates/share-service/market/` gets `map.js` and map CSS from the public repo's `site/static/` (the market embeds public files through the submodule, as it does for creations). |
| `crates/share-service/src/console.rs`, `console/` | A Maps page: each official world, its revision, tile count, size, and Hide map / Hide area, with the audit entry `fleet_audit` already writes. Viewer role sees; operator hides. |
| `crates/share-service/src/limits.rs` | A `Doing::MapTiles` allowance per node, so a bug in a node can't flood the store (a cap on tiles and bytes an hour). |
| `crates/share-service/src/tests.rs`, `fleet.rs` tests | A node uploads tiles and a manifest, the page and tiles are public for an all-ages world and 404 for one that isn't, a different node can't replace the manifest, and `thin_backups` leaves tiles alone. |

Deploy order: the contract (`potluck/docs/market-api.md`, a new section for the map routes) and the game's node code first, as the market's CLAUDE.md requires, then the market, then the nodes (an older market ignores `status.map` and a node that gets a 404 from `map/manifest` stops trying for an hour). Additive only, so old game builds keep working.

### Where it lives

PR 217 moves the market server to private repos. The split follows that rule (public: what a player's game or a self-hoster needs; private: the service):

| Piece | Repo |
|---|---|
| Renderer, tile format, `--map`, the setting, the node's upload | `LinuxGroove/potluck` (public, AGPL; it is part of `potluck-server`, which anyone can run) |
| Viewer (`map.js`, CSS), the page's design | `LinuxGroove/potluck` under `site/` |
| `/api/fleet/maptiles`, the tile store, `/api/public/map/*`, `/map/<world>`, the console's Hide controls, the markers table | `LinuxGroove/potluck-market` (private; PR 217 has merged, so the service code is no longer in this repo and pins this one as a submodule) |

Self-hosters get the renderer and the viewer, so a server of their own can publish its map to its own status page with no market.

## Cost (the render is measured; storage for a big world is an estimate)

- A PNG tile of land is about 41 KB (measured). The island is 4 zoom-0 tiles plus the zoom levels above them, about 220 KB. A world players have walked 2,000 blocks across is about 60 zoom-0 tiles, a few MB. Unchanged tiles are never re-sent.
- Render time per column is 0.45 microseconds for `surface` (measured), so about two million columns a second on one thread. It runs off the tick thread.
- Network: a few tiles every five minutes per busy world, plus markers in the heartbeat (a few KB). Nothing grows with the number of players looking: the CDN serves them.

## Build order

| Step | What | Done when |
|---|---|---|
| M0 | `webmap.rs` renderer and `--map=DIR`; tests on the sample island (tile edges meet, every zoom matches the one below, unexplored is empty, nothing underground ever changes a pixel); golden picture of the island | `potluck-server --map` writes the island, and I can look at it |
| M1 | Tile upload and store, `/api/public/map/*`, `/map/<world>` with the viewer, no markers; Servers page links | Opening the page for pot1's Lobby world shows its island |
| M2 | Markers and layers: Green, arches, villages, ruins found, Places; search; deep link to Join | Layer panel with counts as in the mockup |
| M3 | Players layer (opt-in setting, delayed, rounded, never younger), Busy areas (block changes this week) | Off by default, tested with a younger account |
| M4 | Console: hide map or area, audit log; owner-shared worlds; embed on the website | Staff can remove a build from the map |
| Later | Weekly time lapse from the daily backups (the nightly render, kept); a biome layer; a Long Dusk tab | Only if players ask |

Tests that belong with each step: no creation, sign, chest or younger player's identity reaches a tile, a marker or the API (a test builds a world with all of them and greps the output); a non-all-ages world answers 404 to anonymous requests; the page works with scripts failing to load (a list of places remains).

## Decided (Ken, 2026-12-23: "follow all your suggestions")

1. Players on the map: opt-in, adults only, delayed and rounded; younger players never.
2. Explored land only.
3. Ruins only once found; villages always shown.
4. Owner-shared worlds are in (M4). Ken also asked whether every hosted world can have a map if it's cheap; see "Every world" below.
5. The page lives on the market's own site, `/map/<world>`.

## Every world: what it costs the server

Measured on 2026-12-23 in the cloud container (4 vCPUs, release build of `map::surface` and `map::shade` on the generated island, one thread, three runs):

| What | Time |
|---|---|
| Looking down every column of the 384 x 384 island (`surface`) | 60 to 67 ms, 0.41 to 0.46 microseconds a column |
| Shading all of them (`shade`, slopes and water) | about 4 ms |
| Encoding the island as four 256 x 256 PNG tiles (default compression) | about 1.6 ms for all four |
| Size of those four tiles | 165 KB, about 41 KB a tile |

So **the whole island redraws in about 75 ms of one core**, and a nightly full render of a world explored 2,000 blocks across (about 60 tiles at zoom 0, plus the levels above) would be well under a second. This is far cheaper than my first guess. It does not include making the island (2.5 s, which a world pays once when it is created) or the upload.

- **Work per update is tiny.** After the first draw only changed columns are redrawn: a busy world changes a few thousand columns in five minutes, which is a millisecond or two, plus encoding the few tiles they touch.
- **It never touches the tick.** It runs on a background thread, one job at a time, and skips when the world is empty. Against the measured 2 ms tick for 50 players, the map is far under 1% of one core on a busy world, and zero on an idle one.
- **Sleeping worlds cost nothing.** A world renders once just before it sleeps, uploads, and its last tiles keep being served (from the store and the CDN) while no process runs. So a map for every world, including ones nobody is in, adds storage, not CPU or memory.
- **Memory:** the renderer keeps no copy of the world; it reads the live blocks. Held tiles are only the dirty list (a few KB).
- **Storage and traffic:** about 1 MB for a fresh island, tens of MB for a world explored far; unchanged tiles are never re-sent. Viewers hit the CDN, not the world.
- **The real cost of "every world" is privacy and moderation, not CPU.** So the rule: every *official* world gets a map. Worlds we host for players are **off until the owner turns Share the map on** (one toggle; all-ages only, same rules as above). Maps are always rendered cheaply, but a player's private build shouldn't become public by default. If Ken wants it on by default for all-ages player worlds, that's one flag, and it needs the Hide controls (M4) first.

Cost knobs, if a node ever feels it: `map_every` (default 5 minutes), a cap on tiles uploaded per hour per world, and `map = false` per world in `server.toml`.


## Decisions from Ken (2026-12-24)

- Only regular worlds get a map. Mini games (a world with no land, or one that runs only mini games) never do (`ServerConfig::has_map`).
- Whether a world is all ages no longer decides if its map is public: every regular world on the fleet has one, unless `map = false` or staff hide it. Players still never show unless an adult turns on Show me on world maps, so this changes nothing about who can be seen. The market's filter is `SHOWN` in `maps.rs`.
- Everyone shows as a dot (Ken, 2026-12-24); only adults who opt in get a name. Same delay and rounding for all, and nothing in a dot says why it has no name, so a nameless dot can't mean a child. Keys stay on the node.

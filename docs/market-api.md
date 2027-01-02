# The market's API: what the game and the market agree on

The market is a separate service, and its code is private (`LinuxGroove/potluck-market`). Everything the game, `potluck-server`, the bots and the website need from it is in this file, so the game builds and tests with none of the market's code. `crates/potluck/src/share.rs` is the reference client: the exact request and answer shapes are the types it reads and writes. This file is the promise around them.

## The rules

1. **Additive only.** A market change may add an endpoint, a field in an answer or an optional field in a request. It never removes or renames one, never changes what one means, and never makes an optional field required. Game builds already in players' hands must keep working against a newer market. A real break needs a new path (`/api/v2/...`) and the old one kept until the oldest game that uses it is gone.
2. **The game reads what it knows.** Unknown fields in answers are ignored, and so are unknown values in the fields that list things (kinds, genres, themes).
3. **Errors are JSON.** `{ "error": "plain words" }` with the status code, written for players: the game shows the words as they are.
4. **Who is calling.** Calls that know who you are carry the game server's session in `Authorization: Bearer <token>` (the market checks it with the game server) and the player's name in `X-Potluck-Name`. A younger player's game adds `X-Potluck-Young: 1`, which makes the market apply the all-ages rules. Servers send `Authorization: Server <token>` (`market_token` in `server.toml`), fleet nodes their node token, and the relay a bearer token the market gave it.
5. **Public reading is anonymous.** `/api/public/*` needs no sign-in, shows only what a moderator has checked for all ages, is read-only, open to any origin and cached for a minute. The website (`tools/market_snapshot.py`) uses nothing else.
6. **Files by hash.** `/f/{sha256}` serves a creation's file; the game checks the hash and the signature on the version's manifest (Ed25519, with the key from `/api/key`) before anything is run.

## The families of calls

| Family | Paths | Used by |
|---|---|---|
| Signing in, accounts, devices | `/api/signin`, `/api/me`, `/api/skin`, `/api/privacy`, `/api/link`, `/api/link/code`, `/api/link/leave`, `/api/key` | The game |
| Creations: share, load, versions | `/api/share`, `/api/c/{code}` (and `/page`, `/uses`, `/star`, `/vote`, `/report`, `/unpublish`, `/back`, `/owned`, `/boards`, `/numbers`, `/arcade`, `/offers/{id}`), `/api/mine`, `/api/base`, `/api/items`, `/api/played`, `/f/{sha}`, `/cover/{code}` | The game |
| Suggestions | `/api/c/{code}/suggest`, `/api/c/{code}/suggestions`, `/api/suggestions/{id}` (`/merge`, `/close`) | The game |
| Pieces and tags | `/api/pieces`, `/api/pieces/{id}`, `/api/tags`, `/api/tags/mine`, `/api/tags/request`, `/api/tagpass` | The game |
| Discover, search, follows | `/api/discover`, `/api/discover/mine`, `/api/discover/saw`, `/api/search`, `/api/follow`, `/api/follows` | The game |
| Jams, the Green, boards | `/api/green`, `/api/jams`, `/api/jams/{slug}/enter`, `/api/boards` | The game |
| Friends, parties, live | `/api/friends/*`, `/api/live`, `/api/live/gone`, `/api/party` | The game |
| Worlds shared from home | `/api/worlds`, `/api/worlds/share`, `/api/worlds/join`, `/api/worlds/invite`, `/api/worlds/stop`, `/api/relay/allow` | The game, the relay |
| Servers | `/api/pass`, `/api/servers`, `/api/servers/heartbeat`, `/api/servers/boards`, `/api/servers/saves`, `/api/games/hosted`, `/api/official` | The game, `potluck-server` |
| The fleet | `/api/fleet/heartbeat`, `/api/fleet/worlds`, `/api/fleet/wait`, `/api/fleet/manifest`, `/api/fleet/files/*` | `potluck-server` on fleet nodes |
| The command log | `/api/fleet/commands` (POST), `/api/fleet/commands/{world}` (GET) | `potluck-server` on fleet nodes |
| Web maps | `/api/fleet/map` (POST), `/api/fleet/map/{world}` (GET) | `potluck-server` on fleet nodes |
| Saves, shop, video, arcade | `/api/c/{code}/owned`, `/api/arcade/*`, `/api/video`, `/api/video/*`, `/api/rights` | The game |
| Play test feedback | `/api/playtest/feedback` | The game's play test recorder |
| Public, anonymous | `/api/public/creations`, `/api/public/creations/{code}`, `/api/public/discover`, `/api/public/games`, `/api/public/servers`, `/api/public/boards`, `/api/public/jams`, `/api/public/removed`, `/api/public/schedule`, `/api/public/maps`, `/api/public/map/{world}`, `/api/public/map/{world}/{z}/{x}/{y}.png` | The website, the map page |

The list is the market's route table when this was written; the reference client is what decides what a call means.

## Potluck developers

`/staff on REASON` in a world needs the market's word that whoever typed it is a Potluck developer (docs/commands-plan.md, section 5).

- **`POST /api/pass`** takes an optional `staff: true` beside `server`. The pass for that server then carries `"staff": true` if the account is a Potluck developer's. It never does for an empty `server`, a banned or younger player's account, or someone playing incognito. Without the request a developer's pass is like anyone's, so the servers they join don't hear who they are.
- **For a world shared from home** `server` is `p2p:<the host's key>`. Such a pass opens no door (it names no `peer`): the host reads only `staff` from it, for a player who's in already.
- **A pass without `staff` grants nothing.** That covers an older market and any account that isn't a developer's.
- **Who they are** is kept on the market and given only by `potluck-share developer NAME on|off` on its own machine. Moderators and the web pages can't change it.

## Who made what runs in a world

A creation's own maker has commands for what belongs to it, wherever it runs (docs/commands-plan.md, section 5). The world asks the market who that is.

- **`POST /api/pass/owns`** takes `{"pass": "...", "codes": ["...", ...]}`, at most 200 codes (more is a 400), and answers `{"owns": ["..."]}`: those of the codes whoever the pass is for made. It takes no sign-in: the pass a player came in on is all the leave it needs, so a world hears only of players who came to it.
- **The pass has to be the market's, in date, and for some server.** Anything else is a 403.
- **The answer is empty** for a younger player, a banned account and someone playing incognito, and leaves out what a moderator hid or took down. A creation its maker took off the market or kept to a code still counts, since it still runs by its code. It never says which of those it was.
- **It's limited** like other asks: a few at once and a few hundred a day for an account, over which it answers 429. A world asks once as someone joins.
- **An error, or an older market without the call, means nobody made anything here**, and the world goes on as before.

## The command log

A fleet node copies each of its worlds' command log (`cmdlog.rs`, docs/commands-plan.md, section 10) to the market with every heartbeat. The market only ever adds to its copy: no call changes a line or takes one out.

- **`GET /api/fleet/commands/{world}`** (fleet node token): `{ "last": ["<sha256>", ...] }`, the hash of the last line of each log the market has of that world, the newest first. A world has a log a node, since one that moves starts afresh there. The node carries on after the first of them it finds in its own, or starts a new log when it has none.
- **`POST /api/fleet/commands`** (fleet node token), JSON: `world`, `after` (the hash of the line these come after; empty starts a new log), `lines` (as they stand in the file, in order, without their line ends), `people` (`[{ "n", "key", "name" }]`, those who are new or renamed: the lines have only their numbers, and `key` is a handle with an @ or the name they play by) and `texts` (a function's SHA-256 to what it said). All but `world` may be left out, and a call with no lines only adds people and texts to the log that ends at `after`. At most 20,000 lines, 1,000 people and 8 MB. It answers `{ "last", "texts" }`: where the copy ends now, and the hashes of functions the lines name and the market hasn't the text of. A call counts whole or not at all.
- **Errors:** 403 for a world that isn't the node's (it may still end a log it began), 409 when the market's copy doesn't end at `after`: the node asks again where it was.
- **A line that doesn't follow the one before it is taken and marked**, so a log changed on its server shows. A line's fields may grow; the market keeps every line whole and reads what it knows. The newest is `spoiled`, on a `done` line: the ids of the creations whose round that command stopped counting for the boards.
- **Older markets** answer 404, and the node tries again every five minutes.

## Web maps

A fleet node draws each of its worlds from above (`webmap.rs`, tiles of 256 x 256 pixels, zoom 0 a pixel a block up to zoom 4; the surface only) and sends the tiles to the market, which serves them on the public map page (docs/public-maps-plan.md). A world's `map = false` in `server.toml` keeps it off.

- **`GET /api/fleet/map/{world}`** (fleet node token): `{ "rev": n }`, the newest complete map the market has of that world (0 for none).
- **`POST /api/fleet/map`** (fleet node token), JSON: `world` (the world's id), `rev` (the node's number for this drawing; each tile's own revision is the `rev` it last changed in), `reset` (true when the market's `rev` is ahead of the node's: the world was put back from an older backup, so this is every tile and the market drops the ones it has), `bounds` (`[west, north, east, south]` in blocks), `max_zoom`, `tile` (256), `all_ages`, `tiles` (`"z/x/y"`, where x and y may be negative (the world goes west and north of block 0), to a base64 PNG; at most 64 a call and 4 MB) and `last`. A drawing may arrive in several calls with the same `rev`; the market keeps the tiles at once but takes `rev` as its own only on the call with `last: true`, so a node that stops halfway sends the rest next time. The node sends only tiles whose revision is above the market's `rev`.
- **`POST /api/fleet/map/players`** (fleet node token), JSON: `world` and `players` (`[{kind: "player", name: <market handle>, x, z}]`, at most 100; replaces the list). The node sends every player as a dot with an empty `name`, except adults who turned on Show me on world maps, who come by handle; all with places a minute old rounded to 8 blocks. The market keeps a name only for a known account that isn't a younger player's or banned, and an empty name as an unnamed dot. `GET /api/public/map/{world}` returns them as `players`. Only regular worlds have a map; being all ages makes no difference.
- **`POST /api/fleet/map/markers`** (fleet node token), JSON: `world` and `markers`, a list of `{ "kind", "name", "x", "z" }` (blocks) with `kind` one of `green`, `arch`, `village`, `ruin`; at most 200, names at most 40 characters. The node sends it when the list changes. It replaces the world's list, and it may arrive before the world's first tiles. Only what is public by its nature or has been found is in it: the Green and the arches, villages that are built, ruins somebody opened.
- **`GET /api/public/maps`**: `{ "maps": [{ "world", "name", "bounds", "updated" }] }`, the worlds with a map the public may see.
- **`GET /api/public/map/{world}`**: `{ "world", "name", "rev", "bounds", "max_zoom", "tile", "updated", "markers" }`, `markers` as the node sent them.
- **`GET /api/public/map/{world}/{z}/{x}/{y}.png`**: one tile, cached for a minute (`Cache-Control: public, max-age=60`). No tile there is a 404, and the page draws the sea.

The public calls follow the same all-ages rule as the others: a world the market hasn't marked for all ages, or that staff hid, answers 404. The tiles show the surface and nothing else: no caves, ores, signs, notes, creatures or players, and nothing a younger player did is marked on them.

## Saves and time away

A server's `/api/servers/saves` asks (`open`, `keep`, `close`) are answered with a state, a revision and the player's data. **An `ok` answer to an `open` also says `away`** (saves 0.2): the whole seconds since the market last had that player's progress kept or spoken for, worked out by the market's own clock when the open arrives, and left out when nothing was ever kept before. It is additive: games that don't know it ignore it, and a market that doesn't send it makes `saves.away` nil. A host can't set it for a player on LinuxGroove's servers; a world hosted elsewhere keeps its progress in its own files and says how long ago the file was written.

## Test mode

The game's tests that need a market don't start one in their own process. They run **the market's own program in test mode**:

```sh
potluck-share test-market [--run ID] [--forgejo URL --forgejo-token TOKEN] [--relay URL --relay-token TOKEN]
```

It starts on a free port on this machine with a throwaway PostgreSQL (the test cluster in `testpg`, which stops when the market does), dev accounts on and no invite needed, and prints one line, `READY <address>`, then serves until it is killed. With `--forgejo` it also seeds the base creations. A few extra calls exist **only in this mode** under `/test/` (POST, JSON): `ensure_account`, `account`, `add_server`, `recovery_code`, `recovery_made`, `devices`, `rename_device`, `unlink`, `new_code`, `developer`, `jam_fixture`, `jam_entries`. They let a test set up or look at something the market keeps behind its API. A live market doesn't have them.

The tests find the program in **`POTLUCK_TEST_MARKET_BIN`**. When it isn't set they print `skipped` and pass, so a clone of this repository with no access to the market's code builds and passes its tests. The market's own repository builds the program, sets the variable and runs these tests against its build, at the commit of this repository it pins and again against this repository's `main` each night. A change to a call in the table above, or to `/test/`, is therefore two pull requests: this file and the game first, then the market, with the market deployed before a game build that needs it is released.

## What the market can't change without us

`PROTOCOL` and the game's own network messages are not the market's. The market's passes, the manifests' signature scheme, the all-ages rule (what `/api/public` may show) and the share code format are shared promises: changing any of them is a decision for Ken, in both repositories, the same week.

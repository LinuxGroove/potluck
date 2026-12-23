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
| Saves, shop, video, arcade | `/api/c/{code}/owned`, `/api/arcade/*`, `/api/video`, `/api/video/*`, `/api/rights` | The game |
| Play test feedback | `/api/playtest/feedback` | The game's play test recorder |
| Public, anonymous | `/api/public/creations`, `/api/public/creations/{code}`, `/api/public/discover`, `/api/public/games`, `/api/public/servers`, `/api/public/boards`, `/api/public/jams`, `/api/public/removed`, `/api/public/schedule` | The website |

The list is the market's route table when this was written; the reference client is what decides what a call means.

## Test mode

The game's tests that need a market don't start one in their own process. They run **the market's own program in test mode**:

```sh
potluck-share test-market [--run ID] [--forgejo URL --forgejo-token TOKEN] [--relay URL --relay-token TOKEN]
```

It starts on a free port on this machine with a throwaway PostgreSQL (the test cluster in `testpg`, which stops when the market does), dev accounts on and no invite needed, and prints one line, `READY <address>`, then serves until it is killed. With `--forgejo` it also seeds the base creations. A few extra calls exist **only in this mode** under `/test/` (POST, JSON): `ensure_account`, `account`, `add_server`, `recovery_code`, `recovery_made`, `devices`, `rename_device`, `unlink`, `new_code`, `jam_fixture`, `jam_entries`. They let a test set up or look at something the market keeps behind its API. A live market doesn't have them.

The tests find the program in **`POTLUCK_TEST_MARKET_BIN`**. When it isn't set they print `skipped` and pass, so a clone of this repository with no access to the market's code builds and passes its tests. The market's own repository builds the program, sets the variable and runs these tests against its build, at the commit of this repository it pins and again against this repository's `main` each night. A change to a call in the table above, or to `/test/`, is therefore two pull requests: this file and the game first, then the market, with the market deployed before a game build that needs it is released.

## What the market can't change without us

`PROTOCOL` and the game's own network messages are not the market's. The market's passes, the manifests' signature scheme, the all-ages rule (what `/api/public` may show) and the share code format are shared promises: changing any of them is a decision for Ken, in both repositories, the same week.

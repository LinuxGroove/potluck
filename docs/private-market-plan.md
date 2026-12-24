# Moving the market server to a private repository

A plan, not a build. Written 2026-12-23 against `main` at `d6cc0f3`, at Ken's ask: **put the market server code in a separate private repository, and keep the client (the game, `potluck-server` and the bots) buildable and testable without access to it.** Nothing is moved until Ken goes ahead; both repositories exist and are empty. Ken has decided (2026-12-23) that **every LinuxGroove game's market side is private and all rights reserved**, and each game's market is its own private repository, so that releases never disturb another game. Ken made **`LinuxGroove/potluck-market`** (Potluck's market, the repository this plan fills) and **`LinuxGroove/creation-market`** (the future shared library, with its plan in `VISION.md`). The remaining decisions are below.

## In one paragraph

Today the client already compiles without the market: `crates/potluck` doesn't depend on `potluck-share` except as a **dev-dependency**, used by 13 calls in `src/tests.rs` that start a market in the test process. So the move is mostly a cut along an existing line, plus four things that straddle it: the shared crates (`pieces`, `hud`, `catalog`), the base creations the market embeds with `include_str!`, the duplicated module list, and those in-process tests. The plan is to write down the wire contract, make the client's market tests talk to a market **by address** (skipped when there isn't one, as the Forgejo ones are today), move `crates/share-service` with its history into a private repo that **depends on the public one, never the other way round**, and let the private repo's CI run the client's market tests against its own build. It's about 1 to 1.5 weeks of thread time, and the window in which both copies exist is a day.

## What moves and what stays

| Moves to the private repo | Why |
|---|---|
| `crates/share-service` (31,000 lines: accounts, devices, creations, Forgejo, signing, checks, remixes, suggestions, moderation, friends, worlds, jams, boards, discover, live, limits, saves, shop, video, arcade, playtest, fleet, console, schedule, servers, public API, web pages, store, PostgreSQL, `testpg`) and its `market/` assets (CSS, JS, fonts, logo) | This is the server |
| `deploy/market/` (`share.toml`, `words.txt`, `test.sh`), `tools/forgejo.sh` | Only the market and its tests use them |
| `packaging/potluck-market/` (the snap: market, Forgejo, Caddy, relay, PostgreSQL), `tools/snap-project.sh`'s market case | The server's deployment |
| The `market` job in `ci.yml`, the `potluck-market` leg of `snap.yml`, the snap store name's `STORE_LOGIN` use for it | Same |
| The market's bullets in `CLAUDE.md` (The market, My creations on any device, Sharing a world from home's server half, Friends, Jams, Mini game schedule, Boards, Discover, Arcade, Video creators, The fleet and its console, The market's database, Ages' server half, Saves and shop's server half) | They describe server code; the private repo gets its own `CLAUDE.md` |
| `docs/creator-terms.md`, which `shop_web.rs` embeds | See decision 4 |

| Stays public | Why |
|---|---|
| `crates/potluck` (game, `potluck-server`, `potluck-players`, `potluck-bots`), including `share.rs` (the market's client), `p2p.rs`, `green.rs`, `discover.rs` (the game's side) | The client |
| `crates/pieces`, `crates/hud`, `crates/catalog` | Both sides check and read the same formats; they are format libraries, not server code |
| `creations/` (base creations, `AGENTS.md`, `types/potluck.d.luau`) | The game embeds them; the market embeds the same files |
| `tools/market_snapshot.py`, `site/`, `site.yml` | They read the market's **public, anonymous, all-ages** API only |
| `docs/api.md`, `docs/hosting.md` (the game-server parts), and a new **`docs/market-api.md`** | The contract |

## Where the two sides touch today

| Coupling | What it is | What to do |
|---|---|---|
| **A. In-process tests** | `crates/potluck/src/tests.rs` starts the market with `potluck_share::{serve, config, market, checks, testpg}` (`start_market`, 9 uses) and reaches into its database with `db::ensure_account`, `db::account_by_handle` and `mkt.recovery_code` (4 more) | Tests take `POTLUCK_TEST_MARKET`; see [Tests](#keeping-the-clients-tests-honest) |
| **B. Shared format crates** | `pieces`, `hud` and `catalog` are path dependencies of both | The private repo depends on them from the public repo at a pinned commit |
| **C. Base creations** | `market.rs` has `BASE` built with `include_str!("../../../creations/<id>/...")`, plus `AGENTS.md` and the types file; `shop_web.rs` embeds `docs/creator-terms.md` | Same pin: the private repo has the public repo as a **git submodule** (`potluck/`) and the `include_str!` paths point into it. Submodule rather than a Cargo git dependency, because Cargo only fetches crates, not the creations folder |
| **D. Two module lists** | `MODULES` is in `script.rs` and again in the market's `checks.rs`; the game and the market each parse blocks, items and sounds | The private repo gets a test that reads `script.rs`'s list from the submodule and fails on any difference. The creation kit's K2 and K3 later give both one copy |
| **E. The wire** | JSON over `/api/...`, the signed manifests, the pass format, the relay's `/api/relay/allow`, the fleet heartbeat (`potluck-server` to the market), `Msg` bits that carry market passes | Written down in `docs/market-api.md` before the cut, with the version rules from `docs/api.md` (additive only; old game builds keep working against a newer market) |
| **F. Website** | `market_snapshot.py` | Unchanged; it only uses `/api/public/*` |
| **G. CI and packaging** | `ci.yml` installs PostgreSQL and Forgejo for the market job; `snap.yml` builds the market snap | Moves; the public CI gets *lighter* |
| **H. Docs and CLAUDE.md** | The market is described in about 55 places | Split, with a pointer from the public one |

## The shape of the two repositories

```
LinuxGroove/potluck           (public, AGPL)       the client, pieces, hud, catalog, creations, site, docs/market-api.md
LinuxGroove/potluck-market    (private)            Potluck's market service, its snap, its CI
    potluck/                  git submodule, pinned to a public potluck commit
    crates/...                share-service as it is today; the generic part moves out at K5
LinuxGroove/creation-market   (private, empty)     the shared market library, later; see its VISION.md
```

**The dependency arrow points one way.** The private repo reads the public one (through the submodule, so it needs no token to fetch it). The public repo never mentions the private repo's files, never has a Cargo dependency on it, and its CI never needs a secret to build or test. A person with only the public repository can build every binary the game ships (`potluck`, `potluck-server`, `potluck-players`, `potluck-bots`) and run `cargo test` for all of it.

### Keeping the client's tests honest

Moving the server out must not leave the client's market features untested. Three tiers:

1. **Public CI, no market.** Tests that need a market read `POTLUCK_TEST_MARKET` (an address and an admin token for a market in test mode) and print `skipped` without it, exactly as the Forgejo ones do now. Everything else runs, and now needs no PostgreSQL or Forgejo installed.
2. **The private repo's CI, with its own build.** On every push it builds the market, starts it in test mode with a throwaway PostgreSQL and the Forgejo that `test.sh` runs today, checks out the public repo **at the submodule's pinned commit**, and runs the client's market tests against it (`cargo test -p potluck market`). The same job also runs the market's own tests.
3. **Drift watch.** A nightly private workflow does tier 2 against public `main`'s head, so a client change that breaks the contract is seen within a day, and a pin-bump workflow opens a PR in the private repo whenever public `main` moves (merged when tier 2 is green).

**Test mode is the real work.** The 4 tests that reach into the database can't once the market is another process. The market gets a `--test-mode` switch (127.0.0.1 only, off in the snap, refuses to start with a public `url`) that adds a few `/test/...` endpoints: make an account, look one up by handle, mint a recovery code, set the time. Those calls are the entire set the tests use today. `start_market_with(edit)` (which changes the config per test) becomes a query string on a `POST /test/market` that starts a fresh market on a new port with that config, so tests stay independent as they are now.

## Steps

Potluck changes daily and the market is touched by several threads, so each step is short, and the market's files are frozen (no merges touching `crates/share-service`) from S2 to S4, which are one sitting.

| Step | What | Gate | Size |
|---|---|---|---|
| **S0. Decide** | Ken answers the decisions below, makes the private repository, and adds it to this project. Check open pull requests that touch `crates/share-service` (merge or port them first) | A repository exists | Ken, a few minutes |
| **S1. Make the cut clean, in the public repo** | Write `docs/market-api.md` from `api.rs`, `config.rs` and `share.rs`. Add test mode and the `POTLUCK_TEST_MARKET` path to the 13 test uses, keeping the in-process start as a fallback until S4. Add the `MODULES` parity test. Add a CI job that builds and tests the workspace **without** `crates/share-service` (a `--exclude potluck-share` run), so the end state is proven before it exists | `cargo test` and `deploy/market/test.sh` both green, both ways | 2 to 3 days |
| **S2. Make the private repository** | `git filter-repo` of `crates/share-service`, `deploy/market`, `packaging/potluck-market`, `tools/forgejo.sh` and the market's snap and CI pieces, **keeping history and authors**. Add the submodule and fix the `include_str!` paths and path dependencies. Its `CLAUDE.md` takes the market's bullets. CI is the old `market` job plus tier 2 | Its CI green: market tests, client tests at the pin, snap install check on amd64 and arm64 | 1 day |
| **S3. Move deployment** | The `potluck-market` snap builds, installs and publishes (edge on push, candidate on release) from the private repo: `STORE_LOGIN` and the snap name's ownership are set there. A staging install on amd-halo, then the live market is refreshed from the private repo's build, with Ken's go-ahead as for any deploy | Staging install answers; the relay, Forgejo and PostgreSQL services come up; the live market's data is untouched | half a day, plus Ken's go |
| **S4. Cut the public repo** (after the four things in the next section) | Delete `crates/share-service`, `deploy/market`, `packaging/potluck-market`, `tools/forgejo.sh`; drop the dev-dependency, the workspace member, the `market` CI job and the market leg of `snap.yml`; move the market's `CLAUDE.md` bullets (leave one short paragraph and a link saying the server is private); trim `README.md`, `docs/hosting.md` and `docs/tutorials/` where they tell people to run the market. Remove the in-process fallback from the tests. Lock-file shrinks (axum, tokio-postgres, deadpool, rusty-s3 and others leave the client's build) | A fresh clone with nothing else builds and tests; the site workflow still copies the market's public pages | half a day |
| **S5. Drift watch** | Nightly and pin-bump workflows (tier 3) | One bump PR merged by itself | half a day |
| **S6. Clean up** | A check of the public history for committed secrets (see below); a note in this repo's `CLAUDE.md` for threads about the two-repository workflow | | an hour |

Roughly **1 to 1.5 weeks of one thread's time**, mostly S1. Opus at medium effort suits S1 and S2; the rest is mechanical. The one thing only Ken can do is S0 and the go-ahead at S3.

### Working across two repositories afterwards

- A change to the wire (a new endpoint, a new field, a different pass) is **a pull request in each repository**: contract first (`docs/market-api.md`, public), then the market, then the client, with the market deployed before a client release depends on it, as game-server is today. The client's `PROTOCOL` is unaffected.
- Threads working on the market need the private repository added to the project; threads on the client need nothing new.
- The private repo's `CLAUDE.md` says it **must not** copy public files in; it uses the submodule.

## Status, 2026-12-23

S1, S2, S3 and S4 are done: the market and its snap are built and published from `LinuxGroove/potluck-market`, and the code, tests, deploy files and snap build are gone from this repository. What S4 settled: the maker's `potluck-share check` command went with it (the tutorials now say the market checks a creation as it's shared; a public checks crate and a `potluck check` command remain an option), the arcade terms text the layout test used is copied into `fits.rs`, and the game's market tests run against the private repository's build (`POTLUCK_TEST_MARKET_BIN`). The sections below are the plan as it was written.

## What S1 and S2 found, and what S4 still needs

S1 (this repository) and S2 (`LinuxGroove/potluck-market`, pull request 1 there) are built. S4, taking `crates/share-service` out of this repository, has four things to settle first, found while doing S2:

1. **Makers run the market's checks from source.** The tutorials (`docs/tutorials/`, `tools/tutorial-check.py`) tell makers to run `target/release/potluck-share check DIR`. With the market private that tool is gone. `checks.rs` can't simply be published: it holds moderation policy (the banned-hash list and the base creations list it compares against) next to the format rules makers need. The fix is the creation kit's K2 started early: carve the format rules into a **public crate** (`potluck-checks`, like `pieces`, `hud` and `catalog`; later `ck-format`) that the market uses with its private extras, and give makers `potluck-server --check DIR` (or a `potluck check` command) built on it. About a day and a half. **Needs Ken's go.**
2. **A game test reads the market's source.** `crates/potluck/src/ui/fits.rs` includes `../share-service/src/arcade.rs` to take the arcade's terms text. That text moves into the game (it is shown in the game's own menu), and the market reads it from the submodule.
3. **Docs and tools name `potluck-share`.** `docs/tags.md` (the operator's group and tag commands, now `potluck-market.admin`), `tools/memory_watch.py` (the process list), `docs/hosting.md` (the market snap's own section moves to the private repository, leaving a pointer) and `README.md`.
4. **The market's snap stays published from here until the private one has published.** Until `potluck-market`'s CI has pushed an edge revision and the machines that run it have been checked (below), this repository's `snap.yml` keeps building the market snap, so S4 is last.

## The private snap: installing, refreshing and credentials

Checked against the Snap Store documentation and forum, 2026-12-23:

- **A private snap can only be installed by accounts that can see it** (the owner, and collaborators added in the store dashboard), from a device signed in to the store with `snap login`. A snap that was public and is made private **stops receiving updates on machines that have it** ("installed versions are unaffected, but will no longer receive updates"), and if someone removes it, it can't be installed again without being signed in.
- **Automatic refresh of private snaps is unreliable.** A forum thread reproduces snapd skipping private snaps in its automatic refresh while a manual `snap refresh` works (a store login token that doesn't renew), with a root systemd timer running `snap refresh` as the workaround. Treat refreshes from edge as **not happening on their own** once the snap is private.
- **What the machines that run the market need before the switch:** `pot1` (the live market, which refreshes from edge on its own) and amd-halo (a test copy) each need `sudo snap login` with a store account that is the snap's owner or a collaborator, checked with `snap whoami`, **before** the snap is made private, and then a manual `sudo snap refresh potluck-market` to prove it still works. A root timer (`snap refresh potluck-market` every few hours) keeps them current if automatic refresh doesn't. **Without this the live market silently stops updating.** The order is: login on both machines, make the private repository's CI publish an edge revision, check both machines refresh to it, and only then make the snap private.
- **The build's store credentials:** `snapcraft export-login --snaps potluck-market --channels edge,candidate --expires <date> storelogin.txt`, with the contents saved as the `STORE_LOGIN` secret of `LinuxGroove/potluck-market` (a repository secret there; the one in `LinuxGroove/potluck` stays until S4 for the other snaps). Restricting it to this snap and these channels means it can't touch anything else, and the expiry means it needs renewing: put the date in the repository's `CLAUDE.md`. The credentials come from a store account with rights to the snap, so only Ken can make them.

## History, license and secrets

- **The public history keeps the market code.** The market has been in this repository since PR #1, and forks and clones have it. Moving it makes new work private; it doesn't take back what's been published, and rewriting public history (to purge it) would break every PR link, fork and tag, so this plan doesn't. If Ken wants the old code *gone*, that's a separate, much bigger decision.
- **Secrets:** S6 searches the public history for anything that ever looked like a token (`git log -S` for the key names the market's config and snap use: `relay.token`, `GAME_SERVER_KEY`, Forgejo and S3 credentials, console links). Anything found is rotated, whether or not it was live.
- **License:** the whole repository is AGPL-3.0-or-later (switched 2026-11-30). LinuxGroove holds the copyright (Drew, Kaden and Ken, "The LinuxGroove team"), so it can release the moved code under another license from here on. Code already published stays AGPL for whoever has it. The private repos are all rights reserved (Ken's decision), with the base creations and the client unchanged.

## How this fits the creation kit

The creation-kit plan (game-ideas PR #43, `infrastructure/creation-kit.md`) and this one **overlap and partly conflict.**

| The kit plan says | This plan means | Conflict? |
|---|---|---|
| K5 moves `share-service` (minus the fleet) into **`ck-market`, a crate of the public `LinuxGroove/creation-kit` repo** (AGPL), and `potluck-share` becomes `ck-market` plus Potluck's profile and its fleet, console and server modules *in the Potluck repository* | The market server is private; the client must build without it | **Yes.** As written, K5 would publish the market server again, in the kit, and keep Potluck's fleet and console in the public Potluck repo |
| Each game gets its own market and snap from one codebase (`bell-market`, `sunstill-market`) | Fine: each market is its own private repository | No |
| K2 moves the check runner (`ck-format`) out of `checks.rs`; K3 gives game and market one module registry | The checks and `MODULES` list are the server's copy of what the client knows | No, but order matters: `checks.rs` is in the move, so K2 should land on the private side |
| The younger-player rules live only in the kit, with tests, so no market can be looser | They'd live in a private repo | A little: other games' client repos can't read the policy. The policy lives in the shared `creation-market` library, which every market's CI runs, so it stays enforced; the *client* half of the rules stays public |
| `ck-market-client`, `ck-format`, `ck-check`, `ck-runtime`, `ck-text`, `ck-net`, `ck-test`, `ck-bridge` | All client-side or format code | No. These stay public |

**Decided (Ken, 2026-12-23).** Every game's market code is private and all rights reserved, and **each game's market is its own private repository** (different release cadences; a fix for one market must disturb no other). `LinuxGroove/potluck-market` is where Potluck's market goes now. `LinuxGroove/creation-market` is a placeholder (its `VISION.md` has the plan) for the shared **library** (`ck-market`), made when a second market starts, at the kit's K5: the generic part of `potluck-share` is split out into it, tagged, and each market pins a tag, as games pin `creation-kit`. The public kit keeps everything but the market service (`ck-market-client` included). Dinner Bell's `bell-market` is then its own repository with its own snap and releases.

**Sequencing.** The kit's K1 and `potluck#195` (the draft that pins the kit) don't touch the market, so they go on. K2 rewrites `checks.rs`, so pause K2 until S2 has landed (or run it in the private repo). K5 changes as above. The kit plan's K5 and decision 1 need updating to match.

## Decisions for Ken

1. ~~What the private repos are~~ and 2. ~~their license~~: **decided**. `potluck-market` (now) and `creation-market` (later, for the shared library), each game's market its own repository, all rights reserved.
3. **The public history.** Leave it (recommended), or ask for the market's history to be purged from the public repository, which breaks links and forks.
4. **`docs/creator-terms.md`.** It's a draft, shown on the market's pages. Recommend its source of truth moves to the private repo (the market embeds it) and the public repo keeps a short note, since it needs a lawyer before anything is charged.
5. **Access.** Both repositories are in this project now. Still to do: give the CI the secrets the market snap needs (`STORE_LOGIN`, and the token the nightly job uses to open pin-bump PRs).

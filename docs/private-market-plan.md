# Moving the market server to a private repository

A plan, not a build. Written 2026-12-23 against `main` at `d6cc0f3`, at Ken's ask: **put the market server code in a separate private repository, and keep the client (the game, `potluck-server` and the bots) buildable and testable without access to it.** Nothing is moved, and no repository is made, until Ken picks from [Decisions for Ken](#decisions-for-ken).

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
LinuxGroove/<market repo>     (private)            the market service, its snap, its CI
    potluck/                  git submodule, pinned to a public potluck commit
    crates/...                share-service, split later (see the kit section)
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
| **S4. Cut the public repo** | Delete `crates/share-service`, `deploy/market`, `packaging/potluck-market`, `tools/forgejo.sh`; drop the dev-dependency, the workspace member, the `market` CI job and the market leg of `snap.yml`; move the market's `CLAUDE.md` bullets (leave one short paragraph and a link saying the server is private); trim `README.md`, `docs/hosting.md` and `docs/tutorials/` where they tell people to run the market. Remove the in-process fallback from the tests. Lock-file shrinks (axum, tokio-postgres, deadpool, rusty-s3 and others leave the client's build) | A fresh clone with nothing else builds and tests; the site workflow still copies the market's public pages | half a day |
| **S5. Drift watch** | Nightly and pin-bump workflows (tier 3) | One bump PR merged by itself | half a day |
| **S6. Clean up** | A check of the public history for committed secrets (see below); a note in this repo's `CLAUDE.md` for threads about the two-repository workflow | | an hour |

Roughly **1 to 1.5 weeks of one thread's time**, mostly S1. Opus at medium effort suits S1 and S2; the rest is mechanical. The one thing only Ken can do is S0 and the go-ahead at S3.

### Working across two repositories afterwards

- A change to the wire (a new endpoint, a new field, a different pass) is **a pull request in each repository**: contract first (`docs/market-api.md`, public), then the market, then the client, with the market deployed before a client release depends on it, as game-server is today. The client's `PROTOCOL` is unaffected.
- Threads working on the market need the private repository added to the project; threads on the client need nothing new.
- The private repo's `CLAUDE.md` says it **must not** copy public files in; it uses the submodule.

## History, licence and secrets

- **The public history keeps the market code.** The market has been in this repository since PR #1, and forks and clones have it. Moving it makes new work private; it doesn't take back what's been published, and rewriting public history (to purge it) would break every PR link, fork and tag, so this plan doesn't. If Ken wants the old code *gone*, that's a separate, much bigger decision.
- **Secrets:** S6 searches the public history for anything that ever looked like a token (`git log -S` for the key names the market's config and snap use: `relay.token`, `GAME_SERVER_KEY`, Forgejo and S3 credentials, console links). Anything found is rotated, whether or not it was live.
- **Licence:** the whole repository is AGPL-3.0-or-later (switched 2026-11-30). LinuxGroove holds the copyright (Drew, Kaden and Ken, "The LinuxGroove team"), so it can release the moved code under another licence from here on. Code already published stays AGPL for whoever has it. The private repo's licence is decision 2.

## How this fits the creation kit

The creation-kit plan (game-ideas PR #43, `infrastructure/creation-kit.md`) and this one **overlap and partly conflict.**

| The kit plan says | This plan means | Conflict? |
|---|---|---|
| K5 moves `share-service` (minus the fleet) into **`ck-market`, a crate of the public `LinuxGroove/creation-kit` repo** (AGPL), and `potluck-share` becomes `ck-market` plus Potluck's profile and its fleet, console and server modules *in the Potluck repository* | The market server is private; the client must build without it | **Yes.** As written, K5 would publish the market server again, in the kit, and keep Potluck's fleet and console in the public Potluck repo |
| Each game gets its own market and snap from one codebase (`bell-market`, `sunstill-market`) | Fine with a private repo, as long as that repo can hold more than Potluck's market | Only in naming: a repo called `potluck-market` is the wrong home for Dinner Bell's |
| K2 moves the check runner (`ck-format`) out of `checks.rs`; K3 gives game and market one module registry | The checks and `MODULES` list are the server's copy of what the client knows | No, but order matters: `checks.rs` is in the move, so K2 should land on the private side |
| The younger-player rules live only in the kit, with tests, so no market can be looser | They'd live in a private repo | A little: other games' client repos can't read the policy. All markets live in the one private repo, so it stays enforced; the *client* half of the rules stays public |
| `ck-market-client`, `ck-format`, `ck-check`, `ck-runtime`, `ck-text`, `ck-net`, `ck-test`, `ck-bridge` | All client-side or format code | No. These stay public |

**Recommendation (decision 1).** Do this split first, and make the private repository the home of **every** game's market, not just Potluck's: call it something like `LinuxGroove/creation-market` and let K5 become "inside the private repo, split `potluck-share` into an `ck-market` library crate and Potluck's profile". The public kit keeps everything but the market service (`ck-market-client` included), so the kit's plan loses one crate and gains a private dependency of its *own consumers' markets*, not of any game. Dinner Bell's `bell-market` is a second binary in that repo, with the kit pinned by tag like any game. The alternative is to leave `ck-market` public and keep only Potluck-specific modules (fleet, console, schedule, servers, worlds, arcade, saves, shop, video) private, which is less to move but leaves the sign-in, accounts, moderation, checks and public API open to read, which is probably what Ken wants hidden.

**Sequencing.** The kit's K1 and `potluck#195` (the draft that pins the kit) don't touch the market, so they go on. K2 rewrites `checks.rs`, so pause K2 until S2 has landed (or run it in the private repo). K5 changes as above. If Ken would rather keep the kit's K5 as written, say so, and this plan shrinks to the Potluck-specific modules; the cut is the same, but the private repo is much smaller.

## Decisions for Ken

1. **What the private repo is.** One repository for **every game's market** (recommended; name it `creation-market` or similar, and K5 of the kit lands there), or a repository just for Potluck's (`potluck-market`) with the kit's K5 reworked, or keep `ck-market` public and make only the Potluck-specific parts private.
2. **Its licence.** Keep AGPL-3.0-or-later in a private repo (nothing changes, nothing is owed unless someone else gets the binary), or all rights reserved. Recommend all rights reserved for new code, with the base creations and the client unchanged.
3. **The public history.** Leave it (recommended), or ask for the market's history to be purged from the public repository, which breaks links and forks.
4. **`docs/creator-terms.md`.** It's a draft, shown on the market's pages. Recommend its source of truth moves to the private repo (the market embeds it) and the public repo keeps a short note, since it needs a lawyer before anything is charged.
5. **Access.** Add the new repository to this project so threads can work on it, and give the CI the secrets the market snap needs (`STORE_LOGIN`, and the token the nightly job uses to open pin-bump PRs).

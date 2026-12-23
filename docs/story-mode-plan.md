# Story mode: status and how it meets the creator platform

A full account of the story-mode work: what is built today, what remains, and how it
lines up with the creator platform plan (`docs/creator-platform.md`, pull request #212).
Written 22 December 2026. No code changes — planning only.

---

## 1. The idea

A story campaign for Potluck, inspired by Minecraft Story Mode but distinct:
open-world exploration, a tutorial onboarding town ("Luck of the Pot Town"),
NPC side-quests found on quest boards, animated ground arrows guiding the player
to story NPCs (toggleable in Settings), and seven upgradable stats powered by XP
earned from activities.

The seven stats:

| Stat | Flavor name | Grows by |
|---|---|---|
| STR | Might | fighting, digging |
| DEX | Agility | movement challenges, dodging |
| CON | Vitality | surviving hits, cooking |
| INT | Intellect | crafting, puzzles |
| WIS | Spirit | exploring, finding secrets |
| CHA | Presence | trading, talking |
| LCK | Luck | chance events, rare finds |

---

## 2. What is implemented

Branch `story-mode`, rebased onto `main` (73eb8e8), two commits:

- `6f89b44` — the full spec document (`docs/story-mode.md`)
- `568546e` — engine + first creation

All of the following builds and passes its checks:
`cargo build -p potluck` clean;
`potluck-server --typecheck=luck-of-the-pot` clean;
`potluck-server --test=luck-of-the-pot` 3 of 3 cases pass.

### Engine (Rust)

| Piece | File(s) | Notes |
|---|---|---|
| Goals with a place and a spread | `crates/potluck/src/goals.rs`, `script.rs` | `Goal.at: Option<(Vec3, f32)>` (position + radius), serde-default so old saves load; Luau parsing accepts `at`/`spread` in `world.goals` |
| Ground arrow trail | `crates/potluck/src/story.rs` (new), registered in `main.rs` as `story::draw` | Golden chevrons laid on the ground from the player to the open goal, following both ends as either moves |
| Arrow settings toggle | `settings.rs` (`story_arrows`), `ui.rs` (`Act::StoryArrows`), `map.rs` (cycling button, `story_arrow_name`) | "Main story only" (default) / "All quests" / "Off", on the map settings screen |
| Wire + versions | `net.rs` (`PROTOCOL` 89), world module 0.54 in `script.rs` `MODULES`, `checks.rs`, `potluck.toml` `needs`, `potluck.d.luau`, `docs/api.md` changelog | A new `Goal` field bumps world's version; PROTOCOL went 88→89 |
| Type defs and guide | `creations/types/potluck.d.luau`, `docs/api.md` | `world.goals` entries documented with `at`/`spread`, 0.54 changelog entry |
| BASE registration | `creations.rs` | `"luck-of-the-pot" + "test.luau"` appended to the embedded BASE list |

### The creation (`creations/luck-of-the-pot/`)

- `potluck.toml` — requires `@potluck/world@0.54`, `@potluck/ui@0.5`.
- `main.luau` (~250 lines):
  - STORY beat list, chained with `after`: arrive → get the letter → speak with
    Master Ellin → dig → carry → craft → cook → trade.
  - `world.goals` places each beat on the map (`at`), so arrows guide the player.
  - `advance(p, id)` records progress in `store` and calls `world.achieve`.
  - Master Ellin and the Posted board are spawned creature kinds; talking is `ui.ask`
    dialogue; the board sets errands watched by a `settle()` watcher, paying coins and XP.
  - Level-ups grant stat points allocated across the seven stats; totals live in `store`.
  - `block_broken` counts digs toward the "dig" beat; `player_joined` advances "arrive".
- `test.luau` — three cases: arrival (letter + Ellin present), speaking with Ellin
  opens the dig beat, the coins meter shows and errands pay.

### Deliberately left out of this branch

- `creations/ledger/` and `docs/economy.md` — separate economy work, committed on
  its own `economy` branch (commit `5b3671c`), not part of story mode.

### Known test-suite notes

- `cargo test -p potluck`: everything relevant passes. Failures elsewhere are
  environmental (share-service tests need PostgreSQL, not installed here) or
  flaky-under-load tests that pass in isolation.
- Story mode's own checks (build, typecheck, its 3 tests, the type-checker test
  over BASE) are green.

---

## 3. What is not implemented yet

From the spec, in rough order of when each becomes buildable:

1. **Acts beyond the tutorial** — the full six-act campaign, its towns and NPCs,
   dialogue trees beyond the tutorial beats.
2. **Guild quest boards in other towns** — repeatable side-quest tiers
   (bronze/silver/gold), refresh timers, reputation with each guild.
3. **Profession XP hooks** — block-event hooks beyond digging so each stat grows
   from its intended activity (see the table in section 1).
4. **Wild events on timers** — ambient happenings between towns that hand out
   XP and pull players toward story beats.
5. **Arrow behavior refinements** — "off after Act 1's first guided walk" nuance,
   arrows for every party member, off-screen edge indicators.
6. **Visual verification** — `--shot` / `--demo` passes over the arrows and the
   tutorial flow, and layout checks at every screen size.
7. **Stats/XP progression tuning** — curve per stat, caps, respec, what a high
   stat actually changes in the world.

---

## 4. How story mode meets the creator platform

Pull request #212 (`claude/project-thread-t7tm51`) builds the whole creator
platform: `@potluck/hud`, `@potluck/stage`, `@potluck/saves`, `@potluck/shop`,
Discover, the Arcade, parties, video creators. Story mode predates it and a few
of its choices are the opposite of what the platform now enables. The plan here
is to rebuild story mode **on** the platform, not beside it.

### 4.1 The conflicts, and what changes

| Story mode today | Conflict | What it becomes |
|---|---|---|
| Progress + 7 stats in per-creation `store` (64 KB per world) | `@potluck/saves` keeps progress **per player, per game, following them between copies and rounds** (C3). Per-world store dies when a round ends — exactly the trap the platform plan names. | Beats, coins, XP and the seven stats move to `@potluck/saves`, keyed per player. Store keeps only per-world throwaway state. |
| Objective text via `ui.show`/`ui.meter`/`ui.ask` | The platform replaces these with `@potluck/hud` levels 2–3 (C1): own screens, bindings, rings, custom layouts; the "3 shared meters" limit is called out as a gap being closed. | Objective banner as a bound text piece; coins and XP as a bar/ring bound to saves-backed values; the stat-allocation screen and errand board as level-3 own screens (`hud.open`), with pad navigation for free. |
| Ground arrows drawn by the engine (`story.rs`) + a Settings toggle | Screen ownership now belongs to the game; the platform's player-comfort rules ("Use Potluck's HUD") and `hud.map` pieces make per-game arrows a maker concern, not an engine Settings entry. | Arrows become part of the game's own HUD (a map/goal piece). The engine `story.rs` and the Settings toggle are retired once parity is reached. |
| `Luck of the Pot` runs as a creation inside a normal world | The platform's target form is a **game**: own HUD, camera, music, title card, results, Arcade hosting. Workshop's New game even includes a **"story walk"** starting shape (C4). | Rebuilt as a proper game with `main = "world.toml"` packaging, Arcade-ready. |
| No title card, default camera, game soundtrack | `@potluck/stage` (C2) provides a title card, camera views, layered music, world look. | Title card per act, results card at act end, one or two slow-blend camera moments, calm/chase/victory music layers. |

### 4.2 The version collision

PR #212 takes `PROTOCOL` 88→89 and world→0.54 — **the same versions story-mode
took in its rebase**. The two branches conflict directly. Resolution:

- Rebase `story-mode` onto `claude/project-thread-t7tm51` (or wait for #212 to
  merge into `main`, which is cleaner), keep the higher of each version, and
  re-bump (`PROTOCOL` 90, world 0.55) if story mode lands after.
- `Goal.at`/`spread` survives: the platform plan doesn't touch goals. Re-verify
  `luck-of-the-pot`'s tests and the BASE type-checker test after the rebase.

### 4.3 Roadmap alignment — the order to do it in

The platform's own staging (C0→C4, D0→D5, S1→S2) dictates what story mode can
build on. Tracking it rather than landing early on primitives that will be
replaced:

| Step | Story mode work | Depends on |
|---|---|---|
| S0 | Rebase story-mode onto #212; resolve PROTOCOL/world-version collision | #212 merged (or rebase on the branch) |
| S1 | Rebuild the presentation on `@potluck/hud`: objective banner, coins/XP bars, stat screen, errand board as own screens | C1 (`@potluck/hud` levels 2–3) |
| S2 | Retire the engine arrows + Settings toggle; arrows as the game's own HUD/map piece with goal `at`/`spread` data | C1 |
| S3 | Signature: title card per act, results card, slow-blend camera moments, layered music | C2 (`@potluck/stage`) |
| S4 | Move beats, coins, XP and the seven stats to `@potluck/saves` — progress follows the player | C3 (`@potluck/saves`) |
| S5 | Publish as a game (Arcade-ready); shape the campaign code into the Workshop's "story walk" starting shape so other makers begin a story game from it | C3 + D3 (Arcade hosting); C4 for the starting shape |
| S6 | Hold it to the platform's proof bar (see 4.4) throughout | — |

Realistic landing point for the full conversion: **C3**, with C0/C1 groundwork early.
The remaining spec items in section 3 (acts 2–6, guild boards, profession XP,
wild events) slot in after S4, when progress is portable and screens are owned.

### 4.4 The bar to hold it to

The plan's proof is "four screenshots that look like four different games." A
story game can't be a G1 proof game (those are by Kaden and Drew on ordinary
accounts), but it should meet the same requirements wherever they overlap:

- replaces several HUD parts (objective, coins, XP, map guidance);
- at least one screen of its own (stat allocation, errand board);
- progress that follows the player (`@potluck/saves`);
- works fully on a pad;
- passes the same fits-at-every-screen-size checks menus run (`ui/fits.rs` style);
- remixable: the seven-stat/XP system generic and liftable — "being readable is
  the edge", so someone can Look inside and take it with credit.

### 4.5 Dev-bridge friendliness

The platform's rule: a new part isn't finished until a helper can use it, test it
and see the result. Story mode's tutorial flow is a natural `play` tool scenario —
once C1's `play` and `hud_preview` bridge tools land, add ready-made requests for
"walk the tutorial and report where the arrows or beats break".

---

## 5. Summary

- **Built:** goal places + engine ground arrows + Settings toggle (world 0.54,
  PROTOCOL 89), the tutorial town creation with beat chain, errands, coins/XP and
  the seven stats, and its three passing tests — all on branch `story-mode`.
- **Missing:** acts 2–6, other towns' guild boards, side-quest tiers, profession
  XP hooks, wild events, arrow polish, visual and layout verification, stat tuning.
- **Next, and how it meets the new plan:** rebase onto #212, then rebuild on
  `@potluck/hud` (C1), `@potluck/stage` (C2) and `@potluck/saves` (C3), retire the
  engine arrows for the game's own HUD, publish as an Arcade game and hand the
  campaign scaffolding over as the "story walk" starting shape (C4).

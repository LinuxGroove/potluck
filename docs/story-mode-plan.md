# Story mode: status and how it meets the creator platform

A full account of the story-mode work: what is built today, what remains, and how it
lines up with the creator platform that pull request #212 merged into `main`
(`docs/creator-platform.md`, `docs/market-discovery.md`, `docs/menu-system.md`).
First written 22 December 2026; revised 23 December 2026 for Ken's asks: stories
that players **publish on the market** (each with the **seed** that makes its world),
a **Stories** tab in Discover next to Games and Worlds, and Potluck's own story as a
**top-level menu item** that teaches the whole game. No code changes: planning only.

---

## 1. The idea

A story campaign for Potluck, inspired by Minecraft Story Mode but distinct:
open-world exploration, a tutorial onboarding town ("Luck of the Pot Town"),
NPC side-quests found on quest boards, animated ground arrows guiding the player
to story NPCs (toggleable in Settings), and seven upgradable stats powered by XP
earned from activities.

Two things are now true at once, and the plan keeps them apart:

1. **Potluck's own story** is built in, sits on the title menu, and walks a new player
   through everything in the game (section 6).
2. **A story is a kind of thing on the market**: anyone can make one, publish it with
   the seed that starts it, and players find it under Stories (sections 4 and 5).
   Potluck's own story uses the same format, so it is also the reference to Look
   inside and Remix.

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

Branch `story-mode`, two commits on top of an older `main` (73eb8e8):

- `6f89b44`: the full spec document (`docs/story-mode.md`)
- `568546e`: engine + first creation

All of the following builds and passes its checks on that base:
`cargo build -p potluck` clean;
`potluck-server --typecheck=luck-of-the-pot` clean;
`potluck-server --test=luck-of-the-pot` 3 of 3 cases pass.

### Engine (Rust)

| Piece | File(s) | Notes |
|---|---|---|
| Goals with a place and a spread | `crates/potluck/src/goals.rs`, `script.rs` | `Goal.at: Option<(Vec3, f32)>` (position + radius), serde-default so old saves load; Luau parsing accepts `at`/`spread` in `world.goals` |
| Ground arrow trail | `crates/potluck/src/story.rs` (new), registered in `main.rs` as `story::draw` | Golden chevrons laid on the ground from the player to the open goal, following both ends as either moves |
| Arrow settings toggle | `settings.rs` (`story_arrows`), `ui.rs` (`Act::StoryArrows`), `map.rs` (cycling button, `story_arrow_name`) | "Main story only" (default) / "All quests" / "Off", on the map settings screen |
| Wire + versions | `net.rs` (`PROTOCOL` 89), world module 0.54 in `script.rs` `MODULES`, `checks.rs`, `potluck.toml` `needs`, `potluck.d.luau`, `docs/api.md` changelog | **Both numbers are now taken on `main`** (see 3.2) |
| Type defs and guide | `creations/types/potluck.d.luau`, `docs/api.md` | `world.goals` entries documented with `at`/`spread` |
| BASE registration | `creations.rs` | `"luck-of-the-pot" + "test.luau"` appended to the embedded BASE list |

### The creation (`creations/luck-of-the-pot/`)

- `potluck.toml`: requires `@potluck/world@0.54`, `@potluck/ui@0.5`.
- `main.luau` (~250 lines):
  - STORY beat list, chained with `after`: arrive, get the letter, speak with
    Master Ellin, dig, carry, craft, cook, trade.
  - `world.goals` places each beat on the map (`at`), so arrows guide the player.
  - `advance(p, id)` records progress in `store` and calls `world.achieve`.
  - Master Ellin and the Posted board are spawned creature kinds; talking is `ui.ask`
    dialogue; the board sets errands watched by a `settle()` watcher, paying coins and XP.
  - Level-ups grant stat points allocated across the seven stats; totals live in `store`.
  - `block_broken` counts digs toward the "dig" beat; `player_joined` advances "arrive".
- `test.luau`: three cases: arrival (letter + Ellin present), speaking with
  Ellin opens the dig beat, the coins meter shows and errands pay.

### Deliberately left out of this branch

- `creations/ledger/` and `docs/economy.md`: separate economy work, on its own
  `economy` branch (commit `5b3671c`), not part of story mode.

### Known test-suite notes

- Failures elsewhere in `cargo test -p potluck` are environmental (share-service tests
  need PostgreSQL, not installed here) or flaky under load and pass in isolation.

---

## 3. What changed under it: what #212 already put on `main`

Story mode was written before the platform and assumed pieces that did not exist yet.
Pull request #212 merged all of them (`main` at 7562abb, `PROTOCOL` 89). That changes
the plan in three ways.

### 3.1 Nothing is waiting on the platform any more

The old order waited for C1 (hud), C2 (stage) and C3 (saves). They are in `main`
as modules `hud 0.1`, `stage 0.1`, `saves 0.1` and `shop 0.1` (see `MODULES` in
`script.rs`), along with Discover, the Arcade, parties and the menu foundations (U0,
U1: the new title and the glossary). Story mode can be rebuilt on them straight away.

### 3.2 The version collision is real, and decided

#212 took `PROTOCOL` 89 and world module 0.54, **the same numbers story mode took
for `Goal.at`**. On `main`, `Goal` still has no `at` or `spread`. Resolution:

- Rebase `story-mode` onto `main` (not onto #212's old branch: it is merged).
- Keep `main`'s 89 and 0.54, and re-bump for story mode's own change: **`PROTOCOL` 90,
  world 0.55**, in `net.rs`, `script.rs` `MODULES`, `checks.rs` (the market's copy),
  `potluck.toml` `needs`, `potluck.d.luau` and the `docs/api.md` change list.
- `creations/luck-of-the-pot` moves from `@potluck/world@0.54` to 0.55.
- Re-run the BASE type-checker test and `luck-of-the-pot`'s three cases after the
  rebase. Also check that a market which has not been updated can still serve older
  games (markets and servers must update cleanly, Ken's rule for #212; the update
  notes live in `docs/hosting.md`, "Updating to the creator platform").

### 3.3 The conflicts between old story mode and the platform

| Story mode today | Conflict | What it becomes |
|---|---|---|
| Progress + 7 stats in per-creation `store` (64 KB per world) | `@potluck/saves` keeps progress per player, per game, following them between copies and rounds. Store dies with the world. | Beats, coins, XP, stats and the codex (section 6.3) stay in the story world's own store, but **keyed by player name** instead of one shared set (as XP and pockets already are), so each person in a co-op story has their own. No `@potluck/saves`: a story always runs on the host's computer (4.3), and saves are for games on our servers. |
| Objective text via `ui.show`/`ui.meter`/`ui.ask` | `@potluck/hud` levels 2 and 3 replace these: own screens, bindings, custom layouts. | Objective banner as a bound text piece; coins and XP as bars bound to the player's values; the stat screen, journal and errand board as own screens (`hud.open`), pad navigation included. |
| Ground arrows drawn by the engine (`story.rs`) + a Settings toggle | Screen ownership now belongs to the game; arrows are a maker concern. | The arrow becomes a HUD or map piece of the story. Check `potluck-hud`'s `KINDS` first: if no goal-pointer piece exists, add one there (the market checks pieces too) before retiring `story.rs` and the Settings entry. Until parity, the engine arrows stay. |
| `Luck of the Pot` is a creation in an ordinary world | The platform's target is a packaged **game** with its own HUD, camera, music, title card and results. | A packaged **story** (section 4), a sibling of game and world. |
| Default camera and soundtrack | `@potluck/stage` gives a title card, camera views, layered music, a world look. | Title card per act, results card at act end, a slow-blend camera moment or two, calm/chase/victory music layers. |

---

## 4. Stories as a thing you can publish

### 4.1 What a story is

A **story** is a world package (like a shared world or game) with a fixed starting
point and a path through it. Three things set it apart:

| | World | Game | **Story** |
|---|---|---|---|
| Starts from | its seed and saved blocks | fresh every time, same seed | **its seed, every player's own copy**, same start |
| Who keeps progress | the world's host | boards only | **the story world's host's copy, one set per player in it** |
| Blocks the player changes | kept in the world | thrown away | **kept in that player's own story world** (My worlds), so a built house stays, except in protected places |
| Where it runs | anywhere | our servers or a host | **always the player's own computer**; friends join them there |
| Shape of play | wander and build | rounds | **chapters, a journal and goals with places** |

A story is neither of the others, so it gets a kind of its own, `story`, beside `world`
and `game`. The code that already treats world and game packages alike
(`Manifest::is_world` in `creations.rs`, the same test in the market's `checks.rs`, the
size caps `MAX_WORLD_SIZE`) learns the third word; nothing else about packaging changes.

### 4.2 The seed is part of the story

Ken's ask: every story carries the seed, so players start from the same place the maker
wrote it for. The package already has a home for it: `world.toml` is a `worlds::Plan`
with `seed`, `start`, `start_biome`, `time_start`, `danger` and the creations it needs.
A story uses those as they are:

- `seed` is **required**, and sets the new copy's seed when a player begins
  (`worlds::unpack` already does this for a world).
- `start` (where the player appears) or `start_biome` (so `worldcfg::find_start` picks
  the nearest land of that biome) must be given, so the first minute is the one the
  maker saw. Shown on the page as "Starts in the same world every time".
- **Pin the generator version.** `world::GEN` is bumped whenever what a seed makes
  changes (CLAUDE.md), and a story with towns and goals placed on the map would silently
  break. `Plan` gets a `generator` field, filled in when the story is shared. Beginning a
  story whose `generator` is older than the game's offers the plain choices: play anyway (goals
  may sit in the wrong place), or play the version that matches (not possible for the
  game; so the market marks the story "needs an update" and tells its maker). A test
  makes the official story's start and every goal reachable at the current `GEN`.
- **Prefer building from the seed to hand-placed blocks.** A story's towns are best
  laid out by its own creation at the start, from the seed, with the `fits` checks the
  Villagers and Old Greens already use, so a small generator bump does not move them.
  The package may also carry blocks (the existing up to 1.5 MB, `MAX_WORLD_SIZE`) for
  anything a maker built by hand.

The `[story]` table in `potluck.toml` carries only what the page and the checks need
(never a second copy of the seed):

```toml
kind = "story"
main = "world.toml"

[story]
chapters = 6
minutes = 180        # a rough length, shown on the page
players = [1, 4]     # co-op with friends is host + guests, as worlds are
gen = 7              # world::GEN at the time it was shared

themes = ["cozy"]
[game]
genres = ["roleplay", "coop"]
pad = true
```

### 4.3 Playing a story

- **Begin** makes a kept world from the story's `Plan` (`worlds::unpack` already does
  this for a world: a new `Kept` with the seed, fetching its creations) marked
  `Kept.story = CODE`. It appears in **My worlds** with the story's cover and name, and
  is also what **Continue** returns to.
- **Every player's story world is their own** (decided by Ken, 2026-12-23): unique to
  that person, on their own computer, made from the story's seed. Blocks they place or
  break, and their pockets, are kept in it like any kept world, so a house they build
  stays. **Journal, stats, coins, XP and the codex are kept in that world by player
  name** (the store pattern XP and pockets already use), not in `@potluck/saves`.
- **Some places can't be broken.** Inside certain towns and at story-specific places
  nothing changes: the story marks them with `arena.area(key, {min, max, rule = "all"})`
  (`@potluck/arena`: nothing in it can change, and the story builds it again each start
  because areas aren't saved) and, for single blocks like a vault door, `world.drops`
  level 9 as the Lost Workshops do. A story draws the line itself, and the market
  check (4.4) only wants the places to be given by area, never by hoping a player
  won't.
- **Always local, friends join the host.** A story never starts on a LinuxGroove
  server or in the Arcade. To play with others the owner hosts their story world from
  their own computer, with the tools that exist (host for friends on the LAN, or Share
  this world from home with a code, and a party: `Net::share_from_home`). Friends join
  **their** world: it has the owner's seed, blocks and story state.
- **Co-op guests have no copy of their own in it.** A guest's story data (their
  stats, journal and ledger) is kept **in the host's world under the guest's name**,
  and comes back when they rejoin that world. A guest who wants a story of their own
  begins it separately, in their own My worlds, and the two never mix. A late guest
  gets a catch-up scene from the guild master (spec section 3.3), and act progress
  that is the world's (a town rebuilt, a boss beaten) belongs to the host.
- **Start over** (from the story's page, or by deleting the world in My worlds) makes
  a fresh world from the seed after a confirm in the one dialog. There is nothing
  else to clear.

### 4.4 Publishing a story

From the game, using what exists:

1. **Workshop, New story.** The platform's New game list has a "story walk" starting
   shape (C4). It becomes **New story**: a starter that uses the story kit (4.6), with
   the seed picker from New world (a number or any words, `seed_of`) and its preview.
2. **Make it.** The maker places goals with `world.goals` (`at`, `spread`), writes
   scenes with the kit, and tests with `test.luau`.
3. **Share as a story.** The Change page's **Share it on the market** (today
   `Screen::PublishWorld`: as a world or as a game) gets a third choice, **as a
   story**. `worlds::package` writes `world.toml` (seed, start, `gen`, wanted creations)
   and any blocks, and the market checks it like a game: listing checklist, cover photo,
   genres, themes, review for all ages.

Market checks for a story, added to `checks.rs` (keep in step with the game's own
`Manifest`): kind and `main` agree; `world.toml` has a `seed` and a start; at least three
goals with a place (`at`) or an equivalent journal beat; every creation it wants is
shared and loadable by others (as worlds already require); a title card (`@potluck/stage`);
pad support stated; chapters 1 to 30; no free-typed player text (the platform's rule for
game screens); no story data stored anywhere but the world's own store, and no
request for a LinuxGroove copy (stories never run on our servers). The listing checklist in the Workshop says what is missing.

### 4.5 Where stories sit among the market's existing parts

- **Creator rules hold:** a story's screens replace the HUD only through `@potluck/hud`,
  keep the Menu button, and never ask for an account, code, PIN or money.
- **Ages:** a story is checked for all ages like a game before young players see it.
- **Boards and numbers:** plays, favorites and thumbs count as for games; "players this
  week" counts people who began it. A **chapter-reached** number replaces "round length"
  in the maker's numbers page, which is what tells a maker where players give up.
- **Remix and Look inside:** the whole story is readable and remixable; the license
  line is shown as for every creation.
- **Seeds are not secrets.** Players can read the seed in Look inside. That is fine.

### 4.6 The story kit

Most of the existing `luck-of-the-pot` is not the tutorial; it is a reusable engine:
the beat graph, dialogue, errand boards, the seven-stat screen, XP and the codex. It
moves into a **pack** creation, `creations/story-kit` (a creation whose users name it in
`[uses]`, the way world 0.50 already allows), so the official story and any maker's
story share it, each with its own acts. The kit is the "seven-stat/XP system generic and
liftable" the platform asks for ("being readable is the edge"). It adds no new API
module at first; `@potluck/world`, `hud` and `stage` are enough.

---

## 4.7 What the market needs (for potluck-market)

The game side is on `story-mode` (public repo). The market lives in the private
`LinuxGroove/potluck-market` repo and needs, in this order:

1. **Kind.** Add `story` to the kinds that count as worlds: `Toml::is_world` accepts
   `"world" | "game" | "story"` when `main = "world.toml"`, and `max size` uses
   `MAX_WORLD_SIZE` for it (the game's `creations.rs` does the same).
2. **Modules.** `MODULES`: `@potluck/world` is now **0.55** (a goal's `at` and `spread`).
   Keep the rest as the game's `script.rs` says.
3. **`world.toml` check for a story.** `seed` is required. `generator` (a number, the
   game's `world::GEN`, 7 today) is required and must not be above the newest the market
   knows. A story ships **no** `world/N.txt` blocks and no `store.json`; refuse them.
   Cheats and mode are the game's to force, so the market doesn't need to check them.
   `creations` (market codes) are checked as for a world.
4. **Listing.** A story's tile has `play: "story"` (as `"world"` and `"round"` are set
   today). `/api/search?tab=play&kind=story` returns stories, and `kind=story` is what
   the game's new **Stories** tab asks for. Discover's rows and trending treat it like a
   world. The kinds list the front page returns may include `["story", "Stories"]` as a genre.
5. **Pages.** The market's creation page and the website's list show the seed's
   generator, chapters and minutes (from `[story]` in potluck.toml, all optional) and a
   "Begin the story" link (`potluck://c/CODE`).
6. **Same rules as other worlds:** all-ages review, remixes allowed by default (Ken,
   2026-12-23), younger players' sharing by code only, boards none (a story has no boards,
   shop or money).
7. **Public API.** `/api/public/*` lists reviewed stories like other things.

If this changes, update this section and message the market thread.

## 5. Discover: a Stories tab

Discover's Play side today has the tabs Home, Games, Worlds, Friends, Search (`PLAY` in
`discover.rs`). Stories get their own, between Worlds and Friends:

| Tab | Shows |
|---|---|
| Home | Continue, friends, then rows (a **Stories** row appears once it has four things, like every row) |
| Games | rounds |
| Worlds | places others run |
| **Stories** | **market stories, Potluck's own story first** |
| Friends | what friends are playing |
| Search | codes, addresses, text search |

- **Tiles** say **Story** in the kind chip. Where a game says "players now", a story
  says "chapters" and a length ("6 chapters, about 3 hours"). Thumbs percent, Favorite,
  maker, pad icon and badges (Official, New, Staff pick) are as for every tile.
- **Page** (`Screen::GamePage`, one layout for every kind): big **Begin** (or
  **Continue**, with the chapter you reached), **Play with friends** (host + friends,
  as Host for friends on games), Favorite, thumbs, chapter list (titles only, no
  spoilers beyond them), "Starts in the same world every time", cover and screenshots,
  maker with Follow, **Look inside**, **Remix**, "made with" things, remixes, report.
  A story the player has begun shows the chapter reached and when it was last played, read from their own story world on this computer.
- **Rows** from the same `/api/discover` and `/api/search`: Trending stories, New and
  rising, Staff picks, From makers you follow, Top rated, "Story to play with friends",
  and genre rows when the catalog is large. While fewer than about 30 exist, one grid
  with genre chips, as the plan already does for games.
- **Market:** `discover.rs` gives `play: "story"` for kind `story` (today it is
  `"world"`, `"round"` or empty) and `kind=story` filters. The web front page gets the
  same tab, and the website's snapshot (`tools/market_snapshot.py`) builds a page per
  story with the same all-ages rule. **Make and collect** is unchanged: a story is
  something to play, not something to add.
- **Workshop** lists stories in its type filter (All, Games, Worlds, **Stories**,
  Creatures, ...), with the listing checklist and the chapter-reached numbers.
- **Younger players** see only all-ages stories, and only friends they have approved.
- **Controller:** nothing new: the tab is another page of the same focus grid
  (LB and RB), with `ui/fits.rs` getting the tab and the page at its thirteen sizes.
- **Old games and clients:** the market serves stories only to games that send the new
  version, as it does for other new kinds, so nobody's menu shows a tile it can't
  open; the web shows them to everyone.

---

## 6. Potluck's own story: a top-level menu item

### 6.1 The title line

`title_items` in `ui.rs` is now: Continue, Play, Make and collect, My worlds, Social,
Workshop, Settings, Quit. The new line goes second:

| Line | Right-hand note | Opens |
|---|---|---|
| Continue | last world, story or game | straight in (hidden until there is something to go back to) |
| **Story** | "Begin" or "Chapter 3: The Lantern Road" | the official story: Begin (new world from the story's seed) or Continue; a small page with **Start over**, **Play with friends** and a "How to play" line |
| Play, Make and collect, ... | unchanged | |

That makes nine lines with Continue, which is the limit for an open-air list (menu-system
rule 1), and eight until the player has anything to continue. `ui/fits.rs` gets the new
Title at its thirteen sizes. **Story** is the glossary's word for "a campaign with a seed
and a journal, progress per player"; the glossary in `docs/menu-system.md` gets its row
(Say: Story; Don't say: Campaign, Adventure). "Stories" is the Discover tab's name.

- **First run** keeps its order (birthday, link, name, look), then lands on the title with
  **Story focused** for a player with no worlds. The existing first-world choice
  (`Act::QuickWorld`: survival or creative) stays one line below it, so nobody who just
  wants to build is stopped.
- **Pause** gets a Journal line while in a story (the story's own screen), inside the
  8-line limit by moving something to This world.
- **Offline:** the story is built in. No market, no network and online turned off must
  all still play it (the rule every game here follows).

### 6.2 What it is: it teaches the whole game

An immersive campaign whose job is that, by the end, a player has met and used
**every item, creature, mob, vehicle, block family and system in Potluck** without a
wall of text. Setting and tone are the spec's (`story-mode.md`, section 2): the newest
guest at a potluck, the Closed Pantry that hoards recipes, and sharing as the counter-power.

| Act | Place | Teaches |
|---|---|---|
| 1. Luck of the Pot Town | the starting meadow (the built tutorial) | moving, digging, pockets and the backpack, the crafting grid and Workbench, cooking, trading with beads, the map, goals, chat |
| 2. Hearth and Field | farms and villages | farming and seasons, animals (Woolly, Hens, Goats, Bees, Alpacas, Ponies), food and brewing, the Furnaces and pot, Villagers' jobs, building basics (doors, beds, fences, signs, panes) |
| 3. Down Below | caves, ores, the Diggings | mining and tool levels, ore, Furnaces, anvil, Gnome Diggings, Crystal Grottos, Workshops, circuits, Storage and chests, light |
| 4. The Wild Road | biomes and the sea | hostile and night creatures and how danger works, Armor, shields, bows and spears, fishing and boats, Rails and carts, the hot air balloon, riding (ponies, sea turtles, the Phoenix), the Weather and seasons |
| 5. The Long Dusk | the second place | mirrors, evensteel, the Hush, Far Ruins, the Moon bell parts and the Gloam's stair |
| 6. The Open Pot | the Green and the Closed Pantry's keep | the finale and its three keepers; **sharing**: Look inside, Tweak, Remix, share a creation, join a friend, host a world |

- **Meeting things in the story, not in a list.** A creature, vehicle or item is
  introduced by someone who needs it: a goat to milk before the feast, a cart to ride to
  the quarry, a balloon to cross the gap. The first use of each is a **beat with a goal
  place** (an arrow, if the player wants one), a line of dialogue and a reward of XP.
- **The Pantry Ledger (the codex).** A screen of the story's own (`hud.open`, level 3)
  that fills as the player meets or uses things: items, creatures and mobs, vehicles,
  blocks and stations, each with its picture, a line, and where it was met. It reads
  from the same data the field guide on the website is made from (`site.rs`), so it never
  drifts. A completed section pays XP; a complete ledger is a relic for the Curator.
- **Coverage is a test, not a hope.** `story_covers_everything` walks the base game's
  items (`items::ITEMS` and what base creations make), creature kinds, rideables and
  stations and fails on any that is neither in an act's "meet" list nor marked
  `optional = "reason"` in the story's own data, so a new creature added to Potluck
  forces a decision about where the story introduces it.
- **Always open** (spec principle): the world never locks; beats wait, side quests,
  building and farming do not.
- **Same format as any story.** The built-in one is a `story` package, embedded the way
  base creations are (`BASE` in `creations.rs`, in the group that runs only when asked,
  like the mini games, so ordinary worlds never run it), and its tile in Discover is
  badged Official. It is CC BY 4.0 like the base creations. Reading and remixing it is how
  makers learn to write their own.

### 6.3 Progress, stats and the seven attributes

Unchanged from the spec (`story-mode.md`, sections 4 and 7): seven stats from level
points, professions from play, respec at the Mirror of Intent. Only the storage changes:
the story world's store, one entry per player name (it is 64 KB for the world, with a few
players: compact journal codes, stats a few numbers), and the codex is a bitset by item and creature id kept by name (ids can
move; names don't, as pockets already do).

### 6.4 Camera, sound and the first minute

Per the platform's comfort rules: slow blends only, no shake, roll or zoom; the player's
settings always win. Title card per act, a results card at each act's end (skippable,
never delays Leave), music layered calm, danger and win from the existing soundtrack
plus a few new cues, a story look for the sky. The first minute in the story is a
screenshot-and-demo pass on the p16g3 (`--shot` with `--screen=` and `--demo`), not a
guess.

---

## 7. What is not implemented yet

1. **The story format**: the `story` kind (`creations.rs`, `checks.rs`), `Plan.generator`,
   `Kept.story`, begin/continue/start over, the market checks.
2. **Discover and the market**: the Stories tab, tile and page, `play: "story"`,
   `kind=story`, web and website pages, Workshop filter and listing checklist, the
   chapter-reached numbers.
3. **The official story's menu line**, first-run focus, Journal in Pause.
4. **Acts 2 to 6** and their towns and NPCs, dialogue beyond the tutorial, the Pantry Ledger.
5. **Guild quest boards in other towns**: repeatable tiers (bronze, silver, gold), refresh
   timers, reputation.
6. **Profession XP hooks** beyond digging, so each stat grows from its activity.
7. **Wild events on timers** between towns.
8. **Arrow refinements**: "off after Act 1's first guided walk", arrows for party
   members, off-screen edge indicators; retire the engine arrows for a HUD piece.
9. **Visual verification**: `--shot` and `--demo` over arrows, the first minute, the
   Ledger and the Stories tab; `ui/fits.rs` cases at every size.
10. **Stat curve tuning**: per stat, caps, respec, what a high stat changes.

---

## 8. Order of work

The platform no longer gates anything. Each step is a pull request that stands alone
and keeps `main` working.

| Step | Work | Notes |
|---|---|---|
| **S0** | Rebase `story-mode` onto `main`; `PROTOCOL` 90, world 0.55; re-run the checks (3.2) | Needed first; the branch does not merge today |
| **S1** | Presentation on `@potluck/hud` and `stage`: objective banner, coins/XP bars, stat screen and errand board as own screens, title and results cards, progress by player name in the world's store | Moves `luck-of-the-pot` off `ui.*` and `store` |
| **S2** | The `story` kind, seed and `generator` in `Plan`, `Kept.story`, Begin/Continue/Start over, market checks, share as a story | Market deploys first (hosting.md order) |
| **S3** | Official story's title line, its page, first-run focus, Journal; Act 1 as a packaged story on the story kit | The first visible thing; `fits.rs` for Title |
| **S4** | Discover: Stories tab, tile, page, rows, web, website snapshot, Workshop filter and checklist | Shares the tile and page parts, so mostly data |
| **S5** | Workshop **New story**, the seed picker and preview, `story-kit` as a pack, a maker's guide in AGENTS.md pages and the dev bridge's `play` and `hud_preview` scenarios | "A part isn't finished until a helper can use it" |
| **S6** | Acts 2 to 6, the Pantry Ledger, the coverage test, guild boards, profession XP, wild events | The long part; tune with the average bot of each act's tests |
| **S7** | Retire `story.rs` and the Settings arrow toggle once the HUD piece has parity; screenshot pass on the p16g3; stat tuning | |

**The bar to hold it to** is the platform's: "four screenshots that look like four
different games". The official story must replace several HUD parts (objective, coins,
XP, guidance), have screens of its own (stats, journal, ledger, errand board), keep
progress per player in the story world, work fully on a pad, pass the `fits.rs` checks at every
size, and be readable enough to remix. Any maker's story is held to the same list by the
market's listing checklist, which is the reason to have one.

### Decided (Ken, 2026-12-23)

- **Names:** the Discover tab is **Stories**; the title line is **Story**.
- **Blocks:** changes are kept in that player's own story world, unique to them, and
  they can invite others in. Some places, such as the insides of certain towns and
  story-specific locations, are unbreakable (4.3).
- **Co-op:** guests don't have saves of their own in a host's story: their data is kept
  with the host's world. They can still play their own story separately.
- **Where it runs:** a story always runs on the player's own computer. Inviting a friend
  or a party makes the player the host, on their system. No Arcade hosting, no
  LinuxGroove copies.
- **No cheats:** a story world always has cheats off (`Net.cheats` false, as a kept
  world's `cheats = false` does), so `/op`, `/gamemode`, `/tp`, `/kit` and the pause
  menu's mode choices are refused in every story, the built-in one included, and for
  guests too. The mode is the story's own (survival), locked.

### Also decided

- **Remix:** stories are remixable by default like creations (Ken, 2026-12-23); the official one is CC BY 4.0.

### Still open

- **Cheating at home:** because the host holds everyone's story data, a modified game
  could write itself a million coins. That is harmless here (no boards, no money, no
  shop), so stories offer none of those; a story that publishes boards would need the
  platform's rule that only our servers make real ones.

---

## 9. Summary

- **Built:** goal places, engine ground arrows and a Settings toggle, the tutorial town
  creation with its beat chain, errands, coins, XP and seven stats, three passing tests,
  on branch `story-mode`, which now collides with `main`'s `PROTOCOL` 89 and world 0.54.
- **Decided:** a story is a published kind of thing with the seed in its package and
  the generator version pinned; Discover gets a Stories tab; Potluck's own story is a
  built-in title line that teaches every item, creature, vehicle and system, in the same
  format and with a coverage test.
- **Next:** S0, rebase and re-bump to 90 and 0.55; then S1 and S2, and the visible
  parts, the title line and the Stories tab, in S3 and S4.

# Potluck: Story Mode — Full Specification

**Status:** Draft spec. **Target:** a story-driven campaign mode shipped as a game-kind world on the market (`worlds::Plan`'s `game`), built almost entirely with the existing creation API plus a thin layer of engine support where noted.

## 1. Vision

Potluck: Story Mode is an open-world RPG campaign — the game's systems (breaking, building, crafting, taming, trading, creations, multiplayer) taught and framed through an unfolding story, in the spirit of Minecraft: Story Mode but distinctly Potluck: no cutscene rails, no lose-the-world stakes-by-conversation. You play **the newest potluck guest** in a land where every block is a recipe somebody wrote, and the story is about what happens when someone tries to lock the pot.

Core promises:

- **The story teaches.** Every system in Potluck — controls, inventory, crafting, the backpack, the workbench, taming, trading, creations, boards, remixing, multiplayer — is introduced as a quest, never a wall of text.
- **Always open.** The world never locks. Story beats wait; side quests, building, exploring and farming don't.
- **Guilds everywhere.** Every town has an adventurers' guild with a quest board; the guild network is the hub of side content.
- **Arrows when you want them.** Main-story objective arrows animate on the ground from wherever you are to where the story wants you; toggleable in Settings.
- **Character growth that touches real mechanics.** Seven stats level and visibly change how you play.

## 2. Setting & tone

- **The land:** the endless world from `wild.rs`, seeded fresh per playthrough (fixed default seed for handcrafted town placement, overridable). The 384×384 starting island region is reshaped by the campaign's own creations into a settled countryside.
- **Tone:** warm, a little daft, occasionally spooky. Chatter-style NPC lines reuse `behaviours.rs` speech style. Conflicts are about communities, craft and who gets to decide what the world is made of — never about killing a dark lord with a bigger sword.
- **Antagonist pressure rather than villain fights:** an order called **the Closed Pantry** believes the world is better when recipes are hoarded and locked. Their actions corrupt behaviours, lock creations, seal doors and (later) curse regions. The player's counter-power is literally sharing: remixing, gifting, teaching.

## 3. Campaign architecture

### 3.1 Three layers

1. **Story acts (main quest):** ~6 acts, written as a dependency graph of beats, not a linear list. Most acts have required beats plus optional ones that unlock extra scenes, companions and endings.
2. **Guild quests (side content):** procedurally seeded from templates per guild, refreshed daily per town, tiered by the player's guild rank. Repeatable.
3. **Life skills (professions):** mining, lumberjacking, smithing/smelting, cooking, farming, taming, trading, building, creating. XP from ordinary play (`§7.2`); each profession has ranks that gate some quests and market goods.

### 3.2 Delivery mechanism

The campaign ships as a **game-kind creation** (`Manifest::is_world`, `Kept.game`): fresh world each run, boards preserved. Internally:

- One orchestrator creation (`story.main`, `side = "world"`) holding the beat graph, flags, journal, reputation and arrow state in `@potluck/store`.
- Per-town creation(s) carrying NPC spawns, guild boards, dialogue trees and town-specific ambient scripts.
- Companion and creature creations reusing `creatures.rs` bodies with `model.rs` Blockbench bodies.
- Chapters unlock via `game.set`/knobs so the market's type checker and tests can validate each town's scripts independently (`--test`, `--typecheck` per folder).

### 3.3 Persistence & multiplayer

- As a `Kept.game`, fresh-start semantics are inherent; the **campaign journal** (flags, act, journal entries) lives in `Store` (64 KB cap → journal text is compact codes, human-readable via the journal UI).
- **Shared play:** hosts run the campaign; guests get journal mirroring. Act progress is host-owned; personal stats, professions and reputation are per-player (`§7`). Guests who join late get a catch-up scene ("the guild master explains") so story beats remain playable for a group.

## 4. Player character & stats

### 4.1 The seven attributes

| Stat | Drives (engine mapping) |
|---|---|
| **Might (MIG)** | Melee damage (+6% per point past 8), carrying capacity (+2 pocket stacks per 5 points, survival `Slots`), knockback, break-speed bonus with heavy tools (pickaxe, axe) |
| **Agility (AGI)** | Move/sprint speed (+1.5%/pt), jump height (+0.5%/pt), bow & thrown-item accuracy and draw speed, evasion (chance an enemy swing whiffs, capped 35%) |
| **Vitality (VIT)** | Max hearts (+1 per 2 pts over base 10), poison/hunger-resist, fall damage reduction, sprint stamina pool |
| **Intellect (INT)** | Spell/potion potency, `@potluck/world` interaction bonuses, crafting-yield chance (+1 bonus craft item per 15 pts, roll), enchant-style upgrades |
| **Spirit (SPR)** | Healing given/received, curse resistance, companion morale and tame success, perception of hidden things (sees sealed Pantry marks faintly) |
| **Presence (PRE)** | Dialogue options unlocked, trade prices (±1% per pt), crowd quests, hireling wages discount, chance NPCs volunteer hints |
| **Luck (LCK)** | Critical-hit chance (base 5%, +0.4%/pt), rare drop rates, wild-event frequency (§6.5), reroll token accrual |

- Start at 8 across the board; **+1 point per level**, no caps at first (soft cap 40: points cost 2 beyond 20). Respec once per act at any guild's **Mirror of Intent** (a placed block creation).
- Derived values are computed in the stats creation and applied through allowed API surface (damage via combat creations, speed/jump via `player` interactions, hearts via `world.pockets`-style hooks — see §9 for the engine additions needed).

### 4.2 Levels & XP

- Character levels 1–60. XP sources, all visible in the journal ("why you leveled"):
  - Quests: main beat 200–2000 by act; guild quest 25–150 by tier; profession quests scale.
  - Ordinary life: mining/smelling/crafting/taming/trading/harvesting give small XP (throttled per activity per day so grinding isn't optimal: diminishing returns after ~30 min/activity/day, refreshed at dawn).
  - First-time discoveries (new biome, new block type mined, new recipe learned, new creature catalogued) — flat bonus, encourages open play.
  - Building: XP for structures the world later "adopts" (NPCs walk past and admire; building-use triggers).
- Level-up moment: heartbeat chime, particle ring, the journal opens a "you feel stronger" card, stat point prompt (defer-able).

## 5. The world & towns

- **Luck of the Pot Town** (spawn): a hamlet at the island's heart — starter cottage, shared workshop (crafting stations), the First Pot tavern, Millie's farm plot, the Guild Hall of the Open Hand (the beginners' guild), a notice board, a market square of stalls, a dock.
- **Eight to twelve further settlements** across biomes, each with a guild hall, quest board, inn (rest/save point), trade stalls and 4–8 named NPC residents: e.g. Saltwallow (marsh/cypress, moss-and-fish economy), Cinderfold (badlands edge, kilns and dyes), Timberrest (pine woods, logging camp), Highheath (mountains, climbing and survey quests), Blossomside (grove town, festivals), Deepvein (underground door to old workings), Tidewatch (harbor, coral diving), Murkmire Outpost (frontier, spooky act-5 content).
- Towns grow: buildings the player helps raise during quests become persistent props; a town's prosperity meter (fed by quests, trade and buildings) unlocks better board tiers and shop stock.
- Guilds share one network: **The Adventurers' Fellowship**, with ranks (Greenhorn → Journeyman → Pathfinder → Warden → Loremaster → Guildmaster-elect) gating quest tiers and granting perks (fast travel via waypoint stones — `waypoints.rs`, board refresh, discounted wagons).

## 6. Core systems

### 6.1 Quest board

- A placed board block; aim + Use opens the board screen (reuses `Screen::Panel` with a richer layout — §9). Columns: **Town requests**, **Fellowship contracts**, **Odd jobs**, **Profession tasks**.
- Cards show giver, reward (coins, items, XP, reputation), distance hint (approximate compass direction, precise only with WIS ≥ 14 or a bought map), expiry, and prerequisites.
- Accept up to 5 active guild quests; abandon freely (small reputation dip, never story-blocking).
- Boards are hand-seeded per town at world gen from the quest-template library; template packs are creations so the community can add boards later (flagged all-ages-checked integration).

### 6.2 Dialogue

- Radial/tree dialogue (panel UI): topic list driven by flags, PRE, profession ranks and pending quests. Voice-free; typewriter text with portrait cards drawn in the game's pixel style.
- Options are tagged: `[Persuade — PRE 12]`, `[Timberrest local]`, `[You've read the Old Ledger]`. Failed checks never block main story — they close alternate routes, better prices or extra lore.
- Every NPC has: a greeting rotation, a rumor pool (hints toward undiscovered quests/biomes), a gossip line reacting to recent world events (Pantries burned a bridge; blossom festival tomorrow).

### 6.3 Reputation & factions

- Town reputation (−500..+500): gates shop stock, housing discounts, quest tiers, endings. Sources: quests, gifts, festival participation, repairing after Pantry raids.
- Factions: The Fellowship (guilds), the Openhand Traders (economy), the Wardens (nature/rangers), the Closed Pantry (hostile), the Curators (neutral archivists, endgame). Faction standing shifts some board contents and two mid-story branch outcomes.

### 6.4 Journal

- Tab UI (pause screen): **Story** (current beats, completed with timestamps, ending tracker), **People** (met NPCs, relationship notes), **Places** (discovered towns/landmarks, map pins), **Skills** (stats, professions), **Codex** (creatures/blocks/recipes catalogued — ties into site field-guide style data), **Settings link** for arrows.

### 6.5 Wild events (Luck made visible)

- LCK-weighted random encounters while exploring: traveling merchant caravans, a lost lamb (escort micro-quest), star-falls (rare material), a curious creature that follows you home (free tame candidate), a Pantry scout (stealth-or-chat encounter). Frequency scales with LCK; a "Lucky!" tag appears on the event card.

### 6.6 Companions

- Up to 2 active companions (creatures with dialogue + combat support + a personal 3-beat arc each). Three recruitable early (act 2), two mid, one endgame. They comment on places, react to story choices, hold distinct combat roles (guardian/trickster/healer) driven by player stats.

### 6.7 Combat & danger

- Potluck-scale threat: creatures corrupted by Pantry meddling, sealed-recipe guardians (mini-bosses guarding locked creations), weather emergencies. Act bosses are **puzzles-with-fighting**: e.g. the Locksmith's vault fight where each phase is won by crafting the right key-block, not raw DPS.
- Death: respawn at last rest point (inn/waypoint), item pockets intact but a small coin drop (recoverable marker), VIT softens the penalty. Cooperative-friendly.

## 7. Professions (life skills)

| Profession | XP sources | Rank milestones (Novice/Apprentice/Adept/Expert/Master) |
|---|---|---|
| Mining | ore mined, geode finds | Deepvein access, vein-sense (WIS synergy), drill-mount quest |
| Woodcutting | trees felled, replanting bonus | Timberrest mill rights, rare-wood unlocks |
| Smithing | smelt/craft metal goods | Workbench-tier recipes, repair discount |
| Cooking | meals cooked, fed to NPCs/companions | Festival dishes, stat-food recipes |
| Farming | harvests, crop variety | Seed-vault access, greenhouse quest |
| Taming | tames, ridden journeys | Mount licenses, companion bond perks |
| Trading | stall sales, caravan runs | Own a stall, price haggling tiers (PRE synergy) |
| Building | adopted structures, town projects | Blueprint library, town-planner vote rights |
| Creating | using the creation/remix flow in-story | "Recipe writer" ranks: community-style sharing woven into the plot (see act 4) |

Each profession ties to at least one town, one named NPC mentor and one guild quest chain.

## 8. The story (acts & beats)

Approximately 20–30 hours main path; 60+ with side content. Branching kept honest: choices change *routes, scenes and two endings' flavor*, never lock core mechanics teaching.

### Act 1 — The Guest (Luck of the Pot Town)

Crash-landing invitation (a letter arrives via the Market's green arch — ties the campaign to the real market screen). Tutorial quest chain assigned by **Master Ellin, Guildmistress of the Open Hand**:

1. *Breaking Bread*: break blocks, gather, learn the HUD, eat at the tavern.
2. *Your Own Two Hands*: inventory/pockets, hotbar, stack management, backpack screen.
3. *The Shape of Things*: crafting grid, first tools, the shared workshop stations, the Workbench's Table (3×3).
4. *Fire and Smoke*: furnace/smelting, torch-making, first night defense with the townsfolk.
5. *Growing Things*: Millie's farm — planting, harvesting, feeding a creature, first tame.
6. *Word Gets Around*: the notice board, first odd job, meeting your first companion candidate (a moth-eaten golem called **Potsherd**).
7. **A Sealed Pot**: a Pantry agent seals the town's communal stew recipe into a locked creation; the guildmaster gives you your Adventurer's Mark. Speak to Ellin at the Guild Hall — **first arrow guidance sequence**.

### Act 2 — The Fellowship

- Travel (foot or bought mule) to two nearby towns; learn fast-travel waypoint stones; unlock the guild network, board tiers, profession mentors.
- Central problem emerges: sealed recipes cause "quiet famine" — behaviors go inert where creations are locked.
- Big beat: **The Crossroads Debate** — mass dialogue scene where presence/town reps determine allies.
- Recruit companions #1 (Fen, a Warden ranger) and #2 (Brack, a trader with a wagon).

### Act 3 — The Deep Repositories

- Underground arc: caves, old workings, crystal hollows; the Curators' archive of "everything ever made." Learn that recipes locked by the Pantry can be *unwritten* only by someone who can remake them from memory — building, mining, smithing knowledge becomes literal keys.
- Mini-boss: The Locksmith's Vault (phase-crafted keys). Choice: free the recipes publicly or return them to their makers (reputation splits, two flavor routes).

### Act 4 — The Written World

- The creation/remix/meta layer as plot: the Curators teach the player to author and share creations; community-style jams run in-fiction as festivals. Teaching quest: rewrite a broken creature's behavior, publish it, watch NPCs adopt it.
- Pantry counterstroke: a region-wide **Hush** (silenced behaviors, grayed flora). Play restores it region by region — open-world cleanup with companions' varied methods.

### Act 5 — The Long Winter / The Splinter

- The Pantry splinters: hardliners vs. a faction willing to trade. Branch: confront, negotiate (PRE-heavy route) or expose. Murkmire Outpost arc (spookiest content), a betrayal beat, a companion crisis.

### Act 6 — The Grand Potluck

- Endgame: organize the titular potluck — a server-sized festival where every town contributes a dish, a build and a song. Region restoration mini-sandbox; invite rival factions; final judgment scene where accumulated reputation, choices and companions shape one of **three endings** (The Open Table / The Careful Keepers / The Odd Companions) — same mechanics, different epilogues, unlockable New Game+ modifiers (stat presets, a Curator companion, hardmode Hush storms).

**Optional beats** sprinkled through: ghost-letters of the world's previous keeper, five hidden shrines, the truth of the First Pot, a fully romance-free but deep friendship arc per companion.

## 9. Guided arrows ("Wayfinding")

- **Behavior:** when the active main beat (or an accepted quest with `guided = true`) has a target entity/position, animated arrows are drawn on the ground along a path from the player to the target, updating continuously as the player (or target) moves. Style: soft pulsing chevrons in the player's chosen accent color, fading trail behind, respectful of terrain (path via simple A* over loaded columns, snapping to walkable ground).
- Appears only for guided objectives; a beat can be "unguided" (exploration) — the journal then offers a compass hint instead.
- **Settings:** `Story arrows: Always / Main story only / Off` (off by default only after the player completes Act 1's first guided walk; on by default before that).
- Implementation sketch: a `side = "player"` screen-creation-style renderer is insufficient for world-anchored drawing at this quality — **engine addition**: a lightweight `wayfinding` module (mesh ribbon above ground, ~200 quads max, updated at 4 Hz; `Team`/layer exempt from lighting). Alternatively implemented as a particle-driven creation if the API gains `world.line`/`world.marker` primitives; prefer the module for quality.

## 10. Engine additions required (kept small)

1. **Ground-arrow wayfinding renderer** (`§9`), off by default in vanilla, exposed to the campaign creation via a narrow host-owned channel (the campaign sets the target; the engine draws).
2. **Panel extensions** for rich quest-board/dialogue UI (multi-column list, portraits, tagged options) — or ship these as higher-fidelity variants of `Msg::Panel`.
3. **Stats hooks:** derived-stat plumbing (speed/hearts/damage modifiers) reachable from a designated campaign creation only (a `Trusted` flag on game-kind creations, since games already ship world rules).
4. Nothing else — boards, dialogue, storage, scripting all reuse the creation API (`Store`, `game.shared`, panels, creatures, items, UI).

## 11. Content inventory (initial)

- ~180 main-path beats across 6 acts; ~140 hand-written guild quests; ~60 template-generated odd jobs; 9 professions × 5 ranks; 11 towns; 24 named NPCs; 6 companions; 5 mini-bosses + 3 act set-pieces; ~40 new blocks/items via `made.rs`/`items.rs` creation manifests; ~3 hours original music stems routed through `music.rs`'s director (new "festival", "hush", "vault" moods).

## 12. Acceptance criteria

- Fresh install to finishing Act 1 without external docs; every vanilla mechanic covered by a beat.
- `--typecheck` and `--test` clean per creation folder; arrow rendering capped ≤ 1 ms/frame CPU; campaign total payload under the market's `MAX_WORLD_SIZE` by splitting per-town creations (fetched via `worlds::fetched`).
- All-ages-safe default; younger-player settings honored (no panels during restricted flows).
- Multiplayer: four guests can progress simultaneously; late-joining guest reaches current act without replaying beats.

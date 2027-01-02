# The creation API and its promise

Every creature, block and mini game in Potluck is a creation: Luau code that asks the game for what it needs through the API's modules. The API is the contract with everyone who makes something, so it's built to outlast any version of the game. This page is that contract: what each module is at now, what the limits are, and what we promise to keep.

`creations/AGENTS.md` is the how-to for each function (and goes into every remix); `creations/types/potluck.d.luau` has the types. This page is about versions and keeping things working.

## Modules

A creation asks for a module by name, and can name the version it was made for:

```luau
local world = require("@potluck/world@0.36")
local store = require("@potluck/store")      -- any version this game has
```

and lists what it needs in `potluck.toml`, which the market checks before sharing:

```toml
[needs]
world = "0.36"
store = "0.1"
```

| Module | Version | What |
|---|---|---|
| `@potluck/world` | 0.56 | Blocks (the game's and the creation's own, drawn in `potluck.toml`, still or moving, turning to face the way they're put down, with boxes that join their neighbors) and lights, items of its own (food, tools, weapons, armor and materials, with recipes, dishes for the cooking pot and relics with their stories), creatures (walking, flying or swimming, lighting what's around them, changing kind, behaviors that need no code, and bodies from Blockbench models), players, their health (and how fast it comes back), the blocks they carry and what's in their hand, tools that dig faster and how hard a block each reaches, what breaking a block gives, what they build and use (and use in hand on nothing), how much of a hurt reaches them, what they're seen wearing, their XP and charms, perks (night sight, higher jumps, breathing under water, slow falls, fire resistance, luck, speed), how fast they dig and how hard they hit, things shot and thrown, named spots, messages, the time of day, random numbers, timers, world events, things carried in 3D, the world's rules, the recipe book, goals (0.55: a goal's `at` and `spread` draw ground arrows to it), the kind of land somewhere, doors and beds, hitching creatures together, the Long Dusk (which place a spot is in, and sending players there and back), and creatures borrowed from creations it uses |
| `@potluck/tweak` | 0.1 | Knobs anyone can turn in Tweak without touching the code |
| `@potluck/game` | 0.3 | Boards of players' bests and counts, where a mini game's round is, who came as a party, and sending players on to other servers |
| `@potluck/store` | 0.1 | A creation's own saved data in a world, with a quota |
| `@potluck/saves` | 0.2 | What a game keeps for each player, which follows them to the next round, copy and version |
| `@potluck/shop` | 0.1 | Things players have for good in a game, which Potluck asks them about on a screen of its own |
| `@potluck/command` | 0.1 | Answering the creation's own commands with code, running commands by its rights, and its scores, tags and data |
| `@potluck/sky` | 0.2 | The weather (rain, storms, snow, fog and wind) and the season, the same on every game in the world, and lightning |
| `@potluck/power` | 0.1 | Loads on the Power creation's grids: a creation says a block somewhere wants watts (lights go last), and how many it was given a moment ago |
| `@potluck/portals` | 0.3 | The worlds a server of several worlds leads to, and sending a player to one (a Lobby's own design) |
| `@potluck/holo` | 0.2 | Glowing gates (Rift veil, Glyph arch, Voxel blocks) and titles (Rift, Glyph, Voxel, Graffiti with a plaque for a second line) drawn in the world, the same for everyone and saved with it, and a sign's lines |
| `@potluck/input` | 0.1 | Actions of its own, on pad buttons and keys players can move, while a player rides its creature or it has their controls |
| `@potluck/ui` | 0.8 | Lines on players' screens, meters beside the health bar, effect chips with a picture and a timer, taking the hotbar away for a game played with one thing in hand, hiding the map, and questions with choices, or a container's squares with the backpack beside |
| `@potluck/hud` | 0.1 | The player's screen as the game's own: turning off, moving or restyling each part of Potluck's HUD, pieces to build others from, tied to values, and whole screens with buttons that work on a pad |
| `@potluck/stage` | 0.1 | Everything else about how a game feels: where the camera stands, the colors of the sky, fog and light, its own music, what players wear, how they move, pushes and title cards |
| `@potluck/sound` | 0.3 | The game's sounds and the creation's own (made from numbers in `potluck.toml`), somewhere in the world or for one player, with subtitles |
| `@potluck/net` | 0.2 | Messages between a creation and its client half, a second file that runs on each player's own game for what only they see, reading that game's copy of the world |
| `@potluck/arena` | 0.3 | Mini games' areas, where the host decides what players may change, putting a map back as it was after a round, and keeping players in survival, creative or watching |
| `@potluck/test` | 0.19 | A creation's own tests, in `test.luau`: cases that play in a world of their own, with players made for the test, run by the dev bridge or `potluck-server --test` |

Every module planned for the API is here, and client halves read the world as well as hear their creation.

A creation's actions are part of `potluck.toml`, so the market and the game know them before it runs:

```toml
[actions.pat]
name = "Pat"
pad = "X"
keys = "F"
```

Versions belong to each module, never to the game. The game is `vYYYY.WW.MINOR` like every LinuxGroove game; a creation never names it.

## The promise

From a module's 1.0 on:

1. **A minor version only adds.** A creation made for `world 1.2` works with every `world 1.x` after it: nothing it uses is taken away, renamed or made to mean something else.
2. **Every major stays.** When `world 2.0` arrives, `world 1.x` keeps working as a layer over it, so a creation made in the first month still loads years later. A creation says which major it wants, and gets it.
3. **Deprecated isn't gone.** Something we'd rather creations stopped using keeps working. Its maker sees a note in Look inside, with what to use instead; players never see it.
4. **The limits are part of the API.** The numbers below only become more generous within a major. A creation that fits today fits tomorrow.
5. **Beta has no promise.** A beta module (`world 2.1-beta`) may change or go. Creations that need one can be shared by code or with friends, but not to Everyone, until it's stable.
6. **Bugs get fixed.** If a creation relies on something this page or AGENTS.md doesn't describe, a fix may change it. If a fix would break creations people play, we keep the old behavior for the creations that need the older version.

### Before 1.0

Every module is at 0.x while the API settles in the open beta. In 0.x we keep to the same rules as best we can (minor versions have only added so far), but a 0.x minor may still change something when it has to, and AGENTS.md says what changed. When a module reaches 1.0, creations made for its 0.x keep loading: 0 counts as a major of its own and stays, as rule 2 says.

## Limits

Each creation runs in its own sandbox. These are its limits, per creation, per world:

| Limit | Now |
|---|---|
| Memory | 32 MB |
| Its files | 384 KB in all (1.5 MB for a packed world), 128 KB a file and 64 files; AGENTS.md and the types Potluck puts in the folder don't count |
| Running its top level when it loads | 300 ms |
| Each tick (ten a second): its timers, world events and every creature's handlers together | 15 ms (when every creation together passes 25 ms in a tick, the rest still hear their events and timers, but their creatures' `tick` waits for the next tick and gets the time it missed added to `dt`) |
| Creatures at once | 64 |
| Kinds of creature | 24 (16 before 0.40) |
| A body | 64 boxes (a Blockbench model's cubes past 64 are left out), each up to 6 blocks a side and within 8 blocks of the creature's middle |
| Timers waiting at once | 64 |
| Arena areas (`arena.area`) | 64 in a world, each up to 1024 blocks a side; 400,000 changed blocks remembered; 262,144 blocks an `arena.fill` |
| Shortest timer | 0.1 s, the length of a tick |
| World event, input and message handlers (`world.on`, `input.on`, `net.on`) | 32 |
| Actions | 8, each on a pad button (A, X, Y, LB, RB, LT, RT or the d-pad) and a key (Space or a letter but W, A, S and D) |
| Lines on screens (`ui.show`) | 8 at once (different ids, meters among them), each up to 60 letters |
| Meters (`ui.meter`) | 3 on a screen, from every creation together |
| Effect chips (`ui.effect`) | 6 on a screen, from every creation together |
| Questions (`ui.ask`) | One waiting for each player; 64 waiting over every player; a title of 40 letters, text of 800 and 8 choices of 30. After a player closes one, the creation's questions to them get nil for 10 seconds, until they use one of its creatures or a block it hears `block_used` for |
| The screen (`@potluck/hud`) | 400 pieces, 24 standing on their own, 10 deep, 16 screens, 32 pictures of up to 64 pixels a side, and 64 values a player, each up to 4 KB. A creation that doesn't have the screen shows 3 pieces, up to 260 by 120 |
| Music of its own (`[tunes]`) | 8 tunes of up to 6 parts, 256 steps a part, a minute before one comes round, and 10 minutes counting every part of every tune |
| The stage (`@potluck/stage`) | A camera 2 to 40 blocks away (a fixed one within 96), speed 0.25 to 3 times, jumps up to 3 times as high and 5 before landing, gravity 0.2 to 3 times, pushes up to 40 blocks a second, titles of 40 letters with a line of 80 for up to 8 s |
| A player's progress (`@potluck/saves`) | 64 KB for each player in each game, as JSON; kept every 10 s while it changes, and as they leave |
| Things a game offers (`@potluck/shop`) | 20 in each game; a player is offered one every 10 s at most, and not for 30 s after saying no to it |
| Sounds | 10 a second; heard within 40 blocks |
| Blocks of its own (`[blocks]`) | 32 (16 before 0.23), each with up to 24 colors, pictures 8 to 64 pixels square and up to 16 boxes; 512 (768 and then 1024 earlier on 29 November 2026, 128 before) from every creation in a world together (a block that turns takes four), and as many pictures as the block atlas holds, which run out first |
| Items of its own (`[items]`) | 32, each with up to 24 colors and a picture 8 to 64 pixels square, a recipe of up to 6 things; 256 from every creation in a world together, and as many pictures as the block atlas holds |
| Sounds of its own (`[sounds]`) | 16, each up to 3 seconds, with up to 3 layers besides the first and 32 notes a layer |
| Things given or taken (`world.give`, `world.take`) | 64 at a time; a player's pockets hold 36 slots, of up to 99 of a block or one tool each |
| Hurting or healing (`world.hurt`, `world.heal`) | 20 at a time, a whole health bar, and only players in survival |
| Flying (`flies`, `creature:climb`) | -4 to 4 blocks a second, eased into; no higher than 24 blocks over the world's highest blocks |
| Swimming (`swims`, `creature:climb`) | -4 to 4 blocks a second, eased into; never out of the water |
| Digging speeds (`world.digging`) | 0 to 10 times as fast for each kind of block, every creation's multiplied and kept to that |
| Looking for blocks (`world.find_block`, `world.find_light`) | 16 blocks away |
| Block events (`block_placed`, `block_broken`, `block_used`) | 64 heard a tick; past 512 waiting, the rest are dropped |
| Messages to client halves (`net.send`) | 30 a second from a creation, 10 a second from each player's half; a topic of 32 letters and a value of 4 KB as JSON |
| A client half | 16 MB, 300 ms to load, and 4 ms of each frame on its player's game |
| Boards | 16, of 100 players each |
| Store | 64 KB, counted as JSON |
| XP (`world.reward`) | Up to 100 at once, to players in survival; each creation gives each player at most 120 at once and 4 a second after that |
| Haste and might (`world.haste`, `world.might`) | 0.25 to 4 times as usual from each creation, every creation's multiplied and kept to that |
| Charms (`world.charm`) | 4 on a thing, each named in 1 to 16 letters, on up to 64 kinds of thing a player |
| Things said | `world.say` 120 letters, a creature's `say` 80 |

A creation over a time limit stops with an error, and the world carries on. After about 30 errors close together it's paused, and Look inside says why.

What a creation can never do, at any version: read or write files, reach the network, see another creation's memory, load code from anything but its own files, shake, roll or zoom the player's camera, or put anything over the game's own menus. Its questions and screens always say whose they are and can always be closed, and a player can keep Potluck's own HUD.

## How creatures move

A creature that can move (a `speed` over 0) is animated from its body: there's nothing to write. One with arms and legs on both sides moves as a person does. For any other, the game goes by the words in each part's name, split at `_` (so `leg_front_left` is a leg):

| A part named | Moves |
|---|---|
| with `leg = true` and not one of the names below | A leg. Two take turns, four walk, trot and gallop, six or more ripple; a leg 0.25 blocks tall or more bends at the knee. Two with `back` in their names hop |
| `legs` (one slab for a whole side), with `leg = true` | Rocks, as a crab's do |
| `head`, `face` or `neck`, with `head = true` | The head parts look round, graze, and peck if there's a `beak` or `bill`; an `ear` twitches |
| `beak` or `bill`, on a two-legged body of a creature that `flies` | A bird: in the air its legs fold back under it and stop walking; on the ground it walks, pecks and bobs its head. Other fliers (bats, balloons, a griffin's four legs) keep their legs as built |
| `wing` | Beats if it's flat or faces ahead, quickly when small and slowly, deeper and with pauses to glide, when the wings span 6 blocks or more; folded along the side, it flutters now and then |
| `tail` | Wags or swishes |
| `fin` (with `leg = true`) or `flipper` | Paddles, and its creature swims with a wiggle |
| `neck`, with `leg = true`, on a body with a `tail` | The whole body winds like an eel |
| `trail`, `weed`, or `arms` with `leg = true` | Waves underneath |
| `arm` with `leg = true` | Swings from its top |
| `claw` or `pincer` | Pinches |
| `wheel` | Turns |
| `jelly` or `bell` | The whole body wobbles |

Give each part a side by putting it left or right of the middle (`x`).

## Changes

### `@potluck/world`

- **0.38**: `world.absorb(player, points, seconds?)` (gold hearts that take hurts before health does: 0 to 20 points, two to a heart, for 1 to 600 seconds, 120 if not said; a smaller grant never shrinks what's there, 0 takes it away), `world.health(player)` (their health as the host counts it) and `world.effort(player)` (what they've exerted since you last asked, from sprinting, jumping, fighting, swimming and breaking blocks). The base Hunger creation uses them: food and saturation, healing that costs food, and starving that depends on the world's danger. A golden apple (made by Hunger) gives gold hearts.
- **0.41**: `world.break_block(player, at)` (breaks a block as the player would: it gives what `world.drops` says to a survival player's pockets), and `world.exert(player, amount)`, effort of a creation's own making (a vein miner's) that `world.effort` counts like the player's own, so Hunger charges for it. The Tools creation uses it.
- **0.45**: a fourth world rule, `world.rule("keep_inventory")`: players keep what they carry when they fall, on any danger. A world's settings file (`world.toml`) and a server's `server.toml` set it, and Lost packs reads it. `test.rule` takes it too. Nothing else changes.
- **holo 0.1** (new module, PROTOCOL 78): `holo.gate(key, spec)` and `holo.title(key, spec)` place a glowing gate or a title in the world, `holo.remove(key)`, `holo.clear()` and `holo.list()` take them away or list them, and `holo.sign(at, lines?)` reads a Sign block's lines (or writes them). Keys are your own (a creation can hold 256 in all); everyone sees them and the world saves them. See [portals.md](portals.md).
- **holo 0.2**: `holo.gate`'s spec takes `toward`, a position its front turns to face, at any angle (gates round a circle each face its middle; `facing` stays for quarter turns). Older games draw it at the nearest quarter. The Lobby stands its gates this way.
- **0.46**: `world.hurt(player, n, { from = position })` says where a blow came from, so the player is pushed away from it (a fall, fire or hunger, with no `from`, push nobody). Messages: PROTOCOL 75.
- **0.48**: seeds (any item whose name ends in "seeds") go into the ground with Place, not Interact, and creations hear `world.on("item_placed", fn(player, at, name))` with the block Place was pressed on. `creature:animate(name, seconds?, at?)` shows an attack (`"dive"`, `"claw"`, `"breathe"` with a stream of fire, `"slam"`). Messages: PROTOCOL 80.
- **0.49**: hitching creatures together. A kind says where it can be hitched with `hitch = { front = 1.1, back = -0.9 }` (offsets along its facing: `front` is where something pulls it, `back` where it pulls something). `self:hitch(other, {slack, rigid})` hitches a creature of this creation behind another and returns true, or false and why; `self:unhitch()`; `self:hitched()` returns the one that pulls it and the one hitched behind it. Players hitch across creations by crouching and pressing Interact on each in turn. Hitches hold up to 4 in a chain and 24 blocks apart. Messages: PROTOCOL 86.
- **0.54**: `world.get_creature(id)`, a creature's own table from its id, so code outside its handlers can read where it is, set its fields and call its methods. `world.holiday(name?)`, whether it's a holiday's time of year, so a game can dress up for it.
- **0.53**: `world.send(player, position, name, { facing = position })` says which way they look on arriving, and someone watching (`arena.mode` spectator) arrives exactly there, in the air if that is where it is.
- **0.52**: `world.carry(player, body)`, something carried in a player's hand, drawn in 3D from boxes.
- **0.51**: `world.sharing()`, true while the host has the share screen open.
- **0.50**: building on other creations. `[uses]` in potluck.toml names up to 8 by market code and version; their blocks and items are there by name, and `world.borrow(name, creature)` gives one of their creatures' looks and movement to make your own kind from. Their code never runs.
- **0.47**: a creature's body part can be a `flame` (`flame = true`, glows too): drawn as a soft, tapering tongue of fire with a texture that scrolls upward, taller and shorter and out of step with the flames beside it, never moving its base. With Reduce flashing on the flame holds steady. A flame part whose name contains `wing` flaps with the wing it belongs to. `world.strike(player, at, radius, power)` lands a blow for a player on every creature of another creation within `radius` blocks of `at`, up to 12, as that player's own hit would (a handler sees `power` as `shot.power`); a creation can strike 8 blows a tick. The base game gains birds (songbirds), hybrids (the batmare and the owlpig), the griffin and the Phoenix, with goals for finding, taming and riding the Phoenix. A creature's table has `facing`, a unit vector the way it's looking. Messages: PROTOCOL 76.
- **0.44**: `world.give(player, thing, n, { pockets = true })`: while a `block_broken` handler runs, what you give a survival player lies on the ground where the block was; with `pockets = true` it goes into their pockets instead (a tool that wore out turns into a Broken one in the same slot).  A creation's action with `always = true` in potluck.toml works whenever the player holds its button, with nothing riding or live (the Tools creation's vein miner). Messages: PROTOCOL 73.
- **0.42**: crafting grids. `world.recipes(station, list, options?)` takes more in each recipe: a `shape` (up to 3 rows of up to 3 letters, a space for an empty square) with a `key` from letters to names, `cut` (take exactly the names, not any wood's planks for "Planks") and `hand` (fits the backpack's 2 by 2 grid); and the options table's `block` makes the station a crafting grid that opens when a survival player uses that block. A shaped recipe is made by laying out exactly its squares (mirrored works too); one without a shape takes its `want` in any squares. `recipe_craft` gets a fourth argument, `used` (what was laid out, by name, for one making), once for each making when the player takes several at once, up to 64. The Workbench uses all of it: the table is a 3 by 3 grid, the backpack has a 2 by 2, and the list of things to pick from is gone. Table costs 4 planks (it was 6) to fit a 2 by 2, and a button 2 stone. Messages: PROTOCOL 71.
- **0.43**: `world.fell(at, side, logs, hurt?)`, fells a tree: the log blocks in `logs` (positions, at most 120, within 24 blocks of `at`, the stump's top) leave the world and fall together as one trunk, toppling the way `side` points (a vector along the ground), slowly at first, for everyone to watch. When it comes to rest each log lies as a block where it landed, and anyone it fell on is hurt `hurt` (once, up to 20). Returns false if nothing fell (no logs, or too many trees falling at once). The Timber creation uses it. Messages: PROTOCOL 72.
- **0.56**: `paddles` and `wades` for `world.creature`. A paddler (a duck) walks on land and rides low on the water's top, never bobbing, and walks out onto the bank; a wader (a crab) walks on the bottom under water and never floats up. Nothing else changes.
- **0.55**: a goal in `world.goals` takes `at` (a position) and `spread` (0 to 8): the goal's entry on the Goals screen leads ground arrows from the player to that block, on the ground, in the story's own style (story mode's guided walks; the arrows show only while the goal is open and undone, and Settings, Map turns them off). Messages: PROTOCOL 90.
- **0.40**: `clip` for `world.creature`, a clip its body plays once whenever a creature takes that kind's body (by `world.spawn` or `become`): for a body with arms and legs the baked KayKit clips, `"idle"`, `"hit"`, `"death"` and the rest of the humanoid set, and for one 3 blocks tall or more the big characters' set (`"slam"`, `"slash"`, `"stab"`, `"punch"`, `"kick"`, `"flex"`, `"transform"`, `"dodge"`, `"death"`), played at the body's own size. A name with no clip is ignored. A creation can now define 28 kinds of creature (16 before). The Gloam's three keepers use both, and the base game's creatures are otherwise as they were. Messages: PROTOCOL 64 (a creature's look carries its `clip`).
- **0.39**: `world.on("command", fn(player, name))`, a command the game hands to creations (`"home"`, from `/home`), and `world.may_travel(player)`, whether the world lets them travel by themselves (false where a server turned teleporting off, unless they're an op). The Hearths creation uses them.
- **0.37**: a made block that gives light (`light = true`) can say how bright it is (`brightness = 2`, 0.2 to 4, a lantern is 1) and what color (`tone = "#9ad0ff"`). The base game gains the Power creation: generators in four tiers, batteries, solar panels, lights, an electric furnace, heaters and sprinklers.
- **0.36**: `world.goals(list)`, `world.achieve(player, id)` and `world.achieved(player, id)`: goals like advancements. A creation lists goals (title, text, group, what comes `after`, XP), hands them out as players do them, and players see them on the Goals screen in the pause menu, with a chime and a note when one is done. A creation can make 64 blocks (32 before): the limits only loosen. A goal's `after` is another of the creation's goals, or another creation's as `creation/id` (the base goals are `goals/<id>`), so a creation can hang its goals on the base game's trail. Players open Goals with J, or from the pause menu.
- **0.35**: `floats` for `world.creature`: a boat. A floating creature swims, and rides the top of the water, ridden or not, settling to the surface gently with no bob. Nothing else changes.
- **0.34**: `world.perk(player, name, level?)`: perks for survival players, `"night_sight"` (the dark shows more), `"leap"` (jump higher), `"gills"` (breathe under water; players now have a breath bar and drown slowly without it), `"feather"` (fall slowly, no fall damage), `"fireproof"` (read by Fire and Ember Imps), `"luck"` (read by fishing, mining and the charms), `"stride"` (walk faster) and `"warm"` (read by Armor). Levels are 0 to 4; each creation sets its own and every creation's highest counts. Called without a level it returns that highest. Perks last until the creation sets 0, or stops. With ui 0.3's `ui.effect`, the Brewing pot has 25 brews and Charms 18 charms.
- **0.33**: The Long Dusk, a second place far past the wild where the sun never moves. `world.place(pos)` is `"home"` or `"dusk"`; `world.biome` there is `"glare"`, `"gold"`, `"gloaming"` or `"long_night"`; `world.daylight(pos)` takes a position, for the Long Dusk's standing sun; and `world.send(player, pos, name?)` sends a player somewhere at once, through the dark, as a waypoint does. The game's own blocks gain the Long Dusk's: dusk and gloam grass, rime, salt crust, duskstone and its bricks, glarestone, sunstone ore, starglass, nightglass, duskwood logs, leaves and planks, ember pods, lamp lilies and sunreed, with stairs, slabs and walls of duskstone and its bricks and stairs and slabs of duskwood. The base game's Long Dusk creation has mirrors there and back, evensteel tools and armor, glints, hushers and lanternbacks, and the base creations that build or bring creatures round players leave players in the Long Dusk alone.
- **0.32**: Doors, trapdoors and beds: every wood has a door and a trapdoor (`"Oak door"`, `"Pine trapdoor"`) and every color a bed (`"Red bed"`). `world.set_block` puts a door or a bed down whole (the door's upper half above it, the bed's head the way it faces) and taking away either half takes both. `world.is_open(pos)` and `world.set_open(pos, open)` read and change whether a door or trapdoor is open. A creature kind with `doors = true` opens shut doors it walks into and shuts them behind it. Players sleep in a bed at night and, once everyone is in bed, it's morning; they wake by the last bed they used. Hay and terracotta have stairs and slabs, for roofs. Wool, plaster and rugs come in the sixteen colors (`"Light blue wool"`, `"Pink plaster"`, `"Red rug"`), with a dye for each (`"Red dye"`, an item). The Villagers' houses have doors, beds and stair roofs.
- **0.31**: `swims` for `world.creature`: a swimmer has no gravity in water, wanders up and down as well as about, never swims out of it, and climbs no higher than its top (`creature:climb` works for swimmers); stranded, it sinks and flops, and ridden it keeps to the top. Thrown things can look like `"spores"`. The base game gains the sea and its rivers' creatures, which come where a player is near water: perch and trout in shallow water, mackerel in shoals and flounder in deep water (caught with a spear, a bow or a rod, and cooked in a furnace), sea turtles to ride, moon jellies that glow and sting at night, and snapjaw eels that hunt swimmers at night and underground; fishing catches the new fish by the water's depth, with junk (driftwood, which burns) and now and then treasure (ingots, crystal and two relics, a golden lure and a ship in a bottle). Three new wild creatures scale by danger: bogles, peat mounds that rise from soft ground on dark nights and keep away from light (a shovel breaks them fastest, and they leave peat, which burns long), puffcaps, cave mushrooms that keep their distance and throw spores (and cook into mushroom stew), and rockjaws, rocks in cave nooks that wake and bite when someone comes close (a pickaxe beats them, and they leave flint and sometimes ore). Two farm animals: ponies, which come to apples and carrots and take a saddle (a new item) once one trusts you, and alpacas in three coats, shorn for fleece for a hat and a poncho, which spit when hit. None of them gives meat.
- **0.30**: `world.biome(pos)` is the kind of land the world's seed makes at a place, by a name that stays the same: `"island"`, `"sea"`, `"beach"`, `"meadow"`, `"forest"`, `"birchwood"`, `"pinewood"`, `"snowfield"`, `"desert"`, `"savanna"`, `"marsh"`, `"mountain"`, `"maplewood"`, `"redwoods"`, `"badlands"`, `"flower_fields"` or `"heath"`, for land not made yet too. The base game's Villagers build their villages in the style of the land they stand on.
- **0.29**: `world.recipes(station, list)` tells the item guide (in a player's inventory) what a station makes: a list of `{ give, n, want = { Name = count }, note }`, the same table the creation crafts from, so the guide shows what makes and what uses each thing. Saying it again replaces the last. The guide's + makes a "Table" recipe for someone at a table: creations hear `world.on("recipe_fetch", fn(player, wants, at))` first (Storage brings what chests, crates and barrels within 8 blocks hold to that player's own pockets, never another player's), then on the next tick the creation that said the recipe hears `world.on("recipe_craft", fn(player, station, index))`, with the recipe's place in its list from 1. The Workbench, anvil, furnace, cooking pot and kiln tell the guide their recipes.
- **0.28**: a world has rules, `world.rule(name)`: whether fire spreads (`fire_spreads`), creatures change the world (`mob_griefing`) and players can hurt each other (`pvp`). A server sets them in its `server.toml` and a player for each world on its Change page; fire spreading and creatures changing the world are on, and pvp off, unless they say. Creations hear one player hit another by hand (`world.on("player_hit")`), and with pvp a player's shots hit other players, `landed` hearing which. The base game's Fire and Ember Imps follow the rules, Ranged's shots hurt players only with pvp, and it gains Sparring, which makes hits between players hurt by what's in hand where pvp is on.
- **0.27**: an item a creation makes can be a dish for the cooking pot: `cook` in its `[items.name]` is what a pot over a fire cooks it from, `makes` how many, and `card` something a cook must carry for the pot to offer it (`world.item(name).cook` and `.card` read them). The base game's cooking pot cooks them, a page of six at a time when there are more than eight dishes, and gains the Deep Kitchen, the buried feast hall of the island's first potluck, whose shelf holds recipe cards for glowcap soup, miner's pasty, honey carrots, feast pie and potluck stew, and sometimes the first potluck's menu, a relic for the Curator, and Music boxes, four boxes found among the lost places' prizes that play a tune when wound. A creature's body part can give light (`light`, 0 to 1, as bright as a lantern at 1), which games draw as a real light for the few nearest their player and `world.find_light` finds; Glimmerflies is the example, a glowing moth hatched from a cocoon found in gloom nests and crystal buds that follows its player and lights the dark.
- **0.26**: an item a creation makes can be a relic: `relic` in its `[items.name]` is its story, which `world.item(name).relic` reads. The base game gains the Curator, Hazel on the Green, who collects relics, tells their stories and gives XP and a gift for the first of each; relics of her own (old coins dug from the earth and found in old chests), Mining's (fossil shells in deep stone) the Gnome Diggings' (the brass compass, a gnome's teapot and a carved gnome) Gloom Hollow's gloom pearl, from hollows deep in the rock where gloomlings sleep by day, the Crystal Grottos' singing crystal, from geodes beside caves and grottos far down, which also give glimmer seeds that grow into glowing flowers, and the Lost Workshops' clockwork bird, from vaults underground that open when a player mends their broken wire and pulls the lever (Circuits now picks up wire and parts other creations put down when a part beside them is put down or used), the Moonsilver Vaults' star chart, from sealed sanctums far down that a sentinel core opens (with the moonblade and the moon crown, the best weapon and helmet there are), and the Mole Runs' lost ring, from the hoards in dens under the meadows' molehills.
- **0.25**: a creation makes items of its own in `potluck.toml` (`[items.name]`, with a kind, a picture and what that kind says: food fills, armor's slot, guard and warmth, a weapon's power, a tool's digging, and a recipe), and `world.item(name)` and `world.items()` read them. The base game's Hunger eats made food, Armor wears made armor, the wild creatures feel made weapons and the Workbench makes anything with a recipe. The Gnome Diggings (timbered tunnels in far hillsides with crates of prizes, torn maps to buried crates and a brass compass) is the first base creation to make items of its own.
- **0.24**: `world.wear(player, slot, thing)` says what every game draws a player wearing on their head, body, legs and feet and on their arm (nil for nothing); the base game's Armor says what each player in survival has on.
- **0.23**: `self:follow(points, speed?, more?)` sends a creature along a path of points with no gravity, gathering and losing speed gently and slowing by itself to stop at the end, and `self:following()` says how far it has left, how fast it's going and how many points are left; a kind's `steer = false` stops its rider steering it. `world.spawn` puts a creature where it says when that isn't in a solid block. A creation can make 32 blocks (16 before). The base game gains Rails and carts (rails that join around corners and up slopes by themselves, carts that roll along them, powered rails), pistons and note blocks in Circuits, and dispensers and chutes in Storage.
- **0.22**: players gain XP: `world.reward(player, xp)` gives a player in survival some (rate-limited for each creation), `world.xp(player)` is how much they have and their level, `world.spend_xp` spends it and `world.xp_for(level)` says what a level takes; the game shows it in a bar over the hotbar and says when they go up a level. `world.haste(player, share)` makes a player dig faster or slower and `world.might(player, share)` says how much harder they hit, for creations to read (each creation's share multiplies). `world.charm(player, item, charms)` and `world.charms(player, item)` keep named charms on a player's things, kept with the world. The base game gains Charms (a charm table that charms tools and weapons with XP and gloom dust), XP from mining, smelting, cooking, farming, raising animals, beating wild creatures and relighting Old Greens, and mending with XP at the anvil.
- **0.21**: `world.danger()` is the world's danger, Peaceful, Gentle (the default), Normal or Hard, which players set for each world and servers in `server.toml`; `world.on("player_fell", fn)` hears a player in survival hurt too badly, with where they fell. `self:throw(shot, landed?)` sends something flying from a creature, at a place or the way it aims, and its shots hit players (`landed` gets the player); shots can look like an `"ember"`. A kind's `home = "here"` makes each one's home where it's spawned. The game's items gain leather armor and what wild creatures leave: silk, leather, bristles, raw and cooked meat, embers, sentinel cores and gloom dust. The base game gains Cave Crawlers, Bramble Boars, Ember Imps, Stone Sentinels and Lost packs.
- **0.20**: the game's items gain seeds, berries, apples, baked potatoes, fried eggs, pumpkin and berry pies, bean and fish stews, porridge, honey, honey cake, a milk bucket and feathers. Farming grows potatoes, beans, pumpkins and berry bushes too, Hunger eats them all, Furnaces and campfires gains a cooking pot, and the new Hens, Goats and Bees creations give eggs and feathers, milk and honey. Woollies, hens and goats have young when two are fed.
- **0.19**: `world.shoot(player, shot, landed?)` sends an arrow, a stone or a spear flying the way a player aims; a creature it hits hears `hit(player, shot)` with it, and the creation hears where it landed. `world.aims(item)` makes Interact with a thing in hand always `item_used`, even at a block or a creature. The game's items gain a bow, arrows, a sling and a spear; the workbench makes them, and the new Bows, slings and spears creation shoots them. Gloomlings take a shot's power.
- **0.18**: `world.on("item_used", fn)` hears a player Interact with nothing in reach, with what's in their hand and the way they look; `world.guard(player, share)` is how much of every `world.hurt` reaches a player (creations' shares multiply), and `world.hurt`'s `guarded = false` is a hurt it doesn't touch. The game's items gain caps, helmets, coats, leggings and boots in wool, copper, iron and moonsilver, and a shield. The game's workbench makes wool and copper armor and shields, the anvil makes iron and moonsilver armor, and the new Armor creation puts them on.
- **0.17**: with an item in hand, Interact on water is heard as `block_used` with `"Water"` (it used to go through to the block behind, or nothing). The game's items gain shears, a bucket and a water bucket, a fishing rod, a watering can, a sickle, a hammer, raw fish and cooked fish. The game's workbench makes them, and the new Buckets and fishing creation fills buckets, pours them out and fishes.
- **0.16**: the game's items gain copper, iron and moonsilver pickaxes, axes, shovels and swords, and copper, iron and moonsilver hoes. The game's workbench makes copper tools and an anvil, and the anvil (the Tools creation's) makes iron and moonsilver ones and mends worn tools.
- **0.15**: blocks of a creation's own can turn (`turns = true`: they face north, east, south or west, the way the player looked when they put them down, with the top picture and boxes turned to match) and have boxes that join (`{ box = [...], joins = "east" }`: shown only when the block on that side is one of the same creation's). `world.facing(pos)` says which way one faces, and `world.set_block` takes the way to face; changing one turning block into another keeps it. The game's workbench gains Circuits.
- **Every version**, from 29 November 2026, in the evening: a world holds 512 blocks from creations, down from 768, which is the one limit this promise has tightened: the block atlas runs out of room for pictures at about 440, so no world could use more, and the game's own new building blocks took the rest. Those are the colors of concrete (`"Red concrete"`) and terracotta (`"Red terracotta"`), glass panes (`"Glass pane"`, `"Red stained glass pane"`) and `"Iron bars"`, a `"Ladder"` that players climb, banners in every color (`"Red banner"`), and a fence and fence gate for every wood (`"Birch fence"`, `"Fence gate"`, `"Birch fence gate"`); gates open and shut with Interact, and fences, panes and walls join their own kind whatever the wood or stone. There are signs players write on (`"Sign"`), and blocks that hold things players put on them: a `"Flower pot"` (a plant), an `"Item frame"` and a `"Shelf"`. `world.block` names them as any block; what's written or held on them isn't in the API yet, and `block_used` still comes when one is used. `world.recipes` takes up to 1024 recipes for a station, where it took 512.
- **Every version**, from 29 November 2026, later again: mahogany, cypress, plum and duskwood have doors and trapdoors too (`"Mahogany door"`, `"Duskwood trapdoor"`). A world holds 768 blocks from creations, where it held 1024 earlier that day, since the game's own doors took the rest; the block atlas fills well before either.
- **Every version**, from 29 November 2026, later that day: `world.biome` can say `"rainforest"`, `"swamp"`, `"blossom_grove"`, `"deep_ocean"` and `"coral_reef"`. The game's own blocks gain mahogany, cypress and plum logs, planks and leaves (plum's are blossom); vines, orchids, hanging moss, lily pads, mud and mud bricks, fallen petals and bluebells; kelp, sea grass, and coral and coral branches in four colors, which grow under the water and leave water behind when they're broken there (players and creatures swim through them as water, though `world.block` names them); slate bricks, polished slate, smooth sandstone, basalt bricks, snow bricks and mossy cobblestone; stairs and slabs of the new woods, and stairs, slabs and walls of the new stones; and stained glass, glazed tiles and candles in the sixteen colors (`"Red stained glass"`, `"Cyan glazed tile"`, `"Lime candle"`). The new woods got their doors later that day.
- **Every version**, from 29 November 2026: a world holds 1024 blocks from creations, where it held 128. The game's own blocks gain pine, maple, willow, palm and redwood logs, planks and leaves (with Birch planks); stone bricks, smooth stone, granite, marble, basalt, red sand, red sandstone and terracotta, some polished or in bricks; orange, yellow and pink flowers, lavender, heather, clover and two mushrooms; and stairs, slabs and walls of the stones and woods (`"Stone brick stairs"`, `"Pine slab"`, `"Marble wall"`), which `world.set_block` turns with `facing` as it does a creation's turning blocks. `world.biome` can say `"maplewood"`, `"redwoods"`, `"badlands"`, `"flower_fields"` and `"heath"`. Brickworks' Terracotta is the game's own now.
- **Every version**, from 27 November 2026: the world goes on past the island in every direction (to 30,000 blocks out) and down to bedrock at y = -128, where it stopped at the island's edge and y = 0. Land is made as players come near it, so far from everyone `world.block` says `"Air"` and `world.top` says where the ground will be; `world.set_block` there makes the land first. The island, 0 to 384 each way, is always there.
- **0.14**: moving blocks: a block of a creation's own can give `frames`, more pictures it shows in turn (up to 8 in all), and `speed`, how many a second (0.5 to 8). Players with the new Reduce flashing setting on see only the first. The game's items gain charcoal, flint, copper, iron, gold and moonsilver ingots, a flint and steel, bread and roasted carrots.
- **0.13**: `world.drops`, what breaking a block gives in survival (another thing, a number of them or a range, or nothing) and the level of tool it needs before it breaks; and `level` for `world.digging`, how hard a block a thing in hand reaches among the kinds it digs faster (0 to 9; creations' levels take the highest). A block that needs a better tool doesn't break, and the player is told what would.
- **0.12**: blocks of a creation's own, `[blocks.name]` in `potluck.toml`: pictures drawn in letters with a color for each, a shape (solid, see-through, a plant, or boxes in sixteenths), how hard it is to break, its kind, and light and glow. Every block function takes their names; a world keeps their ids for as long as it lasts, and sends them to everyone who joins.
- **0.11**: `world.model`, a Blockbench model (a `.bbmodel` in the creation's folder) as the list of boxes a body is, 16 pixels to a block, drawn with the model's texture (a part's `texture`; its `color` tints it), with `head`, `leg` and `glow` from its cubes' and groups' names; and `body = "file.bbmodel"` for `world.creature` as short for it. Creations may carry `.bbmodel` files.
- **0.10**: `behaviors` for `world.creature`, what a creature does with no code: `wander`, `follow_food`, `follow_when_used`, `flee_when_hit`, `hop_when_hit`, `chatter` and `sound`. They act before its own handlers, which have the last word.
- **0.9**: `flies` for `world.creature` and `creature:climb` (fliers with no gravity, easing into how fast they rise or sink, steered by riders in the air), `creature:on_ground` and `creature:become` (turn into another of the creation's kinds, keeping its fields, and still counting toward the `count` of the kind it came as). `world.spawn` puts a creature wider than a block that's set down beside a wall just clear of it.
- **0.8**: `world.held` (what's in a player's hand), `world.kind` (what a block is made of) and `world.digging` (a thing held breaks some kinds of block faster, 0 to 10 times; creations' speeds multiply). Tools and swords are things to hold, never put down: `world.set_block` with one is an error.
- **0.7**: `down_to` for `world.hurt`, the least health a hurt leaves (0 to 20).
- **0.6**: `world.healing`, how fast a player heals by themselves (0 to 4, 1 as usual; creations' rates multiply).
- **0.5**: `world.on` for `"block_placed"`, `"block_broken"` and `"block_used"`: a player put down, broke or used (Interact on) a block, with the player, the middle of the block and its name.
- **0.4**: `world.daytime` and `world.daylight` (the time of day), `world.find_light` (the nearest lantern, brazier, candle or other block that gives light), and `world.hurt` and `world.heal` for survival players' health. A client half has `daytime` and `daylight` too.
- **0.3**: `world.pockets`, `world.has`, `world.take` and `world.give`, for the blocks players carry in survival. Since the backpack came, players carry 36 slots rather than nine kinds, and `world.give` can give fewer than asked when they're nearly full. Its answer was always how many it gave.
- **0.2**: `world.after`, `world.every` and `world.cancel` (timers), and `world.on` for `"player_joined"` and `"player_left"`. A creation with no creatures can now run code every tick.
- **0.1**: the first version.

### `@potluck/sky`

- **0.2**: `sky.set_rainbow` and `sky.rainbow`: a rainbow standing on the ground where a creation says, drawn on every game and fading in and out over a few seconds. The base game gains Rainbows and the lucky pot.
- **0.1**: the first version: `sky.weather` and `sky.set_weather` (clear, cloudy, rain, storm, snow or fog, how heavy, the wind, and how long it takes to come in), `sky.season` and `sky.set_season`, and lightning with `sky.strike` and `sky.on("strike")`. The base game gains Weather and seasons, and Farming, Fire and Armor follow them.

### `@potluck/input`

- **0.1**: the first version: `[actions]` in `potluck.toml`, and `input.on`, `input.held`, `input.focus` and `input.focused`.

### `@potluck/net`

- **0.1**: the first version: `client` in `potluck.toml` for a client half, and `net.send` and `net.on` in both halves, with `net.me` in the client half. A client half has `ui.show` and `ui.hide`, `sound.play` and `play_for`, and `world`'s timers, `time`, `random` and `spot` (and from world 0.4, `daytime` and `daylight`).
- **0.2**: a client half reads its player's game's copy of the world: `world.block`, `top`, `find_block` and `kind`, and `players` and `nearest_player` for the players that game knows of. `net.me()` adds `look` and `aim`.
- Screen creations (`side = "player"` in potluck.toml, needing net 0.2): a client half with no main file, run on its player's own screen in any world, which reads only the block its player aims at and themselves, and can't send.

### `@potluck/sound`

- **0.1**: the first version: `sound.play`, `sound.play_for` and `sound.names`, with the game's own sounds.
- **0.2**: sounds of the creation's own, made from numbers in `potluck.toml` (`[sounds.moo]`: a wave, a pitch or notes, a length, how it rises and fades, wobble, pulse, filters, and up to 3 layers). `play`, `play_for`, `names` and behaviors' `sound` find them first. Client halves play them too.
- **0.3**: more lifelike voices in `[sounds]`: `wave = "voice"` and `"click"`, `formants` and `formants_to`, `breath`, `rough`, and a `pitch` that slides through up to 8 points. The game's own animal sounds are made this way.

### `potluck.toml`

- `[game]` (`genres`, `players`, `minutes`, `teams`, `pad`) and `themes`: what a creation says about itself so players find it. Fixed lists, all optional; older games and creations go on without them.

### `@potluck/stage`

- **0.1**: the first version: `camera`, `world`, `dress`, `moves`, `music`, `title` and `push`, and `[tunes]` in `potluck.toml`. How blocks look can't be changed for one game yet.

### `@potluck/hud`

- **0.1**: the first version: `[hud]` and `[pictures]` in `potluck.toml`, `set`, `part`, `open`, `close` and `closed` in the main file, and in a client half the pieces (`row`, `column`, `grid`, `box`, `text`, `bar`, `ring`, `orb`, `segments`, `timer`, `item`, `picture`, `creature`, `slots`, `map`, `button`, `space`), `bind`, `add`, `remove`, `set`, `get`, `part`, `screen`, `open`, `refresh`, `close`, `opened` and `closed`. The waiting room and the results of a mini game are its own `round.luau`'s, so they aren't parts here.

### `@potluck/ui`

- **0.8**: `ui.map(player, false)` takes the minimap, coordinates, waypoints and map screen away.
- **0.7**: `ui.hotbar(player, false)` takes the hotbar, the health, hunger and XP bars, the next goal and the backpack away, for a game with one thing in hand: the player holds what they're given and can't choose slots or drop it. `true` puts it back.
- **Unreleased**: `ui.ask` takes `readable = true` for a sign or notice board: it is drawn as a wooden board, not a menu.
- **0.6**: `ui.ask` can show a search: `find = true`, with `things` as `{ name, count, where }` (what was found, and where in words), and `choices` the names of what the player could put away. The player can narrow it by typing. The answers are a container's (`10000 + row * 100 + n` takes `n` out of a row, from 0; `20000 + choice * 100 + n` puts `n` of that choice away, 0 for all), and `30000` puts away everything that already has a home. At most 96 rows. Storage's `/find` is the example.
- **0.5**: `ui.ask` can show a container: `slots` squares holding `things` (`{ name, count }`), with the player's backpack beside them, like a chest in Minecraft. Clicking a square takes a stack out, a right click or X half, Shift-click moves at once, and clicking a backpack slot then a square puts it in. `choices` are then the names of what could go in, and the answer is a number: `10000 + square * 100 + n` takes `n` out of a square (from 0), `20000 + choice * 100 + n` puts `n` of that choice in (the callback's choice is one more, as always). At most 54 squares.
- **0.4**: `ui.food(player, food, saturation?)`, the hunger bar beside the hotbar: ten drumsticks of two points each, with a yellow ring round those saturation covers (0 to 20 each, nil takes it away). Health shows as ten hearts to its left (gold ones above for `world.absorb`); players can pick hearts and drumsticks, numbers or bars, and turn the shake when low off.
- **0.3**: `ui.effect(player, id, icon?, text?)`, a chip in the bottom-left column with an item's picture and up to two short lines (a name and a timer). A client half has it too.
- **0.2**: `ui.meter`, a bar beside the health bar (0 to 1, in a color of the creation's own). A client half has it too.
- **0.1**: the first version: `ui.show`, `ui.hide`, `ui.ask` and `ui.close`.

### `@potluck/store`

- **0.1**: the first version: `store.get`, `store.set`, `store.keys` and `store.used`.

### `@potluck/saves`

- **0.1**: the first version: `ready`, `get`, `set`, `keys`, `used` and `kind`.
- **0.2**: `saves.away(player)`, whole seconds since the player's progress was last kept, as it opened (nil for a player with nothing kept before), so a game can say what happened while they were gone.

### `@potluck/shop`

- **0.1**: the first version: `on`, `owns`, `offer` and `list`, with `[products.id]` in potluck.toml (PROTOCOL 89).

### `@potluck/game`

- **0.1**: the first version: boards and links to other servers.
- **0.2**: `game.add(board, player, amount?)` adds to a player's count (wins, kills), which adds up across a server's worlds; `game.round(phase)` says where a mini game's round is ("waiting", "starting", "playing", "ending"), so a server running copies of the world sends players to one still filling a round.
- **0.3**: `game.party(player)`, a number shared by players who came together; `game.coming()`, how many of a party are still on their way; and `game.round(phase, { max = n })`, how many a round takes.

### `@potluck/tweak`

- **0.1**: the first version.

### `@potluck/test`

- **0.1**: the first version: `test.case`, `check` and `same`; `wait`; `player` and `move`; what players do (`place`, `dig`, `use_block`, `use`, `hit`, `ride`, `get_off`, `press`, `release`, `answer`, `hold`); and looking (`kind`, `creature`, `health`, `shown`, `asked`).
- **0.2**: `test.heard(name)`, how many times the creation played a sound since the case began.
- **0.3**: `test.sent(player, topic)`, what the creation last sent that player's client half on a topic and how many times, and `test.from_half(player, topic, value?)`, a message to the creation as that half would send it.
- **0.4**: `test.dig` breaks with what the player holds, as the game does: a survival player gets what `world.drops` says, and it returns false (breaking nothing) when the block needs a better tool.
- **0.5**: `test.place(player, pos, block, facing?)` puts down a block that turns facing that way.
- **0.6**: `test.use_item(player, aim?)`, Interact with nothing in reach, heard as `item_used`.
- **0.7**: `test.danger(level)`, the world's danger for the case; a survival player whose health runs out is heard as `player_fell`.
- **0.8**: `test.daytime(time)`, the time of day for the case.
- **0.9**: `test.rule(name, on)`, one of the world's rules for the case, and `test.hit(player, other_player)`, heard as `player_hit`.
- **0.10**: `test.exert(player, amount)` (effort for `world.effort`), `test.absorbed(player)` and `test.food(player)` (food and saturation of the hunger bar). `test.regen(true)` makes test players heal by themselves at the rate `world.healing` says (off otherwise), and `world.health` reads their health, and `world.health` reads their health.
- **0.11**: `test.command(player, name)`, a player typing a command creations answer (`"home"`), heard as `command`.
- **0.12**: `test.asked` also gives a container's `slots` and `things` (ui 0.5).
- **0.14**: `test.sow(player, at)`: Place on a block with a seed in hand.
- **0.13**: `test.asked` also gives a search's `find` and each thing's `where` (ui 0.6).
- **0.18**: `test.stage(player)`, what `@potluck/stage` has a player see; `test.saved(player)`, `test.leave(player)` and `test.player`'s `saved`, for `@potluck/saves`; `test.offered`, `test.get`, `test.owns` and `test.player`'s `owns`, for `@potluck/shop`.
- **0.19**: `test.player`'s `away` (seconds), what `saves.away` says for that player.
- **0.17**: `test.carrying(player)`.
- **0.16**: `test.sharing(on)` opens or closes the host's share screen.
- **0.15**: `test.place` and `test.dig` return false, changing nothing, where an arena's area (`@potluck/arena`) doesn't let that player.

### `@potluck/arena` 0.3

For mini games that take a world over: Bed Wars, Sky Wars, Build Battle, Wrangle Wars and Trapsmith are the examples.

- `arena.area(key, { min, max, rule?, players?, breaks?, pvp? })` makes an area (or changes the one with that key; keys are the creation's own). Inside it the host checks every block a player changes: `rule = "all"` lets nothing change, `"placed"` (the default) lets players put blocks down and take away only blocks players put down since, and `"open"` lets anything change. `players` (a list of ids) lets only them change anything there; `breaks` names blocks anyone let in may break whatever the rule says (Bed Wars' beds). Where areas overlap the smallest decides, so a plot inside a map has its own rule. Players standing in a `rule = "all"` area push no creatures about. Up to 64 areas in a world, each up to 1024 blocks a side. `arena.remove(key)` takes one away. Areas aren't saved: say them again when the creation starts. Blocks creations change are never checked.
- Every block changed inside an area, by anyone, is remembered with what it was before (up to 400,000 in a world). `arena.reset(key)` puts every one inside that area back and returns how many; `arena.keep(key)` forgets them, so what's there now is what `reset` goes back to (call it after building the map). `arena.placed(at)` is whether the block there was put where there was air or water.
- `arena.fill(a, b, block)` fills the box between two corners with one block, up to 262,144 blocks a call, and returns how many changed.
- `arena.mode(player, mode)` keeps a player in `"survival"`, `"creative"` or `"spectator"`, as a server's `mode` does; nil gives them back to the world's. A spectator floats through everything, changes nothing, and other players don't see them. It's false for a player who isn't here, and applies to guests (alone, the player at the keyboard keeps their own mode).
- Where either player stands in an area, only the creation that made it hears them hit each other (`player_hit`) and only its shots hit them, so the world's own fighting (Sparring, Ranged) stays out of mini games. `arena.area(key, { ..., pvp = true })` (0.3) lets it back in for that area: there players hit and shoot each other as anywhere else when the world has pvp on, and the game hears it too.
- `arena.confine(player, min, max)` (0.2) keeps a player inside the box between two corners: a guest's moves out of it are refused and put back, the host's own player is held in it, and a confined player pushes no creatures, so nobody shoves a game's pieces by walking into them. `arena.confine(player)` lets them go. It is false for a player who isn't here. Pair it with a box whose floor is at their feet to keep a watcher above the ground.

### `@potluck/command` 0.1

- `command.on(name, fn)` answers `[commands.name]` in `potluck.toml` when it has no `run`: `fn(player, args)` returns nothing, words for whoever typed it, or false and why it didn't work. `player` is nil from a server's console.
- `command.run(line, { player?, at? }?, done?)` runs a command on the next frame by the creation's own rights, as a line of its functions, and then calls `done(ok, count, why)`. At most 64 of a creation's wait at once; it's false past that.
- `command.score`, `set_score`, `add_score`, `tagged`, `tag`, `data` and `set_data` read and keep the creation's own scores, tags and data, which its functions use too, with the same limits.

### `@potluck/power` 0.1

- `power.consume(at, watts, class?)` says the block at `at` wants `watts` (0 to 5000) while it works, in class 1 (lights), 2 (farm), 3 (machines, the default) or 4 (heavy). Saying it again changes it; 256 loads a creation. It's on a grid when it touches Power cable or another powered part. When a grid hasn't enough, the highest class goes without first.
- `power.got(at)` is the watts it was given a moment ago (0 if it has none, or there is no Power creation). `power.release(at)` takes the load away; a creation's loads go when it stops.
- `power.loads()` and `power.deliver(at, watts)` are for the Power creation, which hands out what the grids make.

### `@potluck/portals` 0.3

- `portals.list()` is the worlds a server of several worlds leads to, as they stand: each `{ id, name, about, state, players, max, mode, danger, all_ages, color, here, lobby, plaza, game }` (`game` from 0.3: a mini game, not a world to stay in; `danger` from 0.2: `"peaceful"`, `"gentle"`, `"normal"`, `"hard"` or `""`). `state` is `"open"`, `"full"`, `"asleep"` (it wakes when someone goes), `"waking"`, `"down"`, `"maintenance"`, `"mismatch"` (another version of Potluck) or `"unknown"`; `here` is the world this creation runs in, `lobby` the Lobby, and `plaza` a Lobby the server made itself. It's empty on a world that's alone.
- `portals.send(player, id)` takes a player (by id) to that world, checked by the host as the Worlds menu is: younger players only to worlds for all ages, nobody into a full or closed world but ops, an asleep world woken first. It's false when there's no such player, and an error for a world that isn't in the list. `portals.here()` is this world's id, or nil.
- `portals.sign(at, lines)` (0.2) writes up to four lines of 15 letters on the sign at `at`. Where there's only air, with a wall behind to the north, it hangs a sign there first, facing south. It's false when there's no sign and no wall, or the world is alone.
- The base Lobby creation is the example: on a Lobby the server makes itself it builds an arch for each world north of the Green, lights it by the world's state, hangs a sign on it saying what it is, shows its name and players to whoever walks up, and sends whoever walks through.

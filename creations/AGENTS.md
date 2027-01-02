# Building a Potluck creation

This folder is a Potluck creation: plain text that the game runs in a sandbox. Edit any file and save; the game reloads it within a second, keeping the creatures where they are and what they remember. If the code has an error, the last good version keeps running and the game shows the error and its line.

## Files

| File | What |
|---|---|
| `potluck.toml` | Its name, who made it, what kind of thing it is (`kind`: `creature`, `block`, `item` for materials and gear, `food` for things to eat, `vehicle` for boats, carts and sleighs, `sky` for weather and light, `building` for structures and decorations, `music`, `npc` for folk who talk and trade, `tool`, `game`, `mod` for changes to how the game plays, `world` or `thing`; `creature` if left out), which file to run (`main`), the API it needs (`[needs] world = "0.3"`, `game = "0.1"` for boards, `store = "0.1"` to keep things, `input = "0.1"` for buttons of its own, `ui = "0.1"` for lines on the screen and questions, `sound = "0.3"` for sounds (and `[sounds]` of its own), `net = "0.1"` for a client half), its `client` file if it has one, its `[actions]` if it has any, its `[blocks]` if it makes any (world 0.12), its `[uses]` if it builds on others (world 0.50), its `[functions]` if any of its files of commands run by themselves, and its license. A remix also says what it's a remix of (`remix_of`, and `[from]` with the market's code and version): leave those as the game wrote them, so the market can show its family tree and send suggested changes back |
| `main.luau` | The code, in Luau (Lua 5.1 with types). `require("./other")` loads `other.luau` from this folder. It runs on the world's host, the only place the world changes |
| `client.luau` | Only if it has a client half (`client = "client.luau"` in potluck.toml): code that runs on each player's own game, for what only they see. See `@potluck/net` |
| `*.bbmodel` | Blockbench models, for creatures' bodies (`world.model`). Make them in Blockbench (any format; save the project, File > Save Model, with the texture kept inside it) |
| `functions/*.txt` | Files of commands, one a line: a game's rules with no code, or beside it. See the page on functions |
| `test.luau` | Only if it has tests of its own: cases that play in a world of their own, to check it does what it should. See `@potluck/test` |
| `types/potluck.d.luau` | The API's types, for editors and AI helpers. Don't edit it: the game writes it |

## The API

For every function's signature on one page, see the [API quick reference](https://linuxgroove.github.io/potluck/make/reference.html), or `types/potluck.d.luau` beside this file. Editors with the Luau language server complete `@potluck/...` from the files the game writes in the creations folder (`.luaurc`, `.potluck/`).

Modules are versioned on their own, never by the game's version: `require("@potluck/world")` or, to be exact, `require("@potluck/world@0.34")`. A newer minor version only adds to an older one, so a creation made for `world 0.1` runs with 0.34. The game's `docs/api.md` is the promise that goes with the versions, and lists the limits.

<!-- page: world | Blocks, places, creatures' bodies, players and timers: the base of `@potluck/world` -->

### `@potluck/world` 0.56

Positions are Luau vectors: `vector.create(x, y, z)`, with `+`, `-` and `*` working on them, `.x`, `.y` and `.z` to read them. A table `{ x, y, z }` works too. y is up; one block is 1.

- `world.creature(def)` defines a kind of creature and returns it, to add handlers to. `def` has:
  - `name` (required), `speed` (blocks a second, default 2), `count` (how many the game keeps in the world, default 1; one that has `become` another kind still counts as the kind it came as), `home` (`"green"`, `"paddock"`, `"creek"`, `"start"` or a position: where they appear and stay near; or, new in 0.21, `"here"`: wherever each is spawned), `rideable`, `seat` (the height a rider sits at), `flies` (new in 0.9: no gravity; it rises and sinks as `self:climb` says), `swims` (new in 0.31: it gets about under water and never leaves it; not with `flies`), `steer` (new in 0.23: false so a rider's movement doesn't steer it, for a cart that goes where its rails go), `doors` (new in 0.32: true so doors it walks into open for it and shut again behind it, as villagers' do; monsters keep it off and stay out)
  - `body`: a list of boxes, each `{ "name", size = { w, h, d }, at = { x, y, z }, color = "#rrggbb" }`, with `leg = true` to swing as it walks, `head = true` to bob, `glow = true` to light up, and (new in 0.27) `flame = true` (new in 0.45) to burn: glow, and flicker taller and shorter out of step with the other flames (still with Reduce flashing on), and `light = 0.5` to glow and light what's around it too, from 0 to 1 (1 as bright as a lantern; `world.find_light` finds it, so gloomlings and crawlers keep away). A game shows the real light of the few lit creatures nearest its player; the rest just glow. The creature faces negative z. Or (new in 0.11) the name of a Blockbench model in the creation's folder, `body = "hedgehog.bbmodel"`: see `world.model`.
  - `size = { w, h, d }`: the box it bumps into things with and stands on. Left out, it's worked out from the body: as wide as its legs stand (or its body across its narrower side), so a long creature's head and tail reach past it rather than holding it up on the block beside it
  - `behaviors` (new in 0.10): what it does by itself, with no code. See below.
  - `clip` (new in 0.40): a clip its body plays once whenever a creature takes this kind's body, by `world.spawn` or `become`. A body with an arm and a leg on each side (`leg = true`, arms named for what they are) plays the baked humanoid clips: `"hit"`, `"death"`, `"swing"`, `"cheer"` and so on. One 3 blocks tall or more has the big characters' clips at its own size: `"slam"`, `"slash"`, `"stab"`, `"punch"`, `"kick"`, `"flex"`, `"transform"`, `"dodge"`, `"hit"` and `"death"`. A name that isn't a clip does nothing. A creation can define 28 kinds of creature.
- `world.borrow(name, creature)` (new in 0.50) gives a creature of another creation as a table to hand to `world.creature`. That creation is named under `[uses]` in potluck.toml by its market code and version, `elves = { code = "HM2CAECH", version = 4 }`, and `creature` is the name it gave the kind. You get its `name`, `body`, `size`, `speed` and how it moves (`rideable`, `seat`, `flies`, `swims`, `floats`, `steer`, `doors`, `clip`), with `count = 0`; never what it does, so write your own handlers and `behaviors`. Change anything before you use it (a new `name`, a `body` laid on its side):

  ```lua
  local elf = world.borrow("elves", "Toymaker elf")
  elf.name = "Pin elf"
  local Pin = world.creature(elf)
  ```

  A used creation's blocks and items are there by name too (`world.set_block(pos, "Rolled peppermint ball")`, `world.give(player, "Candy cane", 1)`). Its code never runs in your world, and what it uses itself isn't followed. The game fetches it from the market the first time, so it needs the internet once; up to 8 creations. A borrowed Blockbench model is drawn in flat colors. Say who made it in your `about`.
- `world.model(file, scale?)` (new in 0.11) reads a Blockbench model (a `.bbmodel` file in the creation's folder, saved from Blockbench) into the list of boxes a `body` is, so code can change it first (`part.color = knobs.fur`). Each cube is a part: 16 pixels to a block (`scale` 0.1 to 4 changes that), drawn with its faces' pictures from the model's texture, as Blockbench shows them. Its `color` is the color most of its faces show (or its marker color if it has no texture): change it and the picture takes on the new color, keeping its detail. Its `texture` says where its picture is in the model; set it to nil to paint the part in its color instead, like a part you write yourself. `head = true` if its name or a group it's in says "head", `leg = true` for "leg" and `glow = true` for "glow". The front is Blockbench's north (negative z). Bodies are upright boxes, so a turned cube is drawn upright and meshes are left out; the log says so. 64 cubes at most.
- `world.block(pos)` is the name of the block there (`"Grass"`, `"Air"`, ...). `world.set_block(pos, name, facing?)` changes it; a block that turns (0.15) faces `facing` (`"north"`, `"east"`, `"south"` or `"west"`), or the way the block it replaces faced, or north. `world.facing(pos)` is the way a block that turns faces, or nil for one that doesn't (0.15).
- Doors, trapdoors and beds (0.32): every wood has a door (`"Oak door"`, `"Pine door"`, ...) and a trapdoor (`"Oak trapdoor"`), and every color a bed (`"Red bed"`, `"Light blue bed"`, ...). A door is two blocks high and a bed two long, and `world.set_block` puts either down whole, the door's upper half above it and the bed's head the way it faces, and taking away either half takes both. `world.is_open(pos)` says whether the door or trapdoor there is open (nil for anything else), and `world.set_open(pos, open)` opens or shuts it, both halves of a door, saying whether it changed. Players open and shut them with Interact, creations hear `block_used` as usual, and a player who uses a bed wakes by it from then on; at night, once everyone in the world is in bed, it's morning. Wool, plaster and rugs come in the same sixteen colors (`"Light blue wool"`, `"Pink plaster"`, `"Red rug"`; white wool is `"Cream wool"`), and each color has a dye (`"Red dye"`), an item.
- The game's own blocks come in shapes too: stairs, slabs and walls of its stones and woods (`"Stone brick stairs"`, `"Pine slab"`, `"Granite wall"`; every wood has stairs and slabs, every stone walls as well). Stairs turn with `facing` as a creation's turning blocks do (north is the way up), a slab named so lies on the bottom half of its block, and players and creatures walk up both. A wall joins to the walls and blocks beside it.
- `world.break_block(player, pos)` breaks the block there as if that player had, for a vein miner or a drill: a survival player gets what it drops (`world.drops`) into their pockets. It returns false, breaking nothing, for air, water and blocks that can't be broken. It doesn't check what they hold or fire `block_broken`.
- `world.top(x, z)` is the height of the highest solid block. `world.find_block(pos, radius, name)` is the nearest block of that name within `radius` (up to 16), or nil.
- `world.biome(pos)` (new in 0.30) is the kind of land the world's seed makes there: `"island"` (the island itself), `"sea"`, `"beach"`, `"meadow"`, `"forest"`, `"birchwood"`, `"pinewood"`, `"snowfield"`, `"desert"`, `"savanna"`, `"marsh"`, `"mountain"`, `"maplewood"`, `"redwoods"`, `"badlands"`, `"flower_fields"`, `"heath"`, `"rainforest"`, `"swamp"`, `"blossom_grove"`, `"deep_ocean"` or `"coral_reef"`. It reads the seed, so it knows land nobody has come near yet. The Villagers build their villages to suit it.
- The world goes on past the island in every direction and down to bedrock at y = -128 (it's 128 at the top). Land is made as players come near it, so far from everyone `world.block` says `"Air"` and `world.top` says where the ground will be (before trees); `world.set_block` there makes the land first. Keep what a creation builds near players, or near the island (0 to 384 each way), which is always there.
- The Long Dusk (0.33) is a second place, far past the wild where nobody walks to it (from x = 20480 east), where the sun never moves: high over the salt flats and mesas of the Glare in the west, low over the copper woods of the Gold, setting in the Gloaming and gone in the frozen Long Night in the east. `world.place(pos)` says which place a spot is in, `"home"` or `"dusk"`, and `world.biome` names its lands `"glare"`, `"gold"`, `"gloaming"` and `"long_night"`. `world.daylight(pos)` there is its own standing sun's light. `world.send(player, pos, name?)` sends a player there at once, through the dark as a waypoint does, landing on the ground near `pos` (or exactly there when it's clear), and their game says "You're at" `name` (the place's, if it's left out); it says whether it sent them, and a later send to the same player replaces it. The Long Dusk creation's mirrors are the way there and back. Its own blocks: `"Dusk grass"`, `"Gloam grass"`, `"Rime"`, `"Salt crust"`, `"Duskstone"` and `"Duskstone bricks"` (with stairs, slabs and walls), `"Glarestone"`, `"Sunstone ore"`, `"Starglass"`, `"Nightglass"`, duskwood (`"Duskwood log"`, `"Duskwood leaves"`, `"Duskwood planks"`, with stairs and slabs), `"Ember pod"`, `"Lamp lily"` and `"Sunreed"`. Base creations that build or bring creatures round players leave players in the Long Dusk alone; a creation of yours should too, unless it's made for there.
- `world.send(player, pos, name, { facing = spot })` (the last part new in 0.53) sends a player somewhere at once, looking at `facing`. A spectator (`arena.mode`) arrives exactly at `pos`, in the air if that is where it is.
- `world.players()` is a list of players; `world.nearest_player(pos, radius?)` is the nearest one, or nil. A player is `{ id, name, position }`.
- `world.spawn(kind, pos)` adds a creature; `world.creatures(kind?)` lists the ids of this creation's creatures. `world.get_creature(id)` (new in 0.54) is the creature with that id, the same table its handlers have as `self`, or nil once it's gone: `for _, id in world.creatures(Gem) do local gem = world.get_creature(id) ... end`.
- `world.spot(name)` is a named place: `"green"`, `"paddock"`, `"creek"` (north-east of the Green), `"start"`.
- `world.say(text)` shows a message to everyone. `world.time()` is seconds since the world started. `world.sharing()` (new in 0.51) is true while the host has the Share this world screen open, so a game can hold its countdown until they're done. `world.carry(player, body)` (new in 0.52) has a player carry something: `body` is boxes as a creature's (`size`, `at`, `color`, at most 64), drawn in 3D in their hand in place of what they hold, and no bigger than a block. While they carry it, Interact is heard as `item_used` (with no item) whatever they aim at. `world.carry(player, nil)` puts it down. `world.random()` is 0 to 1; `world.random(a, b)` is between a and b.
- `print(...)` writes to the creation's log, shown in Look inside.

Timers and world events (new in 0.2), for code that isn't one creature's:

```luau
local round = world.every(60, function()
	world.say("A new round!")
end)
world.after(5, function() world.say("Five seconds in") end)
world.cancel(round)                       -- stops a timer; true if it was waiting

world.on("player_joined", function(player) world.say("Hello, " .. player.name) end)
world.on("player_left", function(player) print(player.name .. " went home") end)
```

- `world.after(seconds, fn)` calls `fn` once, `seconds` from now; `world.every(seconds, fn)` calls it every `seconds`. Both return an id for `world.cancel(id)`. Timers run on the world's ticks, ten a second, so 0.1 is the shortest; at most 64 wait at once.
- `world.on(event, fn)`: `"player_joined"` when someone arrives in the world and `"player_left"` when they go, each with the player. Players already here when the creation starts are in `world.players()`. Block events are below (0.5).
- A creation's top level runs again when it reloads, and sets its timers and handlers up again. Timers started inside handlers don't carry over a reload.

<!-- page: players | What players carry, health, day and light, and hearing what players do -->

The blocks players carry (new in 0.3), for trading, crafting and prizes:

```luau
if world.has(player, "Oak log") >= 2 and world.take(player, "Oak log", 2) then
	world.give(player, "Planks", 8)
end
local carried = world.pockets(player)     -- { ["Oak log"] = 3, Sand = 2 }, or nil in creative
```

- In survival a player carries things in 36 slots: the hotbar's nine and a backpack of 27 more. A slot holds up to 99 of a block, or one tool or sword. In creative they have every block, and nothing is counted.
- `world.pockets(player)` is what they carry, by name, or nil for a player in creative.
- `world.has(player, thing)` is how many of that block or item they carry (`math.huge` in creative).
- `world.take(player, thing, n?)` takes `n` (1 if left out) if they carry that many, and returns whether it did. It takes from the backpack first, so what's in hand lasts. In creative it returns true and takes nothing.
- `world.strike(player, at, radius, power)` (new in 0.47) lands a blow for a player, as their own hit, on every creature of another creation within `radius` of `at` (up to 12; the creature's `hit` sees `power` as `shot.power`). It's how a ridden creature fights wild ones: the creatures' own `hit` decides what that does. Returns false if it couldn't be struck.
- `world.give(player, thing, n?)` puts up to `n` in their pockets and returns how many it gave, which is fewer when they haven't room. It tops up what they carry first, then fills empty slots, the hotbar before the backpack. In creative it returns `n` and gives nothing. While your `block_broken` handler runs for a survival player, what you `give` them lies on the ground where the block was, for them to walk over and pick up, and the answer is `n`; the game does the same for what a broken block gives by itself (`world.drops`). Pass `{ pockets = true }` as a fourth argument (world 0.44) to put it in their pockets anyway.
- `n` is a whole number from 1 to 64. Players can't carry air, water or bedrock.
- A player's pockets live on their own game, so what a creation sees is what their game last said, a moment ago. A player nobody's heard from yet carries nothing.

Night and day, lights, and players' health (new in 0.4), for things that come out after dark:

```luau
if world.daylight() < 0.15 and not world.find_light(self.position, 6) then
	world.hurt(player, 1)                 -- true if they're in survival
end
world.heal(player, 4)
print(world.daytime())                    -- 0.5 is noon
```

- `world.daytime()` is the time of day, 0 to 1: 0 is midnight, 0.25 sunrise, 0.5 noon and 0.75 sunset. A day is 20 minutes.
- `world.daylight(pos?)` is how light it is, 0 in the dead of night to 1 in full day (with a position in the Long Dusk, 0.33, how light it is there, which never changes). It's 1 through most of the day and 0 through most of the night, and moves between them in the minute or so around sunrise and sunset.
- `world.find_light(pos, radius)` is the middle of the nearest block that gives light (a lantern, brazier, candle or torch) within `radius` (up to 16), or (new in 0.27) the lit part of a creature with `light`, or nil.
- `world.hurt(player, amount)` takes `amount` from a player's health and `world.heal(player, amount)` gives it back. Health is 0 to 20; at 0 the player goes back to the hill. Only players in survival have health, so both return false, and do nothing, for anyone in creative. `amount` is 0 to 20. A creature's or player's blow says where it came from, `world.hurt(player, 2, { from = self.position })`, and a player who has Pushed back when hurt on is knocked straight away from that spot; with no `from` (fire, hunger, cold) they aren't pushed.

What players do to blocks (new in 0.5), for crafting tables, farms and anything a player builds:

```luau
world.on("block_used", function(player, at, block)
	if block == "Table" then
		print(player.name .. " wants to make something")
	end
end)
world.on("block_placed", function(player, at, block) end)
world.on("block_broken", function(player, at, block) end)
```

- `world.on("block_placed", fn)` and `world.on("block_broken", fn)` hear a player put a block down or break one; `"block_used"` hears a player Interact on a block (aiming at it, not at a creature), and from 0.17 on water too while they hold an item (a bucket, a fishing rod), with `"Water"` for its name. Each calls `fn(player, at, block)`, with the middle of the block and its name (for `block_broken`, what it was).
- They're only for what players do: blocks creations change with `world.set_block`, and water flowing, aren't heard.
- At most 64 are heard a tick; more wait their turn, and past a few hundred waiting the rest are dropped.

Using what's in hand on nothing (new in 0.18), for armor to put on, bows, wands and anything held that does something by itself:

```luau
world.on("item_used", function(player, item, aim)
	if item == "Iron helmet" then ... end    -- nil for an empty hand
end)
```

- `"item_used"` hears a player Interact with nothing in reach to use: no creature, no block, no water (looking at the sky, or far off). It calls `fn(player, item, aim)`, with the name of what's in their hand (nil for an empty hand) and the way they look, a vector one long.
- It shares the 64 a tick with the block events.
- `world.on("item_placed", fn)` (new in 0.48) hears a player press Place on a block with a seed in hand (any item whose name ends in "seeds"), calling `fn(player, at, name)` with the middle of the block and the seed's name. Plant it there; `block_used` doesn't hear sowing.
- `world.aims(item, on?)` (0.19) makes a thing to hold always aimed: Interact with it in hand is heard as `item_used` whatever it points at, a block or a creature in reach too (aiming at the middle of it), and never as `block_used` or `used`. `world.aims(item, false)` makes it as before.

<!-- page: fighting | Shooting, throwing, danger, XP, healing, hurting and guarding -->

Shooting and throwing (new in 0.19), for bows, slings, spears and anything else that flies:

```luau
world.aims("Bow")
world.on("item_used", function(player, item, aim)
	if item ~= "Bow" then return end
	world.shoot(player, { aim = aim, look = "arrow", speed = 38, drop = 0.45, power = 2 }, function(at, block, creature)
		print(block or "", creature or "")     -- what it came down on, if anything
	end)
end)
function Gloomling:hit(player, shot)
	local bop = if shot then shot.power else 1
end
```

- `world.shoot(player, shot, landed?)` sends something flying from the player's eyes, the way `aim` says, and returns its id (or nil if the player isn't here). `look` is `"arrow"`, `"stone"` (left out) or `"spear"`; `speed` is 4 to 60 blocks a second (30); `drop` is how strongly it falls, 0 not at all to 2, 1 like a stone (1); `power` is 0 to 20 (1), for what it hits to judge how hard.
- It flies until it comes to a creature (which hears `hit(player, shot)`, with whoever shot it) or a solid block, or for 6 seconds. Then `landed(at, block, creature, player)` is called with where it came down and the block's name, the creature's id or (new in 0.28) the player it hit (or none of them). It passes through water, and through other players unless the world's rules let players hurt each other (`world.rule("pvp")`); hurting the player it hit is the creation's to do, with `world.hurt`. Every game draws it as it flies.
- A creation has at most 64 in the air. They go when the creation stops.

Creatures that throw (new in 0.21), for imps, archers and snowball fights:

```luau
function Imp:tick(dt)
	local p = world.nearest_player(self.position, 14)
	if p then
		self:throw({ at = p.position + vector.create(0, 1, 0), look = "ember", speed = 13, drop = 0.3 }, function(at, block, creature, player)
			if player then world.hurt(player, 2) end
		end)
	end
end
```

- `self:throw(shot, landed?)` sends something flying from about the creature's eyes, at `at` (a place) or the way `aim` says, with the same `look` (and `"ember"`, glowing, or, new in 0.31, `"spores"`, a puff of them), `speed`, `drop` and `power` as `world.shoot`, and returns its id.
- It never hits the creature that threw it. Unlike a player's shot it hits players: `landed(at, block, creature, player)` gets the player it hit, and what that does is up to the creation. A creature it hits hears nothing (no player hit it), but `landed` is told which.

How dangerous the world is (new in 0.21), for hostile creatures and what dying costs:

```luau
local HOW = { peaceful = 0, gentle = 0.5, normal = 1, hard = 1.5 }
local bite = 2 * HOW[world.danger()]
world.on("player_fell", function(player, at)
	print(player.name .. " fell at " .. tostring(at))
end)
```

- `world.danger()` is the world's danger: `"peaceful"`, `"gentle"` (the default), `"normal"` or `"hard"`. Players choose it for each world (Change or delete a world), and a server in its `server.toml`. What it means is up to each creation: the base game's hostile creatures don't come on Peaceful, and come fewer and gentler on Gentle.
- `world.on("player_fell", fn)` hears a player in survival hurt too badly, with where they fell, as they go back to the hill. The Lost packs creation drops what they carry there on Normal and Hard.
- `world.on("command", fn)` (new in 0.39) hears a player type a command the game hands to creations, `fn(player, name)`. So far that is `"home"` (`/home`), which the Hearths creation answers. `world.may_travel(player)` says whether the world lets that player go places by themselves: false where the server turned teleporting off (`teleport = false`), unless they're an op. Creations that move players on their own errand (not the Long Dusk's mirrors, which are doors) should respect it.
- `world.rule(name)` (new in 0.28) is whether the world allows something: `"fire_spreads"` (fire spreads to what burns beside it), `"mob_griefing"` (creatures change the world, as Ember Imps start fires) `"pvp"` (players can hurt each other) and, new in 0.45, `"keep_inventory"` (players keep what they carry when they fall, on any danger). The first two are on, pvp and keep_inventory off unless a server's `server.toml`, the world's Change page or its `world.toml` says otherwise. Asking for any other rule is an error. Like danger, what each means is up to the creations that read it, except that players' shots pass through other players without pvp. The base game's Fire, Ember Imps, Ranged and Sparring read them, so a creation that spreads, breaks or hurts something should too.
- `world.fell(at, side, logs, hurt?)` (new in 0.43) fells a tree: the log blocks at the positions in `logs` (at most 120, within 24 blocks of `at`, the stump's top) leave the world and fall together as one trunk the way `side` points, for everyone to watch, and lie as log blocks where they land; whoever it falls on is hurt `hurt` once. Returns false if nothing fell.
- `world.recipes(station, list, options?)` (new in 0.29; shapes and grids are new in 0.42) tells the item guide what a station of yours makes: `list` is `{ { give = "Planks", n = 4, want = { ["Oak log"] = 1 }, note = "optional, 60 letters" }, ... }`, ideally the very table you craft from (the Workbench, anvil, furnace, cooking pot and kiln do), so the guide in everyone's inventory shows what makes and what uses each thing. Saying it again replaces the last. **Crafting grids (0.42):** a recipe may have a `shape`, up to 3 rows of up to 3 letters (a space is an empty square) with a `key` from each letter to a thing's name, like `{ give = "Wooden pickaxe", shape = { "PPP", " S ", " S " }, key = { P = "Planks", S = "Stick" } }`; it's made by laying exactly that out (mirrored left to right works too), one of each thing a square. A recipe without a shape is shapeless: its `want` in any squares, a square holding as many as it likes. `cut = true` makes a recipe take exactly the names given, where "Planks" is otherwise any wood's planks; `hand = true` puts it in the backpack's 2 by 2 grid (which only takes recipes with a `hand`), and the options table's `block = "Table"` makes the station a grid that opens when a player uses that block in survival. Taking what the grid makes is heard as `recipe_craft` with a fourth argument, `used`, a table of what was laid out by name for one making (take exactly that, not what the recipe says: the player may have laid out birch planks where it says "Planks"); the creation may make several in a row. The station "Table" is special: someone at a table can press + on its recipes. Then every creation hears `world.on("recipe_fetch", fn(player, wants, at))` (`wants` is what the recipe takes by name; Storage brings what's short from chests, crates and barrels within 8 blocks into that player's own pockets, never anyone else's), and on the next tick the creation that said the recipe hears `world.on("recipe_craft", fn(player, station, index, used))`, `index` being its place in your list from 1, and makes it from the player's pockets as ever.
- `world.on("player_hit", fn)` (new in 0.28) hears one player hit another by hand, `fn(attacker, victim)`, whatever the rules: whether it hurts is up to the creations that hear it. The Sparring creation hurts the victim by what the attacker holds where pvp is on, and tells the attacker the rules don't let them where it's off. Where either player stands in a mini game's area (`@potluck/arena`: its map or waiting room), only the creation that made the area hears it, and only that creation's shots hit players there, so the world's own fighting stays out of mini games and each game decides its own. An area made with `pvp = true` (arena 0.3) lets it back in: there everyone hears the hit and players' shots hit as anywhere else, when the world has pvp on.
- A creature kind's `home = "here"` makes each one's home wherever it's spawned, so wandering keeps it there rather than drawing it back to a spot: for creatures a creation spawns near players.

XP, and what it buys (new in 0.22), for rewards, charms and anything else worth working toward:

```luau
world.on("block_broken", function(player, _at, block)
	if block == "Iron ore" then
		world.reward(player, 3)                   -- 3 XP, if they're in survival
	end
end)
local xp, level = world.xp(player)            -- 75 XP is level 3
if world.spend_xp(player, 40) then            -- false, and nothing spent, if they haven't 40
	world.charm(player, "Iron pickaxe", { "Swift" })
end
world.haste(player, 1.5)                      -- digs half as fast again, until it's 1 again
world.might(player, 1.5)                      -- for creations to read: world.might(player) is every creation's together
```

- `world.reward(player, xp)` gives a player in survival 0 to 100 XP and returns how much they got: each creation can give each player 120 at once, and 4 a second after that, so a lot at once comes back smaller. Players keep XP by name in each world, the game shows it as a bar over the hotbar with their level, and says when they go up a level.
- `world.xp(player)` returns their XP and level; level n takes `world.xp_for(n)` XP in all, 5 n (n + 1): 10 for the first, 30 for the second, 550 for the tenth. `world.spend_xp(player, xp)` takes that much if they have it and says whether it did.
- `world.haste(player, share)` makes a player dig `share` times as fast (0.25 to 4; 1 is as usual), on top of their tools. `world.might(player, share)` says how much harder they hit, which the game doesn't use itself: creatures that count bops multiply by `world.might(player)`, every creation's shares together. Called without a share, each returns every creation's together. Both last until the creation sets 1, or stops.
- `world.charm(player, item, charms)` puts a list of names on a kind of thing a player has (up to 4, each 1 to 16 letters; an empty list takes them off), and `world.charms(player, item)` returns them, from any creation: kept with the world, by name, so a tool's charms come back when they play again. The base game's Charms creation puts `"Swift"`, `"Sturdy"`, `"Lucky"`, `"Keen"` and `"Thrifty"` on tools and weapons and `"Warm"`, `"Stout"` and `"Hearty"` on armor; the Tools creation wears a Sturdy tool slower, Ranged sometimes keeps a Thrifty bow's or sling's ammo, and Armor reads the armor charms.

- `world.goals(list)` (new in 0.36) lists this creation's goals for the Goals screen, which players open with J or from the pause menu: `{ { id = "first_ore", title = "Black rock", text = "Break coal ore with a pickaxe.", group = "Mining", after = "stone_pick", xp = 5 }, ... }`. `id` is yours alone (no slash), `title` up to 40 letters, `text` up to 120, `group` (24) names the branch of the Goals screen's web it hangs on (default `"Goals"`; a group of your own is under the More tab), `after` is another of your goals' ids that this one comes after, or another creation's as `creation/id`, like `goals/table` (until it's done the screen shows this one as locked), `xp` is 0 to 100. At most 128 a creation; saying it again replaces the list, and goals go when the creation stops.
- `world.achieve(player, id)` marks one of your goals done for that player (kept with the world, by their name), and says whether it was new: the player's game says "Goal: title" with a chime, and a survival player gets its XP, once. `world.achieved(player, id)` says whether it's done. Goals can be done in any order, whatever `after` says. The base game's own goals are the Goals creation's.
- `world.perk(player, name, level?)` (new in 0.34) gives a survival player a perk, level 0 to 4 (0 takes it away), from this list only: `"night_sight"` (the dark shows more), `"leap"` (jump higher), `"gills"` (breathe under water; players have a breath bar and drown slowly without it), `"feather"` (fall slowly, no fall damage), `"fireproof"`, `"luck"`, `"stride"` (walk faster) and `"warm"`. The game applies the first four and `"stride"` itself; for `"fireproof"`, `"luck"` and `"warm"` creations read `world.perk(player, name)` and do what it says (skip the burn, better odds, no cold). Each creation sets its own level and the highest counts; called without a level it returns that highest. Perks last until the creation sets 0, or stops.

How fast players heal (new in 0.6), for hunger, rest and healing springs:

```luau
world.healing(player, 0)                  -- an empty belly: no healing by themselves
world.absorb(player, 8, 120)              -- gold hearts (new in 0.38): four hearts that take hurts first, for 2 minutes
world.health(player)                      -- their health (0 to 20) as the host counts it, nil if unknown (new in 0.38)
world.effort(player)                      -- what they've exerted since you last asked: sprinting, jumping, fighting (new in 0.38)
world.healing(player, 4)                  -- saturated: four times as fast
world.healing(player, 1)                  -- as usual again
```

- Survival players heal by themselves, one health every 4 seconds. `world.healing(player, rate)` changes how fast for that player: 1 as usual, 0 not at all, up to 4. It stays until the creation changes it again, stops, or the player leaves, and returns false for a player whose game hasn't said hello yet.
- When several creations set it, their rates multiply, so any creation's 0 means no healing.

Hurting only so far (new in 0.7), for hunger, thorns and anything that should sting but not send a player back to the hill:

```luau
world.hurt(player, 1, { down_to = 10 })   -- never below half health
```

- `down_to` is the least health the hurt leaves, 0 to 20 (0, or leaving it out, is no limit). A player already at or below it isn't hurt at all. `guarded = false` (0.18) is a hurt that `world.guard` doesn't take its share off.
- Only the player's own game knows their health, so it works out how much to take when the hurt arrives.

Keeping off part of every hurt (new in 0.18), for armor, shields and charms:

```luau
world.guard(player, 0.6)   -- they take 60% of every hurt
world.guard(player, 1)     -- every hurt in full again
```

- `world.guard(player, share)` is how much of every `world.hurt` reaches that player, 0 to 1, from any creation: a Gloomling's bite, say. Falls, which the player's own game works out, aren't guarded. It stays until the creation changes it again, stops, or the player leaves.
- When several creations set it, their shares multiply. A hurt armor shouldn't help with, like starving or burning, says `{ guarded = false }`: `world.hurt(player, 1, { down_to = 10, guarded = false })`. `down_to` holds either way.

<!-- page: gear | What players wear and hold, tools, and what breaking a block gives -->

What a player is seen wearing (new in 0.24), drawn on them by every game:

```luau
world.wear(player, "head", "Iron helmet")
world.wear(player, "arm", "Shield")
world.wear(player, "arm", nil)   -- the shield's off
```

- The slots are `"head"`, `"body"`, `"legs"`, `"feet"` and `"arm"` (a shield). `thing` is any block or item by name, or nil for nothing; it says false for a player whose game hasn't joined yet.
- It's only how they look: what keeps hurts off is `world.guard`. The base game's Armor does both. What's worn goes when the player leaves; a creation says it again when they come back.
- It runs where the world runs, so a creation's client half can't call it.

What players hold, and tools (new in 0.8), for pickaxes, swords, wands and anything else that does something in hand:

```luau
if world.held(player) == "Stone sword" then hits = 3 end     -- what's in their hand, or nil
world.digging("Wooden pickaxe", { hard = 2.5 })               -- stone and brick break 2.5 times as fast
world.digging("Wooden pickaxe", nil)                          -- as usual again
print(world.kind("Oak log"))                                  -- "wood"
```

- Items are things to carry and hold, not blocks: the pickaxes, axes, shovels and swords in wood, stone, copper, iron and moonsilver (the copper, iron and moonsilver ones new in 0.16), copper, iron and moonsilver hoes (0.16), Shears, a Bucket and a Water bucket, a Fishing rod, a Watering can, a Sickle and a Hammer (0.17), caps, helmets, coats, leggings and boots in wool, copper, iron and moonsilver and a Shield (0.18), and in leather (0.21), a Bow, a Sling and a Spear (0.19) and the Flint and steel (one to a slot), Arrow (0.19), Raw fish and Cooked fish (0.17), a Milk bucket (0.20), what farms give and kitchens make, Seeds, Berries, Apple, Baked potato, Fried egg, Pumpkin pie, Berry pie, Bean stew, Fish stew, Porridge, Honey and Honey cake, and a Feather (0.20), what wild creatures leave, Silk, Leather, Bristles, Raw meat, Cooked meat, Ember, Sentinel core and Gloom dust (0.21), what ores give, Coal, Raw copper, Raw iron, Raw gold, Crystal and Raw moonsilver, and what furnaces make and fire needs, Charcoal, Flint, Copper ingot, Iron ingot, Gold ingot, Moonsilver ingot, Bread and Roasted carrots (99 to a slot). They're carried, given and taken by name like blocks, but never put down, and `world.set_block` with one is an error.
- `world.held(player)` is the name of what's in the chosen slot of their hotbar, or nil for an empty hand (an empty slot in survival).
- `world.kind(block)` is what a block is made of: `"soft"` (earth, sand, gravel, wool), `"hard"` (stone, brick, ore), `"wood"`, `"plant"`, `"glass"`, `"water"` or `"air"`.
- `world.digging(block, speeds)` makes a survival player holding `block` break each kind of block faster: speeds by kind (soft, hard, wood, plant or glass), from 0 to 10, 1 as usual and 0 not at all. nil puts it back. When several creations set speeds for the same thing, they multiply; they last until the creation changes them or stops. Breaking happens on the player's own game, so it's told the speeds.
- Nothing wears out by itself: count `block_broken` while `world.held` is your tool, and `world.take` it when it's done.

What breaking a block gives, and tools' levels (new in 0.13), for ores, prizes and blocks that need the right tool:

```luau
world.digging("Stone pickaxe", { hard = 4, level = 2 })         -- reaches hard blocks of level 2
world.drops("Iron ore", { gives = "Raw iron", level = 2 })      -- needs a stone pickaxe or better
world.drops("Coal ore", { gives = "Coal", count = { 1, 2 }, level = 1 })
world.drops("Glass", { gives = false })                        -- breaks into nothing
world.drops("Iron ore", nil)                                    -- gives itself again, and breaks by hand
```

- `world.drops(block, rule)` says what a survival player gets for breaking `block`: `gives` (a block or item's name, false for nothing, or left out for the block itself), `count` (a number from 0 to 64, or `{ least, most }` for somewhere between, 1 if left out) and `level`, the level of tool it needs (0 to 9, 0 if left out). nil puts it back to giving itself. When several creations say what a block gives, the one that said it last counts; a creation's rules go when it stops.
- `level` in `world.digging` is how hard a block a thing reaches, 0 to 9, among the kinds it digs faster than a hand (speed above 1). A block whose drop has a level doesn't break at all until the player holds something of that level or more, and the game tells them which tool would. Empty hands are level 0. When several creations give the same thing a level, the highest counts.
- The base game's levels: wooden tools 1 and stone 2. The mining creation's coal ore needs level 1 and its other ores 2, for now.

<!-- page: creatures | What creatures do: handlers, walking, flying, riding, paths, behaviors with no code -->

A creature's handlers, written as `function Kind:handler(...)`:

- `spawned()` when it first appears
- `tick(dt)` ten times a second; `dt` is the seconds since the last
- `used(player)` when a player interacts with it (if it isn't rideable)
- `ridden(player)` when a player climbs on (rideable ones climb on by themselves)
- `hit(player, shot)` when a player hits it: by hand, or (0.19) with something they shot, when `shot` is `{ id, look, power }` from `world.shoot` (nil by hand)

Inside a handler, `self` is that creature. Fields you set on it (`self.mood = "happy"`) are kept across reloads. It has:

- `self.position`, `self.id`, `self.kind`, `self.rider` (the player riding it, or nil)
- `self:walk_to(pos, speed?)`, `self:wander(speed?)`, `self:stop()`, `self:hop(power?)`, `self:face(pos)`. Walking, it steps up onto anything one block high (never onto a fence) and stops at anything taller; it only ever hops when you say so
- `self:say(text)` (a speech bubble), `self:distance_to(pos)`, `self:throw_rider(force?)`, `self:remove()`
- `self:animate(name, seconds?, at?)` (new in 0.48) shows an attack for `seconds` (0.8 if left out, 6 at most): `"dive"` (nose down, wings back, talons out), `"claw"` (rears up and rakes), `"breathe"` (a thick stream of fire from its beak or head, toward `at` if given) or `"slam"` (lands hard). It's only what's seen: what the attack does is the creation's to say, with `world.hurt`, `world.strike` or `self:throw`.
- `self:hitch(other, opts?)`, `self:unhitch()` and `self:hitched()` (new in 0.49) join creatures of your own creation, a sleigh behind a reindeer: both kinds say where on them it can be hitched, `hitch = { front = 1.1 }` for the sleigh (where it's pulled) and `hitch = { back = -0.9 }` for the reindeer (where it pulls), as offsets along the way each faces. `a:hitch(b)` hitches `a` behind `b` and returns `true`, or `false` and why (no hitch point, a loop, a chain of more than 4, more than 24 blocks apart). `opts.slack` (0.6) is the line's spare length: the follower is dragged only once it's taut, turns to face what pulls it and never goes through blocks; `opts.rigid = true` keeps the points together. `a:hitched()` gives what pulls it and what's hitched behind it. `world.hitch(follower_id, leader_id, opts?)`, `world.unhitch(id)` and `world.hitched(id)` do the same by id. A hitch lets go when either goes, its kind loses the point, or they're 24 apart. Players hitch things (even from different creations) by crouching and pressing Interact on one and then the other, and again to let go.
- `self:on_ground()`, and (new in 0.9) `self:climb(speed)` and `self:become(kind)`, and (new in 0.23) `self:follow(points, speed)` and `self:following()`, below

Fliers and changing kind (new in 0.9), for balloons, birds, hatching eggs and anything with more than one look:

```luau
local Balloon = world.creature { name = "Balloon", flies = true, rideable = true, body = { ... } }
function Balloon:tick(dt)
	if self.rider and input.held("burner", self.rider) then self:climb(1.5) else self:climb(-0.6) end
end
function Egg:hit(player) self:become(Chick) end   -- same creature, the Chick's body and handlers
```

- A creature with `flies = true` has no gravity. `self:climb(speed)` sets how fast it rises (or sinks, below 0), from -4 to 4 blocks a second, and it eases into that speed over a second or so, so whoever rides it is never jolted. It stays at what it was last told; 0 hovers. It returns false for a creature that neither flies nor swims. Fliers float on water, and slow to a stop 24 blocks above the world's highest blocks.
- A creature with `swims = true` (new in 0.31) has no gravity while its middle is in water, and wanders up and down as well as about. It never swims out: a move that would take it out of the water is cut short, so it bumps along the top and the bottom. `self:climb(speed)` works as a flier's does, rising no higher than the top of the water; 0 lets it go up and down to where it walks. Out of the water (stranded, or spawned on land) it sinks and can only flop: it doesn't walk, so a creation should send it back or let it go. Ridden, it keeps to the top of the water so its rider's head is out, and the rider steers it.
- A creature with `floats = true` (new in 0.35) swims too, but rides the top of the water, ridden or not, settling gently with its middle just under the surface and never bobbing, so a boat sits on a lake and carries its rider across. `climb` and wandering up and down are ignored. On land it only flops, as a swimmer does.
- A creature with `paddles = true` (new in 0.56) walks on land as usual and, in water, rides low on the top with no bob (a duck), then walks out onto the bank. `wades = true` (new in 0.56) makes a walker go down through water and walk on the bottom instead of floating up (a crab).
- A rider steers a flier with their movement while it's in the air; it gathers and loses speed gently. On the ground it stays put.
- `self:on_ground()` is whether it's standing on something.
- `self:become(kind)` turns it into another kind of this creation's: the new kind's body, size, speed, `rideable`, `seat`, `flies` and `swims`, and its handlers from then on. Its fields and its rider stay (unless the new kind isn't rideable). `spawned` isn't called again, and it still counts toward the `count` of the kind it came as, so a sheared sheep doesn't bring another.
- Creatures aren't kept when a server restarts (they come back by `count`); keep anything that matters, such as where a balloon is, in `@potluck/store`.

Paths (new in 0.23), for carts on rails, boats on a channel and anything that should glide along a line rather than walk:

```luau
local Cart = world.creature { name = "Cart", rideable = true, steer = false, body = { ... } }
function Cart:tick(dt)
	local left, speed, points = self:following()
	if points < 4 then self:follow(next_rails(self), nil, true) end   -- more of the line, kept on the end
	self:follow(nil, if self.rider and input.held("brake", self.rider) then 0 else 6)
end
```

- `self:follow(points, speed?, more?)` sends it along `points`, a list of up to 128 positions, in straight lines from one to the next with no gravity, facing the way it goes; `more = true` adds them to the end of the path it's on instead of starting a new one. `speed` (0 to 12 blocks a second, or nil to keep the last) is how fast you'd like it to go: it gathers and loses speed gently, about 2.5 blocks a second each second, and slows by itself to stop at the path's last point, so a ride is never jolted. `self:follow({})` stops it there, and it falls and walks as usual again; `walk_to`, `wander` and `stop` end a path too.
- `self:following()` is how far it has left to go along the path, how fast it's going, and how many points are left (the one it's heading for counts).
- A kind with `steer = false` isn't steered by its rider, on a path or off one.
- `world.spawn` (new in 0.23) puts a creature down where it says when that isn't inside a solid block, as on a rail or in a doorway, and only moves it up to the top when it is.

Behaviors (new in 0.10): a creature can do the usual things with no code at all, and code is for what they can't do.

```luau
local Woolly = world.creature {
	name = "Woolly",
	home = "green",
	behaviors = {
		follow_food = "Wheat",       -- comes to a player holding wheat
		follow_when_used = 20,       -- follows whoever pats it, for 20 s
		flee_when_hit = 6,           -- runs 6 blocks from whoever bops it
		hop_when_hit = 0.8,
		chatter = { "Baa.", "Baa?" }, -- says one now and then, and when patted
		sound = "bleat",             -- with a sound, and when patted or bopped
	},
	body = { ... },
}
```

- `wander` (true unless it's false): wanders around its home when it has nothing else to do.
- `follow_food`: a block's name, or a list of them. It comes to the nearest player within 10 blocks with one in their hand, stops a couple of blocks off and looks at them, and goes back to what it was doing when they put it away.
- `follow_when_used`: seconds it follows whoever used it (true for 20, up to 300). Being hit stops it.
- `flee_when_hit`: how far it runs from whoever hit it, straight away from them, at nearly twice its speed (true for 6, up to 16).
- `hop_when_hit`: how high it hops when hit, as `self:hop` has it (true for 0.6, up to 3).
- `chatter`: lines it says now and then (every 10 to 35 seconds) and when it's used, one at random, 80 letters each.
- `sound`: one of the game's sounds or the creation's own (`sound.names()`), with its chatter, and when it's used or hit. It needn't `require` `@potluck/sound`.
- Behaviors act first, each tick and when it's used or hit, and then its own handlers run, so its code has the last word: a `tick` that calls `self:walk_to` takes it somewhere else, and a `hit` that calls `self:say` says something else. A creature being ridden doesn't follow anyone. Kinds that `become` one another can share one table of behaviors, or have their own.

<!-- page: making | Blocks and items of your own, drawn in letters in `potluck.toml` -->

#### Blocks of its own (0.12)

A creation makes blocks in `potluck.toml`, one table each, drawn in letters: each letter in a picture is one pixel, colored by `colors`, and `.` is see-through. Players and code use them by name like the game's own (`world.set_block(at, "Red bricks")`, `world.give`, `follow_food`), and they stay in the world as long as it lasts, even if the creation goes. Require `@potluck/world@0.12` (or newer) so an older game says it needs updating instead of running the code without its blocks.

```toml
[blocks.red_bricks]
name = "Red bricks"   # what players see it called (default: the key, "Red bricks")
kind = "hard"         # how it sounds and which tools dig it: soft, hard, wood, plant or glass (default: by its name)
hardness = 1.5        # seconds to break by hand, 0 to 20 (default 1)
colors = { m = "#cdc3b3", a = "#a4432f", b = "#b24f37" }
picture = """
aaaaaaam
aaaaaaam
mmmmmmmm
aaamaaaa
aaamaaaa
mmmmmmmm
aaaaaaam
mmmmmmmm
"""
```

- A picture is 8, 16, 32 or 64 pixels square: a string of lines, or a list of strings. `picture` is every side; `top`, `side` and `bottom` give one side each.
- `shape`: `"solid"` (the default), `"see-through"` (glass and leaves: `.` pixels show what's behind) or `"plant"` (two crossed pictures, like flowers, that bodies walk through).
- `boxes` makes a block of boxes instead: up to 16 of `[x, y, z, x, y, z]` in sixteenths of a block, from 0 to 16 (a slab is `[[0, 0, 0, 16, 8, 16]]`). Each side of a box shows the part of the picture it covers, so draw the side as the block looks from the side. `solid = false` lets bodies through.
- (0.37) a block with `light = true` can say `brightness` (0.2 to 4; a lantern is 1) and `tone` (a color like `"#9ad0ff"`) for the light it gives.
- `light = true` lights up what's around it, and the letters in `glow` (`glow = "yo"`) shine; a light with no `glow` shines in its brightest pixels.
- Up to 64 blocks (32 before the Power creation, 16 before 0.23), 24 colors each. A block's name in `potluck.toml` is lowercase letters, digits and `_`; what players see it called can't be one of the game's blocks. Names are shared by every creation in a world, so pick one nobody else has.
- Change a color or a row and save, and the world shows it. Each world gives a creation's blocks their ids the first time it runs there and keeps them.

#### Moving pictures (0.14)

A block can flicker, flow or glow on and off: `frames` gives it more pictures, shown in turn, and `speed` how many a second (0.5 to 8, 4 if left out). Require `@potluck/world@0.14` for them.

```toml
[blocks.fire]
shape = "plant"
light = true
glow = "oyw"
speed = 4
colors = { r = "#7a1c08", o = "#e8661c", y = "#ffaa2c", w = "#fff2c0" }
picture = """
...
"""

[[blocks.fire.frames]]
picture = """
...
"""

[[blocks.fire.frames]]
picture = """
...
"""
```

- Each `[[blocks.name.frames]]` is one more picture, up to 7 (8 with the block's own), with `picture`, `top`, `side` or `bottom` as the block has them; a side a frame leaves out stays as the block has it. They share the block's `colors` and `glow`.
- The block's own picture is the first frame, and what players with Reduce flashing on (in Settings, Picture and sound) always see, so draw it as a still picture that stands for the rest.
- Every world shares about 32 MB for moving pictures; past that, new ones stay still. Fire, the lit furnace and the campfire in the base game are examples.

#### Blocks that turn, and boxes that join (0.15)

A block with `turns = true` faces the way the player looked when they put it down: north, east, south or west. Draw its pictures facing north, with the top picture's first row at the front; the game turns the top picture and the boxes for the other three ways, and keeps the side and bottom pictures as they are. A block of boxes can also reach out toward its neighbors: a box written as a table with `joins` shows only when the block on that side (`"east"`, `"west"`, `"up"`, `"down"`, `"south"` or `"north"`) is one of this creation's own blocks. Require `@potluck/world@0.15` for both.

```toml
[blocks.wire]
solid = false
boxes = [
	[6, 0, 6, 10, 1, 10],                              # always there
	{ box = [10, 0, 7, 16, 1, 9], joins = "east" },    # only toward another of this creation's blocks
	{ box = [0, 0, 7, 6, 1, 9], joins = "west" },
]

[blocks.arrow]
turns = true
boxes = [[0, 0, 0, 16, 2, 16], [7, 2, 2, 9, 7, 4]]  # the post at the front, which is north as drawn
```

- `world.facing(pos)` says which way one faces, and `world.set_block(pos, name, facing)` puts one down facing that way. Changing a block that turns into another that turns (an off look to an on look) keeps the way it faces.
- `joins` names the side as the block is drawn, so on a block that turns, `"north"` is its front whichever way it faces.
- Each of the four ways takes an id of its own in the world (which holds 8192 blocks from creations), though it's one block of the 16 in `potluck.toml`: players carry, find and break all four as the one they put down, and `world.block` names them alike. Circuits in the base game is the example: wire that joins up, and inverters and delays that face the way they're put down.

#### Items of its own (0.25)

A creation makes items in `potluck.toml` too: things to carry that aren't blocks, each with a picture for its icon, drawn in letters as a block's is, and a kind. Players and code use them by name like the game's own items (`world.give(player, "Plum jam", 2)`, `world.held`, `world.wear`, `world.digging`), and pockets keep them by name, so they come back with the creation. Require `@potluck/world@0.25` (or newer).

```toml
[items.plum_jam]
name = "Plum jam"     # what players see it called (default: the key, "Plum jam")
kind = "food"         # material (the default), food, tool, weapon or armor
food = 7              # how much it fills, 1 to 20 (4 if left out)
says = "You ate some plum jam. Sweet!"
recipe = { Berries = 4, Honey = 1 }   # what a workbench makes it from
makes = 2             # how many the recipe makes (default 1)
colors = { p = "#6a2050", g = "#c8c2b8", w = "#f0ece4" }
picture = """
..gggg..
.wwwwww.
.pppppp.
.pwpppp.
.pppppp.
.pppppp.
.pppppp.
..pppp..
"""
```

- `picture` is the icon, 8, 16, 32 or 64 pixels square, with `.` for see-through. `stack` is how many fit in a slot: 99 for materials and food unless it says, one for the rest.
- What each kind says, read by the base game's creations: `food` with `food` and `says` (Hunger eats it when hungry, the most filling that fits); `armor` with `slot` (`"head"`, `"body"`, `"legs"`, `"feet"` or `"arm"`), `guard` (0 to 10: each point keeps off 3.5% of a hurt) and `warm = true` if it keeps the cold off as wool does (Armor puts it on); `weapon` with `power`, how hard it bops (0 to 20; a hand is 1 and an iron sword 4); and `tool` with `digs`, speeds by kind of block and a level, as `world.digging` takes them (`digs = { hard = 3, level = 2 }`), which the game gives the creation's tool as it starts. Anything with a `recipe` is on the Workbench, under its kind's page.
- Any item can be a relic (new in 0.26): `relic = "A coin worn smooth, from before anyone remembers."` is its story, 200 letters at most. The base game's Curator, Hazel on the Green, collects relics from players, tells each one's story and gives XP and a gift for the first of each in the world's collection, so a creation that hides old things to find makes them relics.
- A dish for the cooking pot (new in 0.27): `cook = { Carrots = 3, Honey = 1 }` is what a cooking pot over a fire cooks it from (up to 6 things, as a recipe), `makes` how many it makes, and `card = "Honey carrots recipe"` the name of something a cook must carry for the pot to offer it at all, such as a recipe card the creation makes and hides somewhere. The base game's Furnaces read them, and the Deep Kitchen is the example: a buried feast hall whose shelf holds a card for each of its dishes.
- `world.item(name)` reads one back: for a creation's item, its table as written (without the picture and colors), with `name`, `kind`, `stack` and `by`, the creation that made it; for one of the game's own, just `{ name, stack, by = "game" }`; nil for a block or nothing. `world.items()` is the names of every item creations made in this world, so a creation can find foods, armor or recipes it didn't make.

```luau
for _, name in world.items() do
	local it = world.item(name)
	if it and it.kind == "weapon" then
		print(name, "bops", it.power or 1)
	end
end
```

- Up to 32 items a creation, 256 in a world. A name in `potluck.toml` is lowercase letters, digits and `_`, and what players see it called can't be one of the game's blocks or items. A world gives a creation's items their ids each time it starts; save things by name, as `store` and pockets do.

<!-- page: keeping | Knobs anyone can turn, what a world keeps (`store`) and what each player keeps (`saves`) -->

### `@potluck/tweak` 0.1

```luau
local tweak = require("@potluck/tweak")
local knobs = tweak {
	speed = { 2.2, min = 0.5, max = 8, label = "Walking speed" },
	shell = { "#4f7a3a", label = "Shell color" },
	friendly = { true, label = "Says hello" },
}
-- knobs.speed, knobs.shell and knobs.friendly hold what the player chose
```

A knob is a number (a slider from `min` to `max`), a color (`"#rrggbb"`) or true or false (a switch). `order` sorts them. Anyone can change knobs in Tweak without touching the code; the creation reloads with the new values.

### `@potluck/store` 0.1

What a creation keeps in a world: it lasts across reloads and, on a server, across restarts.

```luau
local store = require("@potluck/store")
local tags = store.get("tags") or {}       -- what was kept, or nil
tags[player.name] = (tags[player.name] or 0) + 1
store.set("tags", tags)                    -- keep it (a copy: change it, then set it again)
store.set("old", nil)                      -- forget a key
for _, key in store.keys() do print(key) end
print(store.used() .. " bytes of 65536")
```

- `store.get(key)` is the value kept under `key`, or nil. `store.set(key, value)` keeps it; nil forgets it. Keys are 1 to 64 letters. Values are numbers, strings, true or false, vectors and tables of those (six deep); functions and creatures aren't kept.
- `store.keys()` lists the keys; `store.used()` is the bytes they take as JSON. Each creation has 64 KB in each world, and `store.set` fails with an error past it.
- Each world keeps its own: a server saves it with the world (`store.json`), and so does each world a player keeps in the game (My worlds). A friend's world keeps it on the friend's game.

### `@potluck/saves` 0.2

What your game keeps for each player, up to 64 KB each: coins, levels, what they unlocked. Unlike `store`, which belongs to one world, it follows the player to the next round, another copy of your game and your next version.

```luau
local saves = require("@potluck/saves")
saves.ready(function(player, kept)              -- their progress is here
	local coins = saves.get(player, "coins") or 0
	saves.set(player, "coins", coins + 1)       -- kept by itself, a few seconds later and as they leave
	print(player.name .. " has " .. coins + 1 .. " coins, kept " .. (saves.kind(player) or "?"))
end)
```

- `saves.ready(fn)` calls `fn(player, kept)` once for each player, when their progress is here (a moment after `player_joined`, up to 20 seconds when the market is slow), and again for everyone after a reload. Give it one function, and start everything that needs their progress there: `get` and `set` before it are errors. `kept` is false when nothing can be kept this time, because they aren't signed in on Potluck's servers or it couldn't be reached. Your game still works: `set` and `get` last until they leave, and the player has been told.
- `saves.get(player, key)` is what was kept, or nil. `saves.set(player, key, value)` keeps it; nil forgets it. Keys and values are as `store`'s. It's kept every 10 seconds while it changes, and as they leave (in `player_left` you can still `set`).
- `saves.keys(player)` lists the keys and `saves.used(player)` is the bytes they take of 65536. Past that `set` is an error.
- `saves.kind(player)` is `"official"` on Potluck's own servers, where it's kept with the player's account; `"here"` when somebody hosts your game, whose computer keeps its own (a host could change it, so it never mixes with the real one); `"nowhere"`, or nil before it's ready.
- `saves.away(player)` (new in 0.2) is how many whole seconds it was since the player's progress was last kept, as it opened: nil for a player with nothing kept before. On Potluck's own servers it's the market's clock, which a host can't change; kept "here" it's the host's computer's. Call it from `saves.ready`, work out what happened while they were gone (an incremental game's earnings), cap it (8 hours at full rate is common) and never take anything away because they were gone long. A player who plays two copies one after the other has been away only seconds.
- Players start over themselves, on the market's website. Never make them lose something because a key is missing: a new version of your game meets old progress, so give every `get` an `or`. If you change what a key means, keep a `version` key and bring old progress up to date in `ready`. If an update does spoil someone's progress, they can go back to how it was before it.
- Tests: `test.player("Ada", { saved = { coins = 5 }, away = 3600 })` comes with progress and an hour gone (`away` is new in test 0.19), `test.saved(player)` is what's kept, and `test.leave(player)` followed by `test.player` with the same name is the next round.

<!-- page: shop | Things players have for good in your game (`shop`): passes and things to wear -->

### `@potluck/shop` 0.1

Things a player gets once and has for good in your game: a pass that opens nine more holes, a hat, a color for their kart. Everything is free for now. Name them in `potluck.toml`, up to 20:

```toml
[needs]
shop = "0.1"

[products.moon]              # small letters, digits and _; never change it, since players have it by this name
name = "The moon course"
kind = "pass"                # "pass" opens something, "item" is a thing they have
about = "Nine more holes, where every ball flies three times as far."
```

```luau
local shop = require("@potluck/shop")
local open = {}
shop.on(function(player, product)              -- everything each player has, as they come in and as they get it
	if product == "moon" then open[player.id] = true end
end)
input.on("moon", function(player)
	if not open[player.id] then shop.offer(player, "moon") end
end)
```

- `shop.on(fn)` calls `fn(player, product)` for each thing a player has: a moment after they come in, when they say yes to something, and again after a reload. Give it one function, and do in it whatever the thing is for.
- `shop.offer(player, product)` asks them. Potluck asks on a screen of its own, with the name and the words the market has, over your game and never over a menu, and a player under 13 needs a parent's yes. It returns false when they have it already or you offered them something in the last 10 seconds. There's no answer to wait for: `shop.on` hears a yes, and a no is a no (they aren't asked about it again for 30 seconds).
- `shop.owns(player, product)` says whether they have it as far as this world knows, and `shop.list()` is what potluck.toml says: `id`, `name`, `kind` and `about`.
- Until your game is shared, what's got in it is for practice, and gone when the world is left. Afterwards it's on the player's account, in every world and version of your game. A new version can't take it back, so don't take a product out that players have.
- Offer when a player asks for something (a button, a door they walk up to), not as they come in. No countdowns, no surprises about what's in it, and nothing that helps one player beat another. The market's checks read the words, and staff can stop a game offering anything new.
- Never say a price or ask for money in your own words.
- Tests: `test.player("Ada", { owns = { "moon" } })` has it already, `test.offered(player)` is what you offered them since the last time you looked, `test.get(player, "moon")` says yes for them, and `test.owns(player, "moon")` says whether they have it.

<!-- page: buttons | Buttons of your own (`input`) -->

### `@potluck/input` 0.1

Buttons of a creation's own. Name them in `potluck.toml`, each with a pad button and a key:

```toml
[needs]
input = "0.1"

[actions.pat]
name = "Pat"        # what players see, on the HUD and in Settings
pad = "X"           # A, X, Y, LB, RB, LT, RT, Up, Down, Left or Right
keys = "F"          # Space, or a letter but W, A, S and D
```

```luau
local input = require("@potluck/input")
input.on("pat", function(player) print(player.name .. " patted it") end)

-- a mini game takes a player's controls while they play it
world.on("player_joined", function(player) input.focus(player) end)
world.every(0.1, function()
	for _, p in world.players() do
		if input.held("pat", p) then print(p.name .. " is holding Pat") end
	end
end)
```

- A creation's actions are live for a player while they ride one of its creatures, or while it has their controls. Then its buttons do its actions instead of the game's (B and Shift still get a rider off, and Menu or Esc still pauses), and the HUD shows them.
- `input.on(action, fn)` calls `fn(player)` when a player presses it. Only actions in `potluck.toml` can have handlers; `world.on` and `input.on` handlers together are at most 32.
- `input.held(action, player)` is true while they hold it.
- `input.focus(player)` takes a player's controls, so its actions are live wherever they are; `input.focus(player, false)` gives them back. One creation has a player's controls at a time: the last to ask. `input.focused(player)` says whether this one has them.
- Players can move any action to other buttons (Settings, Controls, Keys and mouse, Ride and mini game buttons), so say what an action does by its name, never by a button. A creation has at most 8 actions. One with a pad button for every action is **pad friendly** on the market.

<!-- page: ui | Lines, meters, questions and containers with one call (`ui`) -->

### `@potluck/ui` 0.8

Lines on a player's screen, meters beside the health bar (new in 0.2), and questions with choices.

```luau
local ui = require("@potluck/ui")
ui.show(player, "score", "Tags: 3")                     -- top right, for one player
ui.show(nil, "round", "Round 2 of 5", { at = "left" })  -- nil: everyone, and whoever comes later
ui.hide(player, "score")

ui.ask(player, {
	title = "Rodeo",
	text = "Ride again?",
	choices = { "Yes", "Not now" },
}, function(player, choice)
	if choice == 1 then print(player.name .. " wants another go") end
	-- choice is the number of the one they chose, or nil if they closed it
end)
```

- `ui.show(player, id, text, { at = ... }?)` shows one line, or changes the one with that id. `at` is `"right"` (top right, the default), `"left"` (top left) `"bottom"` (above the hotbar) or `"center"` (big, in the middle of the screen, for a countdown). `player` nil shows it to everyone in the world, now and when they arrive. A line is up to 60 letters, on one line; a creation shows at most 8 at once (different ids).
- `ui.hide(player, id)` takes it off; `ui.hide(nil, id)` takes it off every screen, including lines shown to one player with that id.
- `ui.food(player, food, saturation?)` (new in ui 0.4) sets the hunger bar beside the hotbar: ten drumsticks, two points to each, `food` 0 to 20 and `saturation` 0 to 20 (a yellow ring round the drumsticks it covers, never more than the food there is). nil for `food` takes it away. It shows only in survival, and one bar to a player: the base Hunger creation sets it, so a remix of Hunger keeps it up to date and others needn't. Players can choose hearts and drumsticks, numbers (`Food 14/20`) or plain bars in Settings.
- `ui.effect(player, id, icon?, text?)` (new in ui 0.3) shows a chip in the bottom-left column: an item's picture (`icon` is an item name) and up to two lines of 24 letters, such as a name and the time left. A screen shows 6 at most, from every creation together; they count among the creation's 8 pieces. nil or `ui.hide` takes it away.
- `ui.meter(player, id, value, { color = "#rrggbb" }?)` shows a bar beside the health bar, `value` full from 0 to 1, amber if no color is given (food, air, a mini game's clock). nil for `value` takes it away, as does `ui.hide`. They share the row above the hotbar with the health bar (which shows only in survival); a screen shows 3 at most, from every creation together. Meters count among a creation's 8 pieces. Give each a color of its own and say once, with a line, what it means.
- `ui.ask(player, { title?, text?, choices? }, fn)` asks one player a question. `title` is up to 40 letters (the creation's name if left out), `text` up to 300 (`"\n"` starts a new line), and up to 8 `choices` of 30 letters (`{ "OK" }` if left out). `fn(player, choice)` is called once, on a later tick, with the number of their choice, or nil if they closed it, the creation asked them something else first, or it couldn't be shown. It returns an id.
- `ui.map(player, false)` (`@potluck/ui@0.8`) takes a player's minimap, coordinates, waypoints and map screen away, for a game where the island's map is beside the point; `true` gives them back, and so does your creation stopping. `nil` for the player is everyone.
- `ui.hotbar(player, false)` (`@potluck/ui@0.7`) takes the hotbar off a player's screen, with the health, hunger and XP bars, the next goal and the backpack: they can't choose slots or drop things, and hold whatever you give them. For a game where there's one thing in your hand, a ball or a racket. `ui.hotbar(player, true)` puts it back, as does your creation stopping; `nil` for the player means everyone.
- A container (`@potluck/ui@0.5`): `ui.ask(player, { title?, text?, slots = 12, things = { { name = "Planks", count = 30 } }, choices = { "names of what they could put in" } }, fn)` shows `slots` squares holding `things`, with the player's backpack beside them, as a chest does in Minecraft. `fn` gets a number (minus one): `10000 + square * 100 + n` is taking `n` out of a square (squares from 0), `20000 + choice * 100 + n` is putting `n` of `choices[choice + 1]` in. Ask again with what's there now to show the result. Storage is the example.
- A search (`@potluck/ui@0.6`): `ui.ask(player, { title?, text?, find = true, things = { { name = "Planks", count = 30, where = "Chest, 5 blocks east" } }, choices = { "names of what they carry" } }, fn)` lists what was found and where, with a search box the player types in; answers are a container's (`10000 + row * 100 + n` takes `n` out of a row, `20000 + choice * 100 + n` puts `n` of a choice away, 0 for all), and `30000` puts away everything that has a home. At most 96 rows. Storage's `find` is the example.
- `ui.close(player)` takes this creation's question back off their screen, and `fn` isn't called.
- The panel opens when the player isn't in a menu, and the game always adds who it's from and a Close button. One question from each creation waits for a player at a time. After a player closes one, the creation's questions to them get nil at once for 10 seconds, so ask again only when they come back to it (using one of its creatures, or a block it hears `block_used` for, lets it ask at once).
- Lines and questions go when the creation stops, and a reload takes its questions away (its lines stay until it shows them again). A player who leaves takes theirs with them, and their `fn` isn't called.

<!-- page: hud | The whole screen made your own: Potluck's parts, your pieces, your screens (`hud`) -->

### `@potluck/hud` 0.1

Your game's screen, made your own: turn off, move or restyle any part of Potluck's HUD, draw your own in its place, and open whole screens of your own (a shop, a map, an inventory). Nothing here is all or nothing: change one part and the rest stay as they are.

**The quick way, in `potluck.toml`.** No code needed:

```toml
[hud]
accent = "#ffb454"                                   # what pieces are drawn in unless they say
font = "Block"                                       # see The fonts, below
hunger = "off"                                       # this part is gone
health = { style = "orb", at = "bottom left", size = 110, color = "#c62f3b" }
minimap = { style = "parchment", at = "top right" }
hotbar = { style = "held", at = "bottom right" }
```

The parts: `hotbar`, `health`, `hunger`, `armor`, `air`, `xp`, `effects`, `meters`, `minimap`, `coordinates`, `waypoints`, `map`, `crosshair`, `held`, `prompts`, `goal`, `world`, `names`, `messages`, `backpack` and `hand`. Each takes `"off"`, or (for those that can move) a table of `at`, `offset`, `size`, `style`, `color`, `back` and `label` (true or false). Health, hunger, armor, air and xp are drawn as a `bar`, an `orb`, a `ring`, `segments` or a `number`; the minimap is `round`, `square` or `parchment`; the crosshair a `plus`, a `dot` or a `circle`.

**The fonts**, for `font` here or on any piece: `Plain`, `Bold` and `Block` are Potluck's own; `Round` (friendly), `Old book`, `Carved` (stone and legends), `Handwritten`, `Cartoon`, `Spooky`, `Terminal` (an old computer), `Space` and `Stencil` (army crates). `Space`, `Stencil` and `Block` are wide, so keep them for titles and numbers. There are no fonts of your own.

The same without typing: with your creation running, open its page and choose **Arrange the HUD** to move, restyle, recolor or turn off each part in the running game. It writes these same lines and leaves the rest of the file alone.

Potluck's own screen is made this way too, as the creation **Potluck's HUD** (`potluck-hud`, kind `hud`): Remix it to start from a whole screen. A creation of kind `hud` changes the screen of any world it's brought into.

**Your own pieces, in the client half** (`client = "client.luau"`):

```luau
local hud = require("@potluck/hud")
hud.add("purse", hud.row {
	at = "top left", pad = 10, gap = 8, back = "#1b1430c0", round = 12,
	hud.item { name = "Gold ingot", size = 28 },
	hud.text { text = hud.bind("gold", "{} gold"), size = 22 },
})
```

and in the main file, on the host:

```luau
local hud = require("@potluck/hud")
hud.set(player, "gold", 25)            -- every piece tied to "gold" follows
hud.set(nil, "wave", 3, 10)            -- nil: everyone; 10 is the most it can be, for a bar
```

- Pieces that hold others: `row`, `column`, `grid` (`columns`), `box` (on top of each other). What they show: `text`, `bar`, `ring`, `orb`, `segments`, `timer` (seconds as 1:05), `item` (by its name), `picture` (yours, below), `creature` (a creation's picture, by its id), `slots` (the hotbar), `map` (`style`, `zoom`, `marks`, and `players = true` to show who's near, which a hiding game leaves out), `button` (in screens only) and `space`.
- What any of them takes: `at` (`"top left"`, `"top"`, `"center"`, `"bottom right"`...), `offset = { x, y }` in from there, `width`, `height`, `size`, `pad`, `gap`, `back`, `border`, `border_color`, `round`, `color`, `align`, `font`, and `show` (there only while that value isn't 0 or empty).
- `hud.bind(name, words?)` ties to a value: one you `set` (in either half), else one of the game's: `health`, `max_health`, `food`, `armor`, `air`, `xp` (0 to 1 toward the next level), `level`, `held`, `held_count`, `slot`, `aim`, `x`, `y`, `z`, `coordinates`, `facing`, `speed`, `players`, `daytime`, `survival`. `words` puts it in a sentence, `{}` where it goes and `{max}` for its most.
- A piece added under a part's name (`hud.add("health", ...)`) takes that part's place.
- `hud.set` is cheap: only what shows it changes. Adding the same piece again does nothing, so there's no harm in calling `hud.add` often.
- `hud.part(player, "minimap", "off")` changes a part while the game runs, from either half (without `player` in the client half); nil puts it back.

**Screens of your own**, which the player works with a pad, keys or a mouse with nothing more from you:

```luau
-- client.luau
hud.screen("shop", function()
	return hud.column {
		pad = 24, gap = 12, back = "#1b1430f0", round = 16,
		hud.text { text = "Pick your gear", size = 30, font = "Block" },
		hud.button { text = "Wool, 4 gold", press = function() net.send("buy", "wool") end },
	}
end)
-- main.luau
hud.open(player, "shop")
hud.closed(function(player) print(player.name .. " left the shop") end)
```

A function screen is asked again after each press (and by `hud.refresh()`), so it shows what changed. Potluck adds a thin strip saying whose screen it is; Back closes it, always, and Potluck's own menus can always be opened. The host decides what a press does: treat what a client half sends as a wish, and check it.

Pictures are drawn in letters, up to 64 each way, 32 of them:

```toml
[pictures.shield]
colors = { b = "#3b6fd4", w = "#f4f1e8" }
rows = ["bbwbb", "bbwbb", "wwwww", ".bwb.", "..w.."]
```

One creation has the screen at a time: the mini game being played, or else one of kind `hud`. Others' pieces show small, three at most. Players can turn games' changes off for themselves (Settings), so say anything that matters in the world too. The market checks that everything fits screens from 5:4 to 21:9 and that words are 12 or bigger; keep every button and word readable on a handheld.

<!-- page: stage | Cameras, colors, music, uniforms, how players move (`stage`) -->

### `@potluck/stage` 0.1

The rest of how your game feels: where the camera stands, the colors of the world, music, uniforms, how players move. In the main file:

```luau
local stage = require("@potluck/stage")
stage.camera(player, { view = "top", distance = 18 })
stage.world(nil, { sky = "#2b1055", horizon = "#ff7a59", fog = "#ff9a76", reach = 90, light = "#ffd2a8" })
stage.dress(player, { top = "#c62f3b", trim = "#f4f1e8" })
stage.moves(player, { speed = 1.3, jumps = 2, gravity = 0.8 })
stage.music(player, "chase", { parts = { "drums", "bass" } })
stage.title(nil, "Round 2", { line = "Hold the bridge", color = "#ffcc00", seconds = 3 })
stage.push(player, { x = 0, y = 14, z = 0 })
```

- `nil` for the player is everyone here now, so set things for someone who joins later in `player_joined`. Leaving out the table gives that thing back to Potluck (`stage.camera(player)`), as does your creation stopping. Each call replaces the whole of what that call set before.
- `camera`'s `view` is `"first"`, `"behind"`, `"shoulder"`, `"top"` (looking down, `tilt` how steeply), `"side"` (`facing` the way it looks, in radians; `lane = true` keeps players walking along the picture) or `"fixed"` (standing `at`, looking at `look`, or at the player). In top, side and fixed views the stick or the keys walk the way the picture faces and the player turns to where they walk. Changes glide over `blend` seconds. There's no shake, roll or zoom, on purpose: they make people ill.
- `world` colors everything over the time of day and the weather: `sky`, `horizon`, `fog`, `light` as `"#rrggbb"`, `reach` in blocks, `warmth` and `bright` from -1 to 1, `color` from 0 (nearly gray) to 2, and `time` holds the sky at a time of day.
- `dress` puts a uniform over each player's own look (`top`, `trim`, `pants`, `shoes`, `hair`), or a whole costume (`look`, a code from the look maker). Players' own hats and glasses come off meanwhile.
- `moves`: `speed`, `jump` and `gravity` are times the usual, `jumps` how many before landing, `fly = true` lets them fly. The host checks them, so nobody gains by changing their own game.
- `push` adds to how fast a player is going, in blocks a second: jump pads, bumpers, wind.
- `title` fades big words in and out. Nothing waits for it and it takes no buttons.

**Your own music** is notes in `potluck.toml`, so it's a few lines you can write, read and remix:

```toml
[tunes.chase]
tempo = 128                      # beats a minute
step = 0.5                       # beats a step takes

[tunes.chase.parts.bass]
wave = "saw"                     # sine, triangle, saw, square or noise
notes = "E2 . E2 G2 | A2 . G2 - | E2 . E2 G2 | B2 . A2 -"
gain = 0.6
lowpass = 600                    # Hz: darker

[tunes.chase.parts.drums]
wave = "noise"
notes = "x . x x"
decay = 0.06
highpass = 3000
```

A note is a letter and an octave (`C4`, `F#3`, `Bb4`), `C4+E4+G4` is a chord, `x` a hit, `.` holds the last note, `-` is a rest and `|` is only for reading. A shorter part goes round by itself, so four steps of drums fit under sixteen of bass. Name fewer `parts` while it's calm and more as it heats up: they come in and out in time, without starting over. Potluck's own music waits while yours plays; `stage.music(player, "")` is quiet. Use only tunes you made up or old ones nobody owns.

Players can turn off games' cameras and colors with the rest of their screen (Settings), so a game should still make sense seen from behind.

<!-- page: sound | Sounds, the game's and your own (`sound`) -->

### `@potluck/sound` 0.3

The game's sounds by name, and sounds of the creation's own. Every one is made from numbers on each player's game, so there are no sound files.

```luau
local sound = require("@potluck/sound@0.2")
sound.play("quack", { at = self })                         -- from a creature, for anyone near
sound.play("chime", { at = world.spot("green"), volume = 0.5 })
sound.play("fanfare")                                      -- nowhere in particular: everyone hears it
sound.play_for(player, "ding", { pitch = 1.5 })            -- only this player
for _, name in sound.names() do print(name) end
```

- The sounds: `pop`, `chime`, `ding`, `boing`, `beep`, `quack`, `croak`, `bleat`, `yip`, `chirp`, `grumble`, `splash`, `thud`, `whoosh`, `fanfare`, `buzz`, `sparkle`, `click`, and the game's own `step`, `step_hard`, `step_wood`, `step_plant`, `dig`, `crack`, `chop`, `rustle`, `shatter`, `place`, `rain`, `thunder`, `door` (a creak) and `door_shut`. `sound.names()` lists them.
- Options: `at` (a position or a creature; left out, it's the same loudness everywhere), `volume` (0 to 1), `pitch` (0.5 to 2; 2 is an octave up) and `caption`, what subtitles say instead of the sound's own word (30 letters).
- A sound somewhere reaches players within 40 blocks, fading with distance. `sound.play_for(player, name, opts?)` plays it to one player only.
- A creation plays at most 10 sounds a second; past that, `play` skips the sound and returns false.
- Players who turn on **Subtitles for sounds** read each sound's caption, and which side it came from, so pick a caption that says what made it (`"Mossback hums"`).

#### Sounds of its own (0.2)

For an animal's voice (new in 0.3; `[needs] sound = "0.3"`), don't reach for a plain tone, which sounds like an old video game. Use `wave = "voice"` (a throat) with `formants`, the mouth it sounds through; `breath` puts air in it and `rough` makes it growl or rasp; `formants_to` moves the mouth, as in a "moo" opening. `wave = "click"` is a run of clicks (`pitch` is clicks a second, from 1), for insects, crabs and grinding stone.

```toml
[sounds.cow]
wave = "voice"
pitch = [110, 135, 100]
length = 1.2
attack = 0.15
decay = 0.8
formants = [300, 700, 2300]    # up to 4 resonances in Hz
formants_to = [500, 900, 2400] # where they've moved by the end
breath = 0.2                   # 0 to 1
rough = 0.3                    # 0 to 1
```

A creation makes its own sounds in `potluck.toml`, one table each, and plays them by name like the game's. Its own come first, so `[sounds.quack]` plays instead of the game's quack for this creation only.

```toml
[sounds.moo]
caption = "Moo"            # what subtitles say (left out: the name, "Moo")
wave = "saw"               # sine, triangle, saw, square, noise, or (0.3) voice or click
pitch = [220, 160]         # Hz, sliding through each in turn, up to 8 (or one number)
length = 0.9               # seconds, up to 3
attack = 0.08              # seconds to full loudness
decay = 0.35               # seconds for it to fade to a third (left out: a third of its length)
wobble = [5, 12]           # vibrato: times a second, and Hz up and down
pulse = [7, 0.3]           # tremolo: times a second, and how much quieter (0 to 1)
lowpass = 1600             # takes the edge off: only what's below this many Hz
# highpass = 200           # only what's above this many Hz

[[sounds.moo.layers]]      # up to 3 more layers, mixed in
wave = "noise"             # for noise, pitch is how bright it is
pitch = 900
length = 0.3
at = 0.05                  # seconds after the start
gain = 0.3                 # how loud against the rest (0 to 2)

[sounds.tada]
wave = "square"
notes = ["C5", "E5", "G5", "-", "C6"]   # one after another; "-" is a rest, and numbers are Hz
each = 0.12                # seconds a note (0.15 if left out); the length is notes times each
lowpass = 3000
```

```luau
sound.play("moo", { at = self })
sound.play_for(player, "tada")
```

- Names are small letters, numbers and `_`, up to 24. A creation has 16 sounds of its own at most, each up to 3 seconds, with up to 3 layers and 32 notes a layer. Numbers out of range are brought into it.
- Every sound is made as loud as the game's own, so set how loud it plays with `volume`. A sound is made once on each game and again only when its table changes, so tweak it, save, and play it again to hear the difference.
- A table that can't be read (`piitch`, a wave that isn't one) stops the creation loading, and Look inside says which and why. The market checks them too.

<!-- page: client | The client half: code on each player's own game (`net`) -->

### `@potluck/net` 0.2

A creation can have a **client half**: a second file, named by `client` in potluck.toml, that runs on each player's own game while the main file runs on the world's host. Use it for what only that player sees and that would otherwise mean a message ten times a second: a clock ticking down, a line that follows what they do, a sound only for them. The half never changes the world. It hears what its creation sends it and answers the same way, and from net 0.2 it reads that player's game's copy of the world: the blocks, the ground and the players near enough to see. The balloon's half shows its rider how high they are.

```luau
-- main.luau, on the host
local net = require("@potluck/net")
net.send(player, "round", { seconds = 30 })   -- to one player's half
net.send(nil, "over", { winner = "Ada" })      -- to every player here now
net.on("ready", function(player, value)      -- from a player's half
	print(player.name .. " is ready")
end)

-- client.luau, on each player's game
local net = require("@potluck/net")
local ui = require("@potluck/ui")
local world = require("@potluck/world")
net.on("round", function(value)
	local ends = world.time() + value.seconds
	world.every(0.1, function()
		ui.show(nil, "clock", string.format("%.1f s left", math.max(0, ends - world.time())), { at = "bottom" })
	end)
end)
net.send("ready", { name = net.me().name })
```

- In the main file: `net.send(player, topic, value?)` sends a message to that player's half, and `net.send(nil, topic, value?)` to every player in the world now (not to those who come later). `net.on(topic, fn(player, value))` is called on the next tick for each message a player's half sends.
- In the client half: `net.send(topic, value?)` sends a message to the main file, `net.on(topic, fn(value))` is called for each message the main file sends this player, and `net.me()` is this player (`id`, `name` and where they stand, and from 0.2 `look`, which way they look, and `aim`, the middle of the block they aim at, or nil).
- A topic is 1 to 32 letters. A value is what the store keeps (numbers, strings, true or false, vectors, and tables of those), at most 4 KB as JSON.
- The main file sends at most 30 messages a second, and each player's half 10; past that, `send` returns false and the message isn't sent. The host drops what a half sends beyond that too.
- What a client half has: `@potluck/net`; `@potluck/hud`, all of it; `@potluck/ui`'s `show` and `hide`, for this player only (`player` is nil, or `net.me()`), at most 8 lines; `@potluck/sound`'s `play`, heard only by this player; and from `@potluck/world` its timers (`after`, `every`, `cancel`), `time` (seconds since this half started, so send it lengths of time rather than the host's times), `random`, `spot`, `daytime` and `daylight` (this game's clock). The rest of the API is the main file's, and says so if a half calls it.
- From net 0.2 a client half reads too: `world.block`, `world.top`, `world.find_block` and `world.kind` from this game's copy of the world, and `world.players` and `world.nearest_player` for the players it knows of (this player first, then those near enough to see). A guest's copy is the host's as it last heard, so it can be a moment behind; anything that matters (who won, what's in a chest) stays the main file's to decide and send.
- A half starts when its player arrives or the creation loads, and starts again, fresh, whenever any of the creation's files change. If it needs to know what's going on, have it say hello (`net.send("hello")`) and answer that from the main file.
- Its lines share ids with the main file's lines for that player, so the last to show one wins. Its lines go when it stops.
- A half has 16 MB and 4 ms of each frame. One that fails or runs too long stops, and Look inside shows why (its prints show there too, marked `client:`).

#### Screen creations

A creation with `side = "player"` in potluck.toml is a **screen creation**: only a `client` file, no main file, for its own player's screen (a compass, a clock, a meter, a helper). It runs in any world, even one where the player is a guest, without the host's say, because it can't change how anyone plays: it sees only what its player sees. `world.block` answers only for the block they aim at (nil for any other), `world.top`, `world.find_block` and `world.nearest_player` are nil, `world.players` is only them, and `net.send` errors, as there's no main file to hear it. Everything else a client half has works as usual. A server can turn screen creations off (`screens = false` in its server.toml).

#### Bringing creations into someone else's world

Whoever hosts a world decides what runs in it. Bringing a creation (anything but a screen creation) to a world you joined, or tweaking one of its creations, works only when its host has turned on **Collaborative mode** (the world's Change page), or for a server's ops; otherwise the game says so. Alone, anything goes.

<!-- page: sky | Weather, seasons, power beside a block and portals (`sky`, `power`, `portals`) -->

### `@potluck/sky` 0.2

The weather and the season, the same on every game in the world. Every game draws them (rain, snow, cloud, fog, the wind in them, autumn's leaves and winter's snow on the land) and plays the rain and the thunder. Nothing sets them but creations: the base game's Weather and seasons counts the days and picks the weather, and Farming, Fire and Armor read it.

```luau
local sky = require("@potluck/sky@0.2")
sky.set_weather("rain", { strength = 0.7, wind = vector.create(3, 0, -2), over = 30 })
local now = sky.weather()          -- { kind = "rain", strength = 0.7, wind = vector(3, 0, -2) }
sky.set_season("autumn", 0.4)      -- 40% of the way through autumn
local season, progress = sky.season()
sky.on("strike", function(at)      -- lightning, from any creation
	print("lightning at", at)
end)
sky.strike(vector.create(100, 70, 40))
sky.set_rainbow(vector.create(120, 66, 40), { facing = 1.2, strength = 1 })   -- 0.2
```

- `sky.set_weather(kind, opts?)`: `kind` is `"clear"`, `"cloudy"`, `"rain"`, `"storm"`, `"snow"` or `"fog"`. `strength` is how heavy, 0 to 1 (0.6 if it isn't said, 0 for clear). `wind` is blocks a second along x and z, up to 12 (the wind stays as it was if it isn't said). `over` is how many seconds every game takes to come into it, 0 to 120 (20 if it isn't said): weather never changes all at once.
- `sky.weather()` is the weather as it was last set: `kind`, `strength` and `wind` (a vector with y 0).
- `sky.set_season(name, progress?)`: `"spring"`, `"summer"`, `"autumn"` or `"winter"`, and how far through it, 0 to 1 (0 if it isn't said). The land follows slowly, over a few minutes: autumn's leaves turn over its first part and fall as winter starts, and winter's snow lies until spring melts it, over its first tenth. `sky.season()` is the season and how far through it; a world nothing has set it in is in spring, after the thaw (0.3). The base Weather and seasons creation starts a new world a little way into spring (two days of seven).
- `sky.strike(at)` is lightning at a place: a soft brightening of the sky on every game near enough to see it (none at all for players with Reduce flashing on), and thunder a moment after, later the further off it was. A creation can make one a second, three at once; past that it says false and nothing strikes.
- `sky.on("strike", fn)` hears every strike from any creation, on the next tick, with where it was. It counts towards the 32 handlers a creation can give `world.on`, `input.on` and `net.on`.
- `sky.set_rainbow(at, opts?)` (0.2) stands a rainbow with its foot at `at`. `facing` is the heading of its arch along the ground in radians (the arch is 60 blocks across and 30 high, in a vertical plane), `strength` how much of it shows, 0 to 1 (1 if it isn't said). Every game draws it and eases it in and out over a few seconds, so say strengths in coarse steps; trees and hills stand in front of it, and it never moves a camera. `sky.set_rainbow(nil)` takes it away. There is one rainbow in a world: setting it again moves it. `sky.rainbow()` is `{ at, facing, strength }`, or nil when there isn't one. It's out of sight in the Long Dusk.
- Whether a place is out under the sky is `world.top(x, z) <= math.floor(y)`: rain falls through leaves but not a roof. Weather drawn on the screen never moves or shakes anyone's camera.
- It runs where the world runs, so a creation's client half can't reach it.

### `@potluck/power` 0.1

Loads on the Power creation's grids. `power.consume(at, watts, class?)` says the block at `at` wants `watts` while it works (class 1 lights, 2 farm, 3 machines, 4 heavy; the higher goes without first). `power.got(at)` is how many watts it was given a moment ago. `power.release(at)` takes it away. A load is on a grid when it touches Power cable or another powered part.

### `@potluck/portals` 0.3

- `portals.list()` is the worlds a server of several worlds leads to, as they stand: each `{ id, name, about, state, players, max, mode, all_ages, color, here, lobby, plaza }`. `state` is `"open"`, `"full"`, `"asleep"` (it wakes when someone goes), `"waking"`, `"down"`, `"maintenance"`, `"mismatch"` (another version of Potluck) or `"unknown"`; `here` is the world this creation runs in, `lobby` the Lobby, and `plaza` a Lobby the server made itself. It's empty on a world that's alone.
- `portals.send(player, id)` takes a player (by id) to that world, checked by the host as the Worlds menu is: younger players only to worlds for all ages, nobody into a full or closed world but ops, an asleep world woken first. It's false when there's no such player, and an error for a world that isn't in the list. `portals.here()` is this world's id, or nil.
- The base Lobby creation is the example: on a Lobby the server makes itself it builds an arch for each world north of the Green, lights it by the world's state, shows its name and players to whoever walks up, and sends whoever walks through.

<!-- page: games | Mini games: rounds, areas, boards and parties (`game`, `arena`) -->

### `@potluck/game` 0.3

For mini games: boards and other servers.

```luau
local game = require("@potluck/game")
game.score("longest ride", player, 12.5)                   -- higher is better
game.score("fastest lap", player, 31.2, { lower = true })   -- lower is better
game.add("Wins", player)                                    -- a count: one more win
game.round("waiting")                                       -- a mini game says where its round is
local top = game.board("longest ride", 5)                   -- { { name, value }, ... }, best first
if table.find(game.links(), "rodeo") then
	game.send(player, "rodeo", "Off to the rodeo!")
end
```

- `game.score(board, player, value, { lower = true }?)` puts a player's score on one of this creation's boards. A board keeps each player's best (highest, or lowest with `lower`), up to 100 players, and at most 16 boards a creation. On a server in the market's list, boards also show on the creation's page.
- `game.add(board, player, amount?)` adds `amount` (1 by default) to a player's count on a board, highest first. Use it for wins, kills and games played: on a server that runs several copies of a world, every copy's counts add up on one board, where `game.score` would keep only the best from one copy.
- `game.round(phase, { max = 8 }?)` says where a mini game's round is: "waiting", "starting", "playing" or "ending". A server running copies of the world (`copies` in its server.toml) sends players to the fullest copy still waiting or starting, and wakes another when every copy is playing. Say it whenever the round moves on. `max` is how many one round takes, so a party of friends is only sent where all of it gets to play. A round that an operator's command changed puts nothing on your boards (your own `who = "player"` commands never do that), and after "ending" the next one counts again.
- `game.party(player)` is a number for the party a player came with: players with the same number came together, so put them on the same team. It's nil for someone who came alone. `game.coming()` is how many of a party are still on their way, with their seats kept for up to 45 seconds: hold a countdown's last seconds while it's more than 0. Both are quiet (nil and 0) in a world hosted at home.
- `game.board(board, n?)` is the best `n` (10 by default) as `{ name, value }`, best first.
- `game.links()` is the names of the other servers this one can send players to (its `[links]`, set by whoever runs it). Alone or hosting from the game it's empty.
- `game.send(player, link, note?)` sends a player to one of those servers, showing them `note`. The player at the keyboard of a hosted world stays: they are the world.

<!-- page: tests | A creation's own tests (`test`) -->

### `@potluck/test` 0.19

A creation's own tests, in `test.luau` beside `main.luau`. They run only when asked for: the dev bridge's `test` tool, or `potluck-server --test=balloon` (an id or a folder, or `all` for every creation that has tests; it ends with 1 if any failed, for scripts). Each case plays in a world of its own: a copy of the world with only this creation in it, its knobs as its code sets them, and players made for the test. Nothing a test does reaches the world anyone plays in. It needn't be in `[needs]`. The base game's balloon and woolly have tests to read.

```luau
local test = require("@potluck/test@0.7")
local world = require("@potluck/world@0.12")

test.case("a basket put down fills up into a balloon", function()
	local p = test.player("Ada")                    -- on the Green
	local x, z = p.position.x + 3, p.position.z
	local at = vector.create(x, world.top(x, z) + 1, z)
	test.place(p, at, "Balloon basket")             -- as if Ada put it down
	test.wait(4)                                     -- four seconds of play
	local ids = world.creatures(test.kind("Hot air balloon"))
	test.same(#ids, 1, "balloons")
	local b = test.creature(ids[1])
	test.ride(p, b)
	test.press(p, "burner")                          -- one of its [actions]
	test.wait(4)
	test.check(b.position.y > at.y + 2, "it rose")
end)
```

- `test.case(name, fn)` adds a case (64 at most). It passes if `fn` returns, and fails at the first error, saying the line. It fails too if the creation's own code goes wrong while it plays.
- `test.check(ok, message?)` fails the case unless `ok`; `test.same(got, want, message?)` unless the two are equal, and says both.
- `test.wait(seconds)` lets the world play on: creatures move, and the creation's ticks, timers and events run, as in play. A case may play 600 s at most, and take 30 s of real time.
- `test.player(name?, { at = pos, survival = true, carrying = { ["Cream wool"] = 2 } }?)` brings a player in, on the Green unless `at` says where. In creative they have every block, as in play. `test.move(player, pos)` moves them (and the table you hold says where they are now, also after `world.send`, 0.18), and makes the land round where they go, as the game does round players (past the island, a case's world has only the land a player has been near; `test.player` makes it round where they start too).
- What players do: `test.place(player, pos, block, facing?)` (`facing` for a block that turns, 0.5; north if left out) and `test.dig(player, pos)` (heard as `block_placed` and `block_broken`; a survival player puts down only what they carry, and keeps what they dig, as `world.drops` says; `test.dig` returns false, breaking nothing, when what they hold can't break it, 0.4), `test.use_block(player, pos)`, `test.use_item(player, aim?)` (Interact on nothing, heard as `item_used`, looking `aim` or north; 0.6), `test.use(player, creature)` and `test.hit(player, creature)` (or, 0.9, `test.hit(player, other_player)`, heard as `player_hit` after a tenth of a second), `test.ride(player, creature)` and `test.get_off(player)`, `test.press(player, action)` and `test.release(player, action)` for its `[actions]`, `test.answer(player, choice)` for the question in front of them (choices count from 1), `test.hold(player, block)` for what's in their hand (nil for nothing), and `test.from_half(player, topic, value?)`, a message from that player's client half as `net.send` sends it there (0.3). Placing, digging, using a block, pressing, answering and messages from a half pass a tenth of a second so the creation hears them; using, hitting and riding a creature are heard at once.
- Looking: `test.kind(name)` is one of its kinds, for `world.creatures` and `world.spawn`. `test.creature(id)` is a creature's table (`position`, `kind`, `rider` and the fields its code keeps), or nil once it's gone; it's the same table from one moment to the next. `test.health(player)` is their health (20 is full), `test.shown(player, id)` the text of one of its pieces on their screen, or nil, `test.asked(player)` the question in front of them (`title`, `text`, `choices`), or nil, and `test.heard(name)` how many times the creation has played that sound (its own or the game's, by the name it plays) since the case began (0.2). `test.sent(player, topic)` is the last value the creation sent that player's client half on that topic (true for a message with no value), and how many times it has since the case began: `nil, 0` if it hasn't (0.3). The half itself doesn't run in a case.
- `test.rule(name, on)` (0.9) sets one of the world's rules for the case (`world.rule`; fire spreads and creatures change the world, players can't hurt each other, until it's set).
- `test.holiday(name)` (0.18) makes it a holiday for the case, whatever today is (`world.holiday`), and `test.holiday("")` an ordinary day.
- `test.danger(level)` (0.7) sets the world's danger for the case (`"peaceful"`, `"gentle"`, `"normal"` or `"hard"`; Gentle until it's set). A survival player whose health runs out in a case is heard as `player_fell` where they stand, and is whole again.
- `test.stage(player)` (0.18) is what `@potluck/stage` has them see now: `camera`, `world`, `music`, `dress`, `moves` and `title`, each with what you set, or nil when it's Potluck's own.
- `test.saved(player)` (0.18) is what `@potluck/saves` keeps for them, by key, also once they've left. `test.player`'s `saved = { coins = 5 }` is what they come with, and `saved = false` is a player nothing can be kept for. `test.leave(player)` (0.18) has them go, and `test.player` with the same name brings them back.
- `test.offered(player)`, `test.get(player, product)` and `test.owns(player, product)` (0.18) are for `@potluck/shop`: what they were offered last, them saying yes, and what they have. `test.player`'s `owns = { "moon" }` is what they had before.
- `test.carrying(player)` (0.17) says whether `world.carry` has them carry something.
- `test.sharing(on)` (0.16) opens or closes the host's share screen, for `world.sharing`.
- `test.daytime(time)` (0.8) sets the time of day for the case, 0 to 1 (0 midnight, 0.25 sunrise, 0.5 noon), and it stays there: the sun doesn't go around in a case. Set it past 0.5 and then back near 0 to have a day go by. The sky starts clear, in spring after the thaw (0.3 of the way through), and `sky.set_weather` and `sky.set_season` set it for the case.
- The rest of the API works in a case as in `main.luau`: `world.block`, `world.pockets`, `store.get` and so on. `main.luau`'s locals aren't reachable: use `test.kind` and `test.creature`.
- `wait`, `player`, `move` and what players do hand over to the game, so give each a line of its own rather than putting one inside a call to `world` or a creature: `local p = test.player()` and then `world.spawn(kind, p.position)`, not `world.spawn(kind, test.player().position)`.

<!-- page: functions | Files of commands, run by themselves or by a command of your own: scores, tags and rules with no code -->

## Functions: files of commands

A function is a text file in the creation's `functions/` folder, one command a line, with `#` before a note. `potluck.toml` says which run by themselves:

```toml
[functions]
load = ["setup"]              # functions/setup.txt, each time the creation starts
tick = ["loop"]               # 20 times a second

[functions.on]                # as a player does something
player_fell = "respawn"
block_placed = "count"
```

```text
# functions/setup.txt
scoreboard objectives add points

# functions/count.txt: @s put the block down, and ~ ~ ~ is where
execute if block ~ ~ ~ Hay run scoreboard players add @s points 1
execute if score @s points matches 10.. run title @a We have a winner!
```

- **What sets one off:** `player_joined`, `player_left`, `player_fell`, `player_hit`, `block_placed`, `block_broken`, `block_used`, `item_placed` and `item_used`. The function runs as the player (`@s`), where the block was or where they fell. For `player_hit` it's as whoever hit, at whoever was hit, so `@p` is the one who was hit. A function can also run another (`function count`), or itself later (`schedule function count 5s`).
- **What they can use:** `scoreboard`, `tag`, `team` and `data` for what the game remembers; `execute` for who, where and if; `summon` and `kill` for your own creatures; `give` and `clear` for your own blocks and items; `setblock`, `fill` and `clone` inside your areas (`@potluck/arena`); `title`, `tellraw` and `playsound`. The field guide on the website has every command. No function can use `op`, `deop`, `staff`, `kick`, `ban`, `pardon`, `allow`, `log`, `undo`, `msg`, `r`, `p`, `help`, `find`, `home`, `worlds`, `spectate`, `ai`, `trigger` or `reload`.
- **Scores that count by themselves:** `scoreboard objectives add falls deaths` counts each player's falls in survival, `player_kills` counts the players each one beats (someone who falls within 10 seconds of their hit, where players can hurt each other), and `level` is always their XP level.
- **Showing scores:** `scoreboard objectives setdisplay sidebar points` shows your objective's ten highest scores at the side of the screen, to the players in your areas; `setdisplay sidebar` alone takes them off. `team add reds red` makes a team whose players' names are red while they're in your areas.
- **By hand:** once it's shared, you can type `/scoreboard`, `/tag`, `/team` and `/data` for your creation in a world that runs it and has cheats on, to see or set what its functions keep.
- **What a command came to:** `execute store result score #left n if entity @e[type=yourcreation:sheep]` keeps how many it found, and `store success` keeps 1 or 0. It goes for how many were given, tagged or taken, and for what `scoreboard players get`, `data get`, `xp query` and `time query` say. What `fill`, `clone` and a function come to isn't known at once: have the function set a score.
- **Whom they reach:** players standing in one of your creation's areas, and your own creatures. Anyone else isn't found.
- **Names are your own.** Your scores, tags, teams and data are kept apart from every other creation's, with the world, so `points` is only ever yours. Someone who runs the world writes it `yourcreation:points`. A creation keeps 64 KB of data at most.
- **Limits:** one run stops at 1,000 commands, 32 functions deep or 262,144 blocks. When the world falls behind, tick functions miss runs and don't make them up. One that stops at a limit 20 times in a row is turned off until the creation starts again. What goes wrong is in the log in Look inside, with its file and line.
- They work in worlds with cheats off too: a function can do no more than your code.

## Commands of your own

A table in `potluck.toml` gives your creation a command, and a function does the work (or your code, below):

```toml
[commands.start]                       # /yourcreation start 4 red
about = "Starts a round"               # for /help
args = ["rounds: whole 1..8 = 4", "color: word red|blue = red"]
run = "start"                          # functions/start.txt
who = "operator"                       # player, operator or developer
alias = true                           # also /start, if nothing else wants it
```

```text
# functions/start.txt
scoreboard players set #rounds points $rounds
team join $color @s
title @a The $color team goes first!
```

- **Who:** `player` is everyone in the world, as a part of your game. `operator` is whoever runs the world, and you; it's what you get when you leave `who` out. `developer` is only you.
- **Arguments** are `name: kind`, in order: `whole 1..8`, `word red|blue`, `player` (a name), `item`, `block`, and `text` (the rest of the line, so it comes last). Add ` = 4` for what it is when it's left out. Errors and Tab come from these, with nothing for you to do. 32 commands and 6 arguments each at most.
- **A world has its own** in the same way: the same tables in its `world.toml`, with the files in its `functions/` folder, typed `/here start`. Those run as an op's commands, so they need cheats on, and they go along when the world is shared.
- **`$rounds`** in the function, and in the functions it runs, is what was typed. It's always one finished value: by itself where an argument goes, inside a name (`#$color`, `@a[team=$color]`) when it's only letters and digits, or anywhere in words and JSON. It's never read as a command or a selector, so nobody can type one into yours.
- **`@s`** is whoever typed it, and your function can answer them (`title @s ...`) wherever they are. Otherwise it reaches what your other functions do.
- Younger players get your commands only once your creation is checked for all ages, and never a `text` argument.
- If your creation's id is one of Potluck's own commands (`weather`), its commands start with the id and your market code, as `/help` shows.

To ask players something and let each answer once: `scoreboard players enable @a choice`, then `/trigger yourcreation:choice set 2` sets their own score in your objective `choice`.

## Commands from code (`@potluck/command` 0.1)

Leave `run` out of `[commands.start]` and your code answers it:

```luau
local command = require("@potluck/command@0.1")

command.on("start", function(player, args)
	if playing then return false, "A round is on already." end
	begin(args.rounds)
	return "Starting " .. args.rounds .. " rounds."
end)
```

- **`command.on(name, fn)`** hears the player who typed it (nil from a server's console) and what they typed: numbers for `whole`, a player for `player`, words for the rest. Return nothing, words for them to read, or `false` and why it didn't work. What your code changes this way isn't for `/undo`.
- **`command.run(line, { player = p, at = pos }?, done?)`** runs a command as a line of your functions would: `player` is `@s` and `at` is `~ ~ ~`. It can do what your functions can, in worlds with cheats off too, and it's in the world's log. It happens on the next frame, and then `done(ok, count, why)` is called: `count` is how many it worked for. It returns false when 64 of yours wait already. To do the same thing 20 times a second, use a tick function instead.
- **Scores and tags**, for a player or a made-up name like `"#round"`: `command.score(who, objective)` (nil with none), `command.set_score(who, objective, n)` (nil clears it, and an objective that isn't there is made), `command.add_score(who, objective, n)`, `command.tagged(who, tag)` and `command.tag(who, tag, on?)`. They're the ones your functions use.
- **Data** that `/data` and your functions read: `command.data("state", "doors.north")` and `command.set_data("state", "doors.north", { open = true })`, where nil takes it away. Leave the place out for all of it.
- In your creation's tests, nothing that `command.run` asks for happens.

<!-- page: found | Genres, themes and how players find it -->

## Being found: genres, themes and what a game says about itself

Players look for something to play by genre, by theme and by how many of them there are. Say so in `potluck.toml` (all of it optional):

```toml
themes = ["cozy", "winter"]     # up to three, for any kind of creation

[game]
genres = ["party", "versus"]    # up to three
players = [2, 16]               # the fewest and the most who can play
minutes = 8                     # about how long one go takes
teams = true
```

- Genres: `party`, `survival`, `coop`, `versus`, `racing`, `building`, `puzzle`, `roleplay`, `minigames`, `showcase`.
- Themes: the seasons `winter`, `spring`, `summer`, `autumn`; one holiday from `new-year`, `lunar-new-year`, `valentines`, `easter`, `independence-day`, `halloween`, `diwali`, `thanksgiving`, `hanukkah`, `christmas`; and the styles `cozy`, `spooky`, `cute`, `retro`, `sci-fi`, `fantasy`, `western`, `underwater`, `space`, `farm`, `transport`. A holiday's games get a row of their own at the top while it's on, every year, so a holiday game is worth sharing a few weeks early.
- **Holidays.** `world.holiday("christmas")` (world 0.54) is whether it's that holiday's time of year, and `world.holiday()` is the one on now, or nil. So a game you already have can dress up for it and go back by itself: name the theme, and put snow and lights up while it's on. The game keeps its rating and favorites from year to year, and changing it for the new year puts it with the new games again. Each big holiday has a jam that's announced eight weeks before.
- `film = true` in `[game]` lets players use the free camera anywhere in it, for making videos. The camera crew, which follows a player like an operator for watching and recording, works in any game, but in a mini game that leaves `film` out it keeps its shots close to the player, so it can't be used to look over walls. A game that sets its own camera with `@potluck/stage` keeps it: the crew steps aside. Leave it out where seeing round corners would spoil the game; anyone watching a round can use it already.
- `pad = false` in `[game]` only if something in it can't be done on a controller. Better: make it work.
- Pick what's true. A person looks at it, and a game that's only labeled Christmas doesn't stay in the row.

<!-- page: start -->

## Rules of the sandbox

- No files, no network, no other creation's memory. `os`, `io` and loading bytecode aren't there.
- Each creation gets 32 MB and a slice of each tick (15 ms for its timers, events and creatures together, counting only while its code runs, not while the computer is busy with something else); a loop that never ends is stopped with an error. When a world's creations together take more than 25 ms of a tick, the ones still to run hear their events and timers but their creatures' `tick` waits a tick, with the time it missed in `dt`, so use `dt` rather than counting ticks. A client half gets 16 MB and 4 ms a frame on its player's game.
- At most 64 creatures and 28 kinds per creation.
- Creations can't shake, roll or zoom the player's camera, and can't cover the game's own menus: their lines and questions sit under them.

## Testing

Run the world (alone is fine), stand near your creation, save the file, and watch it change. Look inside it (L, or D-pad left on a pad) for its log and any error, and for how it's doing against its budgets: how long its ticks take of their 15 ms, on average and at most lately, and its memory of 32 MB.

To check it keeps doing what it should as you change it, give it tests of its own in `test.luau` (see `@potluck/test`) and run them with the dev bridge's `test` tool or `potluck-server --test=<its folder>`.

### The type checker

Each time you save one of your own creations, the game runs Luau's type checker over its files with the API's types (`types/potluck.d.luau`), and Look inside lists what it found under **The type checker spotted**, with the file and line. It speaks up only when it's sure something is wrong:

- a name a module doesn't have (`world.spwan`, with the name it probably should be);
- a global that isn't one (`pritn`);
- a call given too many or too few values;
- a plain value of the wrong kind: text where a number goes, or a word an option doesn't take (`at = "middle"`).

Everything it can only guess at stays quiet, so no hints doesn't mean the code is right; tests do that. `--!strict` at the top changes nothing: it checks every file as strictly and still says only what it's sure of. `--!nocheck` on a file's first line leaves that file out, if it's ever wrong. The dev bridge's `check` tool and `potluck-server --typecheck=<its folder>` (or an id, or `all`; it ends with 1 if it found anything, for scripts) run the same checks.

### With a coding helper: the dev bridge

A coding helper on the same computer can work with the game while you play: choose **Workshop, Make with an AI helper** and turn it on (or turn on **Settings, Online, Dev bridge for coding helpers on this computer**, or start the game with `--bridge`) and add `http://127.0.0.1:47130/mcp` to the helper as an MCP server over HTTP (in Claude Code, `claude mcp add --transport http potluck http://127.0.0.1:47130/mcp`). It answers only programs on this computer, and it's off until you turn it on. Its tools:

- `creations`: every creation in the game, which are running, the folder each of yours is in, their errors, knobs, actions, creatures, memory and load time.
- `guide`: this guide: the start of it and the list of its pages, or one `page`, a finished `example` to read, or the API's `types`.
- `new_game`: starts a game of the player's own from a starting shape that works (a team arena, an obstacle run, collect and upgrade, co-op defense, hide and seek or a story walk), or from any creation you name, in a new folder. It also offers ready-made requests (MCP prompts): make a mini game, give my game its own look, find out why it's slow, get it ready to share.
- `reload`: reads a creation's folder again and starts or restarts it, keeping its creatures; an error says which file and line, and the last good version keeps running. A new folder in your creations folder is a new creation: give it a `potluck.toml` and `main.luau` and reload it by the folder's name (it gets this file and the types).
- `log`: what it printed, its last error, and its client half's lines.
- `run`: a few lines of Luau inside a running creation, as if they were part of its code (`return #require("@potluck/world").creatures()`), with what they printed and returned. Its files' locals aren't reachable, and it has one tick's time.
- `test`: runs its own tests (`test.luau`, as saved in its folder) in a copy of the world, and says which cases passed and why the others failed, with the line and what it printed. Nothing it does reaches the world.
- `check`: runs the type checker over its files as saved, and lists what it's sure is wrong, with the file and line (see The type checker above).
- `publish`: shares one of your own creations on the market as you, by its code (`to` is `code`, the default) or to Everyone (`everyone`, listed once a moderator has looked at it). The game asks you first, naming the creation and who can see it, and nothing is shared unless you say yes; the helper waits up to two minutes for your answer. Sharing again makes the next version. The picture on its card is always one the game took: the last `screenshot` with `cover`, or else the game's own picture of the creation. Picture files in the folder aren't used. The player can take one with no helper too: **Take cover picture** in the pause menu while playing their own game, or on a running creation's page. Run `test` and `check` before it. The maker can also do two things under Share: **Test with friends** makes a draft code only their friends can load, for a week, with no review and no listing, and **Go back a version** puts the version before a broken one out again.
- `tweak`: turns one of its knobs, as Tweak does.
- `look_around`: where you are and what's near you: the block you look at, creatures with their creation, kind, rider and the fields their code keeps, other players, the blocks about and the time of day.
- `saves`: what one of your own running creations keeps for the players in this world (`@potluck/saves`), and how much of the 64 KB each uses. With `start_over` and a `player` it empties theirs first and `saves.ready` calls again, to try the first time someone plays. It never touches progress on LinuxGroove's servers.
- `hud_preview`: a running creation's HUD, and its screen if one is open, drawn by itself at a handheld's, a desktop's and a 4K screen's size, with what runs off which screen, words too small and what overlaps. `reload` first.
- `play`: tries what you made. With `steps` it presses the game's buttons in your world for up to 20 s (`[{ "walk": [0, 1], "seconds": 2 }, { "press": ["dash"] }, { "picture": true }]`) and says where you ended up, what creations printed and what's on the screen; it works creations' own screens and questions, never Potluck's menus. With `creation` and `bots` it has bots play that creation in a copy of the world for `seconds` of the game's time, and says what the first of them saw, what was printed, what went wrong and how long the ticks took.
- `numbers`: how a creation the player shared is doing on the market: players by day, minutes played, who comes back, where people find it, and what they say. Totals only.
- `find_parts`: looks on the market for creatures, items, blocks and HUDs of others' you may use, with the code and version for `[uses]`, the license and the credit to give.
- `screenshot`: the screen as it is, as a picture. With `cover` set to one of your creations' ids the game also keeps the picture as that creation's cover, for `publish` to send.

<!-- page: sky -->

## Gates and titles (`@potluck/holo` 0.2)

`holo.gate(key, spec)` places a glowing gate (`style` `"rift"`, `"glyph"` or `"voxel"`, `at` the bottom middle of the opening, `facing`, `width`, `height`, `color`, `color2`, `frame`), `holo.title(key, spec)` a title (`style` `"rift"`, `"glyph"`, `"voxel"` or `"graffiti"`, `text`, `line2`, `at`, `width` in blocks from 20 blocks away, `color`). `holo.remove(key)`, `holo.clear()` and `holo.list()` manage them, and `holo.sign(at, lines?)` reads or writes a Sign block's lines. They are the same for everyone and saved with the world. Add `holo = "0.1"` to `[needs]`. See docs/portals.md.

<!-- page: games -->

## Arenas for mini games (`@potluck/arena` 0.3)

For a game that takes a whole world over, as Bed Wars, Sky Wars and Build Battle do: build the map, say what players may change in it, and put it back after every round.

```luau
local arena = require("@potluck/arena@0.3")
arena.fill(vector.create(150, 70, -600), vector.create(230, 70, -520), "Stone")   -- a floor
arena.area("map", { min = vector.create(120, 40, -630), max = vector.create(260, 110, -490), rule = "placed", breaks = { "Red bed" } })
arena.area("plot 1", { min = a, max = b, rule = "open", players = { player.id } })    -- only its builder
arena.area("ring", { min = a, max = b, rule = "all", pvp = true })   -- the world's own fighting reaches players here when the world has pvp on (0.3)
arena.keep("map")              -- what's there now is what reset goes back to
arena.confine(player, lo, hi)   -- keeps them inside that box, and they push no creatures; arena.confine(player) lets them go (0.2)
arena.mode(player, "spectator") -- floats, unseen, changes nothing; "survival", "creative", or nil for the world's
local n = arena.reset("map")   -- after the round: every block changed in it put back
if arena.placed(at) then ... end -- a player put that block there since
```

- In an area the host checks every block a player changes: `rule = "all"` nothing, `"placed"` (the default) blocks put down anywhere there's room and broken only if players put them there, `"open"` anything. `players` lets only those ids change anything; `breaks` names blocks anyone may break whatever the rule. Where areas overlap the smallest decides. 64 areas in a world, 1024 blocks a side; they aren't saved, so say them when the creation starts. Blocks your own code changes are never checked.
- `arena.reset(key)` puts back every block changed inside the area, by anyone, since it was made or last kept. Keep maps in the sky away from the island, so nothing else in the world is in the way.
- `arena.fill(a, b, block)` fills a box, up to 262,144 blocks a call.
- `test.place` and `test.dig` (test 0.15) return false where an area refuses that player.
- Add `arena = "0.1"` to `[needs]`. Base creations that use it run only in worlds that name them (a server's `base = "only"` and `base_only`).

### Making a mini game

A mini game is a creation with `minigame = true` in its potluck.toml. It takes a whole world over, so it runs only where it's asked for: its page under **Play** on the title screen (alone, or **Host for friends**: a private world with a code, a waiting room and teams), a kept world that enables it, or a server's `[[world]] game = "CODE"` (a pool of copies behind the Lobby, always day, no land).

The quickest start is **New game** in the Workshop, which gives you a whole small game to change: a team arena (Zone Rush), an obstacle run, collect and upgrade, co-op defense, hide and seek, or a story walk. The first, fourth and fifth are played in rounds. In those, keep `round.luau`, the same file in every mini game: it makes the waiting room, the countdown, rounds, spectators for late joiners, the clock and lines on the left, and putting the map back. You give `round.new` the game's `room` (the waiting room's title), `build` (the map, made a piece at a time), `start(ids)`, `tick(dt)`, `reset`, and optionally `lines`, `joined` and `left`; call `round.finish(r, "Red wins")` when it's over. Everyone in a round is in survival with empty pockets, and the host who is playing is held to it as a guest is. Count wins and plays with `game.add(board, player, n)`, so they add up across copies and on a server's boards. Set `min`, `max`, `wait` and `length` as `tweak` knobs, so a host can change them.

Keep the map in the sky near (192, 70, -560), start it from the first tick of the creation, and test it with `test.player` and `test.wait`, as Zone Rush's test.luau does.

# Tutorial 4: A vehicle

**You'll end up with:** a **Go-kart** you craft, set down, drive, honk and pick up, with five tests.
**Time:** about 30 minutes.
**You need:** [Tutorial 3](03-first-creature.md).

A vehicle is a creature with `rideable = true`. Make `go-kart` with these three files.

## potluck.toml

```toml title=go-kart/potluck.toml
name = "Go-kart"
by = "You"
kind = "vehicle"
about = "A little go-kart. Make one at the Workbench from planks and copper, use it to set it down, Interact to climb in and steer it with your movement, and press Horn to beep. Bop an empty one to pick it back up."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.25"
tweak = "0.1"
input = "0.1"
sound = "0.3"

[actions.horn]
name = "Horn"
pad = "X"
keys = "F"

# a horn: two short, bright notes
[sounds.horn]
caption = "A go-kart beeps"
wave = "square"
pitch = [440, 440, 554, 554]
length = 0.45
attack = 0.01
decay = 0.2

[items.go_kart]
name = "Go-kart"
kind = "material"
stack = 1
recipe = { Planks = 4, "Copper ingot" = 2 }
colors = { r = "#d6402f", d = "#9c2b20", k = "#2a2a2e", g = "#8a8a94", y = "#ffd84a" }
picture = """
................
................
................
................
......rrrr......
.....rddddr.....
....rrrrrrrr....
..rrrrrrrrrrrr..
.yrrrrrrrrrrrry.
.rrrrrrrrrrrrrr.
..kkk......kkk..
.kkgkk....kkgkk.
.kkkkk....kkkkk.
..kkk......kkk..
................
................
"""
```

`[actions.horn]` declares a button with its pad button and key, so the game and the market know it before any code runs. Players can move it in Settings.

## main.luau

```luau title=go-kart/main.luau
--!strict
-- Go-kart: a rideable little car. Use the Go-kart item to set one down,
-- Interact to climb in, steer with your movement and press Horn to beep.
-- Bop an empty kart to pick it up again.

local world = require("@potluck/world@0.25")
local tweak = require("@potluck/tweak")
local input = require("@potluck/input")
local sound = require("@potluck/sound@0.3")

local knobs = tweak {
	speed = { 6, min = 2, max = 14, label = "Top speed", order = 1 },
	paint = { "#d6402f", label = "Paint", order = 2 },
	free = { 1, min = 0, max = 4, label = "Karts waiting at the start", order = 3 },
}

local Kart = world.creature {
	name = "Go-kart",
	speed = knobs.speed,
	rideable = true,
	seat = 0.55,
	count = math.floor(knobs.free),
	home = "start",
	body = {
		{ "chassis", size = { 0.9, 0.18, 1.5 }, at = { 0, 0.3, 0 }, color = knobs.paint },
		{ "nose", size = { 0.6, 0.16, 0.4 }, at = { 0, 0.36, -0.8 }, color = knobs.paint },
		{ "seat", size = { 0.5, 0.3, 0.4 }, at = { 0, 0.5, 0.35 }, color = "#2a2a2e" },
		{ "wheel_front_left", size = { 0.16, 0.34, 0.34 }, at = { -0.5, 0.17, -0.5 }, color = "#222226" },
		{ "wheel_front_right", size = { 0.16, 0.34, 0.34 }, at = { 0.5, 0.17, -0.5 }, color = "#222226" },
		{ "wheel_back_left", size = { 0.18, 0.4, 0.4 }, at = { -0.5, 0.2, 0.5 }, color = "#222226" },
		{ "wheel_back_right", size = { 0.18, 0.4, 0.4 }, at = { 0.5, 0.2, 0.5 }, color = "#222226" },
		{ "light_left", size = { 0.12, 0.1, 0.05 }, at = { -0.22, 0.4, -1.02 }, color = "#ffe98a", glow = true },
		{ "light_right", size = { 0.12, 0.1, 0.05 }, at = { 0.22, 0.4, -1.02 }, color = "#ffe98a", glow = true },
	},
}

-- the horn is an action in potluck.toml. Its button works while you ride a
-- kart, and each kart checks every tick whether its rider pressed it
local honked: { [number]: boolean } = {}
input.on("horn", function(player)
	honked[player.id] = true
end)

function Kart:tick(dt: number)
	local rider = self.rider
	if rider and honked[rider.id] then
		honked[rider.id] = nil
		self:say("Beep beep!")
		sound.play("horn", { at = self })
	end
end

-- Interact on a free kart climbs in; this runs when someone does
function Kart:ridden(player)
	self:say("Vroom!")
end

-- bop an empty kart to pick it up: it goes back in your pockets
function Kart:hit(player)
	if self.rider then
		return
	end
	if world.give(player, "Go-kart", 1) == 1 then
		self:remove()
	end
end

-- using a Go-kart item sets one down in front of you
world.on("item_used", function(player, item: string?, aim: vector)
	if item ~= "Go-kart" then
		return
	end
	if world.has(player, "Go-kart") < 1 or not world.take(player, "Go-kart", 1) then
		return
	end
	local ahead = player.position + vector.create(aim.x, 0, aim.z) * 2.5
	world.spawn(Kart, vector.create(ahead.x, world.top(ahead.x, ahead.z) + 1, ahead.z))
end)
```

Points worth reading slowly:

- `rideable` and `seat`: a rider's movement steers it at `speed`.
- `input.on("horn", …)` hears every press while the player is on one of this creation's creatures, so each kart checks it's its own rider.
- `world.on("item_used", …)` runs when a player presses Interact with an item in hand and nothing else takes it. `aim` is the way they look.
- `world.take`, `world.give` and `self:remove()` move the kart between the world and pockets.

## Tests

```luau title=go-kart/test.luau
--!strict
local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.25")

local function karts(): { any }
	local all = {}
	for _, id in world.creatures(test.kind("Go-kart")) do
		table.insert(all, test.creature(id))
	end
	return all
end

test.case("a kart is waiting at the start", function()
	test.same(#karts(), 1, "karts")
end)

test.case("the Go-kart item sets a kart down in front of you", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Go-kart"] = 1 } })
	test.hold(p, "Go-kart")
	test.use_item(p, vector.create(0, 0, -1))
	test.wait(1)
	test.same(#karts(), 2, "karts")
	test.same(world.has(p, "Go-kart"), 0, "Go-karts left in Ada's pockets")
end)

test.case("in creative the Go-kart item is never used up", function()
	local p = test.player("Ada")
	test.hold(p, "Go-kart")
	test.use_item(p, vector.create(0, 0, -1))
	test.wait(1)
	test.use_item(p, vector.create(0, 0, -1))
	test.wait(1)
	test.same(#karts(), 3, "karts")
end)

test.case("riding, the horn beeps", function()
	local p = test.player("Ada")
	local k = karts()[1]
	test.move(p, k.position + vector.create(1.5, 0, 0))
	test.ride(p, k)
	test.press(p, "horn")
	test.wait(1)
	test.check(test.heard("horn") >= 1, "it beeped")
end)

test.case("bopping a kart you set down picks it up again", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Go-kart"] = 1 } })
	test.hold(p, "Go-kart")
	test.use_item(p, vector.create(0, 0, -1))
	test.wait(1)
	local set_down = karts()[2]
	test.move(p, set_down.position + vector.create(1.5, 0, 0))
	test.hit(p, set_down)
	test.wait(1)
	test.same(world.has(p, "Go-kart"), 1, "Go-karts in Ada's pockets")
	test.check(test.creature(set_down.id) == nil, "the kart is gone")
end)
```

```bash
target/release/potluck-server --typecheck=/path/to/creations/go-kart
target/release/potluck-server --test=/path/to/creations/go-kart
```

**You should see:** `5 of 5 cases passed`.

## Publish it

Check it with `target/release/potluck-share check /path/to/creations/go-kart` (from source), then in the game: **Creations in this world**, Go-kart, **Look inside**, **Share**, then **Share by code only** or **Share to Everyone**. Sharing again later makes a new version.

## Troubleshooting

> **The Horn button isn't there.** It shows only while you ride. Check `[actions.horn]` and `input` under `[needs]`.

## Next

[Tutorial 5: A mini game](05-a-mini-game.md). Creatures can also pull each other (`world.hitch`, world 0.49): see [the API page](https://linuxgroove.github.io/potluck/make/api.html).

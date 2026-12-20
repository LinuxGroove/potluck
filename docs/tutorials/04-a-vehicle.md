# Tutorial 4: A vehicle

**You'll end up with:** a **Go-kart** you can drive. You make it at the Workbench from planks and copper, set it down anywhere with one button, climb in, steer with your movement, beep a horn, and pick it up again. It's a `vehicle` on the market, with tests.
**Time:** about 45 minutes.
**You need:** [Tutorial 3](03-first-creature.md) done. A vehicle is a creature you can ride, so you'll use everything you know about bodies, knobs and sounds, and add three new things: **riding**, **buttons of its own**, and an **item** that sets it down.

![The Go-kart, drawn the way the field guide draws creatures](img/vehicle-go-kart.jpg)

## Step 1: A body that can be ridden

Make the folder, and a `potluck.toml` that says this is a `vehicle`:

```bash
mkdir go-kart
cd go-kart
```

```toml title=go-kart/potluck.toml
name = "Go-kart"
by = "You"
kind = "vehicle"
about = "A little go-kart you can climb into and drive."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.11"
```

`kind = "vehicle"` is what the market lists it under, next to the game's own boats, rails and balloon.

What makes it a vehicle is `rideable = true` on the creature. Make `main.luau`:

```luau title=go-kart/main.luau
--!strict
-- Go-kart: a rideable little car.

local world = require("@potluck/world@0.11")

world.creature {
	name = "Go-kart",
	speed = 6,
	rideable = true,
	seat = 0.55,
	count = 1,
	home = "start",
	body = {
		{ "chassis", size = { 0.9, 0.18, 1.5 }, at = { 0, 0.3, 0 }, color = "#d6402f" },
		{ "nose", size = { 0.6, 0.16, 0.4 }, at = { 0, 0.36, -0.8 }, color = "#d6402f" },
		{ "seat", size = { 0.5, 0.3, 0.4 }, at = { 0, 0.5, 0.35 }, color = "#2a2a2e" },
		{ "wheel_front_left", size = { 0.16, 0.34, 0.34 }, at = { -0.5, 0.17, -0.5 }, color = "#222226" },
		{ "wheel_front_right", size = { 0.16, 0.34, 0.34 }, at = { 0.5, 0.17, -0.5 }, color = "#222226" },
		{ "wheel_back_left", size = { 0.18, 0.4, 0.4 }, at = { -0.5, 0.2, 0.5 }, color = "#222226" },
		{ "wheel_back_right", size = { 0.18, 0.4, 0.4 }, at = { 0.5, 0.2, 0.5 }, color = "#222226" },
		{ "light_left", size = { 0.12, 0.1, 0.05 }, at = { -0.22, 0.4, -1.02 }, color = "#ffe98a", glow = true },
		{ "light_right", size = { 0.12, 0.1, 0.05 }, at = { 0.22, 0.4, -1.02 }, color = "#ffe98a", glow = true },
	},
}
```

- `rideable = true` lets a player climb on with Interact. While they ride, their movement steers it at its `speed` (6 blocks a second).
- `seat = 0.55` is how high above the ground the rider sits.
- The body is a list of boxes, as in Tutorial 3. This one has a chassis, a seat, four wheels, and two headlights with `glow = true` so they shine.

Open **Creations in this world** (Esc, then it's in the list; the game finds new folders when you open it), **Bring in** the Go-kart with **F**, and look near where you start.

**You should see:** a small red kart. Walk up to it and press **F** (X on a pad) to climb in. Move to drive. **B** or **Shift** gets you off.

## Step 2: Tweak it and give it a horn

Players change what a creation *is* with knobs, and what it *does* with **buttons of its own**: actions. Update `potluck.toml` to ask for Tweak, input and sound, and to define the Horn button and its sound:

```toml title=go-kart/potluck.toml
name = "Go-kart"
by = "You"
kind = "vehicle"
about = "A little go-kart you can climb into and drive, with a horn."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.11"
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
```

The `[actions.horn]` table names the button (`name`), a pad button (`pad`) and a key (`keys`). The game shows it at the bottom of the screen while you ride, and **Settings, Controls, Keys and mouse, Ride and mini game buttons** lets players move it to buttons they like better. A sound is made from numbers: a `square` wave that plays two quick notes.

Now the code. Replace `main.luau`:

```luau title=go-kart/main.luau
--!strict
-- Go-kart: a rideable little car with a horn.

local world = require("@potluck/world@0.11")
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
```

What's new:

- `knobs` has `speed`, `paint` and `free` (how many karts wait at the start). Tweak shows all three.
- `input.on("horn", ...)` runs when someone presses Horn. It writes down *who* honked. The kart checks, each tick, whether its rider did, and beeps. (Every kart sees every honk, which is why it checks `self.rider`.)
- `sound.play("horn", { at = self })` plays the sound from the kart, so everyone near it hears.

**You should see:** *Go-kart reloaded.* Climb in, and a **Horn** button shows at the bottom. Press it: a speech bubble says *Beep beep!* and you hear two notes. Open **Look inside**, then **Tweak**, and try a different **Paint** color or a higher **Top speed**.

## Step 3: An item that sets it down

A kart that's only at the start isn't much of a vehicle. Let's make it something you carry. The creation makes an **item** (just as in Tutorial 2) and sets a kart down when you use it. Replace `potluck.toml` one more time (the new part is `[items.go_kart]` at the end, and the world version is `0.25`, the first to have items):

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

`kind = "material"` is a plain thing to carry, and `stack = 1` means one to a slot. The `recipe` is four planks and two copper ingots, and Workbench lists it. (A name with a space in it, like `Copper ingot`, goes in quotes as a key.)

And the whole code, with the pieces that set a kart down and pick it up:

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

How it works:

- `world.on("item_used", ...)` hears a player press Interact with something in hand, while looking at nothing in particular. `item` is the name of what they hold, and `aim` is a vector for which way they're looking.
- We only care about the `"Go-kart"` item. If they have one, we `take` it from their pockets (in creative, you always have everything, so nothing is used up) and `spawn` a kart 2.5 blocks ahead.
- `Kart:hit` runs when a player bops it. If nobody is riding, the kart goes back into their pockets (`world.give`) and `self:remove()` takes it out of the world.
- `Kart:ridden` runs when someone climbs in, for a cheery *Vroom!*.

**You should see:** open **E**, search `go-kart` (it's on the **From creations** page), hold it, look at the ground and press **F** (X on a pad). A kart appears in front of you. Bop it with an empty hand and it's back in your hotbar.

In survival you make it at the Workbench: lay four planks and two copper ingots in the grid and the Go-kart comes out.

## Step 4: Give it tests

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

The first case checks the free kart at the start. The second gives Ada one Go-kart, has her hold it and use it, and checks that a second kart exists and the item is gone. The third checks that in creative, items aren't used up. The fourth rides and presses the horn (`test.press(p, "horn")` is the same as pressing it in the game) and checks that the sound played. The last sets a kart down and bops it back into the pockets.

Run them (the helper's `test` tool, or `target/release/potluck-server --test=/path/to/go-kart`). **You should see:**

```
Go-kart: 5 of 5 cases passed
  pass  a kart is waiting at the start (0.0 s of play)
  pass  the Go-kart item sets a kart down in front of you (1.1 s of play)
  pass  in creative the Go-kart item is never used up (2.2 s of play)
  pass  riding, the horn beeps (1.1 s of play)
  pass  bopping a kart you set down picks it up again (2.1 s of play)
```

And `Go-kart: nothing the type checker is sure is wrong` from the type checker.

> **Why the last test bops the one it set down:** the game keeps `count` karts in the world (the free one at the start), so if you picked *that* one up, the game would put a new one back. Tests have to think about that too.

## Step 5: Put it on the market

Check it: `target/release/potluck-share check /path/to/go-kart`. **You should see** `pass  Made for Potluck: a vehicle called Go-kart`, `pass  Items: makes 1 item of its own`, `pass  Sounds: makes 1 sound of its own`.

A creation with a button of its own gets a **pad friendly** mark on the market when every action has a pad button, and the Horn does. Share it as in Tutorial 2: Esc, **Creations in this world**, Go-kart, **Look inside**, **Share**, then **Share by code only** or **Share to Everyone**. A friend who loads the code can make their own karts with the recipe.

## You did it!

A vehicle with a body, knobs, a button and a sound of its own, an item that sets it down, and tests, shared on the market. Things to try next: add a second kind (a bigger kart, a bike) and give it a different `speed` and `seat`; make a recipe that needs a Go-kart; or remix the **Boats** creation, which rides the water, and compare.

> **Wagons and tethers.** Potluck's next API lets creatures pull each other: a wagon behind your kart. When it lands, this tutorial gets a step for it.

## Troubleshooting

> **I can't climb in.** Rideable creatures are boarded with **Interact** (F, or X on a pad), aiming at the kart and standing close. A kart someone else is riding can't be boarded.
>
> **The kart faces sideways or backwards.** A creature faces negative z: the front lights and nose go at a negative `z`.
>
> **The Horn button isn't there.** Actions show only while you ride one of the creation's creatures. Check `[actions.horn]` is in `potluck.toml` and `input = "0.1"` is in `[needs]`.
>
> **"it didn't start: sounds.horn: …"** A sound in `potluck.toml` has a setting it doesn't know. The message lists the ones it does.
>
> **Using the Go-kart item does nothing.** Hold it first, and aim at the sky or the ground a few blocks off, not at a creature or a block with something to do. (Interact on a block or creature is heard by them, not as `item_used`.)
>
> **The recipe isn't on the Workbench.** Make sure the names are exactly the game's: `Planks` and `Copper ingot`.

## Next

Tutorial 5 makes a mini game, and hosts it in your own game so friends can join.

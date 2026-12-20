# Tutorial 3: Your first creature

**You'll end up with:** the **Pocket cat**, a creature you designed: it has a body made of boxes, trots after anyone holding fish, runs off when it's bopped, purrs and sits still when you pat it, and has knobs for its fur color. It has tests, and you can share it on the market.
**Time:** about 45 minutes.
**You need:** [Tutorial 1](01-setup.md) and [Tutorial 2](02-first-creation.md) done. You'll use the same ideas, with a little code this time.

A creature is a `kind` with a **body** (boxes!), a few **behaviors** that the game already knows how to do, and optionally some **code** for the things only your creature does.

![The Pocket cat, drawn the way the field guide draws creatures](img/creature-pocket-cat.jpg)

## Step 1: Make the folder and say what it is

In your creations folder:

```bash
mkdir pocket-cat
cd pocket-cat
```

Make `potluck.toml`:

```toml title=pocket-cat/potluck.toml
name = "Pocket Cat"
by = "You"
kind = "creature"
about = "A small cat that trots after anyone holding fish, purrs and sits when you pat it, and bolts when it's bopped."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.11"
```

`kind = "creature"` says this is a living thing. `world = "0.11"` is the API module for creatures and the oldest version your cat needs.

**You should see:** one file in the folder.

## Step 2: Build its body

A body is a list of boxes. Each box has a `name`, a `size` (`{ width, height, depth }` in blocks), a place it sits `at` (`{ x, y, z }`, in blocks from the middle of its feet; y is up), and a `color`. **A creature faces negative z**, so its nose goes at a negative z and its tail at a positive one. A box marked `head = true` turns and bobs with the head, and `leg = true` swings when it walks.

Make `main.luau`:

```luau title=pocket-cat/main.luau
--!strict
-- Pocket Cat: a small cat.

local world = require("@potluck/world@0.11")

world.creature {
	name = "Pocket cat",
	speed = 2.4,
	count = 3,
	home = "start",
	body = {
		{ "body", size = { 0.3, 0.28, 0.6 }, at = { 0, 0.42, 0.05 }, color = "#d98c3f" },
		{ "belly", size = { 0.24, 0.1, 0.4 }, at = { 0, 0.3, 0 }, color = "#f5ead8" },
		{ "head", size = { 0.3, 0.26, 0.26 }, at = { 0, 0.62, -0.34 }, color = "#d98c3f", head = true },
		{ "nose", size = { 0.07, 0.05, 0.04 }, at = { 0, 0.6, -0.48 }, color = "#e88a8a", head = true },
		{ "ear_left", size = { 0.08, 0.1, 0.05 }, at = { -0.1, 0.8, -0.32 }, color = "#d98c3f", head = true },
		{ "ear_right", size = { 0.08, 0.1, 0.05 }, at = { 0.1, 0.8, -0.32 }, color = "#d98c3f", head = true },
		{ "eye_left", size = { 0.06, 0.06, 0.03 }, at = { -0.08, 0.66, -0.47 }, color = "#2b2b2b", head = true },
		{ "eye_right", size = { 0.06, 0.06, 0.03 }, at = { 0.08, 0.66, -0.47 }, color = "#2b2b2b", head = true },
		{ "leg_front_left", size = { 0.08, 0.26, 0.08 }, at = { -0.09, 0.13, -0.18 }, color = "#f5ead8", leg = true },
		{ "leg_front_right", size = { 0.08, 0.26, 0.08 }, at = { 0.09, 0.13, -0.18 }, color = "#f5ead8", leg = true },
		{ "leg_back_left", size = { 0.08, 0.26, 0.08 }, at = { -0.09, 0.13, 0.26 }, color = "#f5ead8", leg = true },
		{ "leg_back_right", size = { 0.08, 0.26, 0.08 }, at = { 0.09, 0.13, 0.26 }, color = "#f5ead8", leg = true },
		{ "tail", size = { 0.07, 0.07, 0.4 }, at = { 0, 0.55, 0.48 }, color = "#d98c3f" },
	},
}
```

The other lines of `world.creature`: `speed` is blocks a second, `count` is how many the game keeps in the world, and `home = "start"` is where they live: the hill where everyone starts.

Now get it into the game. Open **Creations** once so the game finds the new folder (or ask your helper to `reload pocket-cat`), enter your creative world, press **Esc**, choose **Creations in this world** and **Bring in** Pocket Cat (**F**).

**You should see:** a toast *Pocket Cat is running*, and within a few seconds three small orange cats wandering near where you start. Walk up to one and look at it. (With your helper: the `look_around` tool lists the cats near you, and `screenshot` takes a picture.)

> **Tip:** Aim at a cat and press **L** (D-pad left) for **Look inside**. It shows the creature's code, its log and any errors.

## Step 3: Give it behaviors

Behaviors are things the game already knows how to do, so you don't write any code for them. Add a `behaviors` table to the creature, after `home = "start",`:

```luau title=pocket-cat/main.luau
--!strict
-- Pocket Cat: a small cat that follows fish and runs off when it's bopped.

local world = require("@potluck/world@0.11")

world.creature {
	name = "Pocket cat",
	speed = 2.4,
	count = 3,
	home = "start",
	behaviors = {
		follow_food = { "Raw fish", "Cooked fish" },
		flee_when_hit = 8,
		chatter = { "Mrrp.", "Mew?", "Prrr." },
	},
	body = {
		{ "body", size = { 0.3, 0.28, 0.6 }, at = { 0, 0.42, 0.05 }, color = "#d98c3f" },
		{ "belly", size = { 0.24, 0.1, 0.4 }, at = { 0, 0.3, 0 }, color = "#f5ead8" },
		{ "head", size = { 0.3, 0.26, 0.26 }, at = { 0, 0.62, -0.34 }, color = "#d98c3f", head = true },
		{ "nose", size = { 0.07, 0.05, 0.04 }, at = { 0, 0.6, -0.48 }, color = "#e88a8a", head = true },
		{ "ear_left", size = { 0.08, 0.1, 0.05 }, at = { -0.1, 0.8, -0.32 }, color = "#d98c3f", head = true },
		{ "ear_right", size = { 0.08, 0.1, 0.05 }, at = { 0.1, 0.8, -0.32 }, color = "#d98c3f", head = true },
		{ "eye_left", size = { 0.06, 0.06, 0.03 }, at = { -0.08, 0.66, -0.47 }, color = "#2b2b2b", head = true },
		{ "eye_right", size = { 0.06, 0.06, 0.03 }, at = { 0.08, 0.66, -0.47 }, color = "#2b2b2b", head = true },
		{ "leg_front_left", size = { 0.08, 0.26, 0.08 }, at = { -0.09, 0.13, -0.18 }, color = "#f5ead8", leg = true },
		{ "leg_front_right", size = { 0.08, 0.26, 0.08 }, at = { 0.09, 0.13, -0.18 }, color = "#f5ead8", leg = true },
		{ "leg_back_left", size = { 0.08, 0.26, 0.08 }, at = { -0.09, 0.13, 0.26 }, color = "#f5ead8", leg = true },
		{ "leg_back_right", size = { 0.08, 0.26, 0.08 }, at = { 0.09, 0.13, 0.26 }, color = "#f5ead8", leg = true },
		{ "tail", size = { 0.07, 0.07, 0.4 }, at = { 0, 0.55, 0.48 }, color = "#d98c3f" },
	},
}
```

| Behavior | What it does |
|---|---|
| `follow_food` | Comes to anyone within 10 blocks who's holding one of these things |
| `flee_when_hit` | Runs 8 blocks away from whoever bops it |
| `chatter` | Says one of these now and then, and when you pat it |
| `wander` | (Always on unless you turn it off) it wanders near its home |

Save, and the game reloads it, keeping the cats where they are.

**You should see:** *Pocket Cat reloaded.* Now press **E** (Y on a pad), search for `raw fish` (it's on the **Food** page) and hold it. Walk toward a cat. **It trots to you** and stops a couple of blocks off, looking at you. Put the fish away and it wanders again. Bop it (left mouse button; the right trigger on a pad) and it runs away.

## Step 4: Add knobs

A **knob** is a setting that anyone can change with Tweak, without touching the code. Let's make the fur color and the number of cats into knobs. First tell the game your creation uses Tweak, in `potluck.toml`:

```toml title=pocket-cat/potluck.toml
name = "Pocket Cat"
by = "You"
kind = "creature"
about = "A small cat that trots after anyone holding fish, purrs and sits when you pat it, and bolts when it's bopped."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.11"
tweak = "0.1"
```

Then in `main.luau`, make a `knobs` table with `tweak`, and use `knobs.fur` where the fur color was. Replace the whole file:

```luau title=pocket-cat/main.luau
--!strict
-- Pocket Cat: a small cat that follows fish and runs off when it's bopped.

local world = require("@potluck/world@0.11")
local tweak = require("@potluck/tweak")

local knobs = tweak {
	count = { 3, min = 0, max = 8, label = "How many cats", order = 1 },
	fur = { "#d98c3f", label = "Fur color", order = 2 },
	belly = { "#f5ead8", label = "Belly and paws", order = 3 },
}

world.creature {
	name = "Pocket cat",
	speed = 2.4,
	count = math.floor(knobs.count),
	home = "start",
	behaviors = {
		follow_food = { "Raw fish", "Cooked fish" },
		flee_when_hit = 8,
		chatter = { "Mrrp.", "Mew?", "Prrr." },
	},
	body = {
		{ "body", size = { 0.3, 0.28, 0.6 }, at = { 0, 0.42, 0.05 }, color = knobs.fur },
		{ "belly", size = { 0.24, 0.1, 0.4 }, at = { 0, 0.3, 0 }, color = knobs.belly },
		{ "head", size = { 0.3, 0.26, 0.26 }, at = { 0, 0.62, -0.34 }, color = knobs.fur, head = true },
		{ "nose", size = { 0.07, 0.05, 0.04 }, at = { 0, 0.6, -0.48 }, color = "#e88a8a", head = true },
		{ "ear_left", size = { 0.08, 0.1, 0.05 }, at = { -0.1, 0.8, -0.32 }, color = knobs.fur, head = true },
		{ "ear_right", size = { 0.08, 0.1, 0.05 }, at = { 0.1, 0.8, -0.32 }, color = knobs.fur, head = true },
		{ "eye_left", size = { 0.06, 0.06, 0.03 }, at = { -0.08, 0.66, -0.47 }, color = "#2b2b2b", head = true },
		{ "eye_right", size = { 0.06, 0.06, 0.03 }, at = { 0.08, 0.66, -0.47 }, color = "#2b2b2b", head = true },
		{ "leg_front_left", size = { 0.08, 0.26, 0.08 }, at = { -0.09, 0.13, -0.18 }, color = knobs.belly, leg = true },
		{ "leg_front_right", size = { 0.08, 0.26, 0.08 }, at = { 0.09, 0.13, -0.18 }, color = knobs.belly, leg = true },
		{ "leg_back_left", size = { 0.08, 0.26, 0.08 }, at = { -0.09, 0.13, 0.26 }, color = knobs.belly, leg = true },
		{ "leg_back_right", size = { 0.08, 0.26, 0.08 }, at = { 0.09, 0.13, 0.26 }, color = knobs.belly, leg = true },
		{ "tail", size = { 0.07, 0.07, 0.4 }, at = { 0, 0.55, 0.48 }, color = knobs.fur },
	},
}
```

A knob is a table: its starting value first (a number, a `#color`, or `true` or `false`), then a `label` players see, and for numbers a `min` and `max`.

**You should see:** the cats keep right where they are, and, when you aim at a cat and press **L** for **Look inside**, a **Tweak** button. Open it: **Fur color** is a color you can change, and the cats change color as you do it. Try a gray cat.

## Step 5: Give it a purr, and something only it does

Two more things make a creature feel alive: a **sound**, and **code** that runs when something happens to it. Sounds are made from numbers, in `potluck.toml`. Replace the whole file:

```toml title=pocket-cat/potluck.toml
name = "Pocket Cat"
by = "You"
kind = "creature"
about = "A small cat that trots after anyone holding fish, purrs and sits when you pat it, and bolts when it's bopped."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.11"
tweak = "0.1"
sound = "0.3"

# a purr: a low rumble that comes and goes, about twenty times a second
[sounds.purr]
caption = "A cat purrs"
wave = "voice"
pitch = [62, 58, 64, 60]
length = 1.2
attack = 0.15
decay = 0.6
pulse = [20, 0.7]
formants = [300, 900]
breath = 0.3
rough = 0.8
```

Now the code. A creature's code is a few functions on the kind you made: `spawned` runs once when it appears, `tick` runs every tick, `used` runs when a player pats it (Interact), and `hit` when it's bopped. Replace `main.luau` one last time. It's the whole creation:

```luau title=pocket-cat/main.luau
--!strict
-- Pocket Cat: a small cat that follows fish, purrs when it's patted and
-- runs off when it's bopped.

local world = require("@potluck/world@0.11")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.3")

local knobs = tweak {
	count = { 3, min = 0, max = 8, label = "How many cats", order = 1 },
	fur = { "#d98c3f", label = "Fur color", order = 2 },
	belly = { "#f5ead8", label = "Belly and paws", order = 3 },
	purr = { 4, min = 1, max = 20, label = "Seconds it sits and purrs", order = 4 },
}

local Cat = world.creature {
	name = "Pocket cat",
	speed = 2.4,
	count = math.floor(knobs.count),
	home = "start",
	behaviors = {
		follow_food = { "Raw fish", "Cooked fish" },
		flee_when_hit = 8,
		chatter = { "Mrrp.", "Mew?", "Prrr." },
	},
	body = {
		{ "body", size = { 0.3, 0.28, 0.6 }, at = { 0, 0.42, 0.05 }, color = knobs.fur },
		{ "belly", size = { 0.24, 0.1, 0.4 }, at = { 0, 0.3, 0 }, color = knobs.belly },
		{ "head", size = { 0.3, 0.26, 0.26 }, at = { 0, 0.62, -0.34 }, color = knobs.fur, head = true },
		{ "nose", size = { 0.07, 0.05, 0.04 }, at = { 0, 0.6, -0.48 }, color = "#e88a8a", head = true },
		{ "ear_left", size = { 0.08, 0.1, 0.05 }, at = { -0.1, 0.8, -0.32 }, color = knobs.fur, head = true },
		{ "ear_right", size = { 0.08, 0.1, 0.05 }, at = { 0.1, 0.8, -0.32 }, color = knobs.fur, head = true },
		{ "eye_left", size = { 0.06, 0.06, 0.03 }, at = { -0.08, 0.66, -0.47 }, color = "#2b2b2b", head = true },
		{ "eye_right", size = { 0.06, 0.06, 0.03 }, at = { 0.08, 0.66, -0.47 }, color = "#2b2b2b", head = true },
		{ "leg_front_left", size = { 0.08, 0.26, 0.08 }, at = { -0.09, 0.13, -0.18 }, color = knobs.belly, leg = true },
		{ "leg_front_right", size = { 0.08, 0.26, 0.08 }, at = { 0.09, 0.13, -0.18 }, color = knobs.belly, leg = true },
		{ "leg_back_left", size = { 0.08, 0.26, 0.08 }, at = { -0.09, 0.13, 0.26 }, color = knobs.belly, leg = true },
		{ "leg_back_right", size = { 0.08, 0.26, 0.08 }, at = { 0.09, 0.13, 0.26 }, color = knobs.belly, leg = true },
		{ "tail", size = { 0.07, 0.07, 0.4 }, at = { 0, 0.55, 0.48 }, color = knobs.fur },
	},
}

function Cat:spawned()
	self.sit = 0
end

-- every tick: while it's sitting and purring it stays put; otherwise the
-- behaviors above do the rest
function Cat:tick(dt: number)
	if self.sit > 0 then
		self.sit -= dt
		self:stop()
	end
end

function Cat:used(player)
	self.sit = knobs.purr
	self:stop()
	self:face(player.position)
	self:say("Purr...")
	sound.play("purr", { at = self })
end
```

Things to notice: `self` is the one cat. A field you give it, like `self.sit`, is remembered for that cat, and it even survives a reload. `knobs.purr` is a number the player can change. Because your behaviors run first and your code has the last word, `self:stop()` in `tick` is what keeps a purring cat from following fish.

**You should see:** *Pocket Cat reloaded.* Walk up to a cat and press **F** (X on a pad). It stops, turns to face you, says *Purr...* in a speech bubble, and you hear a purr. It stays put for four seconds, and then wanders off again.

## Step 6: Give it tests

Make `test.luau`:

```luau title=pocket-cat/test.luau
--!strict
local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.11")

local function cats(): { any }
	local all = {}
	for _, id in world.creatures(test.kind("Pocket cat")) do
		table.insert(all, test.creature(id))
	end
	return all
end

local function far(a: vector, b: vector): number
	return vector.magnitude(vector.create(a.x - b.x, 0, a.z - b.z))
end

test.case("three cats live on the hill", function()
	test.same(#cats(), 3, "cats")
end)

test.case("holding fish, a cat comes trotting", function()
	local p = test.player("Ada")
	local c = cats()[1]
	local x, z = c.position.x + 7, c.position.z
	test.move(p, vector.create(x, world.top(x, z) + 1, z))
	test.hold(p, "Raw fish")
	test.wait(8)
	test.check(far(test.creature(c.id).position, p.position) < 3.5, "it came for the fish")
end)

test.case("patted, a cat sits and purrs", function()
	local p = test.player("Ada")
	local c = cats()[1]
	test.move(p, c.position + vector.create(1.5, 0, 0))
	test.use(p, c)
	test.wait(1)
	test.check(test.heard("purr") >= 1, "it purred")
	local still = test.creature(c.id).position
	test.wait(2)
	test.check(far(test.creature(c.id).position, still) < 0.3, "it stayed put")
end)

test.case("bopped, a cat runs off", function()
	local p = test.player("Ada")
	local c = cats()[1]
	test.move(p, c.position + vector.create(1.5, 0, 0))
	test.hit(p, c)
	test.wait(4)
	test.check(far(test.creature(c.id).position, p.position) > 4, "it ran off")
end)
```

Each case sets up a player (Ada), does what a player would (`test.hold`, `test.use`, `test.hit`), lets time pass (`test.wait`) and checks what happened. `test.wait(8)` means eight seconds of *play*, not of waiting: the tests run much faster than that.

Run the tests (the helper's `test` tool, or `target/release/potluck-server --test=/path/to/pocket-cat`). **You should see:**

```
Pocket Cat: 4 of 4 cases passed
  pass  three cats live on the hill (0.0 s of play)
  pass  holding fish, a cat comes trotting (8.0 s of play)
  pass  patted, a cat sits and purrs (3.0 s of play)
  pass  bopped, a cat runs off (4.0 s of play)
```

And the type checker: `Pocket Cat: nothing the type checker is sure is wrong`.

## Step 7: Put it on the market

Run the market's checks first (from source: `target/release/potluck-share check /path/to/pocket-cat`). **You should see** `pass  Made for Potluck: a creature called Pocket Cat`, `pass  Sounds: makes 1 sound of its own` and `pass  Code: every file compiles`.

Then, as in Tutorial 2: **Esc**, **Creations in this world**, Pocket Cat, **Look inside**, **Share**, and choose **Share by code only** or **Share to Everyone**. **You should see** a code your friends can type into **Enter a code**. Their world gets your cats, with your fur color knob and all.

> A **cover picture** makes your creation's card nicer: put a `cover.png` in the folder. Your helper's `screenshot` tool can take one with the cat in it.

## You did it!

A creature with a body, behaviors, knobs, a sound and code of its own, tested and shared. To make a different creature, change the body and the behaviors. The base game's creatures are all examples you can read: remix **Pup** (code for fetching), **Hedgehog** (a body drawn in Blockbench, no code at all) or **Mossback** (one you can ride).

## Troubleshooting

> **No cats appear.** Check the creation is brought in (**Creations in this world**, then **F**) and look at the log in Look inside. Cats appear a few seconds after the creation starts, near where you start, not wherever you stand.
>
> **The game says `main.luau:12: …`.** That's your code, line 12 (the number changes). Look for a missing comma between two boxes in the body, or a `}` that doesn't match a `{`.
>
> **The cats are upside down, or face backwards.** A creature faces negative z. Put the nose and eyes at a negative `z` and the tail at a positive one.
>
> **Boxes are floating or sunk into the ground.** The `y` in `at` is the middle of a box. A box 0.26 tall that stands on the ground has `y = 0.13`.
>
> **A cat won't follow my fish.** `follow_food` takes the exact name of a block or item (`Raw fish`), and the cat has to be within 10 blocks. In creative you must be holding the fish (E, search, Enter).
>
> **The cat keeps walking after I pat it.** `self:stop()` has to run each tick while it sits, as in the `tick` function. If you took `tick` out, the behaviors take over again.
>
> **"sound": a purr I can't hear.** Turn **Sound volume** up in Settings, and stand close. The `play` line must name the sound exactly as in `potluck.toml` (`purr`).

## Next

Tutorial 4 makes something you can ride: a vehicle.

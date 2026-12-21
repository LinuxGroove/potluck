# Tutorial 3: A creature

**You'll end up with:** the **Pocket cat**: a body made of boxes, built-in behaviors, knobs, a purr and tests.
**Time:** about 30 minutes.
**You need:** [Tutorial 2](02-first-creation.md).

## A body first

Make `pocket-cat` with this `potluck.toml`:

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

and this `main.luau`:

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

`world.creature(def)` defines a kind and returns it. `body` is a list of boxes: `name`, `size` (width, height, depth in blocks) and `at` (from between its feet; y up, **negative z is the front**). `leg = true` swings, `head = true` bobs. `count` is how many the game keeps alive and `home` is where they live.

Bring it in (F). **You should see:** three orange cats near where you start.

## Behaviors, knobs, a sound and code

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

How it fits together:

- **`behaviors`** are built in: `follow_food`, `flee_when_hit`, `chatter`, and wandering.
- **`tweak`** returns your knobs' current values and puts them in the game's Tweak screen.
- **`[sounds.purr]`** is synthesized from numbers; `sound.play("purr", { at = self })` plays it from the cat.
- **Handlers** are methods on the kind: `spawned`, `tick(dt)`, `used(player)`, `hit(player)`. `self` is one cat, and fields you set on it survive reloads. Behaviors run first, so your code has the last word.

The full lists are under **`@potluck/world`** and **`@potluck/sound`** on [the API page](https://linuxgroove.github.io/potluck/make/api.html).

## Tests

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

```bash
target/release/potluck-server --typecheck=/path/to/creations/pocket-cat
target/release/potluck-server --test=/path/to/creations/pocket-cat
```

**You should see:** `4 of 4 cases passed`.

## Publish it

Check it with `target/release/potluck-share check /path/to/creations/pocket-cat` (from source), then in the game: **Creations in this world**, Pocket Cat, **Look inside**, **Share**, then **Share by code only** or **Share to Everyone**. Sharing again later makes a new version.

## Troubleshooting

> **The cat walks backwards.** The nose belongs at a negative `z`.
>
> **No cats appear.** Check **Look inside** for an error, and that **How many cats** isn't 0.

## Next

[Tutorial 4: A vehicle](04-a-vehicle.md).

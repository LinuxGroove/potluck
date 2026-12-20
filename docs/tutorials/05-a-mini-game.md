# Tutorial 5: A mini game

**You'll end up with:** **Hot Spot**, a mini game for two to twelve players. A yellow spot sits on a floating platform and hops to a new place every few seconds. Stand on it *alone* and your score ticks up. Share it and nobody scores. First to 30 seconds wins. Nobody can hurt anybody. You'll host it on your own computer, give your friends a code to join, and put it on the market.
**Time:** about 1 hour.
**You need:** [Tutorial 4](04-a-vehicle.md) done, so knobs, tests and the share steps are familiar. For the friends part you need one friend (or a second copy of the game) and to be online.

## How a mini game is put together

A mini game is a creation with `minigame = true`. It doesn't draw its own waiting room, countdown or clock. Every mini game carries the same helper file, `round.luau`, which does all of that and calls *your* code at the right moments:

- **build**: make the map (you do this).
- **start**: a round begins with these players (you do this).
- **tick**: called twice a second while the round is on (you do this).
- **lines**: the little text lines on the left of the screen (you do this).
- Everything else (waiting for players, the countdown, late joiners watching, the end, putting the map back) is `round.luau`.

You don't write `round.luau`. You copy it.

## Step 1: Start from Zone Rush

1. Start the game and choose **Creations**.
2. Find **Zone Rush**, the starter mini game, and choose **Remix**.
3. **You should see** a new creation in your creations folder, with a `round.luau` in it. Open that folder (**Edit in my editor**).

Make a new folder for Hot Spot and copy `round.luau` into it:

```bash
mkdir hot-spot
cp /path/to/zone-rush/round.luau hot-spot/
cd hot-spot
```

(Replace `/path/to/zone-rush` with the folder you opened. If you remixed it, the file is in your creations folder, in the Zone Rush copy.)

> **Why copy?** The game checks that every mini game's `round.luau` is the same, so waiting rooms and countdowns work the same everywhere. Don't change it.

## Step 2: The description

```toml title=hot-spot/potluck.toml
name = "Hot Spot"
by = "You"
kind = "game"
minigame = true
about = "Everyone races to stand alone on the glowing yellow spot. It hops to a new place every few seconds. Stand on it alone and your score ticks up; share it and nobody scores. First to the goal wins. No fighting, for everyone."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.44"
tweak = "0.1"
game = "0.2"
ui = "0.3"
arena = "0.1"
```

`kind = "game"` and `minigame = true` are what put it in **Host a game**. The `[needs]` lines are the engine pieces it uses: the world, knobs (`tweak`), the shared game helpers (`game`), screens (`ui`), and `arena`, which owns the map and keeps players from breaking it.

## Step 3: The game

Make `main.luau`. It's long, so read the notes under it.

```luau title=hot-spot/main.luau
--!strict
-- Hot Spot: a small mini game. A glowing yellow spot sits on a platform and
-- hops to a new place every few seconds. Stand on it alone and your score
-- ticks up, a second at a time; share it and nobody scores. First to the
-- goal wins, or the most when time runs out. Nobody can hurt anyone.
--
-- round.luau does the rest: the waiting room, the countdown, rounds, the
-- clock and putting the map back. This file says what the map is and what
-- happens in a round.

local world = require("@potluck/world@0.44")
local ui = require("@potluck/ui@0.3")
local game = require("@potluck/game@0.2")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.1")
local round = require("./round")

local knobs = tweak {
	min = { 2, min = 2, max = 16, label = "Players needed to start", order = 1 },
	max = { 12, min = 2, max = 16, label = "Most players in a round", order = 2 },
	wait = { 30, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	length = { 120, min = 30, max = 600, label = "Seconds a round lasts", order = 4 },
	hop = { 12, min = 4, max = 60, label = "Seconds before the spot hops", order = 5 },
	goal = { 30, min = 5, max = 120, label = "Seconds on the spot that win", order = 6 },
}

-- ---- the map ----

-- Keep a mini game's map in the sky near here, away from the island
local C = vector.create(192, 70, -560) -- the platform's top, in its middle
local SIZE = 8 -- it runs from -SIZE to SIZE each way
local LOBBY = C + vector.create(0, 40, 0) -- the waiting room, high above
local WATCH = C + vector.create(0, 16, 0) -- where latecomers float

local spot = C -- the middle of the yellow spot, a 3 by 3 of wool

local function paint(at: vector, block: string)
	arena.fill(at + vector.create(-1, 0, -1), at + vector.create(1, 0, 1), block)
end

local function room()
	arena.area("waiting", { min = LOBBY + vector.create(-8, -1, -8), max = LOBBY + vector.create(8, 7, 8), rule = "all" })
	round.waiting_room(LOBBY, round.ROOM, "Lime wool", "Glass")
	arena.keep("waiting")
end

local function build_map(done: () -> ())
	local lo, hi = C + vector.create(-SIZE - 4, -6, -SIZE - 4), C + vector.create(SIZE + 4, 12, SIZE + 4)
	-- nobody changes the map while a round is on
	arena.area("map", { min = lo, max = hi, rule = "all" })
	round.clear(lo, hi, LOBBY, function()
		arena.fill(C + vector.create(-SIZE, -2, -SIZE), C + vector.create(SIZE, 0, SIZE), "Stone")
		arena.keep("map")
		done()
	end)
end

-- ---- the round ----

local r: round.Round
local score: { [number]: number } = {}
local names: { [number]: string } = {}
local hop_at = 0
local ends = 0
local playing = false

local function pick_spot()
	paint(spot, "Stone")
	spot = C + vector.create(math.floor(world.random(-SIZE + 2, SIZE - 1)), 0, math.floor(world.random(-SIZE + 2, SIZE - 1)))
	paint(spot, "Yellow wool")
end

local function on_spot(at: vector): boolean
	local d = at - spot
	return math.abs(d.x) <= 1.5 and math.abs(d.z) <= 1.5 and d.y >= -1 and d.y <= 4
end

local function start(ids: { number })
	playing = true
	score, names = {}, {}
	for n, id in ids do
		score[id] = 0
		local p = round.player(id)
		if p then
			names[id] = p.name
			game.add("Games played", p, 1)
		end
		-- spread out round the middle
		local angle = n * 2.4
		world.send(id, C + vector.create(math.floor(math.cos(angle) * 5), 1, math.floor(math.sin(angle) * 5)), "Hot Spot")
		ui.show(id, "tip", "Stand alone on the yellow spot.", { at = "bottom" })
	end
	spot = C
	pick_spot()
	hop_at = world.time() + knobs.hop
	ends = world.time() + knobs.length
	world.say("Hot Spot! Stand alone on the yellow spot.")
end

local function best(): (number?, number)
	local who, most = nil, 0
	for id, s in score do
		if s > most then
			who, most = id, s
		end
	end
	return who, most
end

local function lines(): { string }
	local out: { string } = {}
	local who, most = best()
	if who then
		table.insert(out, string.format("Ahead: %s, %d s", names[who] or "someone", most))
	end
	table.insert(out, string.format("Win at %d seconds", knobs.goal))
	return out
end

local function finish()
	local who, most = best()
	if who then
		local p = round.player(who)
		if p then
			game.add("Wins", p, 1)
		end
		round.finish(r, string.format("%s wins with %d seconds on the spot!", names[who] or "Someone", math.floor(most)))
	else
		round.finish(r, "Nobody held the spot!")
	end
end

local function round_tick(dt: number)
	if world.time() >= hop_at then
		hop_at = world.time() + knobs.hop
		pick_spot()
	end
	local holders: { any } = {}
	for _, p in world.players() do
		if score[p.id] then
			if on_spot(p.position) then
				table.insert(holders, p)
			elseif p.position.y < C.y - 6 then
				-- fell off: back to the middle
				world.send(p.id, C + vector.create(0, 1, 0), "Hot Spot")
			end
		end
	end
	if #holders == 1 then
		local id = holders[1].id
		score[id] += dt
		if score[id] >= knobs.goal then
			finish()
			return
		end
	end
	if world.time() >= ends then
		finish()
	end
end

local function reset()
	playing = false
	for id in round.here() do
		ui.hide(id, "tip")
	end
	arena.reset("map")
	arena.keep("map")
end

r = round.new {
	name = "Hot Spot",
	min = math.min(knobs.min, knobs.max),
	max = knobs.max,
	wait = knobs.wait,
	full_wait = 10,
	ending = 10,
	lobby = LOBBY,
	room = room,
	watch = WATCH,
	build = build_map,
	start = start,
	tick = round_tick,
	reset = reset,
	lines = lines,
	joined = function(p)
		ui.show(p.id, "tip", "A round is on: you're watching until the next.", { at = "bottom" })
	end,
	left = function(id)
		score[id] = nil
		if playing then
			local n = 0
			for _ in score do
				n += 1
			end
			if n == 0 then
				round.finish(r, "Everyone left.")
			end
		end
	end,
}
```

What the parts do:

- **`knobs`**: everything you may want to change, as numbers with a smallest, a biggest and a label. Anyone hosting can tweak these before they start.
- **The map** sits high in the sky near (192, 70, -560), away from the island, so it never gets in anyone's way. `build_map` clears the space and lays a stone platform. `arena.keep("map")` says "this is how the map should look", and `arena.reset("map")` puts it back after every round.
- **`round.new{...}`** at the bottom is where you hand your pieces to `round.luau`: `min` and `max` players, how long to wait, the lobby, and your four functions.
- **`pick_spot`** paints the old spot back to stone and a new 3 by 3 spot yellow.
- **`round_tick`** is the game. Every half second it checks who stands on the spot. Exactly one person: they score `dt` seconds. Nobody or two or more: nothing happens.
- **`round.finish`** ends the round with a message. The helper shows it to everyone, waits a few seconds, puts the map back and starts waiting for the next round.
- **`game.add("Wins", p, 1)`** adds to a board. When your game runs on a server, boards go to the market.

Run the type checker (the helper's `check` tool, or `target/release/potluck-server --typecheck=/path/to/hot-spot`). **You should see** `Hot Spot: nothing the type checker is sure is wrong`.

## Step 4: Tests

Tests can play a whole round in a world of their own. Make `test.luau`:

```luau title=hot-spot/test.luau
--!strict
local test = require("@potluck/test@0.15")
local world = require("@potluck/world@0.44")

local C = vector.create(192, 70, -560)
local LOBBY = C + vector.create(0, 40, 0)

-- the map is built a piece a tick from the first tick
local function ready()
	for _ = 1, 60 do
		if world.block(LOBBY) == "Lime wool" and world.block(C + vector.create(5, 0, 5)) == "Stone" then
			return
		end
		test.wait(0.5)
	end
end

local function two()
	local a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0), survival = true })
	local b = test.player("Bo", { at = LOBBY + vector.create(2, 1, 0), survival = true })
	return a, b
end

-- where the yellow spot is, from the blocks
local function spot(): vector?
	for x = -6, 6 do
		for z = -6, 6 do
			local at = C + vector.create(x, 0, z)
			if world.block(at) == "Yellow wool" then
				return at + vector.create(1, 0, 1)
			end
		end
	end
	return nil
end

test.case("the platform and the waiting room are built", function()
	ready()
	test.same(world.block(C + vector.create(5, 0, 5)), "Stone", "the platform")
	test.same(world.block(LOBBY), "Lime wool", "the waiting room's floor")
end)

test.case("nobody can change the map", function()
	ready()
	local a, b = two()
	test.wait(33)
	test.check(test.place(a, C + vector.create(0, 1, 0), "Stone") == false, "nobody changes the platform")
	test.check(b ~= nil)
end)

test.case("alone on the spot scores; sharing it scores nothing", function()
	ready()
	local a, b = two()
	test.wait(33)
	local at = spot()
	test.check(at ~= nil, "there is a yellow spot")
	test.move(a, (at :: vector) + vector.create(0, 1, 0))
	test.move(b, C + vector.create(-7, 1, -7))
	test.wait(4)
	local line = test.shown(a, "line3") or ""
	test.check(string.find(line, "Ahead: Ada", 1, true) ~= nil, "Ada is ahead: " .. line)
	-- Bo joins her on the spot: nobody scores any more
	test.move(b, (at :: vector) + vector.create(1, 1, 0))
	test.wait(1)
	local before = test.shown(a, "line3")
	test.wait(3)
	test.same(test.shown(a, "line3"), before, "sharing the spot scores nothing")
end)

test.case("the spot hops", function()
	ready()
	local a, b = two()
	test.wait(33)
	local first = spot()
	test.wait(13)
	local second = spot()
	test.check(first ~= nil and second ~= nil and first ~= second, "the spot moved")
	test.check(a ~= nil and b ~= nil)
end)
```

Two players wait in the lobby. The countdown is 30 seconds (the first test case waits it out with `test.wait(33)`), then the round starts. The tests don't really take 33 seconds: time in tests is fast-forwarded.

Run them. **You should see:**

```
Hot Spot: 4 of 4 cases passed
```

> **If a test says "Ada is ahead" is wrong:** the lines on the screen are numbered from the top: line 1 is the game's name, line 2 the clock, then yours. Your first line is `line3`.

## Step 5: Host it

1. On the title screen choose **Host a world**.
2. Choose **Host a game**.
3. **You should see** a list of mini games. Hot Spot is in it (your own creations show up here as soon as the game has seen the folder; **Creations** finds new folders when you open it). Choose **Hot Spot**.
4. **You should see** a waiting room with a lime-colored floor and glass walls, floating in empty sky, and a line on the left that says "Waiting for players: 1/2".

The game made a new world for you with no land, noon sun and no cheating, and opened **Share this world**. That screen is next.

> **On a pad:** move with the left stick, jump with A, and press the pad's button for **Interact** on menu items. The platform needs no other buttons.

## Step 6: Invite friends

You have two ways to bring a friend in, and both use the **Share this world** screen (in a game, press Esc and choose **Share this world**):

**With a code.** The screen shows a big code like `K7F-Q2M` (six letters and numbers). Tell your friend. They choose **Join a world** on the title screen and type it. **Who can join** says **Your friends** (only people on your Friends list) or **Anyone with the code**.

**With a friend invite.** If you already swapped friend codes (the title screen's **Friends** page; each code is eight characters), choose **Invite a friend** and pick their name. They'll see it at the top of **Join a world**.

1. Pick one. Have your friend join.
2. **You should see** the line change to "Waiting for players: 2/2", then "Starting in 0:30".
3. When the countdown ends, everyone drops onto the platform. The yellow spot is on the stone.
4. Stand on it alone. **You should see** "Ahead: your name, 1 s", then 2, 3 and on.
5. If you both stand on it, nobody scores. Race to it when it hops!

Someone who joins late floats above the map and watches until the next round.

> **Collaborative mode** and rules: you host, so you decide. A friend can't bring their own creations into your world unless you turn it on. For a mini game leave it off.

## Step 7: Tweak it

Open **Creations in this world**, choose **Hot Spot**, **Look inside**, **Tweak**. Try **Seconds before the spot hops** at 4 and **Seconds on the spot that win** at 10. The next round uses the new numbers.

## Step 8: Put it on the market

Check it first: `target/release/potluck-share check /path/to/hot-spot`. **You should see** `pass  Made for Potluck: a game called Hot Spot`.

Then share it as in Tutorial 2: Esc, **Creations in this world**, Hot Spot, **Look inside**, **Share**, then **Share by code only** or **Share to Everyone**. Friends who load it find it under **Host a game**, and can host it on their own computers.

## You did it!

You wrote a mini game, tested a whole round, hosted it, played it with a friend, and put it on the market. Things to try next: change the platform's size or block; make the spot shrink every hop; give a point for each hop survived instead of each second; or remix a base mini game like **Sky Wars** and read how it builds a bigger map.

## Troubleshooting

> **Hot Spot isn't in Host a game.** Open **Creations** once so the game finds the new folder, or call the helper's `reload`. The folder needs `minigame = true` in `potluck.toml`.
>
> **"Waiting for players" never changes.** `min` is the number needed. The knob says 2. Lower it to 1 to try alone.
>
> **My friend sees "no such world".** Check the code, and **Who can join**: **Your friends** needs you on each other's Friends list.
>
> **It says my round.luau doesn't match.** Copy it again from Zone Rush. Don't edit it.
>
> **Players fall forever.** The map builds a piece at a time. The helper waits until it's ready; if you build your own map, finish it in `build` before calling `done()`.
>
> **Younger players.** A younger player's world can only be shared with friends, and a parent can turn world sharing off under **Settings**, **Family**.

## Next

Tutorial 6 makes your own world, and shares it.

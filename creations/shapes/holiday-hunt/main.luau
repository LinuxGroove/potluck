--!strict
-- Holiday Hunt: everyone looks for treats hidden round a village, together,
-- before the clock runs out. The village dresses up for the holiday.
--
-- LOOKS is what each holiday changes and SPOTS is where treats hide: change
-- those first. To make a game for one holiday, write its name in HOLIDAY.
-- round.luau runs the waiting room and the rounds.

local world = require("@potluck/world@0.54")
local game = require("@potluck/game@0.3")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.3")
local sound = require("@potluck/sound@0.3")
local hud = require("@potluck/hud")
local stage = require("@potluck/stage")
local round = require("./round")

local knobs = tweak {
	min = { 1, min = 1, max = 12, label = "Players needed to start", order = 1 },
	max = { 12, min = 1, max = 16, label = "Most players in a round", order = 2 },
	wait = { 15, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	treats = { 16, min = 4, max = 26, label = "Treats to find", order = 4 },
	time = { 150, min = 30, max = 600, label = "Seconds to find them", order = 5 },
	hint = { 12, min = 3, max = 60, label = "Seconds between hints", order = 6 },
}

local v = vector.create

-- ---- what to change first ----

-- one holiday all year, such as "christmas"; empty is whichever it is now
local HOLIDAY = ""

type Look = {
	treat: string, -- what one is called
	body: any, -- what one looks like, in boxes
	ground: string, -- what the village stands on
	leaves: string, -- the trees
	trim: string, -- the roofs' edges and the square's
	sky: { [string]: any },
	hello: string,
}

local LOOKS: { [string]: Look } = {
	christmas = {
		treat = "Candy cane",
		body = {
			{ "stick", size = { 0.12, 0.5, 0.12 }, at = { 0, 0.25, 0 }, color = "#ffffff" },
			{ "stripe", size = { 0.13, 0.12, 0.13 }, at = { 0, 0.3, 0 }, color = "#e0343c" },
			{ "top", size = { 0.34, 0.12, 0.12 }, at = { 0.11, 0.55, 0 }, color = "#e0343c" },
			{ "tip", size = { 0.12, 0.14, 0.12 }, at = { 0.22, 0.44, 0 }, color = "#ffffff" },
		},
		ground = "Snow", leaves = "Pine needles", trim = "Red wool",
		sky = { sky = "#1d2b55", horizon = "#7b6fa8", fog = "#5a6a9a", reach = 90, light = "#cfd8ff", time = 0.77 },
		hello = "Find the candy canes before the sleigh leaves",
	},
	halloween = {
		treat = "Spooky sweet",
		body = {
			{ "sweet", size = { 0.34, 0.3, 0.3 }, at = { 0, 0.22, 0 }, color = "#ff8a2a", glow = true },
			{ "wrap_left", size = { 0.12, 0.22, 0.2 }, at = { -0.24, 0.22, 0 }, color = "#7a3fb0" },
			{ "wrap_right", size = { 0.12, 0.22, 0.2 }, at = { 0.24, 0.22, 0 }, color = "#7a3fb0" },
		},
		ground = "Dirt", leaves = "Maple leaves", trim = "Orange wool",
		sky = { sky = "#1a1230", horizon = "#8a4a2a", fog = "#3a2440", reach = 60, light = "#c9a6e0", time = 0.8 },
		hello = "Find the sweets before midnight",
	},
	easter = {
		treat = "Painted egg",
		body = {
			{ "egg", size = { 0.3, 0.36, 0.3 }, at = { 0, 0.2, 0 }, color = "#ffd1e6" },
			{ "band", size = { 0.32, 0.1, 0.32 }, at = { 0, 0.2, 0 }, color = "#7ad0ff" },
			{ "top", size = { 0.2, 0.1, 0.2 }, at = { 0, 0.42, 0 }, color = "#fff0a0" },
		},
		ground = "Grass", leaves = "Birch leaves", trim = "Pink wool",
		sky = { sky = "#8fd0f5", horizon = "#fff2d0", fog = "#e6f6e0", reach = 120, warmth = 0.2, time = 0.36 },
		hello = "Find the eggs before the picnic",
	},
	-- every other day of the year
	party = {
		treat = "Party balloon",
		body = {
			{ "balloon", size = { 0.36, 0.42, 0.36 }, at = { 0, 0.55, 0 }, color = "#ff5fa2", glow = true },
			{ "string", size = { 0.04, 0.34, 0.04 }, at = { 0, 0.17, 0 }, color = "#ffffff" },
		},
		ground = "Grass", leaves = "Oak leaves", trim = "Yellow wool",
		sky = { sky = "#7fc4f0", horizon = "#ffe6b0", fog = "#e0f0f5", reach = 120, warmth = 0.2, time = 0.4 },
		hello = "Find the balloons before the cake is cut",
	},
}

-- where a treat can hide, from the middle of the square: behind things,
-- between things and up on things
local SPOTS = {
	v(-13, 1, -17), v(-8, 1, -14), v(-17, 1, -6), v(-13, 1, -12), v(0, 1, -16), v(4, 1, -12), v(13, 1, -17),
	v(16, 1, -9), v(13, 1, -12), v(-17, 1, 0), v(-6, 1, -5), v(6, 1, -5), v(17, 1, 1), v(-6, 1, 5),
	v(6, 1, 5), v(-13, 1, 12), v(-16, 1, 15), v(-12, 1, 16), v(-2, 1, 17), v(3, 1, 12), v(13, 1, 12),
	v(14, 1, 6), v(16, 1, 16), v(-4, 1, 9), v(12, 1, 17), v(-17, 1, -13),
}

-- ---- the village ----

local C = v(192, 70, -560) -- the ground in the middle of the square
local R = 19
local LOBBY = C + v(0, 40, 0)
local WATCH = C + v(0, 16, 14)
local HOUSES = { v(-12, 0, -11), v(12, 0, -11), v(-12, 0, 11), v(12, 0, 11) }
local TREES = { v(0, 0, -14), v(-15, 0, 1), v(15, 0, 3), v(1, 0, 15), v(-5, 0, -17), v(5, 0, -17) }

local look: Look = LOOKS.party

local function choose()
	local day = if HOLIDAY ~= "" then HOLIDAY else world.holiday()
	look = LOOKS[day or ""] or LOOKS.party
end

local function room()
	arena.area("waiting", { min = LOBBY + v(-8, -1, -8), max = LOBBY + v(8, 7, 8), rule = "all" })
	round.waiting_room(LOBBY, round.ROOM, look.trim, "Glass")
	arena.keep("waiting")
end

local function house(at: vector)
	arena.fill(at + v(-3, 1, -3), at + v(3, 3, 3), "Planks")
	arena.fill(at + v(-2, 1, -2), at + v(2, 3, 2), "Air")
	-- a way in on the side that faces the square, and one window
	local way = if at.z < 0 then 3 else -3
	arena.fill(at + v(0, 1, way), at + v(0, 2, way), "Air")
	world.set_block(at + v(2, 2, way), "Glass")
	arena.fill(at + v(-4, 4, -4), at + v(4, 4, 4), look.trim)
	arena.fill(at + v(-3, 4, -3), at + v(3, 4, 3), "Planks")
	arena.fill(at + v(-2, 5, -2), at + v(2, 5, 2), look.trim)
	world.set_block(at + v(0, 3, 0), "Lantern")
end

local function build(done: () -> ())
	local lo, hi = C - v(R + 3, 8, R + 3), C + v(R + 3, 18, R + 3)
	arena.area("map", { min = lo, max = hi, rule = "all" })
	round.clear(lo, hi, LOBBY, function()
		choose()
		arena.fill(C - v(R, 3, R), C + v(R, -1, R), "Dirt")
		arena.fill(C - v(R, 0, R), C + v(R, 0, R), look.ground)
		for _, s in { -1, 1 } do
			arena.fill(C + v(s * R, 1, -R), C + v(s * R, 3, R), look.leaves)
			arena.fill(C + v(-R, 1, s * R), C + v(R, 3, s * R), look.leaves)
		end
		-- the square, with a light at each corner and something tall in the middle
		arena.fill(C - v(4, 0, 4), C + v(4, 0, 4), "Stone bricks")
		for _, x in { -4, 4 } do
			for _, z in { -4, 4 } do
				world.set_block(C + v(x, 1, z), look.trim)
				world.set_block(C + v(x, 2, z), "Lantern")
			end
		end
		arena.fill(C + v(0, 1, 0), C + v(0, 2, 0), "Oak log")
		for y = 0, 2 do
			arena.fill(C + v(y - 2, 3 + y * 2, y - 2), C + v(2 - y, 4 + y * 2, 2 - y), look.leaves)
		end
		world.set_block(C + v(0, 9, 0), "Lantern")
		for _, at in HOUSES do
			house(C + at)
		end
		for _, at in TREES do
			arena.fill(C + at, C + at + v(0, 4, 0), "Oak log")
			arena.fill(C + at + v(-1, 4, -1), C + at + v(1, 6, 1), look.leaves)
		end
		arena.keep("map")
		done()
	end)
end

-- ---- the treats ----

local kinds: { [string]: any } = {}
for id, l in LOOKS do
	kinds[id] = world.creature { name = l.treat, count = 0, speed = 0, home = "here", size = { 0.5, 0.6, 0.5 }, body = l.body }
end

local function kind(): any
	for id, l in LOOKS do
		if l == look then
			return kinds[id]
		end
	end
	return kinds.party
end

-- ---- the hunt ----

local r: round.Round
local playing = false
local hunting: { [number]: boolean } = {}
local found: { [number]: number } = {}
local total, ends, hint = 0, 0, 0

local function left(): { number }
	return world.creatures(kind())
end

local function enter(id: number)
	arena.mode(id, "survival")
	round.empty(id)
	world.heal(id, 20)
	world.send(id, C + v(0, 1, 6), "Holiday Hunt", { facing = C + v(0, 2, 0) })
end

local function start(ids: { number })
	playing, hunting, found = true, {}, {}
	ends, hint = world.time() + knobs.time, world.time() + knobs.hint
	local spots = table.clone(SPOTS)
	total = math.min(knobs.treats, #spots)
	for _ = 1, total do
		local at = table.remove(spots, math.floor(world.random(1, #spots + 0.999)))
		if at then
			world.spawn(kind(), C + at)
		end
	end
	hud.set(nil, "found", 0, total)
	hud.set(nil, "hunting", 1)
	stage.world(nil, look.sky)
	stage.music(nil, "hunt")
	stage.title(nil, "Holiday Hunt", { line = look.hello, color = "#ffd36a", seconds = 4 })
	for _, id in ids do
		hunting[id] = true
		enter(id)
		local p = round.player(id)
		if p then
			game.add("Hunts", p)
		end
	end
end

local function over(won: boolean)
	playing = false
	local got = total - #left()
	local best, name = 0, ""
	for id, n in found do
		local p = round.player(id)
		if p then
			game.add("Treats found", p, n)
			if n > best then
				best, name = n, p.name
			end
		end
	end
	for _, id in left() do
		local t = world.get_creature(id)
		if t then
			t:remove()
		end
	end
	stage.music(nil, "")
	if won then
		local took = math.floor(knobs.time - (ends - world.time()))
		sound.play("fanfare")
		stage.title(nil, "You found them all!", { line = string.format("In %d seconds", took), color = "#ffd36a", seconds = 5 })
	else
		stage.title(nil, "Time's up", { line = string.format("%d of %d found", got, total), color = "#ffffff", seconds = 5 })
	end
	round.finish(r, if name ~= "" then string.format("%s found the most: %d.", name, best) else "Nobody found any this time.")
end

local function tick(_dt: number)
	local now = world.time()
	local ids = left()
	for _, id in ids do
		local t = world.get_creature(id)
		local p = t and world.nearest_player(t.position, 1.6)
		if t and p and hunting[p.id] then
			sound.play("ding", { at = t.position, pitch = 1.2 })
			t:remove()
			found[p.id] = (found[p.id] or 0) + 1
		end
	end
	local still = #left()
	hud.set(nil, "found", total - still, total)
	hud.set(nil, "time", math.max(0, math.ceil(ends - now)))
	if still == 0 then
		over(true)
		return
	elseif now >= ends then
		over(false)
		return
	end
	-- now and then one of them chimes, for those who listen
	if now >= hint then
		hint = now + knobs.hint
		local t = world.get_creature(ids[math.floor(world.random(1, #ids + 0.999))])
		if t then
			sound.play("sparkle", { at = t.position, caption = "A treat chimes" })
		end
	end
	for id in hunting do
		local p = round.player(id)
		if p and p.position.y < C.y - 5 then
			enter(id)
		end
	end
end

local function reset()
	playing, hunting = false, {}
	stage.world(nil)
	hud.set(nil, "hunting", 0)
	arena.reset("map")
	arena.keep("map")
end

choose()
r = round.new {
	name = "Holiday Hunt",
	min = math.min(knobs.min, knobs.max),
	max = knobs.max,
	wait = knobs.wait,
	full_wait = 8,
	ending = 10,
	lobby = LOBBY,
	room = room,
	watch = WATCH,
	build = build,
	start = start,
	tick = tick,
	reset = reset,
	left = function(id)
		hunting[id] = nil
		if playing and next(hunting) == nil then
			over(false)
		end
	end,
}

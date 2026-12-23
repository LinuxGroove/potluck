--!strict
-- Hush Hour: hide and seek. One player in every five seeks; they wait in a
-- box while the rest hide in the garden. Bop someone to find them, and
-- they seek with you.
--
-- GARDEN is the map, drawn in letters, and LEGEND says what each letter is:
-- change those first. round.luau runs the waiting room and the rounds.

local world = require("@potluck/world@0.54")
local game = require("@potluck/game@0.3")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.3")
local sound = require("@potluck/sound@0.3")
local hud = require("@potluck/hud")
local stage = require("@potluck/stage")
local round = require("./round")

local knobs = tweak {
	min = { 2, min = 2, max = 16, label = "Players needed to start", order = 1 },
	max = { 16, min = 2, max = 16, label = "Most players in a round", order = 2 },
	wait = { 25, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	hide = { 25, min = 5, max = 90, label = "Seconds to hide", order = 4 },
	seek = { 150, min = 30, max = 600, label = "Seconds to seek", order = 5 },
	each = { 5, min = 2, max = 16, label = "One seeker for this many", order = 6 },
}

-- ---- the garden: change this first ----

-- each letter is three blocks across, seen from above
local GARDEN = {
	"HHHHHHHHHHHHHHHH",
	"H..T....C....T.H",
	"H.HH.HHHH.HH...H",
	"H.H......H...S.H",
	"H.H.SS.T.H.HHH.H",
	"H...SS...H...H.H",
	"HHH....T...C.H.H",
	"H....HH.HH.....H",
	"H.C..H...H.HHH.H",
	"H.HH.H.T.H...H.H",
	"H..H.H...HHH.H.H",
	"HT.H...........H",
	"H..HHH.HH.SS.T.H",
	"H.C......HSS...H",
	"H....T.........H",
	"HHHHHHHHHHHHHHHH",
}

-- what each letter builds, standing on the grass at `at` (the middle of its
-- three blocks)
local v = vector.create
local LEGEND: { [string]: (at: vector) -> () } = {
	["."] = function(_at) end,
	H = function(at) -- a hedge
		arena.fill(at - v(1, 0, 1), at + v(1, 2, 1), "Oak leaves")
	end,
	T = function(at) -- a tree
		arena.fill(at, at + v(0, 4, 0), "Oak log")
		arena.fill(at + v(-1, 4, -1), at + v(1, 6, 1), "Maple leaves")
	end,
	C = function(at) -- crates to crouch behind
		world.set_block(at, "Crate")
		world.set_block(at + v(1, 0, 0), "Crate")
		world.set_block(at + v(0, 1, 0), "Crate")
	end,
	S = function(at) -- a corner of a shed: hay with room inside
		arena.fill(at + v(-1, 3, -1), at + v(1, 3, 1), "Planks")
		world.set_block(at + v(-1, 0, -1), "Hay")
		world.set_block(at + v(-1, 1, -1), "Hay")
		world.set_block(at + v(-1, 2, -1), "Hay")
	end,
}

local C = v(192, 70, -560) -- the grass, in the garden's middle
local HALF = #GARDEN * 3 / 2
local LOBBY = C + v(0, 40, 0)
local WATCH = C + v(0, 20, 0)
local BOX = C + v(0, 26, 24) -- where seekers count

local function room()
	arena.area("waiting", { min = LOBBY + v(-8, -1, -8), max = LOBBY + v(8, 7, 8), rule = "all" })
	round.waiting_room(LOBBY, round.ROOM, "Orange wool", "Glass")
	arena.keep("waiting")
end

local function build(done: () -> ())
	local lo, hi = C - v(HALF + 4, 6, HALF + 4), C + v(HALF + 4, 32, HALF + 8)
	arena.area("map", { min = lo, max = hi, rule = "all" })
	round.clear(lo, hi, LOBBY, function()
		arena.fill(C - v(HALF, 1, HALF), C + v(HALF, 0, HALF), "Grass")
		arena.fill(BOX - v(3, 1, 3), BOX + v(3, 4, 3), "Slate bricks")
		arena.fill(BOX - v(2, 0, 2), BOX + v(2, 3, 2), "Air")
		-- a row a tick, so the game never waits for the garden
		local row = 0
		local id
		id = world.every(0.1, function()
			row += 1
			local letters = GARDEN[row]
			if not letters then
				world.cancel(id)
				arena.keep("map")
				done()
				return
			end
			for i = 1, #letters do
				local make = LEGEND[string.sub(letters, i, i)]
				if make then
					make(C + v((i - 0.5) * 3 - HALF, 1, (row - 0.5) * 3 - HALF))
				end
			end
		end)
	end)
end

-- a clear spot in the garden
local function spot(): vector
	for _ = 1, 100 do
		local i = math.floor(world.random(2, #GARDEN - 0.001))
		local row = math.floor(world.random(2, #GARDEN - 0.001))
		if string.sub(GARDEN[row], i, i) == "." then
			return C + v((i - 0.5) * 3 - HALF, 1, (row - 0.5) * 3 - HALF)
		end
	end
	return C + v(0, 1, 0)
end

-- ---- the round ----

local r: round.Round
type Role = "hide" | "seek"
local role: { [number]: Role } = {}
local out_at = 0 -- when the seekers are let out
local out = false
local ends = 0

local function count(which: Role): number
	local n = 0
	for _, of in role do
		if of == which then
			n += 1
		end
	end
	return n
end

local function tell()
	hud.set(nil, "hidden", count("hide"))
	hud.set(nil, "seekers", count("seek"))
end

local function seeks(id: number)
	role[id] = "seek"
	hud.set(id, "role", "You seek")
	stage.dress(id, { top = "#e8743b", trim = "#ffd9a0", pants = "#5a3a28" })
end

local function start(ids: { number })
	role, out = {}, false
	out_at = world.time() + knobs.hide
	ends = out_at + knobs.seek
	stage.world(nil, { sky = "#3a4a78", horizon = "#f2a65a", fog = "#c98a5a", reach = 55, warmth = 0.3, time = 0.74 })
	for i = #ids, 2, -1 do
		local j = math.floor(world.random(1, i + 0.999))
		ids[i], ids[j] = ids[j], ids[i]
	end
	local seekers = math.max(1, math.floor(#ids / knobs.each))
	for n, id in ids do
		local p = round.player(id)
		if p then
			game.add("Games played", p)
		end
		if n <= seekers then
			seeks(id)
			world.send(id, BOX, "Counting")
			stage.title(id, "You seek", { line = "Count while they hide", color = "#e8743b", seconds = 4 })
		else
			role[id] = "hide"
			hud.set(id, "role", "You hide")
			world.send(id, spot(), "The garden")
			stage.title(id, "Hide!", { line = "Then keep very still", color = "#f2d08a", seconds = 4 })
		end
	end
	tell()
end

local function finish(result: string, winners: Role)
	for id, of in role do
		local p = round.player(id)
		if p and of == winners then
			game.add("Wins", p)
		end
	end
	sound.play("fanfare")
	round.finish(r, result)
end

local function found(id: number, by: any)
	seeks(id)
	local who = r.names[id] or "Someone"
	game.add("Found", by)
	sound.play("yip", { at = by.position, caption = "Found!" })
	stage.title(id, "Found!", { line = "Now you seek too", color = "#e8743b", seconds = 3 })
	world.say(string.format("%s found %s.", by.name, who))
	tell()
	if count("hide") == 0 then
		finish(who .. " was the last one found!", "seek")
	end
end

world.on("player_hit", function(by, other)
	if out and r.phase == "playing" and role[by.id] == "seek" and role[other.id] == "hide" then
		found(other.id, by)
	end
end)

local function tick(_dt: number)
	local now = world.time()
	hud.set(nil, "clock", math.max(0, math.ceil((if out then ends else out_at) - now)))
	if not out and now >= out_at then
		out = true
		stage.title(nil, "Ready or not!", { color = "#f2a65a", seconds = 2.5 })
		sound.play("chime")
		for id, of in role do
			if of == "seek" then
				world.send(id, spot(), "The garden")
			end
		end
	end
	for id in role do
		local p = round.player(id)
		if p and p.position.y < C.y - 5 then
			world.heal(id, 20)
			world.send(id, spot(), "The garden")
		end
	end
	if now >= ends then
		local n = count("hide")
		finish(if n == 1 then "One stayed hidden!" else n .. " stayed hidden!", "hide")
	end
end

local function reset()
	role = {}
	stage.dress(nil)
	stage.world(nil)
	hud.set(nil, "role", "")
	arena.reset("map")
	arena.keep("map")
end

r = round.new {
	name = "Hush Hour",
	min = math.min(knobs.min, knobs.max),
	max = knobs.max,
	wait = knobs.wait,
	full_wait = 10,
	ending = 10,
	lobby = LOBBY,
	room = room,
	watch = WATCH,
	build = build,
	start = start,
	tick = tick,
	reset = reset,
	left = function(id)
		if not role[id] then
			return
		end
		role[id] = nil
		tell()
		if r.phase == "playing" then
			if count("hide") == 0 then
				finish("Nobody is left hiding.", "seek")
			elseif count("seek") == 0 then
				-- the last seeker went home: somebody else has to look
				for other in role do
					seeks(other)
					break
				end
				tell()
				if count("hide") == 0 then
					finish("Nobody is left to hide.", "seek")
				end
			end
		end
	end,
}

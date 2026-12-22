--!strict
-- Sky Hop: an obstacle run to make your own. A course in the sky, flags you
-- come back to, a clock and your best time.
--
-- Start with COURSE below: it's the whole course, in order. Move its lines
-- about, leave some out, add more. Then change a piece's color or its shape in
-- PIECES, or write one of your own. client.luau draws the screen.

local world = require("@potluck/world@0.54")
local game = require("@potluck/game@0.3")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.3")
local input = require("@potluck/input")
local sound = require("@potluck/sound@0.3")
local hud = require("@potluck/hud")
local stage = require("@potluck/stage")
local saves = require("@potluck/saves")

local knobs = tweak {
	blink = { 2.5, min = 1, max = 6, label = "Seconds a blinking step stays", order = 1 },
	bounce = { 15, min = 8, max = 24, label = "How high a bounce pad throws", order = 2 },
	fall = { 10, min = 4, max = 30, label = "Blocks you fall before you're back", order = 3 },
}

-- ---- the course: change this first ----

local COURSE = { "flag", "steps", "flag", "beam", "flag", "bounce", "flag", "blink", "flag", "climb", "finish" }

local START = vector.create(192, 70, -560)

-- ---- the pieces ----

type Flag = { at: vector, last: boolean }
local flags: { Flag } = {}
local pads: { vector } = {} -- the middle of each bounce pad
local blinks: { { at: vector, odd: boolean } } = {}

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function pad(at: vector, r: number, block: string)
	arena.fill(at - v(r, 0, r), at + v(r, 0, r), block)
end

-- Each piece builds itself on from `at`, the last block that was stood on,
-- and returns the last block of its own. The course runs toward +x. Two
-- blocks of air is an easy jump, three takes a run up, and one block up is
-- as high as anyone jumps.
local PIECES: { [string]: (at: vector) -> vector } = {
	flag = function(at)
		local mid = at + v(5, 0, 0)
		pad(mid, 2, "Yellow wool")
		world.set_block(mid + v(0, 1, 2), "Lantern")
		table.insert(flags, { at = mid, last = false })
		return mid + v(2, 0, 0)
	end,
	finish = function(at)
		local mid = at + v(6, 0, 0)
		pad(mid, 3, "Cream wool")
		pad(mid, 1, "Lime wool")
		table.insert(flags, { at = mid, last = true })
		return mid + v(3, 0, 0)
	end,
	steps = function(at)
		for i = 1, 5 do
			at += v(3, if i % 2 == 0 then -1 else 1, 0)
			arena.fill(at, at + v(0, 0, 1), "Orange wool")
		end
		return at
	end,
	beam = function(at)
		-- a narrow way with corners in it
		arena.fill(at + v(2, 0, 0), at + v(6, 0, 0), "Light blue wool")
		arena.fill(at + v(6, 0, 0), at + v(6, 0, 4), "Light blue wool")
		arena.fill(at + v(6, 0, 4), at + v(12, 0, 4), "Light blue wool")
		arena.fill(at + v(12, 0, 0), at + v(12, 0, 4), "Light blue wool")
		return at + v(12, 0, 0)
	end,
	bounce = function(at)
		local mid = at + v(4, 0, 0)
		pad(mid, 1, "Pink wool")
		table.insert(pads, mid)
		local top = mid + v(5, 3, 0)
		pad(top, 1, "Magenta wool")
		return top + v(1, 0, 0)
	end,
	blink = function(at)
		-- steps that come and go in turn
		for i = 1, 4 do
			at += v(3, 0, 0)
			table.insert(blinks, { at = at, odd = i % 2 == 1 })
		end
		return at
	end,
	climb = function(at)
		for i = 1, 6 do
			at += v(2, 1, 0)
			pad(at + v(0, 0, if i % 2 == 0 then 1 else -1), 1, "Purple wool")
		end
		return at
	end,
}

local function build()
	arena.area("course", { min = START - v(20, 30, 40), max = START + v(400, 60, 40), rule = "all" })
	local at = START - v(5, 0, 0)
	for _, name in COURSE do
		local piece = PIECES[name]
		if piece then
			at = piece(at)
		else
			print("There's no piece called " .. name)
		end
	end
end

-- ---- everyone's run ----

type Run = { flag: number, began: number?, done: boolean, best: number?, falls: number }
local runs: { [number]: Run } = {}

local function to_flag(id: number, r: Run)
	local f = flags[r.flag]
	world.heal(id, 20)
	world.send(id, f.at + v(0, 1, 0), "Sky Hop", { facing = f.at + v(10, 1, 0) })
end

local function start_over(id: number)
	local r = runs[id]
	if not r or #flags == 0 then
		return
	end
	r.flag, r.began, r.done, r.falls = 1, nil, false, 0
	hud.set(id, "time", 0)
	hud.set(id, "falls", 0)
	hud.set(id, "flag", 0, #flags - 1)
	to_flag(id, r)
end

local function arrive(p: any)
	if runs[p.id] then
		return
	end
	runs[p.id] = { flag = 1, began = nil, done = false, best = nil, falls = 0 }
	arena.mode(p.id, "survival")
	input.focus(p)
	stage.world(p, { sky = "#7ec8ff", horizon = "#ffe3c2", fog = "#ffe9d6", reach = 160, warmth = 0.2, time = 0.42 })
	stage.music(p, "hop")
	stage.title(p, "Sky Hop", { line = "Reach the green. Flags remember you.", color = "#ffd166", seconds = 3 })
	start_over(p.id)
end

local function finish(p: any, r: Run)
	local took = world.time() - (r.began or world.time())
	r.done = true
	game.score("Fastest run", p, math.floor(took * 100) / 100, { lower = true })
	game.add("Runs finished", p)
	local new = r.best == nil or took < r.best
	if new then
		r.best = took
		saves.set(p, "best", took)
		hud.set(p, "best", took)
	end
	sound.play_for(p, "fanfare")
	stage.title(p, if new then "Your best yet!" else "You made it!", { line = string.format("%.1f seconds, %d falls", took, r.falls), color = "#9be564", seconds = 4 })
	world.after(6, function()
		-- unless they've gone, or started over by themselves
		if runs[p.id] == r and r.done then
			start_over(p.id)
		end
	end)
end

local function over(p: any, at: vector, r: number): boolean
	local d = p.position - at
	return math.abs(d.x) <= r + 0.6 and math.abs(d.z) <= r + 0.6 and d.y > 0 and d.y < 1.6
end

local bounced: { [number]: number } = {}
local function step(p: any)
	local r = runs[p.id]
	if not r then
		return
	end
	local now = world.time()
	local home = flags[r.flag]
	-- the clock starts as they leave the first flag
	if not r.began and not over(p, home.at, 2) and vector.magnitude(p.position - home.at) < 12 then
		r.began = now
	end
	if p.position.y < home.at.y - knobs.fall or p.position.y < START.y - 25 then
		r.falls += 1
		hud.set(p, "falls", r.falls)
		sound.play_for(p, "whoosh", { volume = 0.5 })
		to_flag(p.id, r)
		return
	end
	for i = r.flag + 1, #flags do
		if over(p, flags[i].at, 2) then
			r.flag = i
			hud.set(p, "flag", i - 1, #flags - 1)
			if flags[i].last then
				finish(p, r)
			else
				sound.play_for(p, "ding", { pitch = 1 + i * 0.08 })
			end
		end
	end
	for _, at in pads do
		if over(p, at, 1) and now - (bounced[p.id] or -10) > 0.8 then
			bounced[p.id] = now
			stage.push(p, { x = 5, y = knobs.bounce, z = 0 })
			sound.play("boing", { at = at })
		end
	end
	if r.began and not r.done then
		hud.set(p, "time", math.floor(now - r.began))
	end
end

-- ---- from the first tick on ----

saves.ready(function(p, _kept)
	arrive(p)
	local best = saves.get(p, "best")
	local r = runs[p.id]
	if best and r and (r.best == nil or best < r.best) then
		r.best = best
		hud.set(p, "best", best)
	end
end)

world.on("player_left", function(p)
	runs[p.id] = nil
end)

input.on("again", function(p)
	start_over(p.id)
end)

local built = false
world.every(0.1, function()
	if not built then
		-- a creation's main file runs before it's in the world: the map waits
		-- for the first tick
		built = true
		build()
		for id in runs do
			start_over(id)
		end
	end
	-- come in any time: there's no round to wait for
	game.round("waiting", { max = 16 })
	for _, p in world.players() do
		step(p)
	end
end)

world.every(knobs.blink, function()
	for _, b in blinks do
		b.odd = not b.odd
		world.set_block(b.at, if b.odd then "Red wool" else "Air")
		world.set_block(b.at + v(0, 0, 1), if b.odd then "Red wool" else "Air")
	end
	if #blinks > 0 then
		sound.play("click", { at = blinks[1].at, volume = 0.4 })
	end
end)

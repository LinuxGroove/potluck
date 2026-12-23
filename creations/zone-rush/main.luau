--!strict
-- Zone Rush: the smallest whole mini game, to remix. Two teams stand on a
-- platform with a glowing zone in its middle. Hold the zone with nobody from
-- the other team in it and your team scores; share it and nobody does. First
-- to the score wins, or the most when the time is up. Nobody can hurt anyone.
--
-- What makes it a game is round.luau, the same file every mini game carries:
-- a waiting room, a countdown, the round, the result and putting the map
-- back, over and over. A game gives `round.new` its map and what to do when
-- the round starts, ticks and ends; everything else is here to read and
-- change. It runs only in a world that asks for it (its page under Play, or a
-- server's `game = "CODE"`), and takes that world over.

local world = require("@potluck/world@0.44")
local ui = require("@potluck/ui@0.3")
local game = require("@potluck/game@0.2")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.1")
local hud = require("@potluck/hud")
local stage = require("@potluck/stage")
local round = require("./round")

local knobs = tweak {
	min = { 2, min = 2, max = 16, label = "Players needed to start", order = 1 },
	max = { 12, min = 2, max = 16, label = "Most players in a round", order = 2 },
	wait = { 30, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	length = { 150, min = 30, max = 600, label = "Seconds a round lasts", order = 4 },
	goal = { 60, min = 10, max = 300, label = "Score that wins", order = 5 },
}

-- ---- the map ----

local C = vector.create(192, 70, -560) -- the platform's top, in its middle
local W, D = 16, 9 -- it runs from -W to W across and -D to D along
local ZONE = 3 -- the zone is 2 * ZONE + 1 blocks across
local LOBBY = C + vector.create(0, 40, 0)
local WATCH = C + vector.create(0, 16, 0)

type Team = { name: string, color: string, floor: string, side: number, tint: string }
local TEAMS: { Team } = {
	{ name = "Red", color = "red", floor = "Red wool", side = -1, tint = "#ff5a4a" },
	{ name = "Blue", color = "blue", floor = "Blue wool", side = 1, tint = "#4a8cff" },
}

-- where a team's players start
local function start_of(t: Team): vector
	return C + vector.create(t.side * (W - 3), 1, 0)
end

local function room()
	arena.area("waiting", { min = LOBBY + vector.create(-8, -1, -8), max = LOBBY + vector.create(8, 7, 8), rule = "all" })
	round.waiting_room(LOBBY, round.ROOM, "Lime wool", "Glass")
	arena.keep("waiting")
end

local function build_map(done: () -> ())
	local lo, hi = C + vector.create(-W - 4, -6, -D - 4), C + vector.create(W + 4, 12, D + 4)
	arena.area("map", { min = lo, max = hi, rule = "all" })
	local steps: { () -> () } = {
		function()
			arena.fill(C + vector.create(-W, -2, -D), C + vector.create(W, 0, D), "Stone")
		end,
		function()
			-- a team's end, three blocks deep
			for _, t in TEAMS do
				local x0, x1 = t.side * (W - 5), t.side * W
				arena.fill(C + vector.create(math.min(x0, x1), 0, -D), C + vector.create(math.max(x0, x1), 0, D), t.floor)
			end
		end,
		function()
			arena.fill(C + vector.create(-ZONE, 0, -ZONE), C + vector.create(ZONE, 0, ZONE), "Yellow wool")
		end,
	}
	round.clear(lo, hi, LOBBY, function()
		local i = 0
		local id
		id = world.every(0.1, function()
			i += 1
			local step = steps[i]
			if step then
				step()
				return
			end
			world.cancel(id)
			arena.keep("map")
			done()
		end)
	end)
end

-- ---- the round ----

local r: round.Round
local playing = false
local team_of: { [number]: Team } = {}
local score: { [string]: number } = {}
local ends = 0

local function stat(id: number, board: string, add: number)
	-- counts add up on the server's boards, across every copy of this world
	local p = round.player(id)
	if p then
		game.add(board, p, add)
	end
end

local function in_zone(at: vector): boolean
	local d = at - C
	return math.abs(d.x) <= ZONE + 0.5 and math.abs(d.z) <= ZONE + 0.5 and d.y >= -1 and d.y <= 4
end

-- the score, for everyone's client.luau to draw
local function show_score(zone: string)
	for _, t in TEAMS do
		hud.set(nil, t.color, score[t.color] or 0, knobs.goal)
	end
	hud.set(nil, "zone", zone)
	hud.set(nil, "time", math.max(0, math.ceil(ends - world.time())))
end

local function start(ids: { number })
	playing = true
	team_of, score = {}, {}
	for _, t in TEAMS do
		score[t.color] = 0
	end
	for n, id in ids do
		local t = TEAMS[(n - 1) % #TEAMS + 1]
		team_of[id] = t
		stat(id, "Games played", 1)
		world.send(id, start_of(t), t.name .. " team")
		stage.dress(id, { top = t.tint, trim = "#ffffff" })
		ui.show(id, "team", "You're on " .. t.name .. ". Hold the yellow zone alone.", { at = "bottom" })
	end
	ends = world.time() + knobs.length
	show_score("Nobody holds the zone")
	hud.set(nil, "on", 1)
	world.say("Zone Rush! Hold the yellow zone.")
end

local function lines(): { string }
	local out = { "Time left: " .. round.clock(ends - world.time()) }
	for _, t in TEAMS do
		table.insert(out, string.format("%s: %d / %d", t.name, score[t.color] or 0, knobs.goal))
	end
	return out
end

local function finish()
	local red, blue = score.red or 0, score.blue or 0
	for id, t in team_of do
		if (score[t.color] or 0) > (score[if t.color == "red" then "blue" else "red"] or 0) then
			stat(id, "Wins", 1)
		end
	end
	if red == blue then
		round.finish(r, string.format("A draw, %d each!", red))
	else
		local w = if red > blue then TEAMS[1] else TEAMS[2]
		round.finish(r, string.format("%s wins, %d to %d!", w.name, math.max(red, blue), math.min(red, blue)))
	end
end

local function round_tick(_dt: number)
	-- who is in the zone, by team
	local held: { [string]: boolean } = {}
	for _, p in world.players() do
		local t = team_of[p.id]
		if t then
			if in_zone(p.position) then
				held[t.color] = true
			elseif p.position.y < C.y - 6 then
				-- fell off: back to the team's end
				world.send(p.id, start_of(t), t.name .. " team")
			end
		end
	end
	local alone: Team? = nil
	local n = 0
	for _, t in TEAMS do
		if held[t.color] then
			n += 1
			alone = t
		end
	end
	if n == 1 and alone then
		score[alone.color] += 1
	end
	show_score(if n == 2 then "Both teams are in the zone" elseif alone then alone.name .. " holds the zone" else "Nobody holds the zone")
	for _, t in TEAMS do
		if (score[t.color] or 0) >= knobs.goal then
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
	team_of = {}
	for id in round.here() do
		ui.hide(id, "team")
	end
	stage.dress(nil)
	hud.set(nil, "on", 0)
	arena.reset("map")
	arena.keep("map")
end

r = round.new {
	name = "Zone Rush",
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
		ui.show(p.id, "team", "A round is on: you're watching until the next.", { at = "bottom" })
	end,
	left = function(id)
		team_of[id] = nil
		if playing then
			local n = 0
			for _ in team_of do
				n += 1
			end
			if n == 0 then
				round.finish(r, "Everyone left.")
			end
		end
	end,
}

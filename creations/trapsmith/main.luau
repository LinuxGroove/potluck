--!strict
-- Trapsmith: everyone gets a lane and a few minutes in creative to build a
-- course along it, from their lane's start to the goal plate at its end:
-- gaps to jump, walls to climb, mazes, Spike traps (step on one and you're
-- back at the start) and Crumble blocks (they fall away a moment after
-- you stand on them, then come back). Then everyone has to finish their own
-- course to prove it can be done; a course nobody can finish isn't raced.
-- Then everyone races everyone else's proven courses, a leg at a time. When
-- only one course is proven, its builder wins outright.
--
-- Points: finishing a course is 10, plus a point for every 6 seconds left;
-- each runner your course stops gives you 4. So the best course is a hard
-- one you can still finish yourself.
--
-- It runs only in a world that asks for it (a server's `base = "only"`
-- with `base_only = ["trapsmith"]`), and takes that world over.

local world = require("@potluck/world@0.44")
local ui = require("@potluck/ui@0.3")
local game = require("@potluck/game@0.2")
local sound = require("@potluck/sound@0.2")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.1")
local holo = require("@potluck/holo@0.1")
local round = require("./round")

local knobs = tweak {
	min = { 2, min = 2, max = 8, label = "Players needed to start", order = 1 },
	max = { 8, min = 2, max = 8, label = "Most players in a round", order = 2 },
	wait = { 30, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	build = { 150, min = 45, max = 600, label = "Seconds to build", order = 4 },
	prove = { 60, min = 20, max = 180, label = "Seconds to prove your own course", order = 5 },
	leg = { 60, min = 20, max = 180, label = "Seconds to run each course", order = 6 },
}

local SPIKES = "Spike trap"
local SPRUNG = "Sprung spike trap"
local SPRUNG_FOR = 0.8
local CRUMBLE = "Crumble block"
local GOAL = "Goal plate"
local FINISH_POINTS = 10
local STOPPED_POINTS = 4

-- ---- the map ----

local C = vector.create(192, 70, -560) -- the lanes' floor, in the middle
local LANES = 8
local LANE_W = 11 -- between lanes' middles (9 inside and a wall each side)
local HALF = 4 -- a lane's inside runs from -HALF to HALF across
local START_Z = 16 -- the start pad's three rows run from START_Z to START_Z + 2 (south)
local GOAL_Z = -15 -- the goal's three rows run from GOAL_Z - 2 to GOAL_Z (north)
local BUILD_LO, BUILD_HI = GOAL_Z + 1, START_Z - 1 -- what a builder may change, along
local TALL = 10 -- how high a builder may build over the floor
local LOBBY = C + vector.create(0, 40, 0)
local WATCH = C + vector.create(0, 22, 26)

local function lane_x(i: number): number
	return C.x + math.floor((i - (LANES + 1) / 2) * LANE_W)
end

local function start_of(i: number): vector
	return vector.create(lane_x(i), C.y + 1, C.z + START_Z + 1)
end

local function goal_of(i: number): vector
	return vector.create(lane_x(i), C.y + 1, C.z + GOAL_Z - 1)
end

-- which lane a spot is in (nil between them, or off the ends)
local function lane_at(at: vector): number?
	for i = 1, LANES do
		if math.abs(at.x - (lane_x(i) + 0.5)) <= HALF + 0.5 and at.z >= C.z + GOAL_Z - 3 and at.z <= C.z + START_Z + 4 then
			return i
		end
	end
	return nil
end

local function room()
	arena.area("waiting", { min = LOBBY + vector.create(-8, -1, -8), max = LOBBY + vector.create(8, 7, 8), rule = "all" })
	round.waiting_room(LOBBY, round.ROOM, "Smooth stone", "Glass")
	arena.keep("waiting")
	holo.title("name", { style = "graffiti", text = "Trapsmith", line2 = "Build it, prove it, race it", at = LOBBY + vector.create(0, 9, -8), width = 18, color = "#ffd24a" })
end

local function build_map(done: () -> ())
	local lo = vector.create(lane_x(1) - HALF - 3, C.y - 8, C.z + GOAL_Z - 6)
	local hi = vector.create(lane_x(LANES) + HALF + 3, C.y + 24, C.z + START_Z + 6)
	arena.area("map", { min = lo, max = hi, rule = "all" })
	local steps: { () -> () } = {}
	for i = 1, LANES do
		table.insert(steps, function()
			local x = lane_x(i)
			local z1, z2 = C.z + GOAL_Z - 3, C.z + START_Z + 3
			-- glass walls either side and at both ends
			arena.fill(vector.create(x - HALF - 1, C.y - 2, z1), vector.create(x + HALF + 1, C.y + TALL + 2, z2), "Glass")
			arena.fill(vector.create(x - HALF, C.y - 2, z1 + 1), vector.create(x + HALF, C.y + TALL + 2, z2 - 1), "Air")
			-- the start pad, the floor to build on, and the goal
			arena.fill(vector.create(x - HALF, C.y, C.z + START_Z), vector.create(x + HALF, C.y, z2 - 1), "Smooth stone")
			arena.fill(vector.create(x - HALF, C.y, C.z + BUILD_LO), vector.create(x + HALF, C.y, C.z + BUILD_HI), "Grass")
			arena.fill(vector.create(x - HALF, C.y, z1 + 1), vector.create(x + HALF, C.y, C.z + GOAL_Z), GOAL)
			holo.title("lane " .. i, { style = "glyph", text = "Lane " .. i, at = vector.create(x + 0.5, C.y + TALL + 4, z2), width = 5, color = "#ffd27a" })
		end)
	end
	round.clear(lo, hi, LOBBY, function()
		local n = 0
		local id
		id = world.every(0.1, function()
			n += 1
			local step = steps[n]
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

-- ---- the round's state ----

type Stage = "build" | "prove" | "run" | "results"
local stage: Stage = "build"
local stage_ends = 0
local lane_of: { [number]: number } = {} -- player -> their lane
local owner: { [number]: number } = {} -- lane -> its builder
local proven: { [number]: boolean } = {} -- lane -> its builder finished it
local proven_list: { number } = {}
local leg = 0
local legs = 0
local target: { [number]: number } = {} -- this leg: player -> the lane they run
local done_leg: { [number]: boolean } = {} -- this leg: player -> finished it
local points: { [number]: number } = {}
local finished_count: { [number]: number } = {}
local back_at: { [number]: number } = {} -- player -> when they were last sent back (not twice at once)
local r: round.Round

-- crumble blocks fallen away, to put back: key -> { at, when }
local fallen: { [string]: { at: vector, when: number } } = {}
local crumbling: { [string]: { at: vector, when: number } } = {}
-- spike traps sprung by a runner, to set again: key -> { at, when }
local sprung: { [string]: { at: vector, when: number } } = {}

local function key_of(at: vector): string
	return string.format("%d,%d,%d", at.x, at.y, at.z)
end

local function put_back_all()
	for k, f in fallen do
		world.set_block(f.at, CRUMBLE)
		fallen[k] = nil
	end
	crumbling = {}
	for k, t in sprung do
		if world.block(t.at) == SPRUNG then
			world.set_block(t.at, SPIKES)
		end
		sprung[k] = nil
	end
end

local function stat(id: number, board: string, add: number)
	-- counts add up on the server's boards, across every copy of this world
	local p = round.player(id)
	if p then
		game.add(board, p, add)
	end
end

local function set_lanes(open: boolean)
	for i = 1, LANES do
		local x = lane_x(i)
		local who = owner[i]
		arena.area("lane " .. i, {
			min = vector.create(x - HALF, C.y - 2, C.z + BUILD_LO),
			max = vector.create(x + HALF, C.y + TALL, C.z + BUILD_HI),
			rule = if open and who then "open" else "all",
			players = if who then { who } else {},
		})
	end
end

local function send_to_start(id: number, lane: number, why: string?)
	back_at[id] = world.time()
	world.heal(id, 20)
	world.send(id, start_of(lane), why or ("Lane " .. lane))
end

-- the lane a player should be in now, if any
local function playing_lane(id: number): number?
	if stage == "build" or stage == "prove" then
		return lane_of[id]
	elseif stage == "run" then
		return target[id]
	end
	return nil
end

local function begin_prove()
	stage = "prove"
	stage_ends = world.time() + knobs.prove
	set_lanes(false)
	put_back_all()
	for id, i in lane_of do
		arena.mode(id, "survival")
		round.empty(id)
		send_to_start(id, i, "Prove your course")
	end
	world.say("Time's up! Now finish your own course to prove it can be done.")
	sound.play("fanfare", { volume = 0.6 })
end

local function begin_leg()
	leg += 1
	if leg > legs then
		-- the results
		stage = "results"
		local best, top = -1, nil
		for id, n in points do
			stat(id, "Points", n)
			if n > best then
				best, top = n, id
			end
		end
		for id, n in finished_count do
			if n > 0 then
				stat(id, "Courses finished", n)
			end
		end
		if top then
			stat(top, "Wins", 1)
			round.finish(r, (r.names[top] or "Someone") .. " wins with " .. best .. " points!")
		else
			round.finish(r, "Nobody scored.")
		end
		sound.play("fanfare")
		return
	end
	stage = "run"
	stage_ends = world.time() + knobs.leg
	put_back_all()
	target, done_leg = {}, {}
	local count = #proven_list
	for id, mine in lane_of do
		local at = table.find(proven_list, mine)
		local lane
		if at then
			-- the next proven lanes after their own, never their own
			lane = proven_list[(at - 1 + leg) % count + 1]
			if lane == mine then
				lane = nil
			end
		else
			lane = proven_list[(leg - 1) % count + 1]
		end
		if lane then
			target[id] = lane
			arena.mode(id, "survival")
			send_to_start(id, lane, string.format("Leg %d: lane %d", leg, lane))
		else
			arena.mode(id, "spectator")
			world.send(id, WATCH, "Watching this leg")
		end
	end
	sound.play("chime", { volume = 0.6 })
end

local function end_leg()
	-- each runner a course stopped scores for its builder
	for id, lane in target do
		if not done_leg[id] then
			local b = owner[lane]
			if b and b ~= id then
				points[b] = (points[b] or 0) + STOPPED_POINTS
			end
		end
	end
end

local function begin_runs()
	proven_list = {}
	for i = 1, LANES do
		if proven[i] then
			table.insert(proven_list, i)
		end
	end
	if #proven_list == 0 then
		stage = "results"
		round.finish(r, "Nobody could finish their own course!")
		return
	end
	if #proven_list == 1 then
		-- the only course anyone could finish wins outright: racing it would
		-- let someone who built nothing that works outscore its builder
		stage = "results"
		local top = owner[proven_list[1]]
		if top and lane_of[top] then
			stat(top, "Wins", 1)
			round.finish(r, (r.names[top] or "Someone") .. " wins: the only course anyone finished!")
		else
			round.finish(r, "Only one course was proven, and its builder left.")
		end
		sound.play("fanfare")
		return
	end
	local everyone = true
	for _, i in lane_of do
		if not proven[i] then
			everyone = false
		end
	end
	legs = if everyone then #proven_list - 1 else #proven_list
	world.say(string.format("%d course%s proven. Race them!", #proven_list, if #proven_list == 1 then "" else "s"))
	leg = 0
	begin_leg()
end

local function reached_goal(id: number)
	local now = world.time()
	if stage == "prove" then
		local i = lane_of[id]
		if i and not proven[i] then
			proven[i] = true
			sound.play_for(id, "ding")
			ui.show(id, "note", "Proven! Your course will be raced.", { at = "bottom" })
			world.say((r.names[id] or "Someone") .. " proved lane " .. i .. ".")
			arena.mode(id, "spectator")
			world.send(id, WATCH, "Proven")
		end
		local left = false
		for _, lane in lane_of do
			if not proven[lane] then
				left = true
			end
		end
		if not left then
			stage_ends = now
		end
	elseif stage == "run" then
		local lane = target[id]
		if lane and not done_leg[id] then
			done_leg[id] = true
			local got = FINISH_POINTS + math.floor(math.max(0, stage_ends - now) / 6)
			points[id] = (points[id] or 0) + got
			finished_count[id] = (finished_count[id] or 0) + 1
			sound.play_for(id, "ding")
			ui.show(id, "note", string.format("Finished lane %d: %d points.", lane, got), { at = "bottom" })
			arena.mode(id, "spectator")
			world.send(id, WATCH, "Finished")
			local left = false
			for other in target do
				if not done_leg[other] then
					left = true
				end
			end
			if not left then
				stage_ends = now
			end
		end
	end
end

-- what's under each runner's feet, ten times a second
world.every(0.1, function()
	local now = world.time()
	for k, c in crumbling do
		if now >= c.when then
			crumbling[k] = nil
			if world.block(c.at) == CRUMBLE then
				world.set_block(c.at, "Air")
				fallen[k] = { at = c.at, when = now + 4 }
				sound.play("crack", { at = c.at, volume = 0.6 })
			end
		end
	end
	for k, f in fallen do
		if now >= f.when then
			fallen[k] = nil
			world.set_block(f.at, CRUMBLE)
		end
	end
	for k, t in sprung do
		if now >= t.when then
			sprung[k] = nil
			if world.block(t.at) == SPRUNG then
				world.set_block(t.at, SPIKES)
			end
		end
	end
	if r == nil or r.phase ~= "playing" or not (stage == "prove" or stage == "run" or stage == "build") then
		return
	end
	for _, p in world.players() do
		local lane = playing_lane(p.id)
		if not lane then
			continue
		end
		local pos = p.position
		local under = vector.create(math.floor(pos.x), math.floor(pos.y - 0.2), math.floor(pos.z))
		local block = world.block(under)
		local fell = pos.y < C.y - 3
		local strayed = lane_at(pos) ~= lane
		if stage == "build" then
			-- builders stay in their own lane
			if (fell or strayed) and now - (back_at[p.id] or -10) > 2 then
				send_to_start(p.id, lane)
			end
			continue
		end
		if (stage == "run" and done_leg[p.id]) or (stage == "prove" and proven[lane]) then
			continue
		end
		if now - (back_at[p.id] or -10) < 1.5 then
			continue
		end
		-- out of the lane first, so another lane's goal plate never counts
		if block == SPIKES or fell or strayed then
			if block == SPIKES then
				-- the spikes spring up, then sink back
				world.set_block(under, SPRUNG)
				sprung[key_of(under)] = { at = under, when = now + SPRUNG_FOR }
				sound.play("crack", { at = under, volume = 0.5 })
			end
			sound.play_for(p.id, "boing")
			send_to_start(p.id, lane, if block == SPIKES then "Spiked! Back to the start" else "Back to the start")
		elseif block == GOAL then
			reached_goal(p.id)
		elseif block == CRUMBLE then
			local k = key_of(under)
			if not crumbling[k] then
				crumbling[k] = { at = under, when = now + 0.8 }
			end
		end
	end
end)

local function start(ids: { number })
	lane_of, owner, proven, points, finished_count, back_at = {}, {}, {}, {}, {}, {}
	for n, id in ids do
		lane_of[id] = n
		owner[n] = id
		points[id] = 0
		stat(id, "Games played", 1)
	end
	stage = "build"
	stage_ends = world.time() + knobs.build
	set_lanes(true)
	for id, i in lane_of do
		arena.mode(id, "creative")
		send_to_start(id, i, "Your lane")
		ui.show(id, "note", "Build a course to the goal. Try Spike traps and Crumble blocks.", { at = "bottom" })
	end
	world.say("Build your course! You'll have to finish it yourself.")
	sound.play("fanfare", { volume = 0.6 })
end

local function lines(): { string }
	local left = round.clock(stage_ends - world.time())
	if stage == "build" then
		return { "Build your course: " .. left }
	elseif stage == "prove" then
		return { "Prove your course: " .. left }
	elseif stage == "run" then
		return { string.format("Leg %d of %d: %s", leg, legs, left) }
	end
	return {}
end

local function tick(_dt: number)
	if world.time() < stage_ends or stage == "results" then
		return
	end
	if stage == "build" then
		begin_prove()
	elseif stage == "prove" then
		begin_runs()
	elseif stage == "run" then
		end_leg()
		begin_leg()
	end
end

local function reset()
	put_back_all()
	for i = 1, LANES do
		arena.remove("lane " .. i)
	end
	arena.reset("map")
	arena.keep("map")
	lane_of, owner, target = {}, {}, {}
	for id in round.here() do
		ui.hide(id, "note")
	end
	stage = "build"
end

r = round.new {
	name = "Trapsmith",
	min = math.min(knobs.min, knobs.max),
	max = knobs.max,
	wait = knobs.wait,
	full_wait = 10,
	ending = 12,
	lobby = LOBBY,
	room = room,
	watch = WATCH,
	build = build_map,
	start = start,
	tick = tick,
	reset = reset,
	lines = lines,
	left = function(id)
		local i = lane_of[id]
		if i then
			lane_of[id] = nil
			target[id] = nil
		end
		local n = 0
		for _ in lane_of do
			n += 1
		end
		if n == 0 then
			round.finish(r, "Everyone left.")
		end
	end,
}

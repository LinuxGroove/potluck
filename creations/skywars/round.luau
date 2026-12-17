--!strict
-- Rounds for arena games: a waiting room, a countdown, play, the end and
-- putting the map back, over and over. The same file is in Bed Wars, Sky
-- Wars and Build Battle; each game gives it what it does at each step.
--
-- A round's players are those in the world when it starts (up to `max`);
-- anyone who comes later watches (`arena.mode(player, "spectator")`)
-- until the next. Health, pockets and modes are the round's: everyone in
-- the waiting room is in survival with empty pockets.

local world = require("@potluck/world@0.44")
local game = require("@potluck/game@0.2")
local ui = require("@potluck/ui@0.3")
local arena = require("@potluck/arena@0.1")

local M = {}

export type Phase = "building" | "waiting" | "starting" | "playing" | "ending"

export type Spec = {
	name: string,
	min: number, -- players needed to start
	max: number, -- most in a round
	wait: number, -- seconds of countdown once there are enough
	full_wait: number, -- seconds once it's full
	ending: number, -- seconds to look at the result
	lobby: vector, -- the waiting room's floor, in its middle
	watch: vector, -- where those watching float
	-- the game's own steps
	build: (done: () -> ()) -> (), -- makes the map, then calls done
	start: (ids: { number }) -> (),
	tick: (dt: number) -> (),
	reset: () -> (), -- puts the map back after a round
	joined: ((p: any) -> ())?, -- someone came while a round was on
	left: ((id: number) -> ())?,
	lines: (() -> { string })?, -- the game's own lines under the clock
}

export type Round = {
	spec: Spec,
	phase: Phase,
	ends: number,
	started: number,
	players: { [number]: boolean }, -- in this round (alive or not: the game says)
	result: string,
	names: { [number]: string },
}

local LINES = 7

-- everyone here, by id
function M.here(): { [number]: any }
	local out = {}
	for _, p in world.players() do
		out[p.id] = p
	end
	return out
end

function M.player(id: number): any?
	for _, p in world.players() do
		if p.id == id then
			return p
		end
	end
	return nil
end

-- takes everything a survival player carries
function M.empty(id: number)
	local carried = world.pockets(id)
	if not carried then
		return
	end
	for name, n in carried do
		world.take(id, name, n)
	end
end

function M.clock(s: number): string
	s = math.max(0, math.floor(s))
	return string.format("%d:%02d", s // 60, s % 60)
end

-- a glass room to wait in, its floor's middle at `at`, `r` blocks out
function M.waiting_room(at: vector, r: number, floor: string, walls: string)
	arena.fill(at + vector.create(-r, 0, -r), at + vector.create(r, 5, r), walls)
	arena.fill(at + vector.create(-r + 1, 1, -r + 1), at + vector.create(r - 1, 5, r - 1), "Air")
	arena.fill(at + vector.create(-r, 0, -r), at + vector.create(r, 0, r), floor)
end

-- the left column: the game's name, then the clock, then the game's lines
function M.show(r: Round, to: any?)
	local lines: { string } = { string.upper(r.spec.name) }
	local now = world.time()
	if r.phase == "building" then
		table.insert(lines, "Getting the map ready...")
	elseif r.phase == "waiting" then
		local n = 0
		for _ in M.here() do
			n += 1
		end
		table.insert(lines, string.format("Waiting for players: %d/%d", n, r.spec.min))
	elseif r.phase == "starting" then
		table.insert(lines, "Starting in " .. M.clock(r.ends - now))
	elseif r.phase == "playing" then
		table.insert(lines, "Time " .. M.clock(now - r.started))
	elseif r.phase == "ending" then
		table.insert(lines, r.result)
	end
	if r.spec.lines and (r.phase == "playing" or r.phase == "ending") then
		for _, l in r.spec.lines() do
			table.insert(lines, l)
		end
	end
	for i = 1, LINES do
		if lines[i] then
			ui.show(to, "line" .. i, lines[i], { at = "left" })
		else
			ui.hide(to, "line" .. i)
		end
	end
end

function M.to_waiting_room(r: Round, id: number)
	arena.mode(id, "survival")
	M.empty(id)
	world.heal(id, 20)
	world.send(id, r.spec.lobby + vector.create(0, 1, 0), r.spec.name)
end

function M.watch(r: Round, id: number)
	arena.mode(id, "spectator")
	world.send(id, r.spec.watch, r.spec.name)
end

-- empties a box of the sky a piece at a time, then calls `done`: a piece is
-- one 32 x 32 column of the world, so no tick makes more than one column of
-- land
function M.clear(lo: vector, hi: vector, done: () -> ())
	local pieces = {}
	local function down(v: number): number
		return math.floor(v / 32) * 32
	end
	for x = down(lo.x), hi.x, 32 do
		for z = down(lo.z), hi.z, 32 do
			table.insert(pieces, {
				vector.create(math.max(x, lo.x), lo.y, math.max(z, lo.z)),
				vector.create(math.min(x + 31, hi.x), hi.y, math.min(z + 31, hi.z)),
			})
		end
	end
	local n = 0
	local id
	id = world.every(0.1, function()
		n += 1
		local p = pieces[n]
		if p then
			arena.fill(p[1], p[2], "Air")
			return
		end
		world.cancel(id)
		done()
	end)
end

function M.new(spec: Spec): Round
	local r: Round = { spec = spec, phase = "building", ends = 0, started = 0, players = {}, result = "", names = {} }
	-- the map is built from the first tick: what a creation's main file does
	-- as it loads isn't in the world yet
	local building = false
	local function build()
		building = true
		spec.build(function()
			r.phase = "waiting"
			for id in M.here() do
				M.to_waiting_room(r, id)
			end
		end)
	end
	world.on("player_joined", function(p)
		r.names[p.id] = p.name
		if r.phase == "playing" or r.phase == "ending" then
			M.watch(r, p.id)
			if spec.joined then
				spec.joined(p)
			end
		elseif r.phase ~= "building" then
			M.to_waiting_room(r, p.id)
		end
	end)
	world.on("player_left", function(p)
		r.players[p.id] = nil
		if spec.left then
			spec.left(p.id)
		end
	end)
	local last = world.time()
	world.every(0.5, function()
		if not building then
			build()
		end
		local now = world.time()
		local dt = now - last
		last = now
		local n = 0
		for id, p in M.here() do
			n += 1
			r.names[id] = p.name
		end
		if r.phase == "waiting" and n >= spec.min then
			r.phase = "starting"
			r.ends = now + spec.wait
		elseif r.phase == "starting" then
			if n < spec.min then
				r.phase = "waiting"
				world.say("Not enough players to start: waiting for more.")
			elseif n >= spec.max and r.ends - now > spec.full_wait then
				r.ends = now + spec.full_wait
			elseif now >= r.ends then
				local ids = {}
				for id in M.here() do
					if #ids < spec.max then
						table.insert(ids, id)
						r.players[id] = true
					else
						M.watch(r, id)
					end
				end
				r.phase = "playing"
				r.started = now
				spec.start(ids)
			end
		elseif r.phase == "playing" then
			spec.tick(dt)
		elseif r.phase == "ending" and now >= r.ends then
			r.players = {}
			r.phase = "building"
			spec.reset()
			r.phase = "waiting"
			for id in M.here() do
				M.to_waiting_room(r, id)
			end
		end
		M.show(r)
		-- the server sends players to a copy of this world still filling a round
		game.round(if r.phase == "building" then "waiting" else r.phase)
	end)
	return r
end

-- the round's over: `result` is its line (who won)
function M.finish(r: Round, result: string)
	if r.phase ~= "playing" then
		return
	end
	r.phase = "ending"
	r.result = result
	r.ends = world.time() + r.spec.ending
	world.say(result)
end

return M

--!strict
-- Rounds for arena games: a waiting room, a countdown, play, the end and
-- putting the map back, over and over. The same file is in every base mini
-- game (Bed Wars, Sky Wars, Build Battle, Wrangle Wars, Trapsmith); each
-- gives it what it does at each step.
--
-- A round's players are those in the world when it starts (up to `max`);
-- anyone who comes later watches (`arena.mode(player, "spectator")`)
-- until the next. Health, pockets and modes are the round's: everyone in
-- the waiting room is in survival with empty pockets.

local world = require("@potluck/world@0.51")
local game = require("@potluck/game@0.3")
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
	room: () -> (), -- makes the waiting room (`M.waiting_room`) and its title, at once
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
-- the waiting room's size: `r` blocks out from its middle, 5 high
M.ROOM = 7

-- everyone here, by id
function M.here(): { [number]: any }
	local out = {}
	for _, p in world.players() do
		out[p.id] = p
	end
	return out
end

-- one player, by id. Games ask this in loops, so everyone here is looked up
-- once a tick and kept until the next
local known: { [number]: any } = {}
local known_at = -1
function M.player(id: number): any?
	local now = world.time()
	if now ~= known_at or not known[id] then
		known, known_at = M.here(), now
	end
	return known[id]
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

-- is a spot in the waiting room (or near enough)?
function M.in_room(r: Round, at: vector): boolean
	local d = at - r.spec.lobby
	return math.abs(d.x) <= M.ROOM + 2 and math.abs(d.z) <= M.ROOM + 2 and d.y >= -2 and d.y <= 8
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
	if r.phase ~= "starting" or world.sharing() then
		ui.hide(to, "countdown")
	end
	local now = world.time()
	if r.phase == "building" then
		table.insert(lines, "Getting the map ready...")
	elseif r.phase == "waiting" then
		local n = 0
		for _ in M.here() do
			n += 1
		end
		table.insert(lines, string.format("Waiting for players: %d/%d", n, r.spec.min))
	elseif r.phase == "starting" and world.sharing() then
		table.insert(lines, "Waiting while the host shares")
	elseif r.phase == "starting" then
		if game.coming() > 0 then
			table.insert(lines, string.format("A party is on its way: %d more", game.coming()))
		else
			table.insert(lines, "Starting in " .. M.clock(r.ends - now))
		end
		local left = math.ceil(r.ends - now)
		if left <= 10 and left >= 0 then
			ui.show(to, "countdown", tostring(left), { at = "center" })
		else
			ui.hide(to, "countdown")
		end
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
	M.send_to_room(r, id)
end

local sent_at: { [number]: number } = {}

function M.send_to_room(r: Round, id: number)
	sent_at[id] = world.time()
	world.send(id, r.spec.lobby + vector.create(0, 1, 0), r.spec.name)
end

function M.watch(r: Round, id: number)
	sent_at[id] = world.time()
	arena.mode(id, "spectator")
	world.send(id, r.spec.watch, r.spec.name)
end

-- far below where those watching float, or far off to the side: a late
-- joiner whose trip or spectating was lost while they were still arriving,
-- falling through the empty sky under the map
function M.lost_watcher(r: Round, at: vector): boolean
	local d = at - r.spec.watch
	return d.y < -40 or math.abs(d.x) > 160 or math.abs(d.z) > 160
end

-- fills the box from `a` to `b` with `block`, leaving out the box from `k1`
-- to `k2`: up to six boxes round it
local function fill_round(a: vector, b: vector, k1: vector, k2: vector, block: string)
	local function box(lo: vector, hi: vector)
		if lo.x <= hi.x and lo.y <= hi.y and lo.z <= hi.z then
			arena.fill(lo, hi, block)
		end
	end
	if k2.x < a.x or k1.x > b.x or k2.z < a.z or k1.z > b.z or k2.y < a.y or k1.y > b.y then
		box(a, b)
		return
	end
	local y1, y2 = math.max(a.y, k1.y), math.min(b.y, k2.y)
	box(a, vector.create(b.x, k1.y - 1, b.z))
	box(vector.create(a.x, k2.y + 1, a.z), b)
	box(vector.create(a.x, y1, a.z), vector.create(k1.x - 1, y2, b.z))
	box(vector.create(k2.x + 1, y1, a.z), vector.create(b.x, y2, b.z))
	local x1, x2 = math.max(a.x, k1.x), math.min(b.x, k2.x)
	box(vector.create(x1, y1, a.z), vector.create(x2, y2, k1.z - 1))
	box(vector.create(x1, y1, k2.z + 1), vector.create(x2, y2, b.z))
end

-- empties a box of the sky a piece at a time, then calls `done`: a piece is
-- one 32 x 32 column of the world, so no tick makes more than one column of
-- land. The waiting room at `keep` (its floor's middle) is left standing,
-- since players wait in it while the map is made.
function M.clear(lo: vector, hi: vector, keep: vector?, done: () -> ())
	local k1, k2 = vector.create(1, 1, 1) * 1e9, vector.create(1, 1, 1) * 1e9
	if keep then
		k1 = keep - vector.create(M.ROOM, 0, M.ROOM)
		k2 = keep + vector.create(M.ROOM, 5, M.ROOM)
	end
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
			fill_round(p[1], p[2], k1, k2, "Air")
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
	-- the waiting room goes up first, so players have somewhere to wait while
	-- the map is made
	local building = false
	local room = false
	local function build()
		building = true
		spec.room()
		room = true
		for id in M.here() do
			M.to_waiting_room(r, id)
		end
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
		elseif room then
			M.to_waiting_room(r, p.id)
		end
	end)
	world.on("player_left", function(p)
		r.players[p.id] = nil
		known[p.id] = nil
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
		local waiting = room and (r.phase == "building" or r.phase == "waiting" or r.phase == "starting")
		for id, p in M.here() do
			n += 1
			r.names[id] = p.name
			-- anyone not in the waiting room while it's waiting goes back (a
			-- trip there can be lost while a player is still arriving)
			if waiting and not M.in_room(r, p.position) and now - (sent_at[id] or -10) > 3 then
				M.send_to_room(r, id)
			end
			-- nothing from an earlier game comes along
			if waiting and M.in_room(r, p.position) then
				M.empty(id)
			end
			-- anyone watching who has dropped out of sight goes back to watch
			if
				(r.phase == "playing" or r.phase == "ending")
				and not r.players[id]
				and M.lost_watcher(r, p.position)
				and now - (sent_at[id] or -10) > 3
			then
				M.watch(r, id)
			end
		end
		if r.phase == "waiting" and n >= spec.min then
			r.phase = "starting"
			r.ends = now + spec.wait
		elseif r.phase == "starting" then
			if n < spec.min then
				r.phase = "waiting"
				world.say("Not enough players to start: waiting for more.")
			elseif world.sharing() then
				-- the host is still inviting people: the count starts over after
				r.ends = now + spec.wait
			elseif n >= spec.max and r.ends - now > spec.full_wait then
				r.ends = now + spec.full_wait
			elseif game.coming() > 0 and r.ends - now < 5 then
				-- seats are kept for the rest of a party: it starts with them
				-- (they're only kept a short while)
				r.ends = now + 5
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
		game.round(if r.phase == "building" then "waiting" else r.phase, { max = spec.max })
	end)
	return r
end

-- shares players out over `n` teams as evenly as they go, keeping those
-- who came together (`game.party`) on one team where it fits: each player's
-- team, by id
function M.share_out(ids: { number }, n: number): { [number]: number }
	local most = math.ceil(#ids / n)
	local groups: { { number } } = {}
	local of: { [number]: { number } } = {}
	for _, id in ids do
		local party = game.party(id)
		local g = if party then of[party] else nil
		if not g or #g >= most then
			g = {}
			table.insert(groups, g)
			if party then
				of[party] = g
			end
		end
		table.insert(g, id)
	end
	-- the biggest first, each to the emptiest team
	table.sort(groups, function(a, b)
		return #a > #b
	end)
	local size = table.create(n, 0)
	local out = {}
	for _, g in groups do
		local best = 1
		for t = 2, n do
			if size[t] < size[best] then
				best = t
			end
		end
		size[best] += #g
		for _, id in g do
			out[id] = best
		end
	end
	return out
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

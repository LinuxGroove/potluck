--!strict
-- Wrangle Wars: two teams, one fenced meadow full of woollies, goats and
-- hens, and a pen at each end. Everyone has a lasso: rope an animal and it
-- comes along at your heels, use the lasso again and you throw it, over a
-- fence if you aim well. Pat one and it trails after you for a while; bop
-- one and it bolts away from you. Get them into your own pen and keep them there:
-- when the clock runs out, every animal standing in a team's pen counts for
-- it, and the other team spends the round luring them back out. Now and then
-- a golden alpaca wanders in, worth three. Nobody can hurt anyone.
--
-- It runs only in a world that asks for it (a server's `base = "only"`
-- with `base_only = ["wrangle"]`), and takes that world over.

local world = require("@potluck/world@0.44")
local ui = require("@potluck/ui@0.3")
local game = require("@potluck/game@0.2")
local sound = require("@potluck/sound@0.2")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.1")
local holo = require("@potluck/holo@0.1")
local round = require("./round")

local knobs = tweak {
	min = { 2, min = 2, max = 16, label = "Players needed to start", order = 1 },
	max = { 12, min = 2, max = 16, label = "Most players in a round", order = 2 },
	wait = { 30, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	length = { 180, min = 60, max = 600, label = "Seconds a round lasts", order = 4 },
	herd = { 10, min = 4, max = 20, label = "Animals loose in the meadow", order = 5 },
	golden = { 60, min = 20, max = 300, label = "Seconds between golden alpacas", order = 6 },
}

local LASSO = "Lasso"
local REACH = 6 -- how far a lasso ropes an animal
local THROW = 10 -- how far a thrown animal goes

-- ---- the map ----

local C = vector.create(192, 70, -560) -- the meadow's floor, in its middle
local W, D = 22, 14 -- the meadow runs from -W to W - 1 across and -D to D - 1 along
local PEN = 10 -- a pen's depth, from the meadow's end
local PEN_HALF = 5 -- a pen runs from -PEN_HALF to PEN_HALF - 1 along the meadow
local GATE = 1 -- the gate is the middle 2 * GATE + 1 blocks of a pen's side
local LOBBY = C + vector.create(0, 40, 0)
local WATCH = C + vector.create(0, 16, 0)
local FENCE = "Fence"

type Team = { name: string, color: string, floor: string, side: number, tint: string }
local TEAMS: { Team } = {
	{ name = "Red", color = "red", floor = "Red wool", side = -1, tint = "#ff5a4a" },
	{ name = "Blue", color = "blue", floor = "Blue wool", side = 1, tint = "#4a8cff" },
}

-- a pen's inside, as world corners (low, high)
local function pen_box(t: Team): (vector, vector)
	if t.side < 0 then
		return C + vector.create(-W, 0, -PEN_HALF), C + vector.create(-W + PEN - 1, 4, PEN_HALF - 1)
	end
	return C + vector.create(W - PEN, 0, -PEN_HALF), C + vector.create(W - 1, 4, PEN_HALF - 1)
end

local function in_pen(t: Team, at: vector): boolean
	local lo, hi = pen_box(t)
	return at.x >= lo.x and at.x < hi.x + 1 and at.z >= lo.z and at.z < hi.z + 1 and at.y >= lo.y - 1 and at.y <= hi.y
end

-- where a team's players start: just outside their pen's gate
local function start_of(t: Team): vector
	return C + vector.create(t.side * (W - PEN - 3), 1, 0)
end

local function room()
	arena.area("waiting", { min = LOBBY + vector.create(-8, -1, -8), max = LOBBY + vector.create(8, 7, 8), rule = "all" })
	round.waiting_room(LOBBY, round.ROOM, "Lime wool", "Glass")
	arena.keep("waiting")
	holo.title("name", { style = "graffiti", text = "Wrangle Wars", line2 = "Herd them home", at = LOBBY + vector.create(0, 9, -8), width = 18, color = "#7ad84a" })
end

local function fence_line(a: vector, b: vector)
	arena.fill(a, b, FENCE)
end

local function build_map(done: () -> ())
	local lo, hi = C + vector.create(-W - 4, -6, -D - 4), C + vector.create(W + 3, 20, D + 3)
	arena.area("map", { min = lo, max = hi, rule = "all" })
	local steps: { () -> () } = {
		function()
			arena.fill(C + vector.create(-W - 1, -3, -D - 1), C + vector.create(W, -1, D), "Dirt")
		end,
		function()
			arena.fill(C + vector.create(-W - 1, 0, -D - 1), C + vector.create(W, 0, D), "Grass")
		end,
		function()
			-- the fence round the meadow
			fence_line(C + vector.create(-W - 1, 1, -D - 1), C + vector.create(W, 1, -D - 1))
			fence_line(C + vector.create(-W - 1, 1, D), C + vector.create(W, 1, D))
			fence_line(C + vector.create(-W - 1, 1, -D - 1), C + vector.create(-W - 1, 1, D))
			fence_line(C + vector.create(W, 1, -D - 1), C + vector.create(W, 1, D))
		end,
	}
	for _, t in TEAMS do
		table.insert(steps, function()
			local plo, phi = pen_box(t)
			arena.fill(vector.create(plo.x, C.y, plo.z), vector.create(phi.x, C.y, phi.z), t.floor)
			-- its two long sides, then the side facing the meadow with a gate in it
			fence_line(vector.create(plo.x, C.y + 1, plo.z - 1), vector.create(phi.x, C.y + 1, plo.z - 1))
			fence_line(vector.create(plo.x, C.y + 1, phi.z + 1), vector.create(phi.x, C.y + 1, phi.z + 1))
			local x = if t.side < 0 then phi.x + 1 else plo.x - 1
			fence_line(vector.create(x, C.y + 1, plo.z - 1), vector.create(x, C.y + 1, phi.z + 1))
			arena.fill(vector.create(x, C.y + 1, C.z - GATE), vector.create(x, C.y + 1, C.z + GATE), "Air")
			-- lanterns on the gateposts
			world.set_block(vector.create(x, C.y + 2, C.z - GATE - 1), "Lantern")
			world.set_block(vector.create(x, C.y + 2, C.z + GATE + 1), "Lantern")
			local mid = (plo + phi) * 0.5
			holo.title("pen " .. t.color, { style = "graffiti", text = t.name .. " pen", at = vector.create(mid.x + 0.5, C.y + 7, mid.z + 0.5), width = 9, color = t.tint })
		end)
	end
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

-- ---- the animals ----

local function part(name: string, size: { number }, at: { number }, color: string, kind: string?): any
	local p: any = { name, size = size, at = at, color = color }
	if kind == "head" then
		p.head = true
	elseif kind == "leg" then
		p.leg = true
	end
	return p
end

-- four legs, a body, a head with eyes: `c` the body's color, `h` the head's
local function beast(w: number, h: number, l: number, leg: number, c: string, hc: string, extra: { any }?): { any }
	local b: { any } = {
		part("body", { w, h, l }, { 0, leg + h / 2, 0 }, c),
		part("head", { w * 0.6, w * 0.6, w * 0.55 }, { 0, leg + h * 0.9, -l / 2 - w * 0.2 }, hc, "head"),
	}
	for _, side in { -1, 1 } do
		local n = if side < 0 then "left" else "right"
		table.insert(b, part("eye_" .. n, { 0.1, 0.1, 0.04 }, { side * w * 0.17, leg + h * 0.98, -l / 2 - w * 0.48 }, "#15110f", "head"))
		table.insert(b, part("leg_front_" .. n, { 0.16, leg, 0.16 }, { side * w * 0.32, leg / 2, -l * 0.32 }, hc, "leg"))
		table.insert(b, part("leg_back_" .. n, { 0.16, leg, 0.16 }, { side * w * 0.32, leg / 2, l * 0.32 }, hc, "leg"))
	end
	for _, e in extra or {} do
		table.insert(b, e)
	end
	return b
end

local SHEEP_BODY = beast(1.0, 0.8, 1.2, 0.45, "#efe9dc", "#3b3430", { part("tail", { 0.22, 0.2, 0.16 }, { 0, 1.0, 0.66 }, "#efe9dc") })
local GOAT_BODY = beast(0.7, 0.6, 1.0, 0.55, "#c9b79c", "#8a7458", {
	part("horn_left", { 0.08, 0.3, 0.08 }, { -0.14, 1.45, -0.62 }, "#e8dcc4", "head"),
	part("horn_right", { 0.08, 0.3, 0.08 }, { 0.14, 1.45, -0.62 }, "#e8dcc4", "head"),
	part("beard", { 0.12, 0.2, 0.08 }, { 0, 0.92, -0.9 }, "#f2ece0", "head"),
})
local HEN_BODY: { any } = {
	part("body", { 0.42, 0.4, 0.52 }, { 0, 0.42, 0 }, "#f4efe4"),
	part("tail", { 0.3, 0.3, 0.12 }, { 0, 0.62, 0.28 }, "#f4efe4"),
	part("head", { 0.26, 0.3, 0.26 }, { 0, 0.78, -0.24 }, "#f4efe4", "head"),
	part("comb", { 0.06, 0.12, 0.16 }, { 0, 0.98, -0.24 }, "#d83a2a", "head"),
	part("beak", { 0.1, 0.06, 0.12 }, { 0, 0.76, -0.42 }, "#f2b230", "head"),
	part("eye_left", { 0.05, 0.06, 0.04 }, { -0.1, 0.84, -0.37 }, "#15110f", "head"),
	part("eye_right", { 0.05, 0.06, 0.04 }, { 0.1, 0.84, -0.37 }, "#15110f", "head"),
	part("leg_left", { 0.06, 0.24, 0.06 }, { -0.1, 0.12, 0 }, "#f2b230", "leg"),
	part("leg_right", { 0.06, 0.24, 0.06 }, { 0.1, 0.12, 0 }, "#f2b230", "leg"),
}
local ALPACA_BODY = beast(0.8, 0.8, 1.1, 0.8, "#f2c84a", "#e8b830", {
	part("neck", { 0.4, 0.8, 0.4 }, { 0, 1.9, -0.5 }, "#f2c84a"),
	part("crown", { 0.3, 0.12, 0.3 }, { 0, 2.6, -0.6 }, "#fff2b0", "head"),
})
-- the alpaca's head sits up on its neck
for _, p in ALPACA_BODY do
	if p.head and p[1] ~= "crown" then
		p.at = { p.at[1], p.at[2] + 0.9, p.at[3] + 0.1 }
	end
end

local function behaviors(chatter: { string }, sound_name: string, flee: number): any
	return { wander = false, follow_when_used = 15, flee_when_hit = flee, hop_when_hit = 0.6, chatter = chatter, sound = sound_name }
end

local Sheep = world.creature { name = "Wrangle woolly", speed = 2.2, count = 0, home = "here", behaviors = behaviors({ "Baa.", "Baa?" }, "bleat", 7), body = SHEEP_BODY }
local Goat = world.creature { name = "Wrangle goat", speed = 2.6, count = 0, home = "here", behaviors = behaviors({ "Meh!", "Mehhh." }, "bleat", 8), body = GOAT_BODY }
local Hen = world.creature { name = "Wrangle hen", speed = 2.8, count = 0, home = "here", behaviors = behaviors({ "Bok.", "Bok bok?" }, "chirp", 9), body = HEN_BODY }
local Alpaca = world.creature { name = "Golden alpaca", speed = 2.0, count = 0, home = "here", behaviors = behaviors({ "Hmmmm.", "Mmm?" }, "bleat", 6), body = ALPACA_BODY }
local KINDS = { Sheep, Goat, Hen, Alpaca }
local VALUE = { [Sheep] = 1, [Goat] = 1, [Hen] = 1, [Alpaca] = 3 }

-- what the game knows of each animal, by id, as each one's tick tells it
type Beast = { at: vector, value: number, pen: string?, golden: boolean }
local beasts: { [number]: Beast } = {}
local epoch = 0 -- a round's animals; older ones take themselves away
local playing = false

-- ---- the round's state ----

local team_of: { [number]: Team } = {}
local ends = 0
local next_golden = 0
local penned_by: { [number]: number } = {} -- player -> animals they brought home
local roped: { [number]: number } = {} -- animal -> the player holding its rope
local holding: { [number]: number } = {} -- player -> the animal on their rope
local thrown: { [number]: { to: vector, hop_at: number, hopped: boolean } } = {} -- animal -> where it's flying
local r: round.Round

local function stat(id: number, board: string, add: number)
	-- counts add up on the server's boards, across every copy of this world
	local p = round.player(id)
	if p then
		game.add(board, p, add)
	end
end

local function player_at(id: number): vector?
	for _, p in world.players() do
		if p.id == id then
			return p.position
		end
	end
	return nil
end

local function let_go(animal: number)
	local who = roped[animal]
	roped[animal] = nil
	if who and holding[who] == animal then
		holding[who] = nil
	end
end

-- a short amble when nobody's luring it, so the meadow looks alive; never
-- out of the meadow, and inside a pen only round the pen
local function amble(self: any)
	local now = world.time()
	if now < (self.amble_at or 0) or now < (self.busy_until or 0) then
		return
	end
	self.amble_at = now + 5 + world.random(0, 6)
	local to = self.position + vector.create(world.random(-3, 3), 0, world.random(-3, 3))
	local lx, hx, lz, hz = C.x - W + 1, C.x + W - 2, C.z - D + 1, C.z + D - 2
	for _, t in TEAMS do
		if in_pen(t, self.position) then
			local lo, hi = pen_box(t)
			lx, hx, lz, hz = lo.x + 1, hi.x - 1, lo.z + 1, hi.z - 1
		end
	end
	to = vector.create(math.clamp(to.x, lx, hx), C.y + 1, math.clamp(to.z, lz, hz))
	self:walk_to(to, 1.2)
end

local function spawned_as(value: number): (any) -> ()
	return function(self: any)
		self.epoch = epoch
		self.value = value
	end
end

local function tick(self: any, _dt: number)
	if self.epoch ~= epoch or not playing then
		beasts[self.id] = nil
		self:remove()
		return
	end
	local b = beasts[self.id]
	if not b then
		b = { at = self.position, value = self.value or 1, pen = nil, golden = (self.value or 1) > 1 }
		beasts[self.id] = b
	end
	b.at = self.position
	-- fell out somehow: back to the middle
	if self.position.y < C.y - 4 then
		beasts[self.id] = nil
		let_go(self.id)
		thrown[self.id] = nil
		self:remove()
		return
	end
	-- thrown: a dash toward where it's going, then up and over
	local t = thrown[self.id]
	if t then
		local now = world.time()
		self:walk_to(t.to, 14)
		if not t.hopped and now >= t.hop_at then
			t.hopped = true
			self:hop(2)
		elseif t.hopped and now > t.hop_at + 0.3 and self:on_ground() then
			thrown[self.id] = nil
			self:stop()
			self.busy_until = now + 3
		elseif now > t.hop_at + 3 then
			thrown[self.id] = nil
		end
		return
	end
	-- on a rope: at the heels of whoever roped it
	local who = roped[self.id]
	if who then
		local at = player_at(who)
		if not at or not team_of[who] then
			let_go(self.id)
		else
			local away = self.position - at
			away = vector.create(away.x, 0, away.z)
			if vector.magnitude(away) > 1.8 then
				self:walk_to(at + vector.normalize(away) * 1.5, 9)
			end
			self.busy_until = world.time() + 1
			return
		end
	end
	amble(self)
end

local function used(self: any)
	self.busy_until = world.time() + 15
end

local function hit(self: any)
	self.busy_until = world.time() + 4
end

for _, k in KINDS do
	local kind: any = k
	kind.spawned = spawned_as(VALUE[k] or 1)
	kind.tick = tick
	kind.used = used
	kind.hit = hit
end

local function loose(): number
	local n = 0
	for _, b in beasts do
		if not b.pen then
			n += 1
		end
	end
	return n
end

local function count(): number
	local n = 0
	for _ in beasts do
		n += 1
	end
	return n
end

local function add_beast(kind: any, golden: boolean?)
	local at = C + vector.create(world.random(-W + PEN + 3, W - PEN - 4), 1, world.random(-D + 2, D - 3))
	local id = world.spawn(kind, at)
	if id then
		beasts[id] = { at = at, value = VALUE[kind] or 1, pen = nil, golden = golden == true }
	end
end

local function top_up()
	-- the meadow always has some loose, up to a limit in all
	local plain = { Sheep, Sheep, Goat, Hen }
	while loose() < knobs.herd and count() < 30 do
		add_beast(plain[math.floor(world.random(1, #plain + 0.999))])
	end
end

local function scores(): { [string]: number }
	local s: { [string]: number } = {}
	for _, t in TEAMS do
		s[t.color] = 0
	end
	for _, b in beasts do
		if b.pen then
			s[b.pen] += b.value
		end
	end
	return s
end

-- who of `t` is nearest `at` (to thank for bringing an animal home)
local function nearest_of(t: Team, at: vector): number?
	local best, who = 14, nil
	for _, p in world.players() do
		if team_of[p.id] == t then
			local d = vector.magnitude(p.position - at)
			if d < best then
				best, who = d, p.id
			end
		end
	end
	return who
end

local function start(ids: { number })
	epoch += 1
	playing = true
	beasts, team_of, penned_by = {}, {}, {}
	roped, holding, thrown = {}, {}, {}
	local side = round.share_out(ids, #TEAMS)
	for _, id in ids do
		local t = TEAMS[side[id]]
		team_of[id] = t
		stat(id, "Games played", 1)
		if world.has(id, LASSO) == 0 then
			world.give(id, LASSO, 1, { pockets = true })
		end
		world.send(id, start_of(t), t.name .. " team")
		ui.show(id, "team", "You're on " .. t.name .. ". Lasso an animal, then use it again to throw.", { at = "bottom" })
	end
	ends = world.time() + knobs.length
	next_golden = world.time() + knobs.golden
	top_up()
	world.say("Wrangle! Get them into your pen.")
	sound.play("fanfare", { volume = 0.6 })
end

local function lines(): { string }
	local s = scores()
	local out = { "Time left: " .. round.clock(ends - world.time()) }
	for _, t in TEAMS do
		table.insert(out, string.format("%s pen: %d", t.name, s[t.color]))
	end
	return out
end

local function finish()
	local s = scores()
	local red, blue = s.red, s.blue
	for id in r.players do
		local t = team_of[id]
		if t and (penned_by[id] or 0) > 0 then
			stat(id, "Animals penned", penned_by[id])
		end
		if t and s[t.color] > s[(if t.color == "red" then "blue" else "red")] then
			stat(id, "Wins", 1)
		end
	end
	if red == blue then
		round.finish(r, string.format("A draw, %d each!", red))
	else
		local w = if red > blue then TEAMS[1] else TEAMS[2]
		round.finish(r, string.format("%s wins, %d to %d!", w.name, math.max(red, blue), math.min(red, blue)))
	end
	sound.play("fanfare")
end

local function round_tick(_dt: number)
	local now = world.time()
	-- which pen each animal stands in, and thanks to whoever brought it in
	for _, b in beasts do
		local was = b.pen
		b.pen = nil
		for _, t in TEAMS do
			if in_pen(t, b.at) then
				b.pen = t.color
				if was ~= t.color then
					local who = nearest_of(t, b.at)
					if who then
						penned_by[who] = (penned_by[who] or 0) + b.value
					end
					sound.play("chime", { volume = 0.4, at = b.at })
				end
			end
		end
	end
	top_up()
	if now >= next_golden then
		next_golden = now + knobs.golden
		add_beast(Alpaca, true)
		world.say("A golden alpaca! It counts for three.")
	end
	-- players who fell or wandered off go back to their gate
	for id, t in team_of do
		local p = round.player(id)
		if p and (p.position.y < C.y - 4 or math.abs(p.position.x - C.x) > W + 6 or math.abs(p.position.z - C.z) > D + 6) then
			world.send(id, start_of(t), t.name .. " team")
		end
	end
	if now >= ends then
		finish()
	end
end

local function reset()
	playing = false
	epoch += 1
	beasts = {}
	team_of = {}
	roped, holding, thrown = {}, {}, {}
	for id in round.here() do
		ui.hide(id, "team")
	end
	arena.reset("map")
	arena.keep("map")
end

-- ---- the lasso ----

-- Interact with the lasso: rope the animal you look at, or throw the one
-- on your rope the way you look
world.aims(LASSO)
world.on("item_used", function(p, item: string?, aim: vector)
	local player = p.id
	if item ~= LASSO or not playing or not team_of[player] then
		return
	end
	local at = p.position
	local mine = holding[player]
	if mine then
		let_go(mine)
		local b = beasts[mine]
		local from = if b then b.at else at
		local flat = vector.create(aim.x, 0, aim.z)
		local way = if vector.magnitude(flat) > 0.01 then vector.normalize(flat) else vector.create(0, 0, -1)
		local to = from + way * THROW
		-- it lands in the meadow or a pen, never past the outer fence
		to = vector.create(math.clamp(to.x, C.x - W + 0.5, C.x + W - 1.5), C.y + 1, math.clamp(to.z, C.z - D + 0.5, C.z + D - 1.5))
		thrown[mine] = { to = to, hop_at = world.time() + 0.12, hopped = false }
		sound.play("boing", { at = from, volume = 0.6 })
		return
	end
	-- the nearest animal along the look, within reach
	local eye = at + vector.create(0, 1.6, 0)
	local best, nearest = REACH, nil
	for id, b in beasts do
		if not roped[id] and not thrown[id] then
			local d = b.at + vector.create(0, 0.6, 0) - eye
			local along = vector.dot(d, aim)
			if along > 0 and along < best and vector.magnitude(d - aim * along) < 1.4 then
				best, nearest = along, id
			end
		end
	end
	if nearest then
		roped[nearest] = player
		holding[player] = nearest
		sound.play_for(player, "chime", { volume = 0.5 })
	end
end)

r = round.new {
	name = "Wrangle Wars",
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
	tick = round_tick,
	reset = reset,
	lines = lines,
	joined = function(p)
		ui.show(p.id, "team", "A round is on: you're watching until the next.", { at = "bottom" })
	end,
	left = function(id)
		local mine = holding[id]
		if mine then
			let_go(mine)
		end
		team_of[id] = nil
		local n = 0
		for _ in team_of do
			n += 1
		end
		if n == 0 then
			round.finish(r, "Everyone left.")
		end
	end,
}

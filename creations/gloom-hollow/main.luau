--!strict
-- Gloom Hollow: where Gloomlings go by day. Deep in the rock, when a player
-- wanders far enough underground, a round hollow opens in the stone near
-- them with a low passage to where they are: a floor of gloom moss that
-- shines a little in the dark, a few glowcaps, nests of shiny things, and
-- gloomlings curled up asleep on the moss.
--
-- Bring a light (a lantern, a torch or a candle in hand, or one put down
-- near) and the sleepers fade away. Creep in without one and they wake
-- and nip, once each, before they run off into the dark; so does opening a
-- nest while they're asleep. A sleeper bopped pops for gloom dust. Nests
-- hold what gloomlings hoard (PRIZES below): gold, crystal, glass, old
-- coins and now and then a gloom pearl, a relic (an item of this
-- creation's, world 0.26) that the Curator on the Green collects.
--
-- Where each hollow is, how many still sleep in it and its nests are kept
-- with @potluck/store, so each is dug once. Sleepers are only there while
-- someone is near. Nobody wakes on a Peaceful world, and creative players
-- can look around in peace. Only natural stone is dug.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	color = { "#221d36", label = "Gloomling color", order = 1 },
	apart = { 160, min = 60, max = 800, label = "How far apart hollows are", order = 2 },
	sleepers = { 4, min = 0, max = 8, label = "Gloomlings asleep in each", order = 3 },
	prizes = { 1, min = 0.5, max = 3, label = "How much is in the nests", order = 4 },
	nip = { 1, min = 0, max = 4, label = "How hard a woken one nips", order = 5 },
}

local MOSS, NEST = "Gloom moss", "Gloom nest"
local MOST = 48 -- hollows a world keeps track of
local RX, RY, FLOOR = 6, 3, -2 -- the hollow's half width, its top, and its floor, from its middle
local DEEP = 8 -- how much rock is over a player before a hollow opens near them
local WAKE = 3 -- a sleeper wakes when someone in the dark comes this close
local SEE = 7 -- and fades when a light comes this close
local GONE = 80 -- and goes, to come back later, with nobody this close

-- what may be dug
local NATURAL: { [string]: boolean } = {
	Stone = true, Dirt = true, Gravel = true, Sand = true, Slate = true, Sandstone = true, Cobblestone = true,
	["Coal ore"] = true, ["Copper ore"] = true, ["Iron ore"] = true, ["Gold ore"] = true, ["Crystal ore"] = true, ["Moonsilver ore"] = true,
	Glowcap = true,
}
-- what in hand sends sleepers off
local LIGHTS: { [string]: boolean } = { Lantern = true, Torch = true, Candle = true, ["Paper lantern"] = true }

-- How much a woken one nips, by the world's danger: nothing on Peaceful.
local DANGER: { [string]: number } = { peaceful = 0, gentle = 0.5, normal = 1, hard = 1.5 }

-- ---- what's in the nests ----

type Prize = { thing: string, chance: number, least: number, most: number }
local PRIZES: { Prize } = {
	{ thing = "Gold ingot", chance = 0.6, least = 1, most = 2 },
	{ thing = "Raw gold", chance = 0.5, least = 1, most = 3 },
	{ thing = "Crystal", chance = 0.5, least = 1, most = 3 },
	{ thing = "Glass", chance = 0.4, least = 2, most = 5 },
	{ thing = "Copper ingot", chance = 0.4, least = 1, most = 3 },
	{ thing = "Gloom dust", chance = 0.5, least = 1, most = 3 },
	{ thing = "Old coin", chance = 0.35, least = 1, most = 2 },
	{ thing = "Gloom pearl", chance = 0.3, least = 1, most = 1 },
	{ thing = "Glimmer cocoon", chance = 0.2, least = 1, most = 1 },
}
local NEST_XP = 6

-- ---- what's kept ----

-- each hollow: its middle, whether it's dug, how many still sleep there,
-- and while it's being dug, the way in
type Hollow = { at: vector, built: boolean, sleeping: number, way: { vector }? }
local hollows: { Hollow } = store.get("hollows") or {}
-- nests still holding something, by place: which hollow
local nests: { [string]: number } = store.get("nests") or {}

local function save()
	store.set("hollows", hollows)
	store.set("nests", nests)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether a thing is in this world: old coins are the Curator's.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

-- the same number every time, for a place
local function hash(x: number, y: number, z: number): number
	local h = (math.floor(x) * 73856093 + math.floor(y) * 19349663 + math.floor(z) * 83492791) % 1000003
	return (h * 7919 % 1000003) / 1000003
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "hollow", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(4, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "hollow")
		end
	end)
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

-- the hollow a place is in (or nearest, within reach)
local function hollow_at(pos: vector, reach: number): number?
	local best, best_d = nil, reach
	for i, h in hollows do
		local d = vector.magnitude(pos - h.at)
		if d < best_d then
			best, best_d = i, d
		end
	end
	return best
end

-- ---- finding a place ----

-- inside the hollow, by how far from its middle
local function inside(x: number, y: number, z: number): boolean
	if y < FLOOR or y > RY then
		return false
	end
	local e = (x / RX) ^ 2 + (y / (RY + 0.5)) ^ 2 + (z / RX) ^ 2
	return e <= 1 - hash(x * 3, y, z * 5) * 0.2
end

-- Whether a hollow fits around `c`: deep in natural rock (a cave through it
-- is fine), with nothing built and no water.
local function fits(c: vector): boolean
	if world.top(c.x, c.z) < c.y + RY + DEEP then
		return false
	end
	local air, n = 0, 0
	for _, dx in { -RX, -3, 0, 3, RX } do
		for _, dz in { -RX, -3, 0, 3, RX } do
			for _, dy in { FLOOR - 1, 0, RY } do
				if dy == FLOOR - 1 or inside(dx, dy, dz) or (dx == 0 and dz == 0) then
					local b = world.block(c + vector.create(dx, dy, dz))
					n += 1
					if b == "Air" then
						if dy == FLOOR - 1 then
							return false -- a floor to stand on
						end
						air += 1
					elseif not NATURAL[b] then
						return false
					end
				end
			end
		end
	end
	return air * 3 <= n
end

-- The way from a hollow's middle out to where a player is: the cells to
-- dig, up to the first open air outside it, or nil if it's built or wet
-- in between, or too far.
local function passage(c: vector, to: vector): { vector }?
	local d = to - c
	local len = vector.magnitude(d)
	if len < 1 then
		return nil
	end
	local step = d / len
	local out = {}
	for t = 0, 40 do
		local at = c + step * t
		local cell = vector.create(math.floor(at.x), math.floor(c.y + FLOOR + (to.y - (c.y + FLOOR)) * math.clamp((t - RX) / math.max(len - RX, 1), 0, 1)), math.floor(at.z))
		local rel = cell - c
		if not inside(rel.x, rel.y, rel.z) then
			local b, above = world.block(cell), world.block(cell + vector.create(0, 1, 0))
			if b == "Air" and above == "Air" then
				return out
			end
			if (b ~= "Air" and not NATURAL[b]) or (above ~= "Air" and not NATURAL[above]) then
				return nil
			end
			table.insert(out, cell)
		end
	end
	return nil
end

-- A place for a hollow near a player deep underground, and the way to it.
local function look_near(p): (vector?, { vector }?)
	for _ = 1, 8 do
		local a = world.random(0, 2 * math.pi)
		local r = world.random(14, 22)
		local c = vector.create(
			math.floor(p.position.x + math.cos(a) * r),
			math.floor(p.position.y + world.random(-3, 1)),
			math.floor(p.position.z + math.sin(a) * r)
		)
		if fits(c) then
			local way = passage(c, p.position)
			if way then
				return c, way
			end
		end
	end
	return nil, nil
end

local function far_from_others(pos: vector, apart: number): boolean
	for _, h in hollows do
		if flat(h.at, pos) < apart then
			return false
		end
	end
	return true
end

-- ---- digging it ----

-- what's left to put down: a place and a block ("" to dig)
type Work = { at: vector, name: string }
local work: { Work } = {}
local done = 0
local digging: Hollow? = nil

-- the floor spots of a hollow, the same each time: where nests, glowcaps
-- and sleepers go
local function floor_spots(c: vector, from: number, to: number, n: number, seed: number): { vector }
	local out = {}
	for i = 1, n do
		local a = hash(c.x + i * 7, seed, c.z) * 2 * math.pi
		local r = from + hash(c.x, seed + i, c.z - i) * (to - from)
		table.insert(out, vector.create(math.floor(c.x + math.cos(a) * r), c.y + FLOOR, math.floor(c.z + math.sin(a) * r)))
	end
	return out
end

local function plan(h: Hollow)
	local c = h.at
	local way = h.way or {}
	work, done = {}, 0
	for x = -RX, RX do
		for z = -RX, RX do
			for y = FLOOR, RY do
				if inside(x, y, z) then
					table.insert(work, { at = c + vector.create(x, y, z), name = "" })
				end
			end
			if inside(x, FLOOR, z) then
				table.insert(work, { at = c + vector.create(x, FLOOR - 1, z), name = MOSS })
			end
		end
	end
	for i, cell in way do
		table.insert(work, { at = cell, name = "" })
		table.insert(work, { at = cell + vector.create(0, 1, 0), name = "" })
		if i <= 4 then
			table.insert(work, { at = cell - vector.create(0, 1, 0), name = MOSS })
		end
	end
	for _, at in floor_spots(c, 1.5, 4, 3, 1) do
		table.insert(work, { at = at, name = NEST })
	end
	for _, at in floor_spots(c, 3, 4, 3, 2) do
		table.insert(work, { at = at, name = "Glowcap" })
	end
end

-- puts down a few hundred blocks a tick
local function step()
	local last = math.min(done + 250, #work)
	for i = done + 1, last do
		local w = work[i]
		local b = world.block(w.at)
		if w.name == "" then
			if NATURAL[b] then
				world.set_block(w.at, "Air")
			end
		elseif w.name == NEST or w.name == "Glowcap" then
			-- on the floor, not in the wall
			if b == "Air" and world.block(w.at - vector.create(0, 1, 0)) == MOSS then
				world.set_block(w.at, w.name)
				if w.name == NEST then
					nests[key(w.at)] = hollow_at(w.at, RX + 2) or 0
				end
			end
		elseif NATURAL[b] or b == "Air" then
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		local h = digging
		if h then
			h.built = true
			h.sleeping = math.floor(knobs.sleepers)
			h.way = nil
			digging = nil
			save()
		end
	end
end

-- ---- the sleepers ----

local function sleeper_body(eyes: string, open: boolean)
	return {
		{ "body", size = { 0.66, 0.34, 0.6 }, at = { 0, 0.17, 0 }, color = knobs.color },
		{ "tuft", size = { 0.3, 0.12, 0.3 }, at = { 0, 0.38, 0.1 }, color = knobs.color, head = true },
		{ "eye_left", size = { 0.13, if open then 0.1 else 0.03, 0.04 }, at = { -0.14, 0.24, -0.31 }, color = eyes, glow = open, head = true },
		{ "eye_right", size = { 0.13, if open then 0.1 else 0.03, 0.04 }, at = { 0.14, 0.24, -0.31 }, color = eyes, glow = open, head = true },
	}
end

local Sleeper = world.creature {
	name = "Sleeping gloomling",
	speed = 0.5,
	count = 0,
	home = "here",
	size = { 0.66, 0.4, 0.62 },
	body = sleeper_body("#5a4c2a", false),
}

local Woken = world.creature {
	name = "Woken gloomling",
	speed = 2.8,
	count = 0,
	home = "here",
	size = { 0.66, 0.5, 0.62 },
	body = {
		{ "body", size = { 0.62, 0.5, 0.62 }, at = { 0, 0.32, 0 }, color = knobs.color },
		{ "tuft", size = { 0.3, 0.14, 0.3 }, at = { 0, 0.63, 0.04 }, color = knobs.color, head = true },
		{ "eye_left", size = { 0.13, 0.1, 0.04 }, at = { -0.14, 0.42, -0.32 }, color = "#ffe27a", glow = true, head = true },
		{ "eye_right", size = { 0.13, 0.1, 0.04 }, at = { 0.14, 0.42, -0.32 }, color = "#ffe27a", glow = true, head = true },
		{ "foot_left", size = { 0.16, 0.1, 0.22 }, at = { -0.16, 0.05, 0 }, color = knobs.color, leg = true },
		{ "foot_right", size = { 0.16, 0.1, 0.22 }, at = { 0.16, 0.05, 0 }, color = knobs.color, leg = true },
	},
}

-- each sleeper's hollow, by creature (each one says, every tick)
local home_of: { [number]: number } = {}
-- when each hollow was last woken by a nest being opened
local alarm: { [number]: number } = {}
-- who's been told about each hollow
local told: { [string]: boolean } = {}

-- one fewer sleeping in its hollow
local function left(g)
	local i = g.hollow
	home_of[g.id] = nil
	if i and hollows[i] then
		hollows[i].sleeping = math.max(0, hollows[i].sleeping - 1)
		save()
	end
end

-- a light near it, or in a near player's hand
local function lit(pos: vector): boolean
	if world.find_light(pos, 5) then
		return true
	end
	for _, p in world.players() do
		local held = world.held(p)
		if held and LIGHTS[held] and vector.magnitude(p.position - pos) < SEE then
			return true
		end
	end
	return false
end

local function fade(g, player)
	sound.play("whoosh", { at = g, volume = 0.3, pitch = 0.6, caption = "A gloomling fades in the light" })
	if player then
		tell(player, "The gloomlings fade away in the light.")
	end
	left(g)
	g:remove()
end

function Sleeper:spawned()
	self.hollow = hollow_at(self.position, RX + 3)
	self.since = world.time()
	self.look_in = world.random(0, 0.5)
end

function Sleeper:tick(dt: number)
	if self.hollow then
		home_of[self.id] = self.hollow
	end
	self.look_in -= dt
	if self.look_in > 0 then
		return
	end
	self.look_in = 0.4
	local p = world.nearest_player(self.position, GONE)
	if not p then
		-- nobody near: it goes, and comes back when someone does
		home_of[self.id] = nil
		self:remove()
		return
	end
	local d = self:distance_to(p.position)
	if d < SEE and lit(self.position) then
		fade(self, p)
		return
	end
	local woke = self.hollow and (alarm[self.hollow] or -1) > self.since
	if (woke or d < WAKE) and world.pockets(p) ~= nil and DANGER[world.danger()] ~= 0 then
		self.prey = p.id
		self.nip_in = 0.5
		self.away_in = 8
		self:become(Woken)
		sound.play("grumble", { at = self, volume = 0.7, pitch = 1.8, caption = "A gloomling wakes" })
		tell(p, "A gloomling wakes! A light would send them off.")
	end
end

function Woken:tick(dt: number)
	if self.hollow then
		home_of[self.id] = self.hollow
	end
	self.away_in = (self.away_in or 8) - dt
	if lit(self.position) then
		fade(self, nil)
		return
	end
	if self.away_in <= 0 then
		-- off into the dark, for good
		left(self)
		self:remove()
		return
	end
	local p = nil
	for _, q in world.players() do
		if q.id == self.prey then
			p = q
		end
	end
	if not p or self.nipped then
		if p then
			local d = self.position - p.position
			self:walk_to(self.position + d * (4 / math.max(vector.magnitude(d), 0.5)), 3)
		end
		return
	end
	if self:distance_to(p.position) < 1.6 then
		self:face(p.position)
		self.nip_in = (self.nip_in or 0) - dt
		if self.nip_in <= 0 then
			self.nipped = true
			self.away_in = math.min(self.away_in, 3)
			self:hop(0.5)
			local hurt = knobs.nip * (DANGER[world.danger()] or 0.5)
			if hurt > 0 and world.hurt(p, hurt, { from = self.position }) then
				sound.play("grumble", { at = self, volume = 0.7, pitch = 1.9, caption = "A gloomling nips" })
			end
		end
	else
		self:walk_to(p.position, 2.8)
	end
end

local function popped(self, player)
	sound.play("pop", { at = self, pitch = 0.7, caption = "A gloomling pops" })
	if exists("Gloom dust") then
		world.give(player, "Gloom dust", 1)
	end
	world.reward(player, 2)
	left(self)
	self:remove()
end

Sleeper.hit = popped
Woken.hit = popped

-- ---- the nests ----

type Find = { thing: string, n: number }
-- what's still in nests players' pockets were too full for, by place
local leftover: { [string]: { Find } } = {}

local function roll(): { Find }
	local out: { Find } = {}
	for _, p in PRIZES do
		if exists(p.thing) and world.random() < math.min(1, p.chance * knobs.prizes) then
			local n = math.floor(world.random(p.least, p.most + 0.999) * knobs.prizes)
			table.insert(out, { thing = p.thing, n = math.clamp(n, 1, 64) })
		end
	end
	if #out == 0 then
		table.insert(out, { thing = "Glass", n = 2 })
	end
	return out
end

-- "You found 2 raw gold, 1 crystal and 3 glass.": as many as fit on a line
-- (60 letters), then "and more"
local function found(finds: { Find }): string
	local parts = {}
	for _, f in finds do
		table.insert(parts, f.n .. " " .. string.lower(f.thing))
	end
	for n = #parts, 1, -1 do
		local line = if n < #parts
			then table.concat(parts, ", ", 1, n) .. " and more"
			elseif n == 1 then parts[1]
			else table.concat(parts, ", ", 1, n - 1) .. " and " .. parts[n]
		line = "You found " .. line .. "."
		if #line <= 60 or n == 1 then
			return line
		end
	end
	return "You found something."
end

-- Gives what's in a nest; true when it's all given.
local function rummage(player, at: vector): boolean
	local k = key(at)
	local finds = leftover[k] or roll()
	local got, still = {}, {}
	for _, f in finds do
		local n = world.give(player, f.thing, f.n)
		if n > 0 then
			table.insert(got, { thing = f.thing, n = n })
		end
		if n < f.n then
			table.insert(still, { thing = f.thing, n = f.n - n })
		end
	end
	-- the noise wakes whoever's asleep in its hollow
	local i = nests[k]
	if i and i > 0 then
		alarm[i] = world.time()
	end
	if #still > 0 then
		leftover[k] = still
		tell(player, "Your pockets are full.")
		return false
	end
	leftover[k] = nil
	nests[k] = nil
	save()
	world.reward(player, NEST_XP)
	sound.play("sparkle", { at = at, caption = "Shiny things in a nest" })
	tell(player, found(got))
	return true
end

-- breaking a nest gives nothing of itself: what's in it comes out instead
world.drops(NEST, { gives = false })

world.on("block_used", function(player, at: vector, block: string)
	if block ~= NEST then
		return
	end
	if nests[key(at)] == nil then
		tell(player, "It's an empty nest of twigs.")
		return
	end
	if world.pockets(player) == nil then
		tell(player, "Gloom nests hold prizes for survival.")
		return
	end
	if rummage(player, at) then
		world.set_block(at, "Air")
	end
end)

world.on("block_broken", function(player, at: vector, block: string)
	if block == NEST and nests[key(at)] ~= nil then
		if world.pockets(player) ~= nil then
			rummage(player, at)
		end
		nests[key(at)] = nil
		leftover[key(at)] = nil
		save()
	end
end)

-- ---- watching players ----

local turn = 0
world.every(0.1, function()
	if #work > 0 then
		step()
		return
	end
	turn += 1
	if turn % 20 ~= 0 then
		return
	end
	local players = world.players()
	if #players == 0 or #hollows >= MOST then
		return
	end
	local p = players[(turn // 20) % #players + 1]
	local pos = p.position
	-- the Long Dusk has finds of its own
	if world.place(pos) == "dusk" then
		return
	end
	-- only deep underground, well away from the Green
	if world.top(pos.x, pos.z) < pos.y + DEEP or pos.y > 12 then
		return
	end
	for _, name in { "green", "start" } do
		local at = world.spot(name)
		if at and flat(pos, at) < 90 then
			return
		end
	end
	if not far_from_others(pos, knobs.apart) then
		return
	end
	local c, way = look_near(p)
	if c and way then
		local h: Hollow = { at = c, built = false, sleeping = 0, way = way }
		table.insert(hollows, h)
		digging = h
		plan(h)
		save()
	end
end)

-- Every few seconds: sleepers back in the hollows somebody's near, and a
-- word to whoever comes on one.
world.every(3, function()
	local live: { [number]: number } = {}
	local alive = {}
	for _, kind in { Sleeper, Woken } do
		for _, id in world.creatures(kind) do
			alive[id] = true
		end
	end
	for id, i in home_of do
		if alive[id] then
			live[i] = (live[i] or 0) + 1
		else
			home_of[id] = nil
		end
	end
	for i, h in hollows do
		if h.built then
			local near = nil
			for _, p in world.players() do
				if vector.magnitude(p.position - h.at) < 48 then
					near = p
				end
				if vector.magnitude(p.position - h.at) < RX + 4 and not told[p.name .. "/" .. i] then
					told[p.name .. "/" .. i] = true
					tell(p, if h.sleeping > 0 then "Gloomlings sleep here, by day. A light would send them off." else "A gloom hollow, empty now.")
				end
			end
			if near and h.sleeping > 0 and (live[i] or 0) == 0 then
				-- on the moss, never in the rock (where a spawn would go up
				-- to the grass)
				local put = 0
				for _, at in floor_spots(h.at, 1.5, 3.5, h.sleeping * 2, 3) do
					local b = world.block(at)
					if put < h.sleeping and (b == "Air" or b == NEST) and world.block(at - vector.create(0, 1, 0)) == MOSS then
						if pcall(world.spawn, Sleeper, at + vector.create(0.5, 0.05, 0.5)) then
							put += 1
						end
					end
				end
				if put < h.sleeping then
					h.sleeping = put
					save()
				end
				live[i] = put
			end
		end
	end
end)

-- a hollow left half dug (the world stopped mid-way) is dug on
for _, h in hollows do
	if not h.built then
		digging = h
		plan(h)
		break
	end
end

world.on("player_left", function(p)
	shown[p.id] = nil
end)

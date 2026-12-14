--!strict
-- Woolly: sheep that graze the Green and nibble the tall grass.
-- Hold wheat and they come to you; Interact with one and it follows you for
-- a while; hit one and it runs. All that is `behaviors`, with no code.
-- In survival, Interact shears it too: you get wool (more with shears in
-- hand, world.held), and it's a Shorn woolly (self:become) until its fleece
-- grows back. Feed two of them wheat and they have a lamb, which grows into
-- a woolly: the lambs and the woollies they grow into are kept with the
-- world (store), since the game only brings back as many as `count` after a
-- restart.

local world = require("@potluck/world@0.22")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")

local knobs = tweak {
	wool = { "#efe9dc", label = "Wool color", order = 1 },
	follow = { 20, min = 5, max = 60, label = "Seconds it follows you", order = 2 },
	flock = { 4, min = 1, max = 8, label = "How many", order = 3 },
	shear = { 1, min = 1, max = 4, label = "Wool from shearing one", order = 4 },
	shears = { 2, min = 0, max = 4, label = "More wool with shears", order = 6 },
	regrow = { 3, min = 0.5, max = 20, label = "Minutes for its wool to grow back", order = 5 },
	grow = { 5, min = 0.5, max = 30, label = "Minutes for a lamb to grow up", order = 7 },
	rest = { 5, min = 0.5, max = 30, label = "Minutes before a woolly has another lamb", order = 8 },
}

local FOOD = "Grain"
-- room for everything else of this creation's under the 64 a creation may have
local MOST = 48

-- one sheep's body at scale `k`: a lumpy fleece (or a clipped one), a big
-- friendly head with a pink muzzle and bright eyes, sturdy legs
local DARK = "#3b3430"
local function sheep(k: number, fleecy: boolean, young: boolean?): { any }
	local function part(name: string, size: { number }, at: { number }, color: string, kind: string?): any
		local p: any = { name, size = { size[1] * k, size[2] * k, size[3] * k }, at = { at[1] * k, at[2] * k, at[3] * k }, color = color }
		if kind == "head" then
			p.head = true
		elseif kind == "leg" then
			p.leg = true
		end
		return p
	end
	local b: { any } = {}
	local hy, hz = 1.05, -0.8
	if young then
		-- a lamb: a small round fluff of cream wool on long thin legs, with
		-- a head too big for it and pink ears, not a small woolly
		local cream = "#fbf4e4"
		table.insert(b, part("fleece", { 0.8, 0.7, 0.95 }, { 0, 1.02, 0.05 }, cream))
		table.insert(b, part("fleece_top", { 0.6, 0.18, 0.7 }, { 0, 1.4, 0.05 }, cream))
		table.insert(b, part("tail", { 0.2, 0.2, 0.14 }, { 0, 1.15, 0.58 }, cream))
		hy, hz = 1.2, -0.62
		table.insert(b, part("head", { 0.72, 0.68, 0.66 }, { 0, hy, hz }, "#6a5b52", "head"))
		table.insert(b, part("muzzle", { 0.3, 0.2, 0.08 }, { 0, hy - 0.12, hz - 0.36 }, "#f1c4bb", "head"))
		for _, side in { -1, 1 } do
			local n = if side < 0 then "left" else "right"
			table.insert(b, part("ear_" .. n, { 0.34, 0.1, 0.16 }, { side * 0.5, hy + 0.06, hz + 0.04 }, "#e9b0a7", "head"))
			table.insert(b, part("eye_" .. n, { 0.18, 0.18, 0.04 }, { side * 0.2, hy + 0.1, hz - 0.34 }, "#f4f1e8", "head"))
			table.insert(b, part("pupil_" .. n, { 0.1, 0.12, 0.04 }, { side * 0.2, hy + 0.09, hz - 0.36 }, "#15110f", "head"))
			table.insert(b, part("leg_front_" .. n, { 0.14, 0.7, 0.14 }, { side * 0.26, 0.35, -0.3 }, "#6a5b52", "leg"))
			table.insert(b, part("leg_back_" .. n, { 0.14, 0.7, 0.14 }, { side * 0.26, 0.35, 0.4 }, "#6a5b52", "leg"))
		end
		return b
	end
	if fleecy then
		table.insert(b, part("fleece", { 1.0, 0.8, 1.3 }, { 0, 0.85, 0.05 }, knobs.wool))
		table.insert(b, part("fleece_shoulders", { 1.1, 0.5, 0.5 }, { 0, 0.95, -0.32 }, knobs.wool))
		table.insert(b, part("fleece_rump", { 1.1, 0.5, 0.5 }, { 0, 0.95, 0.45 }, knobs.wool))
		table.insert(b, part("fleece_top", { 0.8, 0.2, 1.0 }, { 0, 1.32, 0.05 }, knobs.wool))
		table.insert(b, part("fleece_chest", { 0.7, 0.4, 0.2 }, { 0, 0.8, -0.62 }, knobs.wool))
		table.insert(b, part("tail", { 0.24, 0.22, 0.16 }, { 0, 1.0, 0.75 }, knobs.wool))
	else
		hy, hz = 1.0, -0.72
		table.insert(b, part("fleece", { 0.78, 0.58, 1.12 }, { 0, 0.8, 0.05 }, knobs.wool))
		table.insert(b, part("tail", { 0.16, 0.14, 0.12 }, { 0, 0.95, 0.64 }, knobs.wool))
	end
	table.insert(b, part("head", { 0.56, 0.56, 0.54 }, { 0, hy, hz }, DARK, "head"))
	if fleecy then
		table.insert(b, part("fleece_crown", { 0.4, 0.14, 0.36 }, { 0, hy + 0.33, hz + 0.06 }, knobs.wool, "head"))
	end
	table.insert(b, part("muzzle", { 0.24, 0.16, 0.08 }, { 0, hy - 0.1, hz - 0.3 }, "#e8b7ad", "head"))
	for _, side in { -1, 1 } do
		local n = if side < 0 then "left" else "right"
		table.insert(b, part("ear_" .. n, { 0.26, 0.1, 0.14 }, { side * 0.4, hy + 0.1, hz + 0.06 }, "#4a403a", "head"))
		table.insert(b, part("eye_" .. n, { 0.13, 0.13, 0.04 }, { side * 0.14, hy + 0.08, hz - 0.29 }, "#f4f1e8", "head"))
		table.insert(b, part("pupil_" .. n, { 0.07, 0.09, 0.04 }, { side * 0.14, hy + 0.07, hz - 0.31 }, "#15110f", "head"))
		table.insert(b, part("leg_front_" .. n, { 0.2, 0.44, 0.2 }, { side * 0.3, 0.22, -0.4 }, DARK, "leg"))
		table.insert(b, part("leg_back_" .. n, { 0.2, 0.44, 0.2 }, { side * 0.3, 0.22, 0.45 }, DARK, "leg"))
	end
	return b
end

-- what a sheep does by itself, sheared or not
local SHEEP = {
	follow_food = FOOD,
	follow_when_used = knobs.follow,
	flee_when_hit = 6,
	hop_when_hit = 0.8,
	chatter = { "Baa.", "Baa?", "Meh-eh-eh." },
	sound = "bleat",
}

local Woolly = world.creature {
	name = "Woolly",
	speed = 2,
	count = math.floor(knobs.flock),
	home = "green",
	behaviors = SHEEP,
	body = sheep(1, true),
}

-- the same sheep with its fleece clipped short
local Shorn = world.creature {
	name = "Shorn woolly",
	speed = 2.2,
	count = 0,
	home = "green",
	behaviors = SHEEP,
	body = sheep(1, false),
}

-- a young one, small and woolly, too young to shear
local Lamb = world.creature {
	name = "Lamb",
	speed = 1.8,
	count = 0,
	home = "green",
	behaviors = {
		follow_food = FOOD,
		flee_when_hit = 5,
		hop_when_hit = 0.6,
		chatter = { "Meh!", "Baa?" },
		sound = "bleat",
	},
	body = sheep(0.55, true, true),
}

-- ---- lambs: two fed woollies have one ----

-- who's keen and where, each saying every tick (an old word is someone gone)
type Keen = { at: vector, t: number, by: number? }
local keen: { [number]: Keen } = {}
-- XP for each feeding that leads to a young one
local BRED_XP = 3
-- a woolly whose partner had the lamb: it rests too
local done: { [number]: boolean } = {}
-- how grown a lamb spawned from here is to be, by its id, for its `spawned`
local born: { [number]: number } = {}

-- every lamb born here and the woollies they grow into, each saying every
-- tick, kept with the world so they're back after a restart
type Seen = { at: vector, grow: number, t: number }
local seen: { [number]: Seen } = {}
type Kept = { at: vector, grow: number }

local function lamb_at(at: vector, grow: number): boolean
	if #world.creatures() >= MOST then
		return false
	end
	local ok, id = pcall(world.spawn, Lamb, at)
	if ok then
		born[id] = grow
	end
	return ok
end

-- the nearest other keen woolly within ten blocks, and how far
local function partner(self): (number?, number)
	local best, far = nil, 10
	local now = world.time()
	for id, k in keen do
		if id ~= self.id and now - k.t < 1 then
			local d = self:distance_to(k.at)
			if d < far then
				best, far = id, d
			end
		end
	end
	return best, far
end

local function rested(self)
	self.love = nil
	self.rest = knobs.rest * 60
	keen[self.id] = nil
end

-- what a fed woolly does: go to another fed one, and have a lamb between them
local function court(self, dt: number)
	if done[self.id] then
		done[self.id] = nil
		rested(self)
		return
	end
	if self.rest then
		self.rest -= dt
		if self.rest <= 0 then
			self.rest = nil
		end
	end
	if not self.love then
		return
	end
	self.love -= dt
	if self.love <= 0 then
		self.love = nil
		keen[self.id] = nil
		return
	end
	keen[self.id] = { at = self.position, t = world.time(), by = self.fed_by }
	local other, far = partner(self)
	if not other then
		return
	end
	if far > 1.8 then
		self:walk_to(keen[other].at)
	elseif self.id < other then
		-- the one of the two that goes first has it, and tells the other
		local mid = (self.position + keen[other].at) * 0.5
		if lamb_at(mid, knobs.grow * 60) then
			done[other] = true
			-- XP for whoever fed the two (world.reward)
			for _, by in { self.fed_by, keen[other].by } do
				world.reward(by, BRED_XP)
			end
			rested(self)
			self:say("Baa-aa!")
		end
	end
end

-- a fed woolly gets keen; a fed lamb grows a little
local function feed(self, player, young: boolean)
	if young then
		if world.take(player, FOOD, 1) then
			self.grow = math.max(0, (self.grow or 0) - 60)
			self:say("Meh!")
		end
	elseif self.love then
		self:say("Baa.")
	elseif self.rest then
		self:say("Baa. Not now.")
	elseif world.take(player, FOOD, 1) then
		self.love = 30
		self.fed_by = player.id
		self:say("Nom nom.")
	end
end

function Woolly:spawned()
	self.nibble = world.random(10, 40)
end

function Woolly:tick(dt: number)
	court(self, dt)
	if self.bred then
		seen[self.id] = { at = self.position, grow = 0, t = world.time() }
	end
	if self.regrow then
		self.regrow -= dt
		if self.regrow <= 0 then
			self.regrow = nil
			self:become(Woolly)
		end
	end
	-- now and then a mouthful of the tall grass underfoot
	self.nibble = (self.nibble or 30) - dt
	if self.nibble <= 0 then
		self.nibble = world.random(20, 50)
		local spot = world.find_block(self.position, 3, "Tall grass")
		if spot then
			world.set_block(spot, "Air")
			self:say("Nom.")
		end
	end
end

function Woolly:used(player)
	if world.held(player) == FOOD then
		feed(self, player, false)
		return
	end
	-- in survival, a fleecy one gives up its wool
	local wool = math.floor(knobs.shear) + (if world.held(player) == "Shears" then math.floor(knobs.shears) else 0)
	if not self.regrow and world.pockets(player) ~= nil and world.give(player, "Cream wool", wool) > 0 then
		self:become(Shorn)
		self.regrow = knobs.regrow * 60
		self:say("Baa! A bit chilly.")
	end
end

function Woolly:hit(player)
	self:say("Baa!")
end

-- a shorn one is the same sheep
Shorn.spawned = Woolly.spawned
Shorn.tick = Woolly.tick
Shorn.used = Woolly.used
Shorn.hit = Woolly.hit

function Lamb:spawned()
	self.bred = true
	self.grow = born[self.id] or knobs.grow * 60
	born[self.id] = nil
end

function Lamb:tick(dt: number)
	self.grow = (self.grow or 0) - dt
	if self.grow <= 0 then
		self.grow = nil
		self.nibble = world.random(10, 40)
		self:become(Woolly)
		return
	end
	seen[self.id] = { at = self.position, grow = self.grow, t = world.time() }
end

function Lamb:used(player)
	if world.held(player) == FOOD then
		feed(self, player, true)
	end
end

-- ---- kept with the world ----

world.every(15, function()
	local list: { Kept } = {}
	local now = world.time()
	for id, s in seen do
		if now - s.t > 2 then
			seen[id] = nil
		else
			table.insert(list, { at = s.at, grow = s.grow })
		end
	end
	store.set("flock", list)
end)

-- after a restart, the woollies born here come back (a reload keeps them,
-- and they've said where they are by now)
world.after(0.5, function()
	if next(seen) ~= nil then
		return
	end
	local kept: { Kept } = store.get("flock") or {}
	for _, s in kept do
		if not lamb_at(s.at, s.grow) then
			break
		end
	end
end)

--!strict
-- Songbirds: three small birds that come out by day near players, wherever
-- the land suits them (the azure lark over meadows and woods, the ember
-- finch in warm and dry lands, the moss warbler in marshes and rainforest).
-- They are fliers: each lands on the highest block of a spot a few blocks
-- off (a treetop, a roof, a fence post), sits and sings for a while, then
-- flits to another. They startle when a player comes close and fly off
-- when bopped. At night, or with nobody near, they go. They give nothing.

local world = require("@potluck/world@0.25")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 3, min = 0, max = 8, label = "How many near each player by day (0 for none)", order = 1 },
	shy = { 4, min = 1, max = 12, label = "How close you can come before one flies off", order = 2 },
	song = { 8, min = 2, max = 40, label = "Seconds between a bird's songs", order = 3 },
}

local EYE, PUPIL = "#f6f3e6", "#101010"

local function bird(name: string, body: string, belly: string, wing: string, crest: string, tail: string)
	return world.creature {
		name = name,
		speed = 3.2,
		count = 0,
		home = "here",
		flies = true,
		size = { 0.4, 0.5, 0.4 },
		behaviors = { wander = false },
		body = {
			{ "body", size = { 0.22, 0.2, 0.32 }, at = { 0, 0.22, 0 }, color = body },
			{ "belly", size = { 0.18, 0.1, 0.26 }, at = { 0, 0.15, -0.02 }, color = belly },
			{ "breast", size = { 0.2, 0.12, 0.1 }, at = { 0, 0.22, -0.15 }, color = belly },
			{ "head", size = { 0.18, 0.18, 0.18 }, at = { 0, 0.38, -0.18 }, color = body, head = true },
			{ "beak", size = { 0.05, 0.05, 0.1 }, at = { 0, 0.365, -0.31 }, color = "#e8a030", head = true },
			{ "crest", size = { 0.05, 0.1, 0.07 }, at = { 0, 0.5, -0.15 }, color = crest, head = true },
			{ "crest_back", size = { 0.04, 0.07, 0.05 }, at = { 0, 0.5, -0.08 }, color = crest, head = true },
			{ "tail_left", size = { 0.05, 0.03, 0.3 }, at = { -0.04, 0.25, 0.3 }, color = tail },
			{ "tail_right", size = { 0.05, 0.03, 0.3 }, at = { 0.04, 0.25, 0.3 }, color = tail },
			{ "wing_left", size = { 0.34, 0.03, 0.2 }, at = { -0.28, 0.27, -0.02 }, color = wing },
			{ "wing_right", size = { 0.34, 0.03, 0.2 }, at = { 0.28, 0.27, -0.02 }, color = wing },
			{ "wing_tip_left", size = { 0.18, 0.025, 0.16 }, at = { -0.54, 0.27, 0.0 }, color = tail },
			{ "wing_tip_right", size = { 0.18, 0.025, 0.16 }, at = { 0.54, 0.27, 0.0 }, color = tail },
			{ "leg_left", size = { 0.02, 0.1, 0.02 }, at = { -0.05, 0.05, 0 }, color = "#8a6a40", leg = true },
			{ "leg_right", size = { 0.02, 0.1, 0.02 }, at = { 0.05, 0.05, 0 }, color = "#8a6a40", leg = true },
			{ "eye_left", size = { 0.025, 0.06, 0.06 }, at = { -0.095, 0.41, -0.27 }, color = EYE, head = true },
			{ "eye_right", size = { 0.025, 0.06, 0.06 }, at = { 0.095, 0.41, -0.27 }, color = EYE, head = true },
			{ "pupil_left", size = { 0.03, 0.037, 0.037 }, at = { -0.098, 0.41, -0.28 }, color = PUPIL, head = true },
			{ "pupil_right", size = { 0.03, 0.037, 0.037 }, at = { 0.098, 0.41, -0.28 }, color = PUPIL, head = true },
		},
	}
end

local Lark = bird("Azure lark", "#4a90d8", "#f2f0e0", "#2a5aa0", "#ffd040", "#1e4a8a")
local Finch = bird("Ember finch", "#e0603a", "#ffd8a0", "#802a1a", "#ffe070", "#5a1a10")
local Warbler = bird("Moss warbler", "#6aa84a", "#e8f0a0", "#3a6a2a", "#f0f0f0", "#2a4a1c")

-- which birds suit which land (world.biome), and what each one sings
local KINDS: { { kind: any, song: string, lands: { [string]: boolean } } } = {
	{ kind = Lark, song = "lark", lands = { island = true, meadow = true, forest = true, birchwood = true, flower_fields = true, beach = false, pinewood = true, redwoods = true, plum_grove = true } },
	{ kind = Finch, song = "finch", lands = { desert = true, savanna = true, badlands = true, heath = true, maplewood = true, mountain = true } },
	{ kind = Warbler, song = "warbler", lands = { marsh = true, swamp = true, rainforest = true } },
}
local SONG: { [string]: string } = { [Lark.name] = "lark", [Finch.name] = "finch", [Warbler.name] = "warbler" }

local MOST = 18 -- at once in the whole world
local NEAR, FAR = 10, 22 -- how far from a player they turn up
local LONELY = 60 -- and go with nobody this close
local UP = vector.create(0, 1, 0)

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function pick(at: vector): any?
	local land = world.biome(at)
	for _, k in KINDS do
		if k.lands[land] then
			return k.kind
		end
	end
	return nil
end

-- the highest open spot at a place: the top of what stands there
local function perch_at(x: number, z: number): vector?
	local top = world.top(x, z)
	local at = vector.create(math.floor(x) + 0.5, top + 0.05, math.floor(z) + 0.5)
	if world.block(at) ~= "Air" or world.block(at + UP) ~= "Air" then
		return nil
	end
	return at
end

local where: { [number]: vector } = {}

local function gone(self)
	where[self.id] = nil
	self:remove()
end

local function leave(self)
	-- up and away, then gone
	self.fleeing = world.time() + 6
	local a = world.random(0, 2 * math.pi)
	self:climb(3)
	self:walk_to(self.position + vector.create(math.cos(a) * 30, 0, math.sin(a) * 30), 6)
end

local function begin(self)
	self.perch_y = self.perch_y or self.position.y
	self.sit = world.random(4, 14)
	self.sing_in = world.random(1, knobs.song)
	self.perched = true
end

local function tick(self, dt: number)
	where[self.id] = self.position
	if self.fleeing then
		if world.time() > self.fleeing then
			gone(self)
		end
		return
	end
	self.look_in = (self.look_in or 0) - dt
	if self.look_in <= 0 then
		self.look_in = world.random(0.8, 1.4)
		local p = world.nearest_player(self.position, LONELY)
		if not p or world.daylight() < 0.3 or knobs.how_many < 1 then
			gone(self)
			return
		end
		if self.perched and flat(p.position, self.position) < knobs.shy then
			self.perched = false
			self.sit = nil
			-- startled: a short dash up and away from them
			local away = self.position - p.position
			local len = math.max(vector.magnitude(away), 0.1)
			self.goal = self.position + vector.create(away.x / len * 9, 0, away.z / len * 9)
		end
	end
	if self.perched then
		self:climb(math.clamp(((self.perch_y or self.position.y) - self.position.y) * 3, -2, 2))
		self:stop()
		self.sit -= dt
		self.sing_in -= dt
		if self.sing_in <= 0 then
			self.sing_in = knobs.song * world.random(0.7, 1.4)
			sound.play(SONG[self.kind] or "lark", { at = self, volume = 0.55 })
		end
		if self.sit <= 0 then
			self.perched = false
			self.goal = nil
		end
		return
	end
	-- flitting to a new spot
	if not self.goal then
		for _ = 1, 6 do
			local a = world.random(0, 2 * math.pi)
			local r = world.random(4, 11)
			local at = perch_at(self.position.x + math.cos(a) * r, self.position.z + math.sin(a) * r)
			if at then
				self.goal = at
				break
			end
		end
		if not self.goal then
			self:wander(2)
			return
		end
	end
	local g = self.goal :: vector
	self:climb(math.clamp((g.y + 0.6 - self.position.y) * 1.5, -2.5, 2.5))
	self:walk_to(g, 3.4)
	if flat(self.position, g) < 0.6 then
		self.goal = nil
		self.perch_y = g.y
		begin(self)
	end
end

local function hit(self, player)
	sound.play(SONG[self.kind] or "lark", { at = self, volume = 0.5, pitch = 1.6 })
	leave(self)
end

for _, k in KINDS do
	k.kind.tick = tick
	k.kind.hit = hit
	k.kind.spawned = function(self)
		self.look_in = 0
		begin(self)
	end
end

-- Every few seconds by day: a few near each player out on the land, where
-- the land suits one.
world.every(5, function()
	if world.daylight() < 0.4 or knobs.how_many < 1 then
		return
	end
	local live: { [number]: boolean } = {}
	for _, k in KINDS do
		for _, id in world.creatures(k.kind) do
			live[id] = true
		end
	end
	local total = 0
	for id in where do
		if live[id] then
			total += 1
		else
			where[id] = nil
		end
	end
	for _, p in world.players() do
		if total >= MOST then
			return
		end
		if world.place(p.position) == "dusk" or p.position.y < world.top(p.position.x, p.position.z) - 3 then
			continue
		end
		local near = 0
		for _, at in where do
			if vector.magnitude(at - p.position) < FAR + 8 then
				near += 1
			end
		end
		if near < math.floor(knobs.how_many) then
			for _ = 1, 4 do
				local a = world.random(0, 2 * math.pi)
				local r = world.random(NEAR, FAR)
				local x, z = p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r
				local kind = pick(vector.create(x, 0, z))
				local at = if kind then perch_at(x, z) else nil
				if kind and at then
					where[world.spawn(kind, at)] = at
					total += 1
					break
				end
			end
		end
	end
end)

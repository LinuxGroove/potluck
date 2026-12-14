--!strict
-- Bogles: heaps of peat and reeds that heave up out of soft ground on dark
-- nights, wherever someone in survival is out under the sky away from any
-- light (a lantern, torch or campfire keeps them from rising near you, and
-- they won't come close to one). They lumber after you, slow but heavy
-- handed, and sink back into the ground when the sun comes up. Bop one
-- enough to break it up: they're earth, so a shovel bops them twice as
-- hard. A broken bogle leaves peat, which burns long in a furnace, and
-- sometimes reeds. How many rise and how hard they hit go by the world's
-- danger (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 2, min = 0, max = 6, label = "How many rise near you on a dark night (0 for none)", order = 1 },
	hits = { 3, min = 0, max = 8, label = "How hard they hit", order = 2 },
	bops = { 6, min = 2, max = 16, label = "Bops to break one by hand", order = 3 },
	shy = { 5, min = 2, max = 12, label = "How far they keep from a light", order = 4 },
	color = { "#4a3a28", label = "Peat color", order = 5 },
}

local DANGER: { [string]: { many: number, hurt: number, fast: number } } = {
	peaceful = { many = 0, hurt = 0, fast = 0 },
	gentle = { many = 0.5, hurt = 0.5, fast = 1.3 },
	normal = { many = 1, hurt = 1, fast = 1.6 },
	hard = { many = 1.5, hurt = 1.5, fast = 1.9 },
}
local function danger()
	return DANGER[world.danger()] or DANGER.gentle
end

local SWORDS: { [string]: number } = {
	["Wooden sword"] = 2,
	["Stone sword"] = 3,
	["Copper sword"] = 3,
	["Iron sword"] = 4,
	["Moonsilver sword"] = 5,
}

-- what's in hand bops this hard: a sword, a weapon another creation made
-- by its power (world.item), or a hand; any shovel bops twice as hard as a
-- hand or its kind of sword would
local function bops(held: string?): number
	if not held then
		return 1
	end
	if string.find(string.lower(held), "shovel") then
		return 2.5
	end
	if SWORDS[held] then
		return SWORDS[held]
	end
	local it = world.item(held)
	return if it and it.kind == "weapon" then it.power or 1 else 1
end

local REED = "#8a9a48"
local MUD = "#2e2418"
local EYE = "#d8e070"

local Mound = world.creature {
	name = "Bogle (rising)",
	speed = 0,
	count = 0,
	home = "here",
	size = { 0.9, 0.5, 0.9 },
	behaviors = { wander = false },
	body = {
		{ "heap", size = { 1.0, 0.4, 1.0 }, at = { 0, 0.2, 0 }, color = knobs.color },
		{ "top", size = { 0.6, 0.2, 0.6 }, at = { 0, 0.5, 0 }, color = MUD },
		{ "reed_1", size = { 0.05, 0.4, 0.05 }, at = { -0.2, 0.6, 0.1 }, color = REED },
		{ "reed_2", size = { 0.05, 0.3, 0.05 }, at = { 0.25, 0.55, -0.15 }, color = REED },
	},
}

local Bogle = world.creature {
	name = "Bogle",
	speed = 1.6,
	count = 0,
	home = "here",
	size = { 0.9, 1.9, 0.9 },
	behaviors = { wander = false },
	body = {
		{ "base", size = { 1.0, 0.5, 0.9 }, at = { 0, 0.25, 0 }, color = knobs.color, leg = true },
		{ "body", size = { 0.9, 0.8, 0.75 }, at = { 0, 0.9, 0 }, color = knobs.color },
		{ "head", size = { 0.7, 0.5, 0.6 }, at = { 0, 1.55, -0.05 }, color = MUD, head = true },
		{ "eye_left", size = { 0.12, 0.08, 0.04 }, at = { -0.15, 1.6, -0.36 }, color = EYE, glow = true, head = true },
		{ "eye_right", size = { 0.12, 0.08, 0.04 }, at = { 0.15, 1.6, -0.36 }, color = EYE, glow = true, head = true },
		{ "mouth", size = { 0.3, 0.06, 0.04 }, at = { 0, 1.4, -0.36 }, color = "#140e08", head = true },
		{ "arm_left", size = { 0.28, 0.8, 0.3 }, at = { -0.6, 0.85, -0.1 }, color = knobs.color, leg = true },
		{ "arm_right", size = { 0.28, 0.8, 0.3 }, at = { 0.6, 0.85, -0.1 }, color = knobs.color, leg = true },
		{ "fist_left", size = { 0.32, 0.28, 0.34 }, at = { -0.62, 0.38, -0.14 }, color = MUD, leg = true },
		{ "fist_right", size = { 0.32, 0.28, 0.34 }, at = { 0.62, 0.38, -0.14 }, color = MUD, leg = true },
		{ "reed_1", size = { 0.05, 0.5, 0.05 }, at = { -0.2, 1.95, 0.1 }, color = REED, head = true },
		{ "reed_2", size = { 0.05, 0.4, 0.05 }, at = { 0.18, 1.9, -0.05 }, color = REED, head = true },
		{ "reed_3", size = { 0.05, 0.36, 0.05 }, at = { 0.3, 1.2, 0.3 }, color = REED },
		{ "moss", size = { 0.5, 0.1, 0.4 }, at = { -0.1, 1.33, 0.2 }, color = "#4a6a30" },
	},
}

local MOST = 30
local NEAR, FAR = 10, 20
local CHASE = 24
local LONELY = 44
local HIT_EVERY = 1.8
local RISE = 2 -- seconds to heave up out of the ground
local UP = vector.create(0, 1, 0)

-- ground they rise from
local SOFT: { [string]: boolean } = { Grass = true, Dirt = true, Sand = true, Gravel = true, Snow = true, Farmland = true }

local where: { [number]: vector } = {}

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function dark(): boolean
	return world.daylight() < 0.15
end

-- out under the sky: not under rock or a roof
local function outside(at: vector): boolean
	return at.y >= world.top(at.x, at.z) - 0.5
end

local seen_at, seen = -1, {}
local function prey()
	local now = world.time()
	if now ~= seen_at then
		seen_at, seen = now, {}
		for _, p in world.players() do
			if world.pockets(p) ~= nil and outside(p.position) then
				table.insert(seen, p)
			end
		end
	end
	return seen
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

function Mound:spawned()
	self.rise = RISE
	sound.play("heave", { at = self, volume = 0.7, caption = "The ground heaves" })
end

function Mound:tick(dt: number)
	where[self.id] = self.position
	self.rise -= dt
	if self.rise > 0 then
		return
	end
	if self.sinking or not dark() then
		gone(self)
		return
	end
	self:become(Bogle)
	self.hit_in = HIT_EVERY
	self.think = 0
	sound.play("groan", { at = self, volume = 0.8 })
end

function Bogle:spawned()
	self.hit_in = HIT_EVERY
	self.think = 0
end

local function away_from(self, from: vector, far: number, speed: number)
	local d = math.max(flat(self.position, from), 0.1)
	local away = vector.create((self.position.x - from.x) / d, 0, (self.position.z - from.z) / d)
	self:walk_to(self.position + away * far, speed)
end

function Bogle:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 then
		gone(self)
		return
	end
	-- the sun's up: back into the ground
	if not dark() and world.daylight() > 0.3 then
		self.sinking = true
		self.rise = RISE
		self:stop()
		self:become(Mound)
		sound.play("heave", { at = self, volume = 0.5, pitch = 0.8, caption = "A bogle sinks into the ground" })
		return
	end
	if (self.back_off or 0) > 0 then
		self.back_off -= dt
		return
	end
	self.think -= dt
	if self.think <= 0 then
		self.think = world.random(0.6, 1)
		if not world.nearest_player(self.position, LONELY) then
			gone(self)
			return
		end
		self.light = world.find_light(self.position, knobs.shy)
		local best, best_d = nil, CHASE
		for _, p in prey() do
			local dist = vector.magnitude(p.position - self.position)
			if dist < best_d then
				best, best_d = p, dist
			end
		end
		self.prey = if best then best.id else nil
		if world.random() < 0.1 then
			sound.play("groan", { at = self, volume = 0.5 })
		end
		-- stuck against something: heave itself up it
		if self.prey and self.was and vector.magnitude(self.position - self.was) < 0.2 and self:on_ground() then
			self:hop(1.2)
		end
		self.was = self.position
	end
	if self.light then
		away_from(self, self.light, 3, 1.8)
		return
	end
	local p = nil
	for _, q in prey() do
		if q.id == self.prey then
			p = q
		end
	end
	if not p then
		self:wander(0.8)
		return
	end
	local safe = world.find_light(p.position, knobs.shy)
	if safe and flat(self.position, safe) < knobs.shy + 1 then
		away_from(self, safe, 2, 1.2)
		return
	end
	self.hit_in -= dt
	if flat(self.position, p.position) < 1.6 and math.abs(self.position.y - p.position.y) < 1.8 then
		self:stop()
		self:face(p.position)
		if self.hit_in <= 0 then
			self.hit_in = HIT_EVERY
			if knobs.hits > 0 and world.hurt(p, knobs.hits * d.hurt, { from = self.position }) then
				sound.play("thud", { at = self, volume = 0.8, pitch = 0.6, caption = "A bogle swings" })
			end
		end
	else
		self:walk_to(p.position, d.fast)
	end
end

function Bogle:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if self.bopped < knobs.bops then
		away_from(self, player.position, 1, 2)
		self.back_off = 0.6
		self.hit_in = math.max(self.hit_in or 0, 1)
		sound.play("dig", { at = self, volume = 0.8 })
		return
	end
	sound.play("crack", { at = self, pitch = 0.5, caption = "A bogle breaks up" })
	world.give(player, "Peat", math.floor(world.random(1, 3.999)))
	if world.random() < 0.3 and pcall(world.kind, "Reeds") then
		world.give(player, "Reeds", math.floor(world.random(1, 2.999)))
	end
	world.reward(player, 5)
	gone(self)
end

-- somewhere one can rise: the top of soft ground, open to the sky, dry and
-- out of the light
local function ground(x: number, z: number): vector?
	local top = world.top(x, z)
	local at = vector.create(math.floor(x) + 0.5, top, math.floor(z) + 0.5)
	if not SOFT[world.block(at)] then
		return nil
	end
	local over = at + UP
	if world.block(over) ~= "Air" or world.block(over + UP) ~= "Air" then
		return nil
	end
	if world.find_light(over, knobs.shy + 2) then
		return nil
	end
	return vector.create(at.x, top + 1.02, at.z)
end

-- Every few seconds on a dark night: one more near each player out under
-- the sky in survival, with fewer near them than the knob and the danger
-- say, and none near a light.
world.every(4, function()
	if not dark() then
		return
	end
	local d = danger()
	local want = math.floor(knobs.how_many * d.many + 0.5)
	if want < 1 then
		return
	end
	local live = {}
	for _, id in world.creatures() do
		live[id] = true
	end
	local total = 0
	for id in where do
		if live[id] then
			total += 1
		else
			where[id] = nil
		end
	end
	for _, p in prey() do
		-- the Long Dusk has creatures of its own
		if world.place(p.position) == "dusk" then
			continue
		end
		local near = 0
		for _, at in where do
			if vector.magnitude(at - p.position) < CHASE + 4 then
				near += 1
			end
		end
		if total < MOST and near < want and not world.find_light(p.position, knobs.shy) then
			for _ = 1, 4 do
				local a = world.random(0, 2 * math.pi)
				local r = world.random(NEAR, FAR)
				local at = ground(p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r)
				if at then
					where[world.spawn(Mound, at)] = at
					total += 1
					break
				end
			end
		end
	end
end)

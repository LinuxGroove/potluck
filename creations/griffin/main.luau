--!strict
-- Griffin: wild fliers of the mountains, the badlands and the savanna's
-- crags. By day one glides in wide circles over its home, now and then
-- landing on the highest ground near to preen, and cries now and then. It
-- keeps its distance: if a player comes within `shy` blocks it takes off
-- and glides away; a bop sends it off for good. At night, or with nobody
-- near, it goes home. They give nothing.

local world = require("@potluck/world@0.25")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 1, min = 0, max = 3, label = "How many near each player by day (0 for none)", order = 1 },
	shy = { 12, min = 3, max = 30, label = "How close you can come before one takes off", order = 2 },
}

local E, E2, G, D, Y, DK = "#ece4d4", "#cfc2a2", "#b8884a", "#8a5a28", "#e8b830", "#6a4020"

local body: { any } = {
	{ "chest", size = { 0.85, 0.85, 0.7 }, at = { 0, 1.18, -0.45 }, color = E },
	{ "body", size = { 0.8, 0.75, 0.9 }, at = { 0, 1.05, 0.3 }, color = G },
	{ "rump", size = { 0.76, 0.7, 0.5 }, at = { 0, 1.0, 0.85 }, color = D },
	{ "ruff", size = { 0.7, 0.3, 0.4 }, at = { 0, 1.62, -0.7 }, color = E, head = true },
	{ "neck", size = { 0.4, 0.6, 0.4 }, at = { 0, 1.85, -0.78 }, color = E, head = true },
	{ "head", size = { 0.46, 0.44, 0.5 }, at = { 0, 2.25, -0.98 }, color = E, head = true },
	{ "brow", size = { 0.5, 0.08, 0.3 }, at = { 0, 2.4, -1.08 }, color = E2, head = true },
	{ "beak", size = { 0.2, 0.2, 0.4 }, at = { 0, 2.15, -1.38 }, color = Y, head = true },
	{ "beak_hook", size = { 0.14, 0.1, 0.14 }, at = { 0, 2.0, -1.53 }, color = "#c89020", head = true },
	{ "beak_top", size = { 0.16, 0.06, 0.3 }, at = { 0, 2.26, -1.3 }, color = "#f2c850", head = true },
	{ "crest_front", size = { 0.1, 0.3, 0.1 }, at = { 0, 2.6, -0.92 }, color = E2, head = true },
	{ "crest_back", size = { 0.1, 0.25, 0.1 }, at = { 0, 2.55, -0.76 }, color = E2, head = true },
	{ "ear_left", size = { 0.06, 0.34, 0.08 }, at = { -0.18, 2.6, -0.86 }, color = E, head = true },
	{ "ear_right", size = { 0.06, 0.34, 0.08 }, at = { 0.18, 2.6, -0.86 }, color = E, head = true },
	{ "leg_front_left", size = { 0.22, 0.85, 0.22 }, at = { -0.25, 0.52, -0.5 }, color = E, leg = true },
	{ "leg_front_right", size = { 0.22, 0.85, 0.22 }, at = { 0.25, 0.52, -0.5 }, color = E, leg = true },
	{ "claw_front_left", size = { 0.3, 0.12, 0.4 }, at = { -0.25, 0.05, -0.6 }, color = Y, leg = true },
	{ "claw_front_right", size = { 0.3, 0.12, 0.4 }, at = { 0.25, 0.05, -0.6 }, color = Y, leg = true },
	{ "leg_back_left", size = { 0.28, 0.85, 0.3 }, at = { -0.25, 0.42, 0.9 }, color = D, leg = true },
	{ "leg_back_right", size = { 0.28, 0.85, 0.3 }, at = { 0.25, 0.42, 0.9 }, color = D, leg = true },
	{ "paw_back_left", size = { 0.3, 0.1, 0.4 }, at = { -0.25, 0.05, 0.8 }, color = DK, leg = true },
	{ "paw_back_right", size = { 0.3, 0.1, 0.4 }, at = { 0.25, 0.05, 0.8 }, color = DK, leg = true },
	{ "tail", size = { 0.14, 0.9, 0.14 }, at = { 0, 0.85, 1.28 }, color = G },
	{ "tail_tuft", size = { 0.3, 0.32, 0.3 }, at = { 0, 0.38, 1.28 }, color = D },
	{ "eye_left", size = { 0.04, 0.1, 0.1 }, at = { -0.2, 2.33, -1.215 }, color = "#ffcc20", head = true },
	{ "eye_right", size = { 0.04, 0.1, 0.1 }, at = { 0.2, 2.33, -1.215 }, color = "#ffcc20", head = true },
	{ "pupil_left", size = { 0.045, 0.06, 0.06 }, at = { -0.2, 2.33, -1.225 }, color = "#101010", head = true },
	{ "pupil_right", size = { 0.045, 0.06, 0.06 }, at = { 0.2, 2.33, -1.225 }, color = "#101010", head = true },
}
-- wings: an arm, then five flat feathers laid back along it, longer and paler outward
for i = 0, 4 do
	local len = 1.7 + i * 0.35
	local z = 0.0 + i * 0.22
	local c = if i < 2 then E else (if i < 4 then E2 else DK)
	table.insert(body, { "wing_feather_" .. i .. "_left", size = { len, 0.05, 0.3 }, at = { -(0.4 + len / 2), 1.7, z }, color = c })
	table.insert(body, { "wing_feather_" .. i .. "_right", size = { len, 0.05, 0.3 }, at = { 0.4 + len / 2, 1.7, z }, color = c })
end
table.insert(body, { "wing_arm_left", size = { 2.0, 0.1, 0.22 }, at = { -1.4, 1.78, -0.15 }, color = E })
table.insert(body, { "wing_arm_right", size = { 2.0, 0.1, 0.22 }, at = { 1.4, 1.78, -0.15 }, color = E })

local Griffin = world.creature {
	name = "Griffin",
	speed = 3.2,
	count = 0,
	home = "here",
	flies = true,
	size = { 1.0, 2.7, 1.2 },
	behaviors = { wander = false },
	body = body,
}

local LANDS: { [string]: boolean } = { mountain = true, badlands = true, savanna = true }
local MOST = 6
local NEAR, FAR = 30, 55
local LONELY = 90
local UP = vector.create(0, 1, 0)
local where: { [number]: vector } = {}

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

local function leave(self, from: vector)
	local away = self.position - from
	local len = math.max(vector.magnitude(away), 0.1)
	self.goal = nil
	self.landed = nil
	self.flight = world.random(8, 14)
	self.run = vector.create(away.x / len, 0, away.z / len)
end

function Griffin:spawned()
	self.home_at = self.position
	self.circle = world.random(0, 6.28)
	self.rest = world.random(10, 40)
end

function Griffin:tick(dt: number)
	where[self.id] = self.position
	self.look_in = (self.look_in or 0) - dt
	local p = world.nearest_player(self.position, LONELY)
	if self.look_in <= 0 then
		self.look_in = world.random(0.8, 1.4)
		if not p or world.daylight() < 0.3 or knobs.how_many < 1 then
			gone(self)
			return
		end
		if p and flat(p.position, self.position) < knobs.shy and not self.run then
			sound.play("cry", { at = self, volume = 0.7 })
			leave(self, p.position)
		end
	end
	local ground = world.top(self.position.x, self.position.z)
	-- flying off: up and away until the flight's over
	if self.run then
		self.flight -= dt
		self:climb(math.clamp((ground + 14 - self.position.y) * 0.8, -2, 3))
		self:walk_to(self.position + (self.run :: vector) * 20, 5)
		if self.flight <= 0 then
			if p and flat(p.position, self.position) < LONELY - 10 then
				self.run = nil
			else
				gone(self)
			end
		end
		return
	end
	if self.landed then
		self:climb(if self:on_ground() then 0 else -3)
		self:stop()
		self.rest -= dt
		if self.rest <= 0 then
			self.landed = nil
			self.rest = world.random(20, 50)
		end
		return
	end
	-- gliding in a wide ring round home, a way up
	self.circle += dt * 0.18
	self.rest -= dt
	local home = (self.home_at or self.position) :: vector
	local ring = home + vector.create(math.cos(self.circle), 0, math.sin(self.circle)) * 22
	self:climb(math.clamp((ground + 16 - self.position.y) * 0.5, -2, 2))
	self:walk_to(vector.create(ring.x, self.position.y, ring.z), 3.2)
	self.cry_in = (self.cry_in or world.random(10, 30)) - dt
	if self.cry_in <= 0 then
		self.cry_in = world.random(14, 40)
		sound.play("cry", { at = self, volume = 0.6 })
	end
	if self.rest <= 0 then
		-- down onto the ground near, if it's clear
		local x, z = self.position.x, self.position.z
		local top = world.top(x, z)
		local at = vector.create(math.floor(x) + 0.5, top + 0.05, math.floor(z) + 0.5)
		if world.block(at) == "Air" and world.block(at + UP) == "Air" then
			self.landed = true
			self.rest = world.random(8, 20)
			self:climb(-3)
		else
			self.rest = 6
		end
	end
end

function Griffin:hit(player)
	sound.play("cry", { at = self, volume = 0.8, pitch = 1.2 })
	leave(self, player.position)
	self.flight = 20
end

world.every(8, function()
	if world.daylight() < 0.4 or knobs.how_many < 1 then
		return
	end
	local live: { [number]: boolean } = {}
	for _, id in world.creatures(Griffin) do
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
	for _, p in world.players() do
		if total >= MOST then
			return
		end
		if world.place(p.position) == "dusk" or p.position.y < world.top(p.position.x, p.position.z) - 3 then
			continue
		end
		local near = 0
		for _, at in where do
			if vector.magnitude(at - p.position) < FAR + 20 then
				near += 1
			end
		end
		if near < math.floor(knobs.how_many) then
			for _ = 1, 6 do
				local a = world.random(0, 2 * math.pi)
				local r = world.random(NEAR, FAR)
				local x, z = p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r
				if LANDS[world.biome(vector.create(x, 0, z))] then
					local at = vector.create(math.floor(x) + 0.5, world.top(x, z) + world.random(10, 16), math.floor(z) + 0.5)
					if world.block(at) == "Air" then
						where[world.spawn(Griffin, at)] = at
						total += 1
						break
					end
				end
			end
		end
	end
end)

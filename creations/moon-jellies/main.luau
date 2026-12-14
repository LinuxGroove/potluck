--!strict
-- Moon jellies: pale jellyfish that drift in deep water (swims, world
-- 0.31), pulsing slowly up and sinking back, and glowing softly (a part's
-- light, world 0.27), so the sea is full of little lights after dark. More
-- come at night. Swim into one in survival and it stings a little, never
-- below a few hearts (world.hurt's down_to). Bop one and it drifts off.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 3, min = 0, max = 8, label = "How many drift near you by day (0 for none)", order = 1 },
	night = { 6, min = 0, max = 12, label = "And by night", order = 2 },
	sting = { 1, min = 0, max = 4, label = "How hard one stings", order = 3 },
	glow = { 0.35, min = 0, max = 1, label = "How brightly they glow", order = 4 },
	color = { "#c8d8f0", label = "Jelly color", order = 5 },
}

local Jelly = world.creature {
	name = "Moon jelly",
	speed = 0.8,
	count = 0,
	home = "here",
	swims = true,
	size = { 0.5, 0.6, 0.5 },
	behaviors = { wander = false },
	body = {
		{ "bell", size = { 0.6, 0.3, 0.6 }, at = { 0, 0.5, 0 }, color = knobs.color, light = knobs.glow },
		{ "bell_top", size = { 0.4, 0.1, 0.4 }, at = { 0, 0.7, 0 }, color = knobs.color, glow = true },
		{ "ring_1", size = { 0.1, 0.04, 0.1 }, at = { -0.1, 0.66, -0.1 }, color = "#e8b8d8", glow = true },
		{ "ring_2", size = { 0.1, 0.04, 0.1 }, at = { 0.1, 0.66, -0.1 }, color = "#e8b8d8", glow = true },
		{ "ring_3", size = { 0.1, 0.04, 0.1 }, at = { -0.1, 0.66, 0.1 }, color = "#e8b8d8", glow = true },
		{ "ring_4", size = { 0.1, 0.04, 0.1 }, at = { 0.1, 0.66, 0.1 }, color = "#e8b8d8", glow = true },
		{ "arms", size = { 0.24, 0.2, 0.24 }, at = { 0, 0.28, 0 }, color = "#e0e8f8", leg = true },
		{ "trail_1", size = { 0.03, 0.34, 0.03 }, at = { -0.2, 0.18, -0.2 }, color = knobs.color, leg = true },
		{ "trail_2", size = { 0.03, 0.34, 0.03 }, at = { 0.2, 0.18, -0.2 }, color = knobs.color, leg = true },
		{ "trail_3", size = { 0.03, 0.34, 0.03 }, at = { -0.2, 0.18, 0.2 }, color = knobs.color, leg = true },
		{ "trail_4", size = { 0.03, 0.34, 0.03 }, at = { 0.2, 0.18, 0.2 }, color = knobs.color, leg = true },
	},
}

local MOST = 32
local NEAR, FAR = 6, 20
local LONELY = 44
local DEEP = 4
local STING_EVERY = 2
local UP = vector.create(0, 1, 0)

local where: { [number]: vector } = {}
local stung: { [number]: number } = {} -- when each player was last stung

local function water(at: vector): boolean
	return world.block(at) == "Water"
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

function Jelly:spawned()
	self.pulse = world.random(0, 3)
	self.think = world.random(0, 1)
end

function Jelly:tick(dt: number)
	where[self.id] = self.position
	-- a slow pulse up, then a long sink
	self.pulse -= dt
	if self.pulse <= 0 then
		self.pulse = world.random(2.5, 4)
		self.rising = 0.8
	end
	if (self.rising or 0) > 0 then
		self.rising -= dt
		self:climb(if water(self.position + UP * 1.2) then 0.9 else 0)
	else
		self:climb(-0.25)
	end
	self.think -= dt
	if self.think > 0 then
		return
	end
	self.think = world.random(0.4, 0.6)
	if knobs.how_many + knobs.night < 1 or not world.nearest_player(self.position, LONELY) then
		gone(self)
		return
	end
	-- drifts, and stings whoever swims into it
	if not self.drifting then
		self:wander(0.5)
	end
	self.drifting = nil
	if knobs.sting <= 0 then
		return
	end
	local now = world.time()
	for _, p in world.players() do
		local d = vector.magnitude(p.position + UP * 0.8 - (self.position + UP * 0.4))
		if d < 1.1 and now - (stung[p.id] or -10) > STING_EVERY then
			if world.hurt(p, knobs.sting, { down_to = 6, from = self.position }) then
				stung[p.id] = now
				sound.play_for(p, "sting", { caption = "A jelly stings you" })
			end
		end
	end
end

function Jelly:hit(player)
	local away = self.position - player.position
	local flat = vector.create(away.x, 0, away.z)
	if vector.magnitude(flat) > 0.1 then
		self:walk_to(self.position + vector.normalize(flat) * 3, 1.5)
		self.drifting = true
	end
end

-- More drift in near each player by deep water, most at night.
world.every(3, function()
	local night = world.daylight() < 0.3
	local want = math.floor(if night then knobs.night else knobs.how_many)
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
	for _, p in world.players() do
		-- the Long Dusk has creatures of its own
		if world.place(p.position) == "dusk" then
			continue
		end
		local near = 0
		for _, at in where do
			if vector.magnitude(at - p.position) < FAR + 6 then
				near += 1
			end
		end
		if total >= MOST or near >= want then
			continue
		end
		for _ = 1, 3 do
			local a = world.random(0, 2 * math.pi)
			local r = world.random(NEAR, FAR)
			local x, z = math.floor(p.position.x + math.cos(a) * r) + 0.5, math.floor(p.position.z + math.sin(a) * r) + 0.5
			local floor = world.top(x, z) + 1
			local n = 0
			while n < 10 and water(vector.create(x, floor + n, z)) do
				n += 1
			end
			if n >= DEEP then
				local at = vector.create(x, floor + world.random(1, n - 1.5), z)
				where[world.spawn(Jelly, at)] = at
				total += 1
				break
			end
		end
	end
end)

world.on("player_left", function(p)
	stung[p.id] = nil
end)

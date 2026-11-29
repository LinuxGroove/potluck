--!strict
-- Sea turtles: big, slow, gentle turtles out in deep water (swims, world
-- 0.31), now and then near anyone by the sea. Climb on one (it's rideable)
-- and it carries you across the water, at the top so you can breathe: steer
-- with your movement, and get off as you would anything else. Bop one and
-- it pulls into its shell for a moment (self:become). They give nothing:
-- they're for riding and for looking at.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 1, min = 0, max = 3, label = "How many swim near you out at sea (0 for none)", order = 1 },
	speed = { 2.6, min = 1, max = 5, label = "How fast one swims with a rider", order = 2 },
	shell = { "#5a6a3a", label = "Shell color", order = 3 },
}

local SKIN = "#8a9a6a"
local SPOT = "#3a4a28"
local EYE, PUPIL = "#f4f2e8", "#141414"

local function body(hidden: boolean): { any }
	local b: { any } = {
		{ "shell", size = { 1.1, 0.34, 1.3 }, at = { 0, 0.42, 0.05 }, color = knobs.shell },
		{ "shell_top", size = { 0.8, 0.14, 1.0 }, at = { 0, 0.64, 0.05 }, color = knobs.shell },
		{ "plate_1", size = { 0.3, 0.04, 0.3 }, at = { 0, 0.72, -0.2 }, color = SPOT },
		{ "plate_2", size = { 0.3, 0.04, 0.3 }, at = { 0, 0.72, 0.25 }, color = SPOT },
		{ "plate_3", size = { 0.2, 0.04, 0.26 }, at = { -0.32, 0.6, 0.05 }, color = SPOT },
		{ "plate_4", size = { 0.2, 0.04, 0.26 }, at = { 0.32, 0.6, 0.05 }, color = SPOT },
		{ "belly", size = { 1.0, 0.1, 1.2 }, at = { 0, 0.24, 0.05 }, color = "#d8d0a0" },
	}
	if hidden then
		return b
	end
	table.insert(b, { "head", size = { 0.34, 0.3, 0.4 }, at = { 0, 0.42, -0.78 }, color = SKIN, head = true })
	table.insert(b, { "beak", size = { 0.2, 0.08, 0.1 }, at = { 0, 0.34, -1.0 }, color = "#5a5a40", head = true })
	for _, s in { -1, 1 } do
		local n = if s < 0 then "left" else "right"
		table.insert(b, { "eye_" .. n, size = { 0.04, 0.1, 0.1 }, at = { s * 0.17, 0.48, -0.88 }, color = EYE, head = true })
		table.insert(b, { "pupil_" .. n, size = { 0.04, 0.06, 0.06 }, at = { s * 0.19, 0.48, -0.9 }, color = PUPIL, head = true })
		table.insert(b, { "flipper_front_" .. n, size = { 0.6, 0.06, 0.28 }, at = { s * 0.72, 0.36, -0.35 }, color = SKIN, leg = true })
		table.insert(b, { "flipper_back_" .. n, size = { 0.3, 0.06, 0.22 }, at = { s * 0.5, 0.32, 0.65 }, color = SKIN, leg = true })
	end
	table.insert(b, { "tail", size = { 0.12, 0.08, 0.2 }, at = { 0, 0.34, 0.78 }, color = SKIN })
	return b
end

local Turtle = world.creature {
	name = "Sea turtle",
	speed = knobs.speed,
	count = 0,
	home = "here",
	swims = true,
	rideable = true,
	seat = 0.85,
	size = { 1.0, 0.6, 1.0 },
	behaviors = { wander = false },
	body = body(false),
}

local Shy = world.creature {
	name = "Sea turtle (in its shell)",
	speed = 0,
	count = 0,
	home = "here",
	swims = true,
	size = { 1.0, 0.6, 1.0 },
	behaviors = { wander = false },
	body = body(true),
}

local MOST = 8
local NEAR, FAR = 10, 24
local LONELY = 64
local DEEP = 4 -- blocks of water it wants under it

local UP = vector.create(0, 1, 0)
local where: { [number]: vector } = {}

local function water(at: vector): boolean
	return world.block(at) == "Water"
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

function Turtle:spawned()
	self.think = 0
	self.surface = world.random(8, 20)
end

local function common(self, dt: number): boolean
	where[self.id] = self.position
	if knobs.how_many < 1 and not self.rider then
		gone(self)
		return false
	end
	self.think -= dt
	if self.think > 0 then
		return false
	end
	self.think = world.random(0.8, 1.4)
	if not self.rider and not world.nearest_player(self.position, LONELY) then
		gone(self)
		return false
	end
	return true
end

function Turtle:tick(dt: number)
	if self.rider then
		self.surface = 4
		return
	end
	if not common(self, dt) then
		return
	end
	-- now and then it comes up for air, then goes back down
	self.surface -= 1
	if self.surface <= 0 then
		self:climb(0.8)
		if not water(self.position + UP * 1.2) then
			self.surface = world.random(10, 24)
			self:climb(0)
		end
		return
	end
	self:wander(1.2)
end

function Turtle:hit(player)
	self.hidden = 3
	sound.play("thud", { at = self, volume = 0.5, pitch = 0.7, caption = "A turtle hides in its shell" })
	self:become(Shy)
	self:stop()
end

function Shy:tick(dt: number)
	where[self.id] = self.position
	self.hidden = (self.hidden or 0) - dt
	if self.hidden <= 0 then
		self.hidden = nil
		self:become(Turtle)
	end
end

function Turtle:ridden(player)
	sound.play("splash", { at = self, volume = 0.5, pitch = 0.7 })
end

-- Now and then one more out in deep water near each player by the sea.
world.every(6, function()
	local want = math.floor(knobs.how_many)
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
			if vector.magnitude(at - p.position) < FAR + 16 then
				near += 1
			end
		end
		if total >= MOST or near >= want or world.random() > 0.5 then
			continue
		end
		for _ = 1, 3 do
			local a = world.random(0, 2 * math.pi)
			local r = world.random(NEAR, FAR)
			local x, z = math.floor(p.position.x + math.cos(a) * r) + 0.5, math.floor(p.position.z + math.sin(a) * r) + 0.5
			local floor = world.top(x, z) + 1
			local n = 0
			while n < DEEP + 1 and water(vector.create(x, floor + n, z)) do
				n += 1
			end
			if n >= DEEP then
				local at = vector.create(x, floor + 1, z)
				where[world.spawn(Turtle, at)] = at
				total += 1
				break
			end
		end
	end
end)

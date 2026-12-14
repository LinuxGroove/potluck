--!strict
-- Rockjaws: stony things that lie in wait in the dark of caves, looking
-- for all the world like a lump of rock against the wall. Come within a
-- few blocks in survival and one wakes (self:become), lunges and bites,
-- then lumbers after you for a while before settling down as a rock again
-- wherever it is. Light doesn't scare them, but they never settle in it.
-- They're hard as stone, so a pickaxe bops them twice as hard as a hand,
-- and a beaten one leaves flint and sometimes whatever ore it swallowed.
-- How many lie about and how hard they bite go by the world's danger
-- (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 2, min = 0, max = 6, label = "How many lie in wait about you in caves (0 for none)", order = 1 },
	bite = { 3, min = 0, max = 8, label = "How hard they bite", order = 2 },
	wakes = { 3.5, min = 1.5, max = 8, label = "How close you come before one wakes", order = 3 },
	bops = { 6, min = 2, max = 16, label = "Bops to beat one by hand", order = 4 },
}

local DANGER: { [string]: { many: number, hurt: number, fast: number } } = {
	peaceful = { many = 0, hurt = 0, fast = 0 },
	gentle = { many = 0.5, hurt = 0.5, fast = 2 },
	normal = { many = 1, hurt = 1, fast = 2.4 },
	hard = { many = 1.5, hurt = 1.5, fast = 2.8 },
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

-- what's in hand bops this hard: any pickaxe twice what a hand does, a
-- sword, a weapon another creation made by its power, or a hand
local function bops(held: string?): number
	if not held then
		return 1
	end
	if string.find(string.lower(held), "pickaxe") then
		return 2.5
	end
	if SWORDS[held] then
		return SWORDS[held]
	end
	local it = world.item(held)
	return if it and it.kind == "weapon" then it.power or 1 else 1
end

local STONE = "#7c7a74"
local DARK = "#5a5854"
local LIGHT = "#9a9890"
local EYE = "#f0a030"

local function rock(awake: boolean): { any }
	local b: { any } = {
		{ "lump", size = { 0.9, 0.62, 0.9 }, at = { 0, 0.31, 0.02 }, color = STONE },
		{ "top", size = { 0.6, 0.2, 0.62 }, at = { 0.05, 0.7, 0.08 }, color = DARK },
		{ "chip_1", size = { 0.24, 0.16, 0.2 }, at = { -0.3, 0.58, 0.25 }, color = LIGHT },
		{ "chip_2", size = { 0.2, 0.14, 0.2 }, at = { 0.3, 0.2, 0.3 }, color = DARK },
		{ "chip_3", size = { 0.16, 0.12, 0.16 }, at = { -0.28, 0.16, -0.36 }, color = LIGHT },
	}
	if awake then
		table.insert(b, { "jaw", size = { 0.84, 0.18, 0.3 }, at = { 0, 0.12, -0.4 }, color = DARK, head = true })
		table.insert(b, { "mouth", size = { 0.7, 0.1, 0.04 }, at = { 0, 0.26, -0.47 }, color = "#2a1410", head = true })
		for i, x in { -0.24, -0.08, 0.08, 0.24 } do
			table.insert(b, { "tooth_" .. i, size = { 0.07, 0.08, 0.04 }, at = { x, 0.33, -0.48 }, color = "#e8e0cc", head = true })
		end
		table.insert(b, { "eye_left", size = { 0.12, 0.08, 0.04 }, at = { -0.2, 0.48, -0.47 }, color = EYE, glow = true, head = true })
		table.insert(b, { "eye_right", size = { 0.12, 0.08, 0.04 }, at = { 0.2, 0.48, -0.47 }, color = EYE, glow = true, head = true })
		for _, s in { -1, 1 } do
			local n = if s < 0 then "left" else "right"
			table.insert(b, { "leg_front_" .. n, size = { 0.2, 0.18, 0.2 }, at = { s * 0.36, 0.06, -0.22 }, color = DARK, leg = true })
			table.insert(b, { "leg_back_" .. n, size = { 0.2, 0.18, 0.2 }, at = { s * 0.36, 0.06, 0.3 }, color = DARK, leg = true })
		end
	else
		-- a seam where its mouth is, if you look closely
		table.insert(b, { "seam", size = { 0.6, 0.03, 0.03 }, at = { 0, 0.26, -0.44 }, color = DARK })
	end
	return b
end

local Still = world.creature {
	name = "Rockjaw (still)",
	speed = 0,
	count = 0,
	home = "here",
	size = { 0.8, 0.7, 0.8 },
	behaviors = { wander = false },
	body = rock(false),
}

local Rockjaw = world.creature {
	name = "Rockjaw",
	speed = 2.4,
	count = 0,
	home = "here",
	size = { 0.8, 0.7, 0.8 },
	behaviors = { wander = false },
	body = rock(true),
}

local MOST = 20
local NEAR, FAR = 10, 18
local CHASE = 14
local LONELY = 48
local BITE_EVERY = 1.6
local AWAKE = 12 -- seconds it keeps after someone who's got away
local DEEP = 4
local UP = vector.create(0, 1, 0)
local SIDES = { vector.create(1, 0, 0), vector.create(-1, 0, 0), vector.create(0, 0, 1), vector.create(0, 0, -1) }

-- what it may have swallowed, by its chance: only what's in this world
local SWALLOWED = {
	{ thing = "Coal", chance = 0.2 },
	{ thing = "Raw copper", chance = 0.12 },
	{ thing = "Raw iron", chance = 0.08 },
}

local where: { [number]: vector } = {}

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function solid(at: vector): boolean
	local ok, kind = pcall(world.kind, world.block(at))
	return ok and kind ~= "air" and kind ~= "water" and kind ~= "plant"
end

local function below_ground(at: vector): boolean
	return at.y < world.top(at.x, at.z) - DEEP
end

local seen_at, seen = -1, {}
local function prey()
	local now = world.time()
	if now ~= seen_at then
		seen_at, seen = now, {}
		for _, p in world.players() do
			if world.pockets(p) ~= nil and below_ground(p.position) then
				table.insert(seen, p)
			end
		end
	end
	return seen
end

local function nearest(pos: vector, within: number)
	local best, best_d = nil, within
	for _, p in prey() do
		local dist = vector.magnitude(p.position - pos)
		if dist < best_d then
			best, best_d = p, dist
		end
	end
	return best
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

function Still:spawned()
	self.think = world.random(0, 0.5)
end

local function wake(self)
	self:become(Rockjaw)
	self.bite_in = 0.4
	self.lost = 0
	self.lunged = false
	sound.play("grind", { at = self, volume = 0.9, caption = "A rock wakes up" })
end

function Still:tick(dt: number)
	where[self.id] = self.position
	self.think -= dt
	if self.think > 0 then
		return
	end
	self.think = world.random(0.25, 0.4)
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 or not world.nearest_player(self.position, LONELY) then
		gone(self)
		return
	end
	local p = nearest(self.position, knobs.wakes)
	if p then
		wake(self)
	end
end

function Rockjaw:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 then
		gone(self)
		return
	end
	if (self.back_off or 0) > 0 then
		self.back_off -= dt
		return
	end
	local p = nearest(self.position, CHASE)
	if not p then
		-- they got away: it settles down as a rock again, out of the light
		self.lost = (self.lost or 0) + dt
		self:stop()
		if self.lost > AWAKE and not world.find_light(self.position, 4) then
			self:become(Still)
			self.think = 1
		end
		return
	end
	self.lost = 0
	self.bite_in = (self.bite_in or 0) - dt
	local close = flat(self.position, p.position)
	if close < 1.5 and math.abs(self.position.y - p.position.y) < 1.4 then
		self:face(p.position)
		self:stop()
		if self.bite_in <= 0 then
			self.bite_in = BITE_EVERY
			if knobs.bite > 0 and world.hurt(p, knobs.bite * d.hurt, { from = self.position }) then
				sound.play("chomp", { at = self, volume = 0.9 })
			end
		end
	else
		self:walk_to(p.position, d.fast)
		-- its first move is a lunge
		if not self.lunged and self:on_ground() then
			self.lunged = true
			self:hop(0.8)
			self:walk_to(p.position, d.fast * 2)
		end
	end
end

function Rockjaw:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if self.bopped < knobs.bops then
		sound.play("crack", { at = self, volume = 0.6, pitch = 1.3 })
		self.back_off = 0.5
		self.bite_in = math.max(self.bite_in or 0, 0.8)
		return
	end
	sound.play("crack", { at = self, pitch = 0.6, caption = "A rockjaw crumbles" })
	world.give(player, "Flint", math.floor(world.random(1, 2.999)))
	for _, s in SWALLOWED do
		if world.random() < s.chance and pcall(world.kind, s.thing) then
			world.give(player, s.thing, 1)
			break
		end
	end
	world.reward(player, 6)
	gone(self)
end

-- woken by a hit while still: it wakes and goes for whoever did it
function Still:hit(player, shot)
	wake(self)
	Rockjaw.hit(self, player, shot)
end

-- somewhere one can lie: a cave floor out of the light, as near a wall
-- as it can find going on away from the player
local function floor_at(p: vector): vector?
	for dy = 3, -3, -1 do
		local q = p + UP * dy
		if world.block(q) == "Air" and world.block(q + UP) == "Air" and solid(q - UP) and below_ground(q) then
			return vector.create(q.x, math.floor(q.y), q.z)
		end
	end
	return nil
end

local function nook(x: number, y: number, z: number, from: vector): vector?
	local at = floor_at(vector.create(math.floor(x) + 0.5, y, math.floor(z) + 0.5))
	if not at then
		return nil
	end
	local out = vector.create(at.x - from.x, 0, at.z - from.z)
	out = if vector.magnitude(out) > 0.1 then vector.normalize(out) else vector.create(1, 0, 0)
	local spot = at
	for _ = 1, 6 do
		local beside = false
		for _, s in SIDES do
			if solid(spot + s) then
				beside = true
			end
		end
		if beside then
			break
		end
		local step_to = vector.create(math.floor(spot.x + out.x) + 0.5, spot.y, math.floor(spot.z + out.z) + 0.5)
		local ahead = floor_at(step_to)
		if not ahead then
			break
		end
		spot = ahead
	end
	if world.find_light(spot, 6) then
		return nil
	end
	return vector.create(spot.x, spot.y + 0.02, spot.z)
end

-- Every few seconds: one more lies in wait somewhere ahead of each player
-- in survival down a cave, with fewer near them than the knob and the
-- danger say.
world.every(5, function()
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
			if vector.magnitude(at - p.position) < FAR + 8 then
				near += 1
			end
		end
		if total < MOST and near < want then
			for _ = 1, 4 do
				local a = world.random(0, 2 * math.pi)
				local r = world.random(NEAR, FAR)
				local at = nook(p.position.x + math.cos(a) * r, math.floor(p.position.y), p.position.z + math.sin(a) * r, p.position)
				if at then
					where[world.spawn(Still, at)] = at
					total += 1
					break
				end
			end
		end
	end
end)

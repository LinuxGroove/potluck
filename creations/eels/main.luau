--!strict
-- Snapjaw eels: long dark eels that hunt in deep water at night, and in
-- the dark water of caves at any hour (swims, world 0.31). Swim out there
-- in survival and they come for you, snap, and dart back to come again;
-- climb out of the water and they lose interest. Bop one three times (a
-- sword, a spear or an arrow bops harder) and it leaves an eel, which a
-- furnace or a campfire cooks into cooked fish. How many come and how hard
-- they snap go by the world's danger (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 2, min = 0, max = 6, label = "How many come for you in dark water (0 for none)", order = 1 },
	snap = { 2, min = 0, max = 6, label = "How hard they snap", order = 2 },
	bops = { 3, min = 1, max = 8, label = "Bops to beat one by hand", order = 3 },
	color = { "#2e3a2a", label = "Eel color", order = 4 },
}

local DANGER: { [string]: { many: number, hurt: number, fast: number } } = {
	peaceful = { many = 0, hurt = 0, fast = 0 },
	gentle = { many = 0.5, hurt = 0.5, fast = 2.2 },
	normal = { many = 1, hurt = 1, fast = 2.6 },
	hard = { many = 1.5, hurt = 1.5, fast = 3 },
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
	Spear = 3,
}

-- what's in hand bops this hard: a sword, a weapon another creation made
-- by its power (world.item), or a hand
local function bops(held: string?): number
	if not held then
		return 1
	end
	if SWORDS[held] then
		return SWORDS[held]
	end
	local it = world.item(held)
	return if it and it.kind == "weapon" then it.power or 1 else 1
end

local BELLY = "#7a8a50"
local Eel = world.creature {
	name = "Snapjaw eel",
	speed = 2.6,
	count = 0,
	home = "here",
	swims = true,
	size = { 0.36, 0.3, 0.36 },
	behaviors = { wander = false },
	body = {
		{ "head", size = { 0.22, 0.24, 0.36 }, at = { 0, 0.15, -0.7 }, color = knobs.color, head = true },
		{ "jaw", size = { 0.18, 0.06, 0.28 }, at = { 0, 0.04, -0.72 }, color = BELLY, head = true },
		{ "tooth_left", size = { 0.03, 0.05, 0.03 }, at = { -0.07, 0.08, -0.84 }, color = "#e8e4d0", head = true },
		{ "tooth_right", size = { 0.03, 0.05, 0.03 }, at = { 0.07, 0.08, -0.84 }, color = "#e8e4d0", head = true },
		{ "eye_left", size = { 0.03, 0.06, 0.06 }, at = { -0.12, 0.21, -0.78 }, color = "#e8d040", glow = true, head = true },
		{ "eye_right", size = { 0.03, 0.06, 0.06 }, at = { 0.12, 0.21, -0.78 }, color = "#e8d040", glow = true, head = true },
		{ "neck", size = { 0.2, 0.22, 0.4 }, at = { 0, 0.14, -0.34 }, color = knobs.color, leg = true },
		{ "middle", size = { 0.2, 0.2, 0.4 }, at = { 0, 0.14, 0.02 }, color = knobs.color },
		{ "belly", size = { 0.16, 0.04, 0.8 }, at = { 0, 0.04, -0.15 }, color = BELLY },
		{ "back", size = { 0.18, 0.18, 0.4 }, at = { 0, 0.13, 0.38 }, color = knobs.color, leg = true },
		{ "tail", size = { 0.12, 0.16, 0.36 }, at = { 0, 0.13, 0.74 }, color = knobs.color },
		{ "fin", size = { 0.02, 0.08, 1.2 }, at = { 0, 0.27, 0.2 }, color = "#4a5a38" },
	},
}

local MOST = 24
local NEAR, FAR = 8, 15
local CHASE = 20
local LONELY = 40
local SNAP_EVERY = 1.6
local UP = vector.create(0, 1, 0)

local where: { [number]: vector } = {}

local function water(at: vector): boolean
	return world.block(at) == "Water"
end

-- in water with the dark round them: at night, or under the ground
local function in_dark_water(p): boolean
	if not (water(p.position) or water(p.position + UP)) then
		return false
	end
	return world.daylight() < 0.2 or p.position.y < world.top(p.position.x, p.position.z) - 4
end

local seen_at, seen = -1, {}
local function prey()
	local now = world.time()
	if now ~= seen_at then
		seen_at, seen = now, {}
		for _, p in world.players() do
			if world.pockets(p) ~= nil and in_dark_water(p) then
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

function Eel:spawned()
	self.snap_in = SNAP_EVERY
	self.think = 0
	sound.play("splash", { at = self, volume = 0.3, pitch = 0.6, caption = "Something stirs in the water" })
end

local function back_off(self, from: vector, far: number)
	local away = self.position - from
	if vector.magnitude(away) < 0.1 then
		away = vector.create(1, 0, 0)
	end
	local spot = self.position + vector.normalize(away) * far
	if water(spot) then
		self:walk_to(spot, 3.4)
	end
	self.back_off = 1.4
end

function Eel:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 then
		gone(self)
		return
	end
	if not water(self.position + UP * 0.15) then
		-- flopped out somehow: it slips away
		gone(self)
		return
	end
	if (self.back_off or 0) > 0 then
		self.back_off -= dt
		return
	end
	self.think -= dt
	if self.think <= 0 then
		self.think = world.random(0.4, 0.7)
		if not world.nearest_player(self.position, LONELY) then
			gone(self)
			return
		end
		local best, best_d = nil, CHASE
		for _, p in prey() do
			local dist = vector.magnitude(p.position - self.position)
			if dist < best_d then
				best, best_d = p, dist
			end
		end
		self.prey = if best then best.id else nil
		if not best then
			-- nobody in the water: back into the dark after a while
			self.idle = (self.idle or 0) + 1
			if self.idle > 20 then
				gone(self)
				return
			end
		else
			self.idle = 0
		end
	end
	local p = nil
	for _, q in prey() do
		if q.id == self.prey then
			p = q
		end
	end
	if not p then
		self:wander(1.2)
		return
	end
	local mouth = p.position + UP * 0.7
	local close = vector.magnitude(mouth - self.position)
	self.snap_in -= dt
	if close < 1.5 then
		self:face(p.position)
		if self.snap_in <= 0 then
			self.snap_in = SNAP_EVERY
			if knobs.snap > 0 and world.hurt(p, knobs.snap * d.hurt, { from = self.position }) then
				sound.play("snap", { at = self, volume = 0.8 })
			end
			back_off(self, mouth, 3)
		end
	else
		self:walk_to(mouth, d.fast)
	end
end

function Eel:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if self.bopped < knobs.bops then
		back_off(self, player.position + UP, 4)
		self.snap_in = 1.5
		sound.play("splash", { at = self, volume = 0.5, pitch = 1.2 })
		return
	end
	sound.play("splash", { at = self, volume = 0.7, pitch = 0.8, caption = "An eel is beaten" })
	world.give(player, "Eel", 1)
	world.reward(player, 3)
	gone(self)
end

-- Every few seconds: one more near each player swimming in dark water,
-- with fewer near them than the knob and the danger say.
world.every(3, function()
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
		if total >= MOST or near >= want then
			continue
		end
		for _ = 1, 4 do
			local a = world.random(0, 2 * math.pi)
			local r = world.random(NEAR, FAR)
			local at = vector.create(math.floor(p.position.x + math.cos(a) * r) + 0.5, math.floor(p.position.y) - world.random(0, 2), math.floor(p.position.z + math.sin(a) * r) + 0.5)
			at = vector.create(at.x, math.floor(at.y) + 0.3, at.z)
			if water(at) and water(at + UP) then
				where[world.spawn(Eel, at)] = at
				total += 1
				break
			end
		end
	end
end)

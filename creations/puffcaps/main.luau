--!strict
-- Puffcaps: waddling mushrooms that live in the dark of caves. Underground
-- and away from any light, they keep a few blocks off anyone in survival
-- and lob puffs of spores at them (self:throw, world 0.21, the "spores"
-- look of world 0.31) in a high arc, so step aside when you see one come.
-- They keep out of the light themselves, but they'll throw into it. Bop one
-- up close and it puffs in your face; an arrow, a stone from a sling or a
-- spear is better. A popped one leaves a puffcap, which you can eat, and
-- which a cooking pot makes into mushroom stew. How many come, how often
-- they throw and how hard the spores sting go by the world's danger
-- (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 2, min = 0, max = 6, label = "How many waddle about you in caves (0 for none)", order = 1 },
	sting = { 2, min = 0, max = 6, label = "How hard spores sting", order = 2 },
	every = { 4, min = 1.5, max = 12, label = "Seconds between puffs", order = 3 },
	bops = { 2, min = 1, max = 6, label = "Bops to pop one by hand", order = 4 },
	shy = { 4, min = 2, max = 10, label = "How far they keep from a light", order = 5 },
	cap = { "#b84a3a", label = "Cap color", order = 6 },
}

local DANGER: { [string]: { many: number, hurt: number, pace: number } } = {
	peaceful = { many = 0, hurt = 0, pace = 1 },
	gentle = { many = 0.5, hurt = 0.5, pace = 1.4 },
	normal = { many = 1, hurt = 1, pace = 1 },
	hard = { many = 1.5, hurt = 1.5, pace = 0.7 },
}
local SPEED, DROP = 10, 0.55 -- how a puff of spores flies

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

local STALK = "#e8dcc0"
local SPOT = "#f4ecd8"
local Puffcap = world.creature {
	name = "Puffcap",
	speed = 1.4,
	count = 0,
	home = "here",
	size = { 0.5, 0.9, 0.5 },
	behaviors = { wander = false },
	body = {
		{ "stalk", size = { 0.34, 0.44, 0.34 }, at = { 0, 0.36, 0 }, color = STALK },
		{ "cap", size = { 0.8, 0.26, 0.8 }, at = { 0, 0.7, 0 }, color = knobs.cap, head = true },
		{ "cap_top", size = { 0.56, 0.14, 0.56 }, at = { 0, 0.88, 0 }, color = knobs.cap, head = true },
		{ "spot_1", size = { 0.14, 0.04, 0.14 }, at = { -0.16, 0.96, 0.1 }, color = SPOT, head = true },
		{ "spot_2", size = { 0.12, 0.04, 0.12 }, at = { 0.18, 0.96, -0.12 }, color = SPOT, head = true },
		{ "spot_3", size = { 0.1, 0.1, 0.04 }, at = { 0.2, 0.74, -0.41 }, color = SPOT, head = true },
		{ "spot_4", size = { 0.1, 0.1, 0.04 }, at = { -0.24, 0.7, -0.41 }, color = SPOT, head = true },
		{ "gills", size = { 0.7, 0.04, 0.7 }, at = { 0, 0.56, 0 }, color = "#c8b898" },
		{ "eye_left", size = { 0.07, 0.08, 0.03 }, at = { -0.08, 0.46, -0.18 }, color = "#1a1410" },
		{ "eye_right", size = { 0.07, 0.08, 0.03 }, at = { 0.08, 0.46, -0.18 }, color = "#1a1410" },
		{ "foot_left", size = { 0.14, 0.14, 0.18 }, at = { -0.1, 0.07, 0 }, color = STALK, leg = true },
		{ "foot_right", size = { 0.14, 0.14, 0.18 }, at = { 0.1, 0.07, 0 }, color = STALK, leg = true },
	},
}

local MOST = 24
local NEAR, FAR = 9, 16
local CHASE = 20
local LONELY = 40
local KEEP = 7 -- how far off they like to stay
local REACH = 14 -- the farthest they lob
local DEEP = 4 -- blocks under the ground over them that counts as a cave
local UP = vector.create(0, 1, 0)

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

local function gone(self)
	where[self.id] = nil
	self:remove()
end

local function away_from(self, from: vector, far: number, speed: number)
	local d = math.max(flat(self.position, from), 0.1)
	local away = vector.create((self.position.x - from.x) / d, 0, (self.position.z - from.z) / d)
	self:walk_to(self.position + away * far, speed)
end

function Puffcap:spawned()
	self.throw_in = world.random(2, 4)
	self.think = 0
end

local function sting(at: vector, _block: string?, _creature: number?, player)
	if player and knobs.sting > 0 and world.hurt(player, knobs.sting * danger().hurt, { from = at }) then
		sound.play_for(player, "cough", { caption = "Spores make you cough" })
	end
end

function Puffcap:tick(dt: number)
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
	end
	if self.light then
		away_from(self, self.light, 3, 2)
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
	-- keep their distance: back off when close, come on when far
	local far = flat(self.position, p.position)
	if far < KEEP - 2 then
		away_from(self, p.position, 2, 1.8)
	elseif far > KEEP + 3 then
		self:walk_to(p.position, 1.4)
	else
		self:stop()
		self:face(p.position)
	end
	self.throw_in -= dt
	if self.throw_in <= 0 then
		self.throw_in = knobs.every * d.pace * world.random(0.8, 1.25)
		if vector.magnitude(p.position - self.position) < REACH then
			-- lobbed: aimed high by as much as the puff will fall on its way (shots
			-- fall at 16 blocks a second each second, times their drop)
			local t = vector.magnitude(p.position - self.position) / SPEED
			local lift = 0.5 * 16 * DROP * t * t
			local ok = pcall(function()
				self:throw({ at = p.position + UP * (0.9 + lift), look = "spores", speed = SPEED, drop = DROP, power = 1 }, sting)
			end)
			if ok then
				sound.play("puff", { at = self, volume = 0.7 })
			end
		end
	end
end

function Puffcap:hit(player, shot)
	local held = world.held(player)
	local bop = if shot then shot.power else bops(held) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	-- bopped by hand, it puffs in your face
	if not shot and knobs.sting > 0 then
		world.hurt(player, math.max(0.5, knobs.sting * 0.5 * danger().hurt), { from = self.position })
		sound.play_for(player, "cough", { caption = "Spores make you cough" })
	end
	if self.bopped < knobs.bops then
		away_from(self, player.position, 3, 2.5)
		self.back_off = 1
		sound.play("puff", { at = self, volume = 0.6, pitch = 1.3 })
		return
	end
	sound.play("pop", { at = self, pitch = 0.8, caption = "A puffcap pops" })
	world.give(player, "Puffcap", math.floor(world.random(1, 2.999)))
	world.reward(player, 3)
	gone(self)
end

-- somewhere one can come out: two blocks of air on the ground, in a cave,
-- out of the light
local function hole(x: number, y: number, z: number): vector?
	local at = vector.create(math.floor(x) + 0.5, y, math.floor(z) + 0.5)
	for dy = 3, -3, -1 do
		local p = at + UP * dy
		if world.block(p) == "Air" and world.block(p + UP) == "Air" and solid(p - UP) and below_ground(p) then
			if not world.find_light(p, knobs.shy + 1) then
				return vector.create(p.x, math.floor(p.y) + 0.05, p.z)
			end
			return nil
		end
	end
	return nil
end

world.every(4, function()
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
		if total < MOST and near < want then
			for _ = 1, 4 do
				local a = world.random(0, 2 * math.pi)
				local r = world.random(NEAR, FAR)
				local at = hole(p.position.x + math.cos(a) * r, math.floor(p.position.y), p.position.z + math.sin(a) * r)
				if at then
					where[world.spawn(Puffcap, at)] = at
					total += 1
					break
				end
			end
		end
	end
end)

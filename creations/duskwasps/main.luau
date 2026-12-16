--!strict
-- Duskwasps: papery nests that hang under the leaves in the woods at night,
-- each with a few wasps buzzing round it. Come under one in survival and
-- they swarm you and sting, but they never follow far from home. A wasp
-- pops with one bop; knock the nest down (a few bops, harder with a sword
-- or a shot) and the rest give up and go, and it leaves dusk wax, which the
-- Gloam's Moon bell takes. A light under a nest calms its wasps, and nests
-- are gone by sunrise. How many wasps a nest has and how hard they sting go
-- by the world's danger (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")
local ui = require("@potluck/ui@0.2")

local knobs = tweak {
	on = { true, label = "Duskwasps nest in the woods at night", order = 1 },
	wasps = { 3, min = 1, max = 6, label = "Wasps to a nest", order = 2 },
	sting = { 1, min = 0, max = 5, label = "How hard a wasp stings", order = 3 },
	bops = { 12, min = 1, max = 36, label = "Bops to knock a nest down by hand", order = 4 },
	guard = { 6, min = 3, max = 12, label = "How close to its nest sets them off", order = 5 },
	stripe = { "#e0a030", label = "Wasp stripe color", order = 6 },
}

local DANGER: { [string]: { many: number, hurt: number, pace: number } } = {
	peaceful = { many = 0, hurt = 0, pace = 0 },
	gentle = { many = 0.67, hurt = 0.5, pace = 1.4 },
	normal = { many = 1, hurt = 1, pace = 1 },
	hard = { many = 1.67, hurt = 1.5, pace = 0.75 },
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

local LEAVES: { [string]: boolean } = {
	["Oak leaves"] = true, ["Birch leaves"] = true, ["Maple leaves"] = true, ["Willow leaves"] = true,
	["Pine needles"] = true, ["Redwood needles"] = true,
}

local PAPER = "#8a8078"
local DARK = "#2a2018"
local EYE = "#fff6e8"
local PUPIL = "#140c06"

local Nest = world.creature {
	name = "Duskwasp nest",
	speed = 0,
	count = 0,
	home = "here",
	flies = true,
	size = { 0.6, 0.8, 0.6 },
	behaviors = { wander = false },
	body = {
		{ "stalk", size = { 0.08, 0.2, 0.08 }, at = { 0, 0.78, 0 }, color = DARK },
		{ "top", size = { 0.42, 0.16, 0.42 }, at = { 0, 0.64, 0 }, color = PAPER },
		{ "middle", size = { 0.6, 0.34, 0.6 }, at = { 0, 0.4, 0 }, color = "#9a9088" },
		{ "band", size = { 0.62, 0.05, 0.62 }, at = { 0, 0.46, 0 }, color = "#6a625a" },
		{ "bottom", size = { 0.4, 0.16, 0.4 }, at = { 0, 0.16, 0 }, color = PAPER },
		{ "hole", size = { 0.16, 0.14, 0.03 }, at = { 0, 0.3, -0.31 }, color = "#ffb040", glow = true },
	},
}

local Wasp = world.creature {
	name = "Duskwasp",
	speed = 4.5,
	count = 0,
	home = "here",
	flies = true,
	size = { 0.4, 0.4, 0.4 },
	behaviors = { wander = false },
	body = {
		{ "thorax", size = { 0.18, 0.16, 0.18 }, at = { 0, 0.2, -0.02 }, color = DARK },
		{ "head", size = { 0.2, 0.18, 0.16 }, at = { 0, 0.22, -0.18 }, color = DARK, head = true },
		{ "eye_left", size = { 0.08, 0.1, 0.03 }, at = { -0.055, 0.24, -0.27 }, color = EYE, glow = true, head = true },
		{ "pupil_left", size = { 0.045, 0.055, 0.03 }, at = { -0.05, 0.235, -0.285 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.08, 0.1, 0.03 }, at = { 0.055, 0.24, -0.27 }, color = EYE, glow = true, head = true },
		{ "pupil_right", size = { 0.045, 0.055, 0.03 }, at = { 0.05, 0.235, -0.285 }, color = PUPIL, head = true },
		{ "belly_1", size = { 0.2, 0.18, 0.12 }, at = { 0, 0.18, 0.12 }, color = knobs.stripe },
		{ "belly_2", size = { 0.18, 0.16, 0.1 }, at = { 0, 0.16, 0.23 }, color = DARK },
		{ "belly_3", size = { 0.14, 0.13, 0.08 }, at = { 0, 0.14, 0.32 }, color = knobs.stripe },
		{ "sting", size = { 0.03, 0.03, 0.08 }, at = { 0, 0.12, 0.4 }, color = DARK },
		{ "wing_left", size = { 0.22, 0.02, 0.12 }, at = { -0.14, 0.3, 0.02 }, color = "#c8c0d8", leg = true },
		{ "wing_right", size = { 0.22, 0.02, 0.12 }, at = { 0.14, 0.3, 0.02 }, color = "#c8c0d8", leg = true },
	},
}

local MOST = 8 -- nests at once in the whole world
local NEAR, FAR = 5, 14 -- how far from a player a nest is found
local LEASH = 14 -- wasps never go farther than this from their nest
local LONELY = 48 -- nests go with nobody this close
local SPACE = 24 -- one nest near a player at a time
local CALM = 4 -- a light this close to a nest calms it
local STING_EVERY = 1.4
local UP = vector.create(0, 1, 0)

-- each nest's place, and each wasp's nest
local nests: { [number]: vector } = {}
local home_of: { [number]: number } = {}
-- whoever each nest is angry with, whom its wasps go after
local angry: { [number]: number } = {}

local function dark(): boolean
	return world.daylight() < 0.15
end

local function by_id(id: number?)
	if not id then
		return nil
	end
	for _, q in world.players() do
		if q.id == id then
			return q
		end
	end
	return nil
end

-- the nearest player in survival within `within` of a place
local function intruder(at: vector, within: number)
	local best, best_d = nil, within
	for _, p in world.players() do
		if world.pockets(p) ~= nil then
			local d = vector.magnitude(p.position + UP - at)
			if d < best_d then
				best, best_d = p, d
			end
		end
	end
	return best
end

-- ---- nests ----

function Nest:spawned()
	self.look_in = 0
	nests[self.id] = self.position
end

local function break_up(nest: number)
	nests[nest] = nil
	angry[nest] = nil
	for w, n in home_of do
		if n == nest then
			home_of[w] = nil
		end
	end
end

function Nest:tick(dt: number)
	nests[self.id] = self.position
	self:climb(0)
	local d = danger()
	if not knobs.on or d.many == 0 or world.daylight() > 0.3 then
		break_up(self.id)
		self:remove()
		return
	end
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = 1
		if not world.nearest_player(self.position, LONELY) then
			break_up(self.id)
			self:remove()
			return
		end
		local calm = world.find_light(self.position, CALM) ~= nil
		local p = if calm then nil else intruder(self.position, knobs.guard)
		local was = by_id(angry[self.id])
		if p then
			if not was then
				sound.play("drone", { at = self, volume = 0.9 })
			end
			angry[self.id] = p.id
		elseif calm or not was or vector.magnitude(was.position - self.position) > LEASH then
			-- a light, or they've gone far enough: calm down
			angry[self.id] = nil
		end
		if world.random() < 0.15 then
			sound.play("drone", { at = self, volume = 0.35 })
		end
	end
end

function Nest:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if world.pockets(player) ~= nil then
		angry[self.id] = player.id
	end
	if self.bopped < knobs.bops then
		sound.play("drone", { at = self, volume = 1, pitch = 1.3, caption = "The nest's wasps are angry" })
		return
	end
	sound.play("rustle", { at = self, pitch = 0.7, caption = "A duskwasp nest falls" })
	world.give(player, "Dusk wax", math.floor(world.random(1, 2.999)))
	world.reward(player, 6)
	-- its wasps give up and go
	break_up(self.id)
	self:remove()
	if world.item("Moon bell") ~= nil and world.pockets(player) ~= nil then
		ui.show(player, "find", "Dusk wax. A Moon bell takes some.", { at = "bottom" })
		world.after(4, function()
			ui.hide(player, "find")
		end)
	end
end

-- ---- wasps ----

local function nest_of(self): (number?, vector?)
	local n = home_of[self.id]
	if n and nests[n] then
		return n, nests[n]
	end
	return nil, nil
end

function Wasp:spawned()
	self.side = world.random(0, 2 * math.pi)
	self.sting_in = world.random(0.5, 1.5)
	self.lost = 0
end

function Wasp:tick(dt: number)
	local d = danger()
	if not knobs.on or d.many == 0 or world.daylight() > 0.3 then
		home_of[self.id] = nil
		self:remove()
		return
	end
	local n, at = nest_of(self)
	if not n or not at then
		-- no nest: off and away
		self.lost += dt
		self:climb(1.5)
		self:wander(3)
		if self.lost > 3 then
			self:remove()
		end
		return
	end
	local target = by_id(angry[n])
	if target and vector.magnitude(target.position - at) > LEASH then
		target = nil
	end
	if not target then
		-- round the nest
		self.side += dt * 2.2
		local ring = at + vector.create(math.cos(self.side), 0, math.sin(self.side)) * 1.1
		self:climb(math.clamp((at.y + 0.3 + math.sin(self.side * 1.7) * 0.3 - self.position.y) * 2, -2, 2))
		self:walk_to(vector.create(ring.x, self.position.y, ring.z), 2.5)
		return
	end
	-- buzz round their head and sting
	local head = target.position + UP * 1.5
	self.side += dt * 3
	local near = head + vector.create(math.cos(self.side), 0, math.sin(self.side)) * 0.8
	self:climb(math.clamp((head.y - self.position.y) * 2.5, -3, 3))
	self:walk_to(vector.create(near.x, self.position.y, near.z), 4.5)
	self.sting_in -= dt
	if self.sting_in <= 0 and vector.magnitude(self.position - head) < 1.6 then
		self.sting_in = STING_EVERY * d.pace * world.random(0.8, 1.3)
		if knobs.sting > 0 and world.hurt(target, knobs.sting * d.hurt, { from = self.position }) then
			sound.play("sting", { at = self, volume = 0.7 })
		end
	end
end

function Wasp:hit(player, shot)
	local n = home_of[self.id]
	if n and world.pockets(player) ~= nil then
		angry[n] = player.id
	end
	home_of[self.id] = nil
	sound.play("pop", { at = self, pitch = 1.8, caption = "A duskwasp pops" })
	world.reward(player, 1)
	self:remove()
end

-- ---- where nests go ----

-- under the leaves near a place: the air under a leaf with room to hang
local function hanging(x: number, y0: number, z: number): vector?
	local fx, fz = math.floor(x) + 0.5, math.floor(z) + 0.5
	for y = math.floor(y0) + 3, math.floor(y0) + 16 do
		local at = vector.create(fx, y, fz)
		if LEAVES[world.block(at)] then
			local under = at - UP
			if world.block(under) == "Air" and world.block(under - UP) == "Air" then
				return vector.create(fx, y - 0.85, fz)
			end
			return nil
		end
	end
	return nil
end

-- Every few seconds at night: a nest near each player in survival in the
-- woods, if there's none near them yet.
world.every(5, function()
	if not knobs.on or not dark() then
		return
	end
	local d = danger()
	if d.many == 0 then
		return
	end
	local live = {}
	for _, id in world.creatures(Nest) do
		live[id] = true
	end
	local total = 0
	for id in nests do
		if live[id] then
			total += 1
		else
			break_up(id)
		end
	end
	for _, p in world.players() do
		-- the Long Dusk has creatures of its own
		if world.place(p.position) == "dusk" then
			continue
		end
		if total >= MOST then
			return
		end
		if world.pockets(p) ~= nil then
			local close = false
			for _, at in nests do
				if vector.magnitude(at - p.position) < SPACE then
					close = true
				end
			end
			if not close then
				for _ = 1, 6 do
					local a = world.random(0, 2 * math.pi)
					local r = world.random(NEAR, FAR)
					local at = hanging(p.position.x + math.cos(a) * r, p.position.y, p.position.z + math.sin(a) * r)
					if at and not world.find_light(at, CALM + 2) then
						local n = world.spawn(Nest, at)
						nests[n] = at
						total += 1
						for i = 1, math.max(1, math.floor(knobs.wasps * d.many + 0.5)) do
							local t = i / 6 * 2 * math.pi
							home_of[world.spawn(Wasp, at + vector.create(math.cos(t), 0.2, math.sin(t)))] = n
						end
						break
					end
				end
			end
		end
	end
end)

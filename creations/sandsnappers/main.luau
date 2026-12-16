--!strict
-- Sandsnappers: shelled snappers that swim under the sand of the deserts,
-- the badlands and the far beaches at night. One comes at anyone in
-- survival standing on the sand, as a hump with two eyes on stalks; close
-- by it bursts out (self:become), snaps its claws for a few seconds and
-- digs back down to come again. Under the sand, swords and fists glance
-- off it, but a shovel digs it out, dazed for a moment. Beat one and it
-- leaves its shell, which the Gloam's Moon bell takes. A light keeps them
-- off, and they go at sunrise. How many come and how hard they snap go by
-- the world's danger (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")
local ui = require("@potluck/ui@0.2")

local knobs = tweak {
	how_many = { 2, min = 0, max = 6, label = "How many come at you on the sand at night (0 for none)", order = 1 },
	snap = { 2.5, min = 0, max = 8, label = "How hard they snap", order = 2 },
	bops = { 18, min = 2, max = 48, label = "Bops to beat one by hand", order = 3 },
	shy = { 5, min = 2, max = 12, label = "How far they keep from a light", order = 4 },
	color = { "#d8b070", label = "Shell color", order = 5 },
}

local DANGER: { [string]: { many: number, hurt: number, fast: number } } = {
	peaceful = { many = 0, hurt = 0, fast = 0 },
	gentle = { many = 0.5, hurt = 0.5, fast = 2.2 },
	normal = { many = 1, hurt = 1, fast = 2.8 },
	hard = { many = 1.5, hurt = 1.5, fast = 3.4 },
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

local function shovel(held: string?): boolean
	return held ~= nil and string.find(string.lower(held), "shovel") ~= nil
end

local LANDS: { [string]: boolean } = { desert = true, badlands = true, beach = true }
local SANDY: { [string]: boolean } = { Sand = true, ["Red sand"] = true }
local LIGHTS: { [string]: boolean } = { Torch = true, Lantern = true, Candle = true, Brazier = true }

local SAND = "#e0c890"
local DARK = "#6a4824"
local EYE = "#fff8e0"
local PUPIL = "#1a1008"

local Hump = world.creature {
	name = "Sandsnapper (buried)",
	speed = 2.8,
	count = 0,
	home = "here",
	size = { 0.8, 0.4, 0.8 },
	behaviors = { wander = false },
	body = {
		{ "hump", size = { 0.9, 0.22, 0.9 }, at = { 0, 0.11, 0 }, color = SAND },
		{ "ridge", size = { 0.5, 0.12, 0.6 }, at = { 0, 0.26, 0.05 }, color = SAND },
		{ "stalk_left", size = { 0.05, 0.3, 0.05 }, at = { -0.12, 0.38, -0.3 }, color = knobs.color, head = true },
		{ "stalk_right", size = { 0.05, 0.3, 0.05 }, at = { 0.12, 0.38, -0.3 }, color = knobs.color, head = true },
		{ "eye_left", size = { 0.15, 0.15, 0.15 }, at = { -0.12, 0.58, -0.3 }, color = EYE, glow = true, head = true },
		{ "pupil_left", size = { 0.08, 0.09, 0.03 }, at = { -0.12, 0.58, -0.385 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.15, 0.15, 0.15 }, at = { 0.12, 0.58, -0.3 }, color = EYE, glow = true, head = true },
		{ "pupil_right", size = { 0.08, 0.09, 0.03 }, at = { 0.12, 0.58, -0.385 }, color = PUPIL, head = true },
	},
}

local Snapper = world.creature {
	name = "Sandsnapper",
	speed = 2.4,
	count = 0,
	home = "here",
	size = { 1.0, 0.7, 1.0 },
	behaviors = { wander = false },
	body = {
		{ "shell", size = { 0.8, 0.34, 0.9 }, at = { 0, 0.42, 0.05 }, color = knobs.color },
		{ "shell_top", size = { 0.56, 0.14, 0.64 }, at = { 0, 0.64, 0.08 }, color = "#e8c888" },
		{ "belly", size = { 0.66, 0.12, 0.76 }, at = { 0, 0.22, 0.05 }, color = DARK },
		{ "face", size = { 0.5, 0.22, 0.12 }, at = { 0, 0.4, -0.44 }, color = DARK, head = true },
		{ "stalk_left", size = { 0.05, 0.24, 0.05 }, at = { -0.13, 0.66, -0.4 }, color = knobs.color, head = true },
		{ "stalk_right", size = { 0.05, 0.24, 0.05 }, at = { 0.13, 0.66, -0.4 }, color = knobs.color, head = true },
		{ "eye_left", size = { 0.16, 0.16, 0.16 }, at = { -0.13, 0.84, -0.4 }, color = EYE, glow = true, head = true },
		{ "pupil_left", size = { 0.08, 0.09, 0.03 }, at = { -0.13, 0.84, -0.49 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.16, 0.16, 0.16 }, at = { 0.13, 0.84, -0.4 }, color = EYE, glow = true, head = true },
		{ "pupil_right", size = { 0.08, 0.09, 0.03 }, at = { 0.13, 0.84, -0.49 }, color = PUPIL, head = true },
		{ "claw_left", size = { 0.26, 0.2, 0.34 }, at = { -0.46, 0.34, -0.56 }, color = knobs.color, leg = true },
		{ "claw_right", size = { 0.26, 0.2, 0.34 }, at = { 0.46, 0.34, -0.56 }, color = knobs.color, leg = true },
		{ "pincer_left", size = { 0.08, 0.1, 0.18 }, at = { -0.38, 0.44, -0.78 }, color = DARK, leg = true },
		{ "pincer_right", size = { 0.08, 0.1, 0.18 }, at = { 0.38, 0.44, -0.78 }, color = DARK, leg = true },
		{ "leg_1", size = { 0.3, 0.06, 0.06 }, at = { -0.5, 0.18, -0.12 }, color = DARK, leg = true },
		{ "leg_2", size = { 0.3, 0.06, 0.06 }, at = { 0.5, 0.18, -0.12 }, color = DARK, leg = true },
		{ "leg_3", size = { 0.32, 0.06, 0.06 }, at = { -0.52, 0.18, 0.14 }, color = DARK, leg = true },
		{ "leg_4", size = { 0.32, 0.06, 0.06 }, at = { 0.52, 0.18, 0.14 }, color = DARK, leg = true },
		{ "leg_5", size = { 0.28, 0.06, 0.06 }, at = { -0.48, 0.18, 0.38 }, color = DARK, leg = true },
		{ "leg_6", size = { 0.28, 0.06, 0.06 }, at = { 0.48, 0.18, 0.38 }, color = DARK, leg = true },
		{ "tail_1", size = { 0.2, 0.16, 0.3 }, at = { 0, 0.4, 0.6 }, color = knobs.color },
		{ "tail_2", size = { 0.14, 0.26, 0.14 }, at = { 0, 0.6, 0.76 }, color = knobs.color },
		{ "sting", size = { 0.08, 0.12, 0.16 }, at = { 0, 0.78, 0.68 }, color = DARK },
	},
}

local MOST = 24 -- at once in the whole world
local NEAR, FAR = 9, 15 -- how far from a player they turn up
local CHASE = 20 -- they go after players this close
local LONELY = 40 -- and go with nobody this close
local BURST = 2.2 -- how close they come before bursting out
local OUT = 6 -- seconds out of the sand before digging down again
local SNAP_EVERY = 1.3
local DAZED = 2 -- seconds a shovel leaves one dazed
local UP = vector.create(0, 1, 0)

local where: { [number]: vector } = {}

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function dark(): boolean
	return world.daylight() < 0.15
end

local function on_sand(at: vector): boolean
	return SANDY[world.block(vector.create(at.x, at.y - 0.5, at.z))] == true
end

-- players in survival on the sand, out under the sky
local seen_at, seen = -1, {}
local function prey()
	local now = world.time()
	if now ~= seen_at then
		seen_at, seen = now, {}
		for _, p in world.players() do
			if world.pockets(p) ~= nil and on_sand(p.position) and p.position.y >= world.top(p.position.x, p.position.z) - 0.5 then
				table.insert(seen, p)
			end
		end
	end
	return seen
end

local function light_near(at: vector, within: number): vector?
	local lit = world.find_light(at, within)
	if lit then
		return lit
	end
	for _, p in world.players() do
		local held = world.held(p)
		if held and LIGHTS[held] and vector.magnitude(p.position - at) < within then
			return p.position
		end
	end
	return nil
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

local function find_prey(self)
	local best, best_d = nil, CHASE
	for _, p in prey() do
		local dist = vector.magnitude(p.position - self.position)
		if dist < best_d then
			best, best_d = p, dist
		end
	end
	return best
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

-- out of the sand, `wait` seconds before its first snap
local function burst(self, wait: number)
	self:stop()
	self:become(Snapper)
	self.out = OUT
	self.snap_in = wait
	sound.play("burst", { at = self, volume = 0.9 })
end

-- ---- under the sand ----

function Hump:spawned()
	self.look_in = 0
	self.rest = 0
	sound.play("hiss", { at = self, volume = 0.5 })
end

function Hump:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 or world.daylight() > 0.3 then
		gone(self)
		return
	end
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = world.random(0.5, 0.8)
		if not world.nearest_player(self.position, LONELY) then
			gone(self)
			return
		end
		local p = find_prey(self)
		self.prey = if p then p.id else nil
		self.light = light_near(self.position, knobs.shy)
		if world.random() < 0.12 then
			sound.play("hiss", { at = self, volume = 0.4 })
		end
	end
	if self.light then
		away_from(self, self.light, 4, d.fast)
		return
	end
	-- just dug down: off a little way first
	if (self.rest or 0) > 0 then
		self.rest -= dt
		return
	end
	local p = by_id(self.prey)
	if not p or not on_sand(self.position) then
		self:wander(1)
		return
	end
	if flat(self.position, p.position) < BURST and math.abs(self.position.y - p.position.y) < 1.5 then
		self:face(p.position)
		burst(self, 0.5)
		return
	end
	self:walk_to(p.position, d.fast)
end

function Hump:hit(player, shot)
	local held = if shot then nil else world.held(player)
	if shovel(held) then
		-- dug out, dazed
		burst(self, DAZED)
		self.bopped = (self.bopped or 0) + 2 * world.might(player)
		self:say("!")
		return
	end
	if shot then
		self.bopped = (self.bopped or 0) + shot.power * 0.5
	end
	sound.play("hiss", { at = self, volume = 0.6, pitch = 1.3, caption = "A blow glances off the sand" })
	if world.pockets(player) ~= nil and not shot then
		ui.show(player, "glance", "It's under the sand. A shovel would dig it out.", { at = "bottom" })
		world.after(3, function()
			ui.hide(player, "glance")
		end)
	end
end

-- ---- out of the sand ----

function Snapper:spawned()
	self.out = OUT
	self.snap_in = 0.5
	self.look_in = 0
end

function Snapper:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 then
		gone(self)
		return
	end
	self.out -= dt
	if self.out <= 0 or world.daylight() > 0.3 then
		-- back down, and off a little way before coming again
		self:become(Hump)
		self.rest = 2.5
		self.look_in = 0
		sound.play("burst", { at = self, volume = 0.5, pitch = 1.3, caption = "A sandsnapper digs down" })
		local p = by_id(self.prey)
		if p then
			away_from(self, p.position, 6, d.fast)
		end
		return
	end
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = 0.5
		local p = find_prey(self)
		self.prey = if p then p.id else nil
	end
	local p = by_id(self.prey)
	if not p then
		self:stop()
		return
	end
	self.snap_in -= dt
	if flat(self.position, p.position) < 1.7 and math.abs(self.position.y - p.position.y) < 1.5 then
		self:stop()
		self:face(p.position)
		if self.snap_in <= 0 then
			self.snap_in = SNAP_EVERY
			if knobs.snap > 0 and world.hurt(p, knobs.snap * d.hurt, { from = self.position }) then
				sound.play("snap", { at = self, volume = 0.9 })
			end
		end
	elseif self.snap_in <= 0 then
		self:walk_to(p.position, d.fast * 0.8)
	end
end

function Snapper:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if self.bopped < knobs.bops then
		sound.play("snap", { at = self, volume = 0.6, pitch = 0.8 })
		self:hop(0.4)
		self.snap_in = math.max(self.snap_in or 0, 0.8)
		return
	end
	sound.play("crack", { at = self, pitch = 1.3, caption = "A sandsnapper is beaten" })
	world.give(player, "Snapper shell", 1)
	world.reward(player, 6)
	gone(self)
	if world.item("Moon bell") ~= nil and world.pockets(player) ~= nil then
		ui.show(player, "find", "A snapper shell. A Moon bell takes one.", { at = "bottom" })
		world.after(4, function()
			ui.hide(player, "find")
		end)
	end
end

-- on top of the sand, out of the light
local function sand_at(x: number, z: number): vector?
	local top = world.top(x, z)
	local at = vector.create(math.floor(x) + 0.5, top, math.floor(z) + 0.5)
	if not SANDY[world.block(at)] or world.block(at + UP) ~= "Air" then
		return nil
	end
	local over = vector.create(at.x, top + 1.02, at.z)
	if light_near(over, knobs.shy + 2) then
		return nil
	end
	return over
end

-- Every few seconds at night: one more near each player on the sand of the
-- deserts, the badlands and the beaches past the island.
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
	for _, id in world.creatures(Hump) do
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
		if total >= MOST then
			return
		end
		if LANDS[world.biome(p.position)] and not light_near(p.position, knobs.shy) then
			local near = 0
			for _, at in where do
				if vector.magnitude(at - p.position) < CHASE + 4 then
					near += 1
				end
			end
			if near < want then
				for _ = 1, 4 do
					local a = world.random(0, 2 * math.pi)
					local r = world.random(NEAR, FAR)
					local at = sand_at(p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r)
					if at then
						where[world.spawn(Hump, at)] = at
						total += 1
						break
					end
				end
			end
		end
	end
end)

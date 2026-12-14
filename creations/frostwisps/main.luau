--!strict
-- Frostwisps: little drifting spirits of frost that come out on cold
-- nights (the snowfields, the pine woods and the mountains, or anywhere
-- there's snow or ice underfoot), wherever someone in survival is out under
-- the sky away from any light. They circle a player, then dart in for a
-- chilly touch: it stings, and for a while that player heals slowly
-- (world.healing). A torch, lantern or campfire, put down or in hand,
-- keeps them off, and they melt at sunrise. They're brittle: two bops pop
-- one, and it leaves a frost shard, which the Gloam's Moon bell takes. How
-- many come and how hard they chill go by the world's danger
-- (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")
local ui = require("@potluck/ui@0.2")

local knobs = tweak {
	how_many = { 3, min = 0, max = 8, label = "How many come near you on a cold night (0 for none)", order = 1 },
	touch = { 1.5, min = 0, max = 6, label = "How hard a touch stings", order = 2 },
	chill = { 8, min = 0, max = 30, label = "Seconds a touch keeps you from healing well", order = 3 },
	bops = { 2, min = 1, max = 8, label = "Bops to pop one by hand", order = 4 },
	shy = { 5, min = 2, max = 12, label = "How far they keep from a light", order = 5 },
	color = { "#bfe8ff", label = "Frost color", order = 6 },
}

local DANGER: { [string]: { many: number, hurt: number, pace: number } } = {
	peaceful = { many = 0, hurt = 0, pace = 0 },
	gentle = { many = 0.5, hurt = 0.5, pace = 1.4 },
	normal = { many = 1, hurt = 1, pace = 1 },
	hard = { many = 1.5, hurt = 1.5, pace = 0.75 },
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

-- where they come: these lands, or anywhere with snow or ice underfoot
local COLD: { [string]: boolean } = { snowfield = true, pinewood = true, mountain = true }
local ICY: { [string]: boolean } = { Snow = true, Ice = true }
-- lights in hand that keep them off
local LIGHTS: { [string]: boolean } = { Torch = true, Lantern = true, Candle = true, Brazier = true }

local ICE = "#e8f8ff"
local EYE = "#f4fbff"
local PUPIL = "#16304a"

local Wisp = world.creature {
	name = "Frostwisp",
	speed = 3,
	count = 0,
	home = "here",
	flies = true,
	size = { 0.6, 0.8, 0.6 },
	behaviors = { wander = false },
	body = {
		{ "core", size = { 0.46, 0.46, 0.4 }, at = { 0, 0.42, 0 }, color = knobs.color, glow = true },
		{ "crown_1", size = { 0.08, 0.24, 0.08 }, at = { 0, 0.76, 0.02 }, color = ICE, glow = true, head = true },
		{ "crown_2", size = { 0.07, 0.18, 0.07 }, at = { -0.16, 0.7, 0.04 }, color = ICE, head = true },
		{ "crown_3", size = { 0.07, 0.18, 0.07 }, at = { 0.16, 0.7, 0.04 }, color = ICE, head = true },
		{ "eye_left", size = { 0.15, 0.17, 0.03 }, at = { -0.1, 0.48, -0.21 }, color = EYE, glow = true, head = true },
		{ "pupil_left", size = { 0.08, 0.1, 0.03 }, at = { -0.09, 0.46, -0.235 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.15, 0.17, 0.03 }, at = { 0.1, 0.48, -0.21 }, color = EYE, glow = true, head = true },
		{ "pupil_right", size = { 0.08, 0.1, 0.03 }, at = { 0.09, 0.46, -0.235 }, color = PUPIL, head = true },
		{ "mouth", size = { 0.1, 0.03, 0.03 }, at = { 0, 0.32, -0.21 }, color = PUPIL, head = true },
		{ "shard_left", size = { 0.22, 0.06, 0.06 }, at = { -0.3, 0.42, 0.02 }, color = ICE, leg = true },
		{ "shard_right", size = { 0.22, 0.06, 0.06 }, at = { 0.3, 0.42, 0.02 }, color = ICE, leg = true },
		{ "tail_1", size = { 0.24, 0.12, 0.24 }, at = { 0, 0.16, 0.06 }, color = knobs.color },
		{ "tail_2", size = { 0.12, 0.1, 0.12 }, at = { 0, 0.04, 0.12 }, color = ICE },
	},
}

local MOST = 24 -- at once in the whole world
local NEAR, FAR = 8, 14 -- how far from a player they turn up
local CHASE = 20 -- they go after players this close
local LONELY = 36 -- and melt away with nobody this close
local RING = 2.6 -- how far off they circle
local UP = vector.create(0, 1, 0)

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

local function cold(at: vector): boolean
	if COLD[world.biome(at)] then
		return true
	end
	return ICY[world.block(vector.create(at.x, at.y - 0.5, at.z))] == true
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

-- a light near a place: put down, or in the hand of a player near it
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

-- ---- the chill ----

-- when each chilled player warms up again, by id
local chilled: { [number]: number } = {}
local told: { [number]: boolean } = {}

local function chill(p, seconds: number)
	if seconds <= 0 then
		return
	end
	local was = chilled[p.id]
	chilled[p.id] = math.max(was or 0, world.time() + seconds)
	world.healing(p, 0.25)
	if not was and not told[p.id] then
		told[p.id] = true
		ui.show(p, "chill", "You're chilled: you heal slowly for a while.", { at = "bottom" })
		world.after(4, function()
			ui.hide(p, "chill")
		end)
	end
end

world.every(0.5, function()
	local now = world.time()
	for _, p in world.players() do
		local until_ = chilled[p.id]
		if until_ and now >= until_ then
			chilled[p.id] = nil
			world.healing(p, 1)
		end
	end
end)

world.on("player_left", function(p)
	chilled[p.id] = nil
	told[p.id] = nil
end)

-- ---- frostwisps ----

local function gone(self)
	where[self.id] = nil
	self:remove()
end

function Wisp:spawned()
	self.side = world.random(0, 2 * math.pi)
	self.dart_in = world.random(2, 4)
	self.look_in = 0
	sound.play("tinkle", { at = self, volume = 0.5 })
end

function Wisp:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 then
		gone(self)
		return
	end
	-- melts at sunrise
	if world.daylight() > 0.3 then
		sound.play("tinkle", { at = self, volume = 0.4, pitch = 0.7, caption = "A frostwisp melts" })
		gone(self)
		return
	end
	if (self.back_off or 0) > 0 then
		self.back_off -= dt
		return
	end
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = world.random(0.5, 0.8)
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
		self.warm = light_near(self.position, knobs.shy)
		if world.random() < 0.08 then
			sound.play("tinkle", { at = self, volume = 0.35 })
		end
	end
	-- keeps off a light
	if self.warm then
		local away = self.position - self.warm
		local len = math.max(vector.magnitude(away), 0.1)
		self:climb(0.5)
		self:walk_to(self.position + vector.create(away.x / len, 0, away.z / len) * 4, 3)
		return
	end
	local p = nil
	for _, q in prey() do
		if q.id == self.prey then
			p = q
		end
	end
	if not p then
		self:climb(0)
		self:wander(1.2)
		return
	end
	local head = p.position.y + 1.4
	self.dart_in -= dt
	if self.dart_in > 0 then
		-- circle at a distance, a little over their head
		self:climb(math.clamp((head + 0.6 - self.position.y) * 1.2, -2.5, 2.5))
		self.side += dt * 0.7
		local ring = p.position + vector.create(math.cos(self.side), 0, math.sin(self.side)) * RING
		self:walk_to(vector.create(ring.x, self.position.y, ring.z), if flat(self.position, p.position) > RING + 3 then 3.6 else 2.2)
		self:face(p.position)
		return
	end
	-- darting in
	self:climb(math.clamp((head - self.position.y) * 2, -3, 3))
	self:walk_to(p.position, 4.5)
	if flat(self.position, p.position) < 1.1 and math.abs(self.position.y - head) < 1.4 then
		self.dart_in = 3.2 * d.pace * world.random(0.8, 1.3)
		if knobs.touch > 0 and world.hurt(p, knobs.touch * d.hurt, { from = self.position }) then
			sound.play("chill", { at = self, volume = 0.8 })
			chill(p, knobs.chill * d.hurt)
		end
		self.back_off = 0.6
	elseif self.dart_in < -2.5 then
		-- couldn't reach them: circle again
		self.dart_in = 1.5
	end
end

function Wisp:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if self.bopped < knobs.bops then
		local away = self.position - player.position
		self:walk_to(self.position + vector.normalize(vector.create(away.x, 0, away.z) + vector.create(0.01, 0, 0)) * 3, 4)
		self:climb(1.2)
		self.back_off = 0.8
		self.dart_in = math.max(self.dart_in or 0, 1.5)
		sound.play("tinkle", { at = self, volume = 0.7, pitch = 1.4 })
		return
	end
	sound.play("shatter", { at = self, pitch = 1.5, caption = "A frostwisp pops" })
	world.give(player, "Frost shard", math.floor(world.random(1, 2.999)))
	world.reward(player, 4)
	gone(self)
	if world.item("Moon bell") ~= nil and world.pockets(player) ~= nil then
		ui.show(player, "find", "A frost shard. A Moon bell takes one.", { at = "bottom" })
		world.after(4, function()
			ui.hide(player, "find")
		end)
	end
end

-- open air a few blocks over the ground, out of the light
local function air(x: number, z: number): vector?
	local top = world.top(x, z)
	local at = vector.create(math.floor(x) + 0.5, top + world.random(2.5, 4), math.floor(z) + 0.5)
	if world.block(at) ~= "Air" or world.block(at + UP) ~= "Air" then
		return nil
	end
	if light_near(at, knobs.shy + 2) then
		return nil
	end
	return at
end

-- Every few seconds on a dark night: one more near each player out in the
-- cold in survival, with fewer near them than the knob and the danger say.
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
	for _, id in world.creatures(Wisp) do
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
		if cold(p.position) and not light_near(p.position, knobs.shy) then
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
					local at = air(p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r)
					if at then
						where[world.spawn(Wisp, at)] = at
						total += 1
						break
					end
				end
			end
		end
	end
end)

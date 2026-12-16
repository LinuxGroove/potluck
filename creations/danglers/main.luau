--!strict
-- Danglers: things that hang from the ceilings of deep caves on a thread,
-- with a little glowing lure under them. Down in the caves (well under the
-- ground, below y = -10) and away from any light, one creeps along the
-- rock toward anyone in survival, and when they walk under it, it drops on
-- them, bites and climbs back up its thread. Bop it while it's down (or
-- shoot it up there) and beat it, and it leaves its lure, which the Gloam's
-- Moon bell takes, and sometimes silk. A light near it keeps it from
-- dropping. How many hang about and how hard they bite go by the world's
-- danger (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")
local ui = require("@potluck/ui@0.2")

local knobs = tweak {
	how_many = { 2, min = 0, max = 6, label = "How many hang near you in deep caves (0 for none)", order = 1 },
	bite = { 3, min = 0, max = 8, label = "How hard they bite", order = 2 },
	bops = { 14, min = 1, max = 36, label = "Bops to beat one by hand", order = 3 },
	shy = { 4, min = 2, max = 12, label = "How far a light keeps them from dropping", order = 4 },
	lure = { "#80e8d8", label = "Lure color", order = 5 },
}

local DANGER: { [string]: { many: number, hurt: number } } = {
	peaceful = { many = 0, hurt = 0 },
	gentle = { many = 0.5, hurt = 0.5 },
	normal = { many = 1, hurt = 1 },
	hard = { many = 1.5, hurt = 1.5 },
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

local LIGHTS: { [string]: boolean } = { Torch = true, Lantern = true, Candle = true, Brazier = true }

local HIDE = "#3a3048"
local DARK = "#221c2c"
local EYE = "#f0fff8"
local PUPIL = "#120e18"

local Dangler = world.creature {
	name = "Dangler",
	speed = 1,
	count = 0,
	home = "here",
	flies = true,
	size = { 0.6, 1.2, 0.6 },
	behaviors = { wander = false },
	body = {
		{ "thread", size = { 0.03, 0.4, 0.03 }, at = { 0, 1.22, 0 }, color = "#c8c0d0" },
		{ "body", size = { 0.5, 0.46, 0.5 }, at = { 0, 0.82, 0.02 }, color = HIDE },
		{ "spots", size = { 0.52, 0.1, 0.4 }, at = { 0, 0.9, 0.04 }, color = DARK },
		{ "head", size = { 0.44, 0.34, 0.4 }, at = { 0, 0.44, -0.02 }, color = HIDE, head = true },
		{ "eye_left", size = { 0.15, 0.16, 0.03 }, at = { -0.1, 0.48, -0.23 }, color = EYE, glow = true, head = true },
		{ "pupil_left", size = { 0.08, 0.09, 0.03 }, at = { -0.09, 0.47, -0.25 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.15, 0.16, 0.03 }, at = { 0.1, 0.48, -0.23 }, color = EYE, glow = true, head = true },
		{ "pupil_right", size = { 0.08, 0.09, 0.03 }, at = { 0.09, 0.47, -0.25 }, color = PUPIL, head = true },
		{ "fangs", size = { 0.2, 0.06, 0.03 }, at = { 0, 0.32, -0.23 }, color = "#e8e0d0", head = true },
		{ "leg_1", size = { 0.06, 0.44, 0.06 }, at = { -0.32, 0.86, -0.18 }, color = DARK, leg = true },
		{ "leg_2", size = { 0.06, 0.44, 0.06 }, at = { 0.32, 0.86, -0.18 }, color = DARK, leg = true },
		{ "leg_3", size = { 0.06, 0.44, 0.06 }, at = { -0.32, 0.86, 0.2 }, color = DARK, leg = true },
		{ "leg_4", size = { 0.06, 0.44, 0.06 }, at = { 0.32, 0.86, 0.2 }, color = DARK, leg = true },
		{ "stalk", size = { 0.03, 0.2, 0.03 }, at = { 0, 0.18, -0.16 }, color = DARK, head = true },
		{ "bulb", size = { 0.13, 0.13, 0.13 }, at = { 0, 0.06, -0.16 }, color = knobs.lure, glow = true, head = true },
	},
}

local MOST = 24 -- at once in the whole world
local DEEP = -10 -- only below this
local ROCK = 8 -- with this much ground over them
local NEAR, FAR = 6, 14 -- how far from a player they turn up
local CREEP = 12 -- they creep toward players this close
local LONELY = 40 -- and go with nobody this close
local UNDER = 1.6 -- how close under it sets one off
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

local function deep(at: vector): boolean
	return at.y < DEEP and at.y < world.top(at.x, at.z) - ROCK
end

local seen_at, seen = -1, {}
local function prey()
	local now = world.time()
	if now ~= seen_at then
		seen_at, seen = now, {}
		for _, p in world.players() do
			if world.pockets(p) ~= nil and deep(p.position) then
				table.insert(seen, p)
			end
		end
	end
	return seen
end

local function light_near(at: vector, within: number): boolean
	if world.find_light(at, within) then
		return true
	end
	for _, p in world.players() do
		local held = world.held(p)
		if held and LIGHTS[held] and vector.magnitude(p.position - at) < within then
			return true
		end
	end
	return false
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

local function gone(self)
	where[self.id] = nil
	self:remove()
end

-- where it hangs at a place: its feet a body's height under the rock, or
-- nil if there's no rock over it to hang from
local function hang_at(x: number, y: number, z: number): number?
	local fx, fz = math.floor(x) + 0.5, math.floor(z) + 0.5
	for dy = 0, 4 do
		local at = vector.create(fx, math.floor(y) + dy, fz)
		if world.block(at) ~= "Air" then
			return nil
		end
		if solid(at + UP) then
			return at.y + 1 - 1.3
		end
	end
	return nil
end

function Dangler:spawned()
	self.state = "hang"
	self.top = self.position.y
	self.look_in = 0
	self.wait = 0
end

local function drop(self, p)
	self.state = "drop"
	self.prey = p.id
	self.bit = false
	self.wait = 0
	sound.play("drop", { at = self, volume = 0.9 })
end

function Dangler:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 then
		gone(self)
		return
	end
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = world.random(0.4, 0.6)
		if not world.nearest_player(self.position, LONELY) then
			gone(self)
			return
		end
		self.lit = light_near(self.position, knobs.shy)
		if world.random() < 0.05 then
			sound.play("tick", { at = self, volume = 0.4 })
		end
	end
	if self.state == "drop" then
		local p = by_id(self.prey)
		self:stop()
		if not p then
			self.state = "climb"
			return
		end
		local head = p.position.y + 1.4
		if not self.bit and self.position.y > head and not self:on_ground() then
			self:climb(-4)
			return
		end
		self:climb(0)
		if not self.bit then
			self.bit = true
			if flat(self.position, p.position) < 1.6 and math.abs(self.position.y - head) < 2 and knobs.bite > 0 then
				if world.hurt(p, knobs.bite * d.hurt, { from = self.position }) then
					sound.play("nip", { at = self, volume = 0.9 })
				end
			end
		end
		self.wait += dt
		if self.wait > 1 then
			self.state = "climb"
		end
		return
	end
	if self.state == "climb" then
		if self.position.y < self.top - 0.1 then
			self:climb(2.5)
			return
		end
		self:climb(0)
		self.state = "hang"
		return
	end
	-- hanging: hold its place under the rock
	self:climb(math.clamp((self.top - self.position.y) * 2, -1, 1))
	if self.lit then
		self:stop()
		return
	end
	local best, best_d = nil, CREEP
	for _, p in prey() do
		local dist = flat(self.position, p.position)
		if dist < best_d and p.position.y < self.top and self.top - p.position.y < 8 then
			best, best_d = p, dist
		end
	end
	if not best then
		self:stop()
		return
	end
	if best_d < UNDER then
		drop(self, best)
		return
	end
	-- creep along the rock toward them, where there's rock to hang from
	local to = best.position - self.position
	local step = self.position + vector.normalize(vector.create(to.x, 0, to.z) + vector.create(0.001, 0, 0)) * 0.8
	local top = hang_at(step.x, self.top, step.z)
	if top and math.abs(top - self.top) < 1.1 then
		self.top = top
		self:walk_to(vector.create(step.x, self.position.y, step.z), 1)
	else
		self:stop()
	end
end

function Dangler:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if self.bopped < knobs.bops then
		sound.play("tick", { at = self, volume = 0.8, pitch = 1.3 })
		-- poked while it hangs: it comes down at whoever did it
		if self.state == "hang" and world.pockets(player) ~= nil then
			drop(self, player)
		end
		return
	end
	sound.play("pop", { at = self, pitch = 0.6, caption = "A dangler is beaten" })
	world.give(player, "Dangler lure", 1)
	if world.random() < 0.5 then
		world.give(player, "Silk", 1)
	end
	world.reward(player, 5)
	gone(self)
	if world.item("Moon bell") ~= nil and world.pockets(player) ~= nil then
		ui.show(player, "find", "A dangler lure. A Moon bell takes one.", { at = "bottom" })
		world.after(4, function()
			ui.hide(player, "find")
		end)
	end
end

-- Every few seconds: one more near each player deep in a cave in survival
-- and out of the light, with fewer near them than the knob and the danger
-- say: on the ceiling, with room under it to drop.
world.every(4, function()
	local d = danger()
	local want = math.floor(knobs.how_many * d.many + 0.5)
	if want < 1 then
		return
	end
	local live = {}
	for _, id in world.creatures(Dangler) do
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
		local near = 0
		for _, at in where do
			if vector.magnitude(at - p.position) < CREEP + 6 then
				near += 1
			end
		end
		if near < want and not light_near(p.position, knobs.shy + 2) then
			for _ = 1, 5 do
				local a = world.random(0, 2 * math.pi)
				local r = world.random(NEAR, FAR)
				local x, z = math.floor(p.position.x + math.cos(a) * r) + 0.5, math.floor(p.position.z + math.sin(a) * r) + 0.5
				local top = hang_at(x, p.position.y + 1, z)
				if top and top > p.position.y + 1.5 then
					local at = vector.create(x, top, z)
					if not light_near(at, knobs.shy + 1) then
						where[world.spawn(Dangler, at)] = at
						total += 1
						break
					end
				end
			end
		end
	end
end)

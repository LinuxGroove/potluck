--!strict
-- Fenlures: soft lights that bob over the marshes at night. One drifts
-- just ahead of anyone in survival who comes after it (a little slower
-- than they walk, so they catch up), and when they're close a mossy head
-- with a mouthful of teeth rises under the light (self:become) and bites,
-- then it closes and slips off to lure again. Bop or shoot the light and
-- it opens up in surprise; beat it and it leaves its fen glow, which the
-- Gloam's Moon bell takes. Its light is a real light (a part's `light`), so
-- other night creatures keep away from it. How many come and how hard they
-- bite go by the world's danger (world.danger): none on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")
local ui = require("@potluck/ui@0.2")

local knobs = tweak {
	how_many = { 2, min = 0, max = 5, label = "How many bob near you in the marsh at night (0 for none)", order = 1 },
	bite = { 3, min = 0, max = 8, label = "How hard they bite", order = 2 },
	bops = { 14, min = 1, max = 36, label = "Bops to beat one by hand", order = 3 },
	glow = { "#d8f070", label = "Light color", order = 4 },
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

local MOSS = "#3a5a28"
local DARK = "#1e2a14"
local EYE = "#f4ffd8"
local PUPIL = "#101808"
local TOOTH = "#ece4c8"

local Lure = world.creature {
	name = "Fenlure",
	speed = 1.4,
	count = 0,
	home = "here",
	flies = true,
	size = { 0.5, 0.6, 0.5 },
	behaviors = { wander = false },
	body = {
		{ "light", size = { 0.34, 0.34, 0.34 }, at = { 0, 0.3, 0 }, color = knobs.glow, glow = true, light = 0.5 },
		{ "halo_1", size = { 0.12, 0.12, 0.12 }, at = { 0.24, 0.42, 0.06 }, color = knobs.glow, glow = true },
		{ "halo_2", size = { 0.1, 0.1, 0.1 }, at = { -0.22, 0.2, -0.04 }, color = knobs.glow, glow = true },
		{ "stalk", size = { 0.04, 0.2, 0.04 }, at = { 0, 0.04, 0 }, color = DARK },
	},
}

local Open = world.creature {
	name = "Fenlure (open)",
	speed = 1.6,
	count = 0,
	home = "here",
	flies = true,
	size = { 1.0, 1.4, 1.0 },
	behaviors = { wander = false },
	body = {
		{ "light", size = { 0.34, 0.34, 0.34 }, at = { 0, 1.9, -0.3 }, color = knobs.glow, glow = true, light = 0.5, head = true },
		{ "stalk", size = { 0.05, 0.5, 0.05 }, at = { 0, 1.5, -0.18 }, color = DARK, head = true },
		{ "head", size = { 1.0, 0.9, 0.9 }, at = { 0, 0.75, 0 }, color = MOSS, head = true },
		{ "brow", size = { 0.9, 0.14, 0.2 }, at = { 0, 1.14, -0.4 }, color = DARK, head = true },
		{ "eye_left", size = { 0.24, 0.24, 0.04 }, at = { -0.22, 0.96, -0.46 }, color = EYE, glow = true, head = true },
		{ "pupil_left", size = { 0.12, 0.14, 0.03 }, at = { -0.2, 0.94, -0.49 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.24, 0.24, 0.04 }, at = { 0.22, 0.96, -0.46 }, color = EYE, glow = true, head = true },
		{ "pupil_right", size = { 0.12, 0.14, 0.03 }, at = { 0.2, 0.94, -0.49 }, color = PUPIL, head = true },
		{ "mouth", size = { 0.8, 0.3, 0.04 }, at = { 0, 0.5, -0.46 }, color = "#2a0e0a", head = true },
		{ "tooth_1", size = { 0.07, 0.12, 0.03 }, at = { -0.3, 0.6, -0.48 }, color = TOOTH, head = true },
		{ "tooth_2", size = { 0.07, 0.12, 0.03 }, at = { -0.1, 0.6, -0.48 }, color = TOOTH, head = true },
		{ "tooth_3", size = { 0.07, 0.12, 0.03 }, at = { 0.1, 0.6, -0.48 }, color = TOOTH, head = true },
		{ "tooth_4", size = { 0.07, 0.12, 0.03 }, at = { 0.3, 0.6, -0.48 }, color = TOOTH, head = true },
		{ "tooth_5", size = { 0.07, 0.1, 0.03 }, at = { -0.2, 0.4, -0.48 }, color = TOOTH, head = true },
		{ "tooth_6", size = { 0.07, 0.1, 0.03 }, at = { 0.2, 0.4, -0.48 }, color = TOOTH, head = true },
		{ "weed_1", size = { 0.08, 0.4, 0.08 }, at = { -0.4, 0.3, 0.3 }, color = "#5a7a30", leg = true },
		{ "weed_2", size = { 0.08, 0.36, 0.08 }, at = { 0.42, 0.28, 0.2 }, color = "#5a7a30", leg = true },
		{ "weed_3", size = { 0.08, 0.3, 0.08 }, at = { 0.1, 0.24, 0.42 }, color = "#5a7a30", leg = true },
	},
}

local MOST = 12 -- at once in the whole world
local NEAR, FAR = 10, 18 -- how far from a player they turn up
local LURE = 18 -- they lure players this close
local LONELY = 40 -- and go with nobody this close
local KEEP = 6 -- how far ahead they drift
local CLOSE = 2.6 -- and how close before they open
local OPEN = 4 -- seconds it stays open
local BITE_EVERY = 1.4
local HOVER = 1.2 -- over the ground or the water
local UP = vector.create(0, 1, 0)

local where: { [number]: vector } = {}

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function dark(): boolean
	return world.daylight() < 0.15
end

-- the top of the ground or the water at a place
local function surface(x: number, z: number): number
	local y = world.top(x, z) + 1
	for _ = 1, 8 do
		if world.block(vector.create(x, y, z)) ~= "Water" then
			break
		end
		y += 1
	end
	return y
end

local seen_at, seen = -1, {}
local function prey()
	local now = world.time()
	if now ~= seen_at then
		seen_at, seen = now, {}
		for _, p in world.players() do
			if world.pockets(p) ~= nil and p.position.y >= world.top(p.position.x, p.position.z) - 0.5 then
				table.insert(seen, p)
			end
		end
	end
	return seen
end

local function nearest(at: vector, within: number)
	local best, best_d = nil, within
	for _, p in prey() do
		local d = vector.magnitude(p.position - at)
		if d < best_d then
			best, best_d = p, d
		end
	end
	return best
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

local function hover(self, over: number)
	local want = surface(self.position.x, self.position.z) + over + math.sin(world.time() * 1.6 + self.id) * 0.15
	self:climb(math.clamp((want - self.position.y) * 1.5, -2, 2))
end

local function opens(self, wait: number)
	self:stop()
	self:become(Open)
	self.open = OPEN
	self.bite_in = wait
	sound.play("rise", { at = self, volume = 0.9 })
end

-- ---- the light ----

function Lure:spawned()
	self.look_in = 0
	sound.play("hum", { at = self, volume = 0.4 })
end

function Lure:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 or world.daylight() > 0.3 then
		gone(self)
		return
	end
	hover(self, HOVER)
	if (self.rest or 0) > 0 then
		self.rest -= dt
		return
	end
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = world.random(0.4, 0.7)
		if not world.nearest_player(self.position, LONELY) then
			gone(self)
			return
		end
		local p = nearest(self.position, LURE)
		self.prey = if p then p.id else nil
		if world.random() < 0.06 then
			sound.play("hum", { at = self, volume = 0.3 })
		end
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
	local dist = flat(self.position, p.position)
	if dist < CLOSE then
		self:face(p.position)
		opens(self, 0.6)
	elseif dist < KEEP then
		-- drift away, a little slower than they walk
		local away = vector.create(self.position.x - p.position.x, 0, self.position.z - p.position.z) / math.max(dist, 0.1)
		local side = vector.create(-away.z, 0, away.x) * math.sin(world.time() * 0.5 + self.id)
		self:walk_to(self.position + (away + side * 0.5) * 3, 1.4)
	else
		self:stop()
		self:face(p.position)
	end
end

-- beaten: it goes out, and leaves its glow
local function beaten(self, player)
	sound.play("pop", { at = self, pitch = 0.7, caption = "A fenlure goes out" })
	world.give(player, "Fen glow", 1)
	world.reward(player, 5)
	gone(self)
	if world.item("Moon bell") ~= nil and world.pockets(player) ~= nil then
		ui.show(player, "find", "Fen glow. A Moon bell takes one.", { at = "bottom" })
		world.after(4, function()
			ui.hide(player, "find")
		end)
	end
end

local function bop_of(player, shot): number
	return if shot then shot.power * 1.5 else bops(world.held(player)) * world.might(player)
end

function Lure:hit(player, shot)
	self.bopped = (self.bopped or 0) + bop_of(player, shot)
	if self.bopped >= knobs.bops then
		beaten(self, player)
		return
	end
	-- surprised: it opens up
	opens(self, 0.8)
end

-- ---- open ----

function Open:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 then
		gone(self)
		return
	end
	hover(self, 0)
	self.open -= dt
	if self.open <= 0 or world.daylight() > 0.3 then
		-- closes and slips off to lure again
		self:become(Lure)
		self.rest = 2
		self.look_in = 0
		local p = nearest(self.position, LURE)
		if p then
			local away = vector.create(self.position.x - p.position.x, 0, self.position.z - p.position.z)
			self:walk_to(self.position + vector.normalize(away + vector.create(0.01, 0, 0)) * 6, 3)
		end
		return
	end
	local p = nearest(self.position, LURE)
	if not p then
		self:stop()
		return
	end
	self:face(p.position)
	self.bite_in -= dt
	if flat(self.position, p.position) < 2 then
		self:stop()
		if self.bite_in <= 0 then
			self.bite_in = BITE_EVERY
			if knobs.bite > 0 and world.hurt(p, knobs.bite * d.hurt, { from = self.position }) then
				sound.play("chomp", { at = self, volume = 0.9 })
			end
		end
	else
		self:walk_to(p.position, 1.6)
	end
end

function Open:hit(player, shot)
	self.bopped = (self.bopped or 0) + bop_of(player, shot)
	if self.bopped >= knobs.bops then
		beaten(self, player)
		return
	end
	sound.play("chomp", { at = self, volume = 0.6, pitch = 0.7 })
	self.bite_in = math.max(self.bite_in or 0, 0.6)
end

-- Every few seconds at night: one more near each player out in the marsh in
-- survival, with fewer near them than the knob and the danger say.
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
	for _, id in world.creatures(Lure) do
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
		local land = world.biome(p.position)
		if land == "marsh" or land == "swamp" then
			local near = 0
			for _, at in where do
				if vector.magnitude(at - p.position) < LURE + 4 then
					near += 1
				end
			end
			if near < want then
				for _ = 1, 4 do
					local a = world.random(0, 2 * math.pi)
					local r = world.random(NEAR, FAR)
					local x, z = math.floor(p.position.x + math.cos(a) * r) + 0.5, math.floor(p.position.z + math.sin(a) * r) + 0.5
					local at = vector.create(x, surface(x, z) + HOVER, z)
					if world.block(at) == "Air" and world.block(at + UP) == "Air" then
						where[world.spawn(Lure, at)] = at
						total += 1
						break
					end
				end
			end
		end
	end
end)

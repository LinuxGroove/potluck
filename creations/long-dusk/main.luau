--!strict
-- The Long Dusk: a land far past the wild where the sun never moves, in a
-- band of the world nobody can walk to (world.place calls it "dusk").
-- West to east it runs from the Glare, salt flats and mesas under a high
-- sun, through the Gold, copper-leaved duskwood at the golden hour, and the
-- Gloaming, to the Long Night, frozen under the stars.
--
-- A Dusk mirror (glass, gold and crystal, at the Workbench) is the way
-- there. Use one at home and it clouds over, and you step through
-- (world.send) into the Gold, where this creation builds a mirror on a
-- dais of duskstone bricks for the way back. Using that one takes you to
-- the mirror you came through. A mirror put down in the Long Dusk takes
-- you to the Green. Each pair of mirrors is kept with @potluck/store.
--
-- Why go: sunstone under the Glare's salt (a moonsilver pickaxe breaks it),
-- starglass in the Long Night (an iron one), ember fruit hanging under the
-- duskwood, and evensteel, made of moonsilver, sunstone and starglass, for
-- the best tools and armor there are: an evensteel pickaxe is the only
-- thing that breaks nightglass. Glints lie still on the salt and dart out
-- to bite; hushers drift in the Long Night's dark and keep off light; and
-- lanternbacks graze in the Gold with a lamp on their backs, and follow
-- whoever holds ember fruit, so one led into the night keeps hushers off.
-- No glints or hushers on a Peaceful world.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	glints = { 3, min = 0, max = 8, label = "Glints near you on the salt (0 for none)", order = 1 },
	hushers = { 2, min = 0, max = 6, label = "Hushers near you in the Long Night (0 for none)", order = 2 },
	lanternbacks = { 3, min = 0, max = 8, label = "Lanternbacks grazing near you in the Gold", order = 3 },
	bite = { 2, min = 0, max = 8, label = "How hard a glint bites", order = 4 },
	touch = { 3, min = 0, max = 8, label = "How hard a husher's touch hurts", order = 5 },
	shy = { 6, min = 2, max = 12, label = "How far hushers keep from a light", order = 6 },
	glow = { 0.7, min = 0.1, max = 1, label = "How brightly a lanternback's lamp glows", order = 7 },
}

local MIRROR, LAMP, BRICKS = "Dusk mirror", "Sun lamp", "Duskstone bricks"
local GOLD_X = 24600 -- mirrors come out between here and 256 east: the Gold
local EDGE = 29000 -- and never past this far north or south
local SEA = 19 -- the water's top
local UP = vector.create(0, 1, 0)
local MOST_PAIRS = 64

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function in_dusk(at: vector): boolean
	return world.place(at) == "dusk"
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "dusk", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "dusk")
		end
	end)
end

world.on("player_left", function(p)
	shown[p.id] = nil
end)

-- ---- what the land gives ----

world.drops("Sunstone ore", { gives = "Sunstone", count = { 1, 2 }, level = 5 })
world.drops("Starglass", { gives = "Starglass shard", count = { 1, 3 }, level = 4 })
world.drops("Nightglass", { level = 6 })
world.drops("Ember pod", { gives = "Ember fruit", count = { 1, 2 } })
-- the mirrors' dais and lamps where they came out break as any do

-- XP for the land's finds, once a block (what breaking gives is the drops')
local FIND_XP: { [string]: number } = { ["Sunstone ore"] = 9, Starglass = 5, Nightglass = 3 }
world.on("block_broken", function(player, _at: vector, block: string)
	local xp = FIND_XP[block]
	if xp and world.pockets(player) ~= nil then
		world.reward(player, xp)
	end
end)

-- ---- mirrors ----

-- each pair: the mirror at home and the one in the Long Dusk
type Pair = { home: vector, dusk: vector }
local pairs_: { Pair } = store.get("pairs") or {}
local function save()
	store.set("pairs", pairs_)
end

local function pair_of(at: vector): Pair?
	local k = key(at)
	for _, p in pairs_ do
		if key(p.home) == k or key(p.dusk) == k then
			return p
		end
	end
	return nil
end

-- where to stand by a mirror: on the side it was put down from, or the
-- spot itself (the game finds the ground)
local SIDES: { [string]: vector } = { north = v(0, 0, 1), south = v(0, 0, -1), east = v(-1, 0, 0), west = v(1, 0, 0) }
local function before(at: vector): vector
	local side = SIDES[world.facing(at) or "north"] or SIDES.north
	return v(math.floor(at.x) + 0.5, math.floor(at.y), math.floor(at.z) + 0.5) + side
end

-- where a mirror at home comes out: in the Gold, as far north or south as
-- it stands, and east or west by where it stands, on dry land
local function landing_for(home: vector): vector?
	local x0 = GOLD_X + (math.floor(home.x) % 256)
	local z0 = math.clamp(math.floor(home.z), -EDGE, EDGE)
	for i = 0, 15 do
		local a = i * 2.4
		local r = i * 6
		local x, z = math.floor(x0 + math.cos(a) * r), math.floor(z0 + math.sin(a) * r)
		local top = world.top(x, z)
		if top > SEA and in_dusk(v(x, 0, z)) then
			return v(x, top + 1, z)
		end
	end
	return nil
end

-- the dais a mirror stands on where you come out: duskstone bricks 5 by
-- 5, cleared over and filled under, with a sun lamp at two corners
local function build_dais(at: vector)
	for dx = -2, 2 do
		for dz = -2, 2 do
			local c = at + v(dx, -1, dz)
			world.set_block(c, BRICKS)
			for dy = 1, 3 do
				if world.block(c - v(0, dy, 0)) == "Air" or world.block(c - v(0, dy, 0)) == "Water" then
					world.set_block(c - v(0, dy, 0), "Duskstone")
				end
			end
			for dy = 1, 3 do
				world.set_block(c + v(0, dy, 0), "Air")
			end
		end
	end
	world.set_block(at + v(-2, 0, -2), LAMP)
	world.set_block(at + v(2, 0, -2), LAMP)
	world.set_block(at, MIRROR, "south")
end

-- one trip at a time for each player, while a dais is built
local going: { [number]: boolean } = {}

local function step_through(player, to: vector, name: string)
	sound.play("mirror", { at = player.position })
	world.send(player, to, name)
end

world.on("block_used", function(player, at: vector, block: string)
	if block ~= MIRROR or going[player.id] then
		return
	end
	local p = pair_of(at)
	if in_dusk(at) then
		if p then
			step_through(player, before(p.home), "home")
		else
			-- a mirror put down here: home to the Green
			step_through(player, world.spot("green"), "the Green")
		end
		return
	end
	if p then
		step_through(player, before(p.dusk), "the Long Dusk")
		return
	end
	if #pairs_ >= MOST_PAIRS then
		tell(player, "This mirror stays clear: the dusk has room for no more.")
		return
	end
	local out = landing_for(at)
	if not out then
		tell(player, "The glass clouds, then clears again. Try another spot.")
		return
	end
	-- the far mirror first, then through it
	going[player.id] = true
	tell(player, "The glass clouds over, and warm light comes through.")
	sound.play("mirror", { at = at })
	local pair: Pair = { home = v(math.floor(at.x), math.floor(at.y), math.floor(at.z)), dusk = out }
	table.insert(pairs_, pair)
	save()
	world.after(0.1, function()
		build_dais(out)
		world.after(0.2, function()
			going[player.id] = nil
			step_through(player, before(out), "the Long Dusk")
		end)
	end)
end)

-- a home mirror broken: its pair forgets it, and the one in the dusk goes
-- to the Green from then on
world.on("block_broken", function(_player, at: vector, block: string)
	if block ~= MIRROR then
		return
	end
	local k = key(at)
	for i, p in pairs_ do
		if key(p.home) == k or key(p.dusk) == k then
			table.remove(pairs_, i)
			save()
			return
		end
	end
end)

-- ---- telling players where they are ----

local LANDS: { [string]: string } = {
	glare = "The Glare: the sun stands high over the salt.",
	gold = "The Gold: the sun hangs low and never sets.",
	gloaming = "The Gloaming: the last of the light.",
	long_night = "The Long Night: frozen under the stars.",
}
local last_land: { [number]: string } = {}

-- ---- the land's creatures ----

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

local LIGHTS: { [string]: boolean } = { Torch = true, Lantern = true, Candle = true, Brazier = true, ["Sun lamp"] = true }
-- a light near a place: put down, a lit creature (a lanternback), or in the
-- hand of a player near it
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

-- lanternbacks: broad, slow grazers with a lamp of their own on a stalk
local Lanternback = world.creature {
	name = "Lanternback",
	speed = 1.2,
	count = 0,
	home = "here",
	size = { 1.4, 1.4, 1.8 },
	behaviors = { wander = true, follow_food = "Ember fruit", chatter = { "Hrrm.", "Mmm." }, sound = "low" },
	body = {
		{ "body", size = { 1.3, 0.8, 1.6 }, at = { 0, 0.85, 0 }, color = "#6e4a3a" },
		{ "shell", size = { 1.1, 0.35, 1.3 }, at = { 0, 1.35, 0.05 }, color = "#a86a3c" },
		{ "head", size = { 0.6, 0.55, 0.55 }, at = { 0, 0.9, -1.0 }, color = "#7e5644", head = true },
		{ "eye_left", size = { 0.1, 0.1, 0.04 }, at = { -0.18, 1.0, -1.28 }, color = "#1a1210", head = true },
		{ "eye_right", size = { 0.1, 0.1, 0.04 }, at = { 0.18, 1.0, -1.28 }, color = "#1a1210", head = true },
		{ "stalk", size = { 0.08, 0.6, 0.08 }, at = { 0, 1.8, 0.3 }, color = "#4a3020" },
		{ "lamp", size = { 0.3, 0.3, 0.3 }, at = { 0, 2.2, 0.3 }, color = "#ffc868", glow = true, light = knobs.glow },
		{ "leg_1", size = { 0.3, 0.45, 0.3 }, at = { -0.45, 0.22, -0.55 }, color = "#5a3a2c", leg = true },
		{ "leg_2", size = { 0.3, 0.45, 0.3 }, at = { 0.45, 0.22, -0.55 }, color = "#5a3a2c", leg = true },
		{ "leg_3", size = { 0.3, 0.45, 0.3 }, at = { -0.45, 0.22, 0.55 }, color = "#5a3a2c", leg = true },
		{ "leg_4", size = { 0.3, 0.45, 0.3 }, at = { 0.45, 0.22, 0.55 }, color = "#5a3a2c", leg = true },
	},
}

-- glints: salt-white lizards that lie still on the Glare's crust, then
-- dart out to bite whoever comes near
local Glint = world.creature {
	name = "Glint",
	speed = 4.5,
	count = 0,
	home = "here",
	size = { 0.7, 0.4, 0.9 },
	behaviors = { wander = false },
	body = {
		{ "body", size = { 0.5, 0.25, 0.8 }, at = { 0, 0.18, 0 }, color = "#e8dcc0" },
		{ "back", size = { 0.3, 0.1, 0.6 }, at = { 0, 0.34, 0.02 }, color = "#fff6e0", glow = true },
		{ "head", size = { 0.34, 0.2, 0.3 }, at = { 0, 0.2, -0.52 }, color = "#d8c8a4", head = true },
		{ "eye_left", size = { 0.06, 0.06, 0.03 }, at = { -0.12, 0.26, -0.67 }, color = "#c84a1a", head = true, glow = true },
		{ "eye_right", size = { 0.06, 0.06, 0.03 }, at = { 0.12, 0.26, -0.67 }, color = "#c84a1a", head = true, glow = true },
		{ "tail", size = { 0.14, 0.1, 0.5 }, at = { 0, 0.14, 0.62 }, color = "#c8b894" },
		{ "leg_1", size = { 0.12, 0.12, 0.12 }, at = { -0.3, 0.06, -0.25 }, color = "#c8b894", leg = true },
		{ "leg_2", size = { 0.12, 0.12, 0.12 }, at = { 0.3, 0.06, -0.25 }, color = "#c8b894", leg = true },
		{ "leg_3", size = { 0.12, 0.12, 0.12 }, at = { -0.3, 0.06, 0.25 }, color = "#c8b894", leg = true },
		{ "leg_4", size = { 0.12, 0.12, 0.12 }, at = { 0.3, 0.06, 0.25 }, color = "#c8b894", leg = true },
	},
}

-- hushers: tall, pale, silent shapes that drift toward people in the Long
-- Night's dark, and away from any light
local Husher = world.creature {
	name = "Husher",
	speed = 2,
	count = 0,
	home = "here",
	flies = true,
	size = { 0.7, 2.2, 0.7 },
	behaviors = { wander = false },
	body = {
		{ "veil", size = { 0.6, 1.6, 0.4 }, at = { 0, 1.1, 0 }, color = "#c8cee0" },
		{ "hem", size = { 0.7, 0.3, 0.5 }, at = { 0, 0.25, 0 }, color = "#a8b0c8" },
		{ "head", size = { 0.42, 0.42, 0.38 }, at = { 0, 2.05, 0 }, color = "#e8ecf6", head = true },
		{ "eye_left", size = { 0.08, 0.12, 0.03 }, at = { -0.1, 2.08, -0.2 }, color = "#2a3048", head = true },
		{ "eye_right", size = { 0.08, 0.12, 0.03 }, at = { 0.1, 2.08, -0.2 }, color = "#2a3048", head = true },
		{ "arm_left", size = { 0.14, 0.9, 0.14 }, at = { -0.4, 1.2, -0.05 }, color = "#c8cee0", leg = true },
		{ "arm_right", size = { 0.14, 0.9, 0.14 }, at = { 0.4, 1.2, -0.05 }, color = "#c8cee0", leg = true },
	},
}

local LONELY = 40 -- creatures go with nobody this close
local MOST = { glint = 24, husher = 16, lanternback = 24 }
local where: { [string]: { [number]: vector } } = { glint = {}, husher = {}, lanternback = {} }

local function gone(kind: string, self)
	where[kind][self.id] = nil
	self:remove()
end

-- survival players in the Long Dusk, in a land
local function in_land(land: string, survival_only: boolean)
	local out = {}
	for _, p in world.players() do
		if in_dusk(p.position) and world.biome(p.position) == land and (not survival_only or world.pockets(p) ~= nil) then
			table.insert(out, p)
		end
	end
	return out
end

local function nearest_in(list, at: vector, within: number)
	local best, best_d = nil, within
	for _, p in list do
		local d = vector.magnitude(p.position - at)
		if d < best_d then
			best, best_d = p, d
		end
	end
	return best
end

function Lanternback:tick(_dt: number)
	where.lanternback[self.id] = self.position
	self.look_in = (self.look_in or 0) - 1
	if self.look_in <= 0 then
		self.look_in = 20
		if not world.nearest_player(self.position, LONELY + 20) then
			gone("lanternback", self)
		end
	end
end

function Lanternback:used(player)
	if world.held(player) == "Ember fruit" and world.pockets(player) ~= nil and world.take(player, "Ember fruit", 1) then
		self:say("Mmm")
		sound.play("low", { at = self })
		world.reward(player, 1)
	end
end

function Glint:spawned()
	self.rest = true
	self.bite_in = 0
end

function Glint:tick(dt: number)
	where.glint[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.glints < 1 then
		gone("glint", self)
		return
	end
	self.look_in = (self.look_in or 0) - dt
	if self.look_in <= 0 then
		self.look_in = 0.5
		if not world.nearest_player(self.position, LONELY) then
			gone("glint", self)
			return
		end
		local p = nearest_in(in_land("glare", true), self.position, if self.rest then 6 else 14)
		self.prey = if p then p.id else nil
	end
	local p = nil
	for _, q in world.players() do
		if q.id == self.prey then
			p = q
		end
	end
	if not p then
		-- back to lying still on the salt
		if not self.rest then
			self.rest = true
			self:stop()
		end
		return
	end
	if self.rest then
		self.rest = false
		sound.play("chitter", { at = self })
	end
	self.bite_in -= dt
	if (self.back_off or 0) > 0 then
		self.back_off -= dt
		return
	end
	self:walk_to(p.position, 4.5)
	if flat(self.position, p.position) < 1.1 and self.bite_in <= 0 then
		self.bite_in = 1.6 * d.pace
		if knobs.bite > 0 and world.hurt(p, knobs.bite * d.hurt, { from = self.position }) then
			sound.play("chitter", { at = self, pitch = 0.8 })
		end
		local away = self.position - p.position
		self:walk_to(self.position + vector.normalize(v(away.x, 0, away.z) + v(0.01, 0, 0)) * 3, 4)
		self.back_off = 0.7
	end
end

function Glint:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if self.bopped < 3 then
		local away = self.position - player.position
		self:walk_to(self.position + vector.normalize(v(away.x, 0, away.z) + v(0.01, 0, 0)) * 3, 5)
		self.back_off = 0.8
		sound.play("chitter", { at = self, pitch = 1.3 })
		return
	end
	sound.play("shatter", { at = self, pitch = 1.6, caption = "A glint cracks" })
	world.give(player, "Glint scale", math.floor(world.random(1, 2.999)))
	world.reward(player, 4)
	gone("glint", self)
end

function Husher:spawned()
	self.reach_in = world.random(1, 2)
end

function Husher:tick(dt: number)
	where.husher[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.hushers < 1 then
		gone("husher", self)
		return
	end
	self.look_in = (self.look_in or 0) - dt
	if self.look_in <= 0 then
		self.look_in = world.random(0.5, 0.8)
		if not world.nearest_player(self.position, LONELY) then
			gone("husher", self)
			return
		end
		local p = nearest_in(in_land("long_night", true), self.position, 24)
		self.prey = if p then p.id else nil
		self.lit = light_near(self.position, knobs.shy)
	end
	if (self.back_off or 0) > 0 then
		self.back_off -= dt
		return
	end
	-- keeps off a light, and fades if it's caught in one
	if self.lit then
		local away = self.position - self.lit
		local len = math.max(flat(self.position, self.lit), 0.1)
		if len < 2 then
			sound.play("hush", { at = self, volume = 0.6, caption = "A husher fades in the light" })
			gone("husher", self)
			return
		end
		self:climb(0)
		self:walk_to(self.position + v(away.x / len, 0, away.z / len) * 5, 2.5)
		return
	end
	local p = nil
	for _, q in world.players() do
		if q.id == self.prey then
			p = q
		end
	end
	if not p then
		self:climb(0)
		self:wander(1)
		return
	end
	-- drifts at the height of their feet
	self:climb(math.clamp((p.position.y + 0.2 - self.position.y) * 1.5, -2, 2))
	self:face(p.position)
	self.reach_in -= dt
	if flat(self.position, p.position) > 1.3 then
		self:walk_to(p.position, 2.2)
	elseif self.reach_in <= 0 then
		self.reach_in = 2.4 * d.pace * world.random(0.8, 1.3)
		if knobs.touch > 0 and world.hurt(p, knobs.touch * d.hurt, { from = self.position }) then
			sound.play("hush", { at = self })
		end
		local away = self.position - p.position
		self:walk_to(self.position + vector.normalize(v(away.x, 0, away.z) + v(0.01, 0, 0)) * 3, 3)
		self.back_off = 0.8
	end
end

function Husher:hit(player, shot)
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	self.bopped = (self.bopped or 0) + bop
	if self.bopped < 6 then
		local away = self.position - player.position
		self:walk_to(self.position + vector.normalize(v(away.x, 0, away.z) + v(0.01, 0, 0)) * 3, 3)
		self.back_off = 0.8
		sound.play("hush", { at = self, volume = 0.5, pitch = 1.3 })
		return
	end
	sound.play("hush", { at = self, pitch = 0.7, caption = "A husher comes apart" })
	world.give(player, "Hush silk", math.floor(world.random(1, 2.999)))
	world.reward(player, 6)
	gone("husher", self)
end

-- open ground near a spot, for something that walks
local function ground(x: number, z: number): vector?
	local top = world.top(x, z)
	if top <= SEA then
		return nil
	end
	local at = v(math.floor(x) + 0.5, top + 1, math.floor(z) + 0.5)
	if world.block(at) ~= "Air" or world.block(at + UP) ~= "Air" then
		return nil
	end
	return at
end

-- counts what's still about of a kind, forgetting the gone
local function live(kind: string, made): number
	local ids = {}
	for _, id in world.creatures(made) do
		ids[id] = true
	end
	local n = 0
	for id in where[kind] do
		if ids[id] then
			n += 1
		else
			where[kind][id] = nil
		end
	end
	return n
end

local function near(kind: string, at: vector, r: number): number
	local n = 0
	for _, pos in where[kind] do
		if vector.magnitude(pos - at) < r then
			n += 1
		end
	end
	return n
end

-- one more near a player, at most `want` within `r`
local function bring(kind: string, made, p, want: number, r: number, lo: number, hi: number, high: boolean)
	if near(kind, p.position, r) >= want then
		return
	end
	for _ = 1, 4 do
		local a = world.random(0, 2 * math.pi)
		local d = world.random(lo, hi)
		local at = ground(p.position.x + math.cos(a) * d, p.position.z + math.sin(a) * d)
		if at then
			if high then
				at += v(0, 0.5, 0)
			end
			where[kind][world.spawn(made, at)] = at
			return
		end
	end
end

world.every(3, function()
	-- where each player is, said once each time they come into a land
	for _, p in world.players() do
		local land = if in_dusk(p.position) then world.biome(p.position) else "home"
		if last_land[p.id] ~= land then
			last_land[p.id] = land
			if LANDS[land] and not shown[p.id] then
				tell(p, LANDS[land])
			end
		end
	end
	local d = danger()
	-- lanternbacks for anyone in the Gold, in any mode
	if knobs.lanternbacks >= 1 and live("lanternback", Lanternback) < MOST.lanternback then
		for _, p in in_land("gold", false) do
			bring("lanternback", Lanternback, p, math.floor(knobs.lanternbacks), 40, 14, 30, false)
		end
	end
	local glints = math.floor(knobs.glints * d.many + 0.5)
	if glints >= 1 and live("glint", Glint) < MOST.glint then
		for _, p in in_land("glare", true) do
			bring("glint", Glint, p, glints, 24, 9, 18, false)
		end
	end
	local hushers = math.floor(knobs.hushers * d.many + 0.5)
	if hushers >= 1 and live("husher", Husher) < MOST.husher then
		for _, p in in_land("long_night", true) do
			if world.daylight(p.position) < 0.15 and not light_near(p.position, knobs.shy) then
				bring("husher", Husher, p, hushers, 28, 12, 20, true)
			end
		end
	end
end)

world.on("player_left", function(p)
	last_land[p.id] = nil
	going[p.id] = nil
end)

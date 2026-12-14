--!strict
-- The Hush: a great pale stag of the Long Night, kept by the old star
-- keepers in a court of nightglass spires on the ice.
--
-- Far in the Long Night, away from where anyone has been, a Still Court
-- opens near a player: a round floor of duskstone bricks, six spires of
-- nightglass round it, four star crystals standing in it, four sun lamps
-- on pedestals and, in the middle, the Still altar. The Hush sleeps at its
-- north end. Make a Star chime at a workbench (evensteel, starglass and
-- hush silk), ring it at the altar and the Hush wakes, and fights in three
-- parts:
--   1. It gores and charges. A charge is shown first: it lowers its
--      antlers and stamps. Step aside, and it's dazed after, so hit it
--      then (a blow counts half as much again).
--   2. While star crystals stand in the court the starlight shields it
--      and a blow counts for a quarter. Break the crystals (an iron
--      pickaxe breaks starglass). At 66% and 33% the stars gather and some
--      grow back.
--   3. From 66% on it holds its breath and the air goes still: a cold pulse
--      hurts everyone who isn't near a light (a sun lamp, a torch in hand).
--      At 33% it rages: quicker, charging more, pulsing sooner.
-- Beat it and everyone who fought gets its antler (a relic for the
-- Curator), starglass, XP and, the first time each, a Hush crown. The chime
-- stays in the altar until the Hush is beaten, so a fight that goes badly
-- can be tried again. After a minute and a half it gathers again, for
-- another chime.
--
-- How tough it is and how hard it hits go by the world's danger (and grow
-- with every player who fights it). It never wakes on a Peaceful world, and
-- fights only players in survival.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	on = { true, label = "The Hush keeps a court in the Long Night", order = 1 },
	health = { 300, min = 40, max = 1000, label = "How much it takes to beat (Normal, one player)", order = 2 },
	hits = { 4, min = 0, max = 12, label = "How hard it gores", order = 3 },
	cold = { 4, min = 0, max = 12, label = "How hard the cold pulse hurts", order = 4 },
	apart = { 500, min = 150, max = 2000, label = "How far apart courts are", order = 5 },
	eyes = { "#bfe8ff", label = "Eye color", order = 6 },
	coat = { "#dfe6f2", label = "Coat color", order = 7 },
}

local DANGER: { [string]: { health: number, hurt: number, speed: number } } = {
	peaceful = { health = 0, hurt = 0, speed = 0 },
	gentle = { health = 0.6, hurt = 0.5, speed = 0.85 },
	normal = { health = 1, hurt = 1, speed = 1 },
	hard = { health = 1.4, hurt = 1.5, speed = 1.2 },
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
	["Evensteel sword"] = 6,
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

local FLOOR, RIM, SPIRE, CRYSTAL, ALTAR = "Duskstone bricks", "Snow bricks", "Nightglass", "Starglass", "Still altar"
local CHIME, ANTLER, CROWN = "Star chime", "Hush's antler", "Hush crown"
local LIGHTS: { [string]: boolean } = { Torch = true, Lantern = true, Candle = true, Brazier = true, ["Sun lamp"] = true }

local R, TALL = 12, 10 -- the court's radius, and how much air over it
local MOST = 12 -- courts a world keeps track of
local NEAR, GONE = 48, 64 -- the sleeper comes with a player this close, and goes with none
local REST = 90 -- seconds before a beaten Hush gathers again
local SETTLE = 15 -- seconds with nobody fighting before it settles
local COOL = 0.45 -- a player's blows count at most this often
local STAR, RAGE = 0.66, 0.33
local METER = "#9fd8ff"
local WARM = 4 -- how near a light keeps the cold off
local EDGE = 29000

-- what may be cleared or filled over
local NATURAL: { [string]: boolean } = {
	Air = true, Rime = true, Ice = true, Snow = true, Duskstone = true, Stone = true, Gravel = true, Sand = true,
	Dirt = true, Water = true, Granite = true, Marble = true, Basalt = true, Slate = true, Starglass = true, Nightglass = true, [FLOOR] = true, [RIM] = true, [ALTAR] = true,
	["Sun lamp"] = true, Lantern = true,
}

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function exists(name: string): boolean
	return pcall(world.kind, name)
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "hush", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "hush")
		end
	end)
end

-- ---- what's kept ----

-- each court: the altar's cell (the middle, over the floor), whether it's
-- built, whether a chime is in its altar, and how often its Hush was beaten
type Court = { at: vector, built: boolean, chime: boolean, beaten: number }
local courts: { Court } = store.get("courts") or {}
local crowns: { [string]: boolean } = store.get("crowns") or {}

local function save()
	store.set("courts", courts)
end

-- ---- where things are in a court ----

local function crystal_cells(c: Court): { vector }
	return { c.at + v(4, 0, 4), c.at + v(-4, 0, 4), c.at + v(4, 0, -4), c.at + v(-4, 0, -4) }
end

local function lamp_cells(c: Court): { vector }
	return { c.at + v(8, 3, 0), c.at + v(-8, 3, 0), c.at + v(0, 3, 8), c.at + v(0, 3, -8) }
end

-- where the Hush sleeps: the court's north end
local function bed(c: Court): vector
	return c.at + v(0.5, 0, -5.5)
end

local function nearest_court(at: vector, within: number): number?
	local best, best_d = nil, within
	for i, c in courts do
		local d = vector.magnitude(at - c.at)
		if d < best_d then
			best, best_d = i, d
		end
	end
	return best
end

local function in_court(c: Court, at: vector): boolean
	return flat(at, c.at + v(0.5, 0, 0.5)) < R + 1 and at.y > c.at.y - 3 and at.y < c.at.y + TALL
end

local function fighters(c: Court)
	local out = {}
	for _, p in world.players() do
		if world.pockets(p) ~= nil and in_court(c, p.position) then
			table.insert(out, p)
		end
	end
	return out
end

local function stars(c: Court): number
	local n = 0
	for _, at in crystal_cells(c) do
		if world.block(at) == CRYSTAL then
			n += 1
		end
	end
	return n
end

-- a star crystal is a column three high; the cell is its foot, and the
-- rest goes when the foot does, so no two stand alone
local function grow_column(at: vector)
	world.set_block(at, CRYSTAL)
	world.set_block(at + v(0, 1, 0), CRYSTAL)
	world.set_block(at + v(0, 2, 0), CRYSTAL)
end

-- the stars gather: crystals grow back until this many stand
local function regrow(c: Court, upto: number)
	local n = stars(c)
	for _, at in crystal_cells(c) do
		if n >= upto then
			break
		end
		if world.block(at) ~= CRYSTAL then
			grow_column(at)
			n += 1
		end
	end
end

local function warm(p): boolean
	if world.find_light(p.position + v(0, 1, 0), WARM) then
		return true
	end
	local held = world.held(p)
	return held ~= nil and LIGHTS[held] == true
end

-- ---- building it ----

type Work = { at: vector, name: string }
local work: { Work } = {}
local done = 0
local building: number? = nil

local function plan(i: number)
	local c = courts[i].at
	work, done = {}, 0
	local function put(at: vector, name: string)
		table.insert(work, { at = at, name = name })
	end
	local lamp = if exists("Sun lamp") then "Sun lamp" else "Lantern"
	local inner = (R + 0.5) * (R + 0.5)
	for dx = -R, R do
		for dz = -R, R do
			local d2 = dx * dx + dz * dz
			if d2 <= inner then
				local ring = d2 > 9 * 9 and d2 <= 10 * 10 + 4
				-- under the floor, down to the ground
				local ground = world.top(c.x + dx, c.z + dz)
				for y = math.max(ground + 1, c.y - 9), c.y - 2 do
					put(v(c.x + dx, y, c.z + dz), FLOOR)
				end
				put(v(c.x + dx, c.y - 1, c.z + dz), if ring then RIM else FLOOR)
				for dy = 0, TALL - 1 do
					put(v(c.x + dx, c.y + dy, c.z + dz), "Air")
				end
			end
		end
	end
	-- six spires of nightglass, a starglass cap on each
	for k = 0, 5 do
		local a = k * math.pi / 3 + math.pi / 6
		local x, z = math.floor(math.cos(a) * 10.5 + 0.5), math.floor(math.sin(a) * 10.5 + 0.5)
		for dy = 0, 6 do
			put(c + v(x, dy, z), SPIRE)
		end
		put(c + v(x, 7, z), CRYSTAL)
	end
	-- four lamps on pedestals
	for _, at in lamp_cells(courts[i]) do
		for dy = -3, -1 do
			put(at + v(0, dy, 0), FLOOR)
		end
		put(at, lamp)
	end
	for _, at in crystal_cells(courts[i]) do
		for dy = 0, 2 do
			put(at + v(0, dy, 0), CRYSTAL)
		end
	end
	put(c, ALTAR)
end

-- puts down a few hundred blocks a tick
local function step()
	local last = math.min(done + 250, #work)
	for k = done + 1, last do
		local w = work[k]
		local b = world.block(w.at)
		if NATURAL[b] and b ~= w.name then
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		local i = building
		building = nil
		if i then
			local c = courts[i]
			c.built = true
			save()
			for _, p in world.players() do
				if vector.magnitude(p.position - c.at) < 60 then
					tell(p, "A ring of dark glass spires stands on the ice, far off.")
				end
			end
		end
	end
end

-- nothing cuts the altar
world.drops(ALTAR, { gives = false, level = 9 })

-- ---- finding a place ----

local function far_from_others(at: vector, apart: number): boolean
	for _, c in courts do
		if flat(c.at, at) < apart then
			return false
		end
	end
	return true
end

-- level enough ground for the court, a little way off from a player
local function site_near(p): vector?
	local a = world.random() * math.pi * 2
	local d = world.random(24, 40)
	local x, z = math.floor(p.position.x + math.cos(a) * d), math.floor(p.position.z + math.sin(a) * d)
	if math.abs(x) > EDGE or math.abs(z) > EDGE or world.biome(v(x, 0, z)) ~= "long_night" then
		return nil
	end
	local lo, hi = math.huge, -math.huge
	for dx = -R, R, 6 do
		for dz = -R, R, 6 do
			local top = world.top(x + dx, z + dz)
			local b = world.block(v(x + dx, top, z + dz))
			if b == "Ice" or b == "Water" or world.biome(v(x + dx, 0, z + dz)) ~= "long_night" then
				return nil
			end
			lo, hi = math.min(lo, top), math.max(hi, top)
		end
	end
	if hi - lo > 5 then
		return nil
	end
	return v(x, hi + 1, z)
end

local function look(p)
	if #courts >= MOST or world.pockets(p) == nil then
		return
	end
	if world.place(p.position) ~= "dusk" or world.biome(p.position) ~= "long_night" then
		return
	end
	if not far_from_others(p.position, knobs.apart) then
		return
	end
	local at = site_near(p)
	if at then
		table.insert(courts, { at = at, built = false, chime = false, beaten = 0 })
		building = #courts
		plan(#courts)
		save()
	end
end

-- ---- the Hush ----

local COAT, FROST, EYE, ANTL = knobs.coat, "#a8b8d4", knobs.eyes, "#9fb0c8"
local STAR_GLOW = "#9cc4ff"

local function awake_body(lowered: boolean)
	local head_y = if lowered then 1.7 else 3.1
	local head_z = if lowered then -2.2 else -1.5
	local tip_y = if lowered then 1.6 else 4.2
	local tip_z = if lowered then -3.2 else -1.5
	return {
		{ "leg_1", size = { 0.5, 1.7, 0.5 }, at = { -0.7, 0.85, -0.9 }, color = FROST, leg = true },
		{ "leg_2", size = { 0.5, 1.7, 0.5 }, at = { 0.7, 0.85, -0.9 }, color = FROST, leg = true },
		{ "leg_3", size = { 0.5, 1.7, 0.5 }, at = { -0.7, 0.85, 1.1 }, color = FROST, leg = true },
		{ "leg_4", size = { 0.5, 1.7, 0.5 }, at = { 0.7, 0.85, 1.1 }, color = FROST, leg = true },
		{ "body", size = { 1.9, 1.5, 3.0 }, at = { 0, 2.2, 0.1 }, color = COAT },
		{ "stars", size = { 0.7, 0.1, 0.7 }, at = { 0.4, 2.95, 0.3 }, color = STAR_GLOW, glow = true },
		{ "stars2", size = { 0.5, 0.1, 0.5 }, at = { -0.5, 2.95, -0.5 }, color = STAR_GLOW, glow = true },
		{ "mane", size = { 1.1, 1.0, 1.0 }, at = { 0, 2.9, -1.3 }, color = FROST },
		{ "neck", size = { 0.8, 1.4, 0.8 }, at = { 0, if lowered then 2.0 else 3.0, -1.3 }, color = COAT },
		{ "head", size = { 0.9, 0.8, 1.1 }, at = { 0, head_y, head_z }, color = COAT, head = true },
		{ "eye_left", size = { 0.2, 0.2, 0.05 }, at = { -0.28, head_y + 0.1, head_z - 0.57 }, color = EYE, glow = true, head = true },
		{ "eye_right", size = { 0.2, 0.2, 0.05 }, at = { 0.28, head_y + 0.1, head_z - 0.57 }, color = EYE, glow = true, head = true },
		{ "antler_left", size = { 0.18, 1.5, 0.18 }, at = { -0.45, tip_y, head_z + 0.1 }, color = ANTL, head = true },
		{ "antler_right", size = { 0.18, 1.5, 0.18 }, at = { 0.45, tip_y, head_z + 0.1 }, color = ANTL, head = true },
		{ "tine_left", size = { 0.7, 0.14, 0.14 }, at = { -0.8, tip_y + 0.3, head_z + 0.1 }, color = ANTL, head = true },
		{ "tine_right", size = { 0.7, 0.14, 0.14 }, at = { 0.8, tip_y + 0.3, head_z + 0.1 }, color = ANTL, head = true },
		{ "tip_left", size = { 0.16, 0.16, 0.16 }, at = { -1.15, tip_y + 0.3, tip_z + 1.7 }, color = EYE, glow = true, head = true },
		{ "tip_right", size = { 0.16, 0.16, 0.16 }, at = { 1.15, tip_y + 0.3, tip_z + 1.7 }, color = EYE, glow = true, head = true },
		{ "tail", size = { 0.3, 0.9, 0.3 }, at = { 0, 2.5, 1.8 }, color = FROST },
	}
end

local Still = world.creature {
	name = "The Hush (still)",
	speed = 0.5,
	count = 0,
	home = "here",
	size = { 2.4, 1.8, 3.0 },
	behaviors = { wander = false },
	body = {
		{ "body", size = { 2.0, 1.1, 3.0 }, at = { 0, 0.55, 0.1 }, color = COAT },
		{ "stars", size = { 0.5, 0.08, 0.5 }, at = { 0.4, 1.1, 0.3 }, color = STAR_GLOW, glow = true },
		{ "stars2", size = { 0.4, 0.08, 0.4 }, at = { -0.5, 1.1, -0.4 }, color = STAR_GLOW, glow = true },
		{ "head", size = { 0.9, 0.7, 1.0 }, at = { 0, 0.4, -1.9 }, color = COAT },
		{ "lid_left", size = { 0.24, 0.05, 0.05 }, at = { -0.28, 0.5, -2.43 }, color = EYE, glow = true },
		{ "lid_right", size = { 0.24, 0.05, 0.05 }, at = { 0.28, 0.5, -2.43 }, color = EYE, glow = true },
		{ "antler_left", size = { 0.16, 0.9, 0.16 }, at = { -0.4, 1.15, -1.9 }, color = ANTL },
		{ "antler_right", size = { 0.16, 0.9, 0.16 }, at = { 0.4, 1.15, -1.9 }, color = ANTL },
		{ "legs", size = { 1.8, 0.3, 1.6 }, at = { 0, 0.15, -0.9 }, color = FROST },
	},
}

local Hush = world.creature {
	name = "The Hush",
	speed = 1.5,
	count = 0,
	home = "here",
	size = { 2.2, 4.2, 3.0 },
	behaviors = { wander = false },
	body = awake_body(false),
}

-- head down for the charge
local Charging = world.creature {
	name = "The Hush (charging)",
	speed = 0.1,
	count = 0,
	home = "here",
	size = { 2.2, 3.0, 3.0 },
	behaviors = { wander = false },
	body = awake_body(true),
}

-- the fight in each court, outside the creatures so the kinds share it
local stirred: { [number]: number } = {}
local awake: { [number]: boolean } = {}
local waking: { [number]: boolean } = {}
local hitters: { [number]: { [string]: boolean } } = {}
local resting: { [number]: number } = {}
local metered: { [number]: boolean } = {}
local last_hit: { [number]: number } = {}

local function stale(i: number): boolean
	return world.time() - (stirred[i] or -10) > 2
end

local function show_meter(p, self)
	ui.meter(p, "hush_meter", math.clamp(self.health / self.most, 0, 1), { color = METER })
	metered[p.id] = true
end

local function hide_meters(c: Court)
	for _, p in world.players() do
		if metered[p.id] and vector.magnitude(p.position - c.at) < 90 then
			metered[p.id] = nil
			ui.meter(p, "hush_meter", nil)
		end
	end
end

local function by_id(id: number?)
	for _, q in world.players() do
		if q.id == id then
			return q
		end
	end
	return nil
end

function Still:spawned()
	self.court = nearest_court(self.position, 30)
	self.breath_in = world.random(2, 5)
end

local function wake(self, c: Court)
	local d = danger()
	local crew = math.max(#fighters(c), 1)
	self:become(Hush)
	self.phase = 1
	self.crew = crew
	self.most = knobs.health * d.health * (1 + 0.6 * (crew - 1))
	self.health = self.most
	self.state = "stalk"
	self.timer = 0
	self.charge_in = 6
	self.swipe_in = 1
	self.cold_in = 1e9
	self.chill = 0
	self.look_in = 0
	self.alone = 0
	self.rage = false
	awake[self.court] = true
	hitters[self.court] = {}
	sound.play("roar", { at = self, volume = 1 })
	for _, p in fighters(c) do
		tell(p, "The Hush wakes! Break the star crystals first.")
		show_meter(p, self)
	end
end

function Still:tick(dt: number)
	local i = self.court
	local c = if i then courts[i] else nil
	if not i or not c or not knobs.on or danger().health == 0 or not world.nearest_player(self.position, GONE) then
		self:remove()
		return
	end
	stirred[i] = world.time()
	self:stop()
	if waking[i] then
		waking[i] = nil
		wake(self, c)
		return
	end
	self.breath_in -= dt
	if self.breath_in <= 0 then
		self.breath_in = world.random(5, 8)
		sound.play("breath", { at = self, volume = 0.6 })
	end
end

local function settle(self, c: Court)
	awake[self.court] = nil
	hide_meters(c)
	c.chime = true
	regrow(c, 4)
	save()
	for _, p in world.players() do
		if vector.magnitude(p.position - c.at) < 40 then
			tell(p, "The Hush settles back to sleep. The chime stays.")
		end
	end
	self:become(Still)
	self.breath_in = 3
end

-- the cold pulse: everyone not near a light is hurt
local function pulse(self, c: Court, d)
	sound.play("frost", { at = self, volume = 1 })
	for _, p in fighters(c) do
		if not warm(p) then
			world.hurt(p, knobs.cold * d.hurt * (if self.phase == 3 then 1.25 else 1), { from = self.position })
		end
	end
end

function Hush:tick(dt: number)
	local i = self.court
	local c = if i then courts[i] else nil
	local d = danger()
	if not i or not c or not knobs.on or d.health == 0 then
		if c then
			hide_meters(c)
		end
		if i then
			awake[i] = nil
		end
		self:remove()
		return
	end
	stirred[i] = world.time()
	awake[i] = true
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = 0.5
		local all = fighters(c)
		if #all == 0 then
			self.alone += 0.5
			if self.alone >= SETTLE then
				settle(self, c)
				return
			end
		else
			self.alone = 0
		end
		if #all > self.crew then
			local more = knobs.health * d.health * 0.6 * (#all - self.crew)
			self.most += more
			self.health += more
			self.crew = #all
		end
		local best, best_d = nil, math.huge
		for _, p in all do
			show_meter(p, self)
			local dist = flat(p.position, self.position)
			if dist < best_d then
				best, best_d = p, dist
			end
		end
		self.target = if best then best.id else nil
	end
	-- the cold: a warning, then the pulse
	if self.phase >= 2 then
		if self.chill > 0 then
			self.chill -= dt
			if self.chill <= 0 then
				pulse(self, c, d)
				self.cold_in = if self.phase == 3 then 8 else 13
			end
		else
			self.cold_in -= dt
			if self.cold_in <= 0 then
				self.chill = 2.5
				sound.play("hush", { at = self, volume = 1 })
				for _, p in fighters(c) do
					tell(p, "The air goes still. Get to a light!")
				end
			end
		end
	end
	local p = by_id(self.target)
	local speed = 1.5 * d.speed * (if self.phase == 3 then 1.4 else 1)
	-- dazed after a charge: stands where it stopped
	if self.state == "daze" then
		self.timer -= dt
		self:stop()
		if self.timer <= 0 then
			self.state = "stalk"
		end
		return
	end
	-- head down and stamping: it charges where you stood
	if self.state == "wind" then
		self.timer -= dt
		self:stop()
		if self.timer <= 0 then
			self.state = "dash"
			self.timer = 1.2
			self.struck = {}
			sound.play("charge", { at = self, volume = 1 })
		end
		return
	end
	if self.state == "dash" then
		self.timer -= dt
		self:walk_to(self.lock, 9 * d.speed)
		for _, q in fighters(c) do
			if not self.struck[q.id] and flat(q.position, self.position) < 2.8 and math.abs(q.position.y - self.position.y) < 3 then
				self.struck[q.id] = true
				world.hurt(q, knobs.hits * 1.8 * d.hurt, { from = self.position })
			end
		end
		if self.timer <= 0 or flat(self.position, self.lock) < 1 then
			self.state = "daze"
			self.timer = 2.4
			self:stop()
			self:become(Hush)
			sound.play("puff", { at = self, volume = 0.8 })
			for _, q in fighters(c) do
				tell(q, "It's dazed! Hit it now.")
			end
		end
		return
	end
	if not p then
		self:stop()
		return
	end
	local dist = flat(p.position, self.position)
	self.charge_in -= dt
	if self.charge_in <= 0 and dist > 3 then
		self.charge_in = if self.phase == 3 then 5 else 8
		self.state = "wind"
		self.timer = 1.3
		local away = vector.create(p.position.x - self.position.x, 0, p.position.z - self.position.z)
		local to = p.position + vector.normalize(away) * 3
		local mid = c.at + v(0.5, 0, 0.5)
		if flat(to, mid) > R - 2 then
			local off = vector.create(to.x - mid.x, 0, to.z - mid.z)
			to = mid + vector.normalize(off) * (R - 2)
		end
		self.lock = to
		self:stop()
		self:face(p.position)
		self:become(Charging)
		sound.play("stamp", { at = self, volume = 1 })
		return
	end
	if dist < 4 then
		self:stop()
		self:face(p.position)
		self.swipe_in -= dt
		if self.swipe_in <= 0 then
			self.swipe_in = if self.phase == 3 then 1.1 else 1.6
			sound.play("gore", { at = self, volume = 1 })
			if knobs.hits > 0 and math.abs(p.position.y - self.position.y) < 3 then
				world.hurt(p, knobs.hits * d.hurt * (if self.phase == 3 then 1.25 else 1), { from = self.position })
			end
		end
	else
		local to = p.position
		local mid = c.at + v(0.5, 0, 0.5)
		if flat(to, mid) > R - 2 then
			local off = vector.create(to.x - mid.x, 0, to.z - mid.z)
			to = mid + vector.normalize(off) * (R - 2)
		end
		self:walk_to(to, speed)
	end
end

local function beaten(self, c: Court)
	local i = self.court
	awake[i] = nil
	sound.play("dawn", { at = self, volume = 1 })
	hide_meters(c)
	regrow(c, 4)
	c.chime = false
	c.beaten += 1
	resting[i] = world.time() + REST
	save()
	local who = {}
	local names = hitters[i] or {}
	for _, p in world.players() do
		if world.pockets(p) ~= nil and (in_court(c, p.position) or (names[p.name] and vector.magnitude(p.position - c.at) < 50)) then
			table.insert(who, p)
		end
	end
	for _, p in who do
		world.reward(p, 150)
		world.give(p, ANTLER, 1)
		local shards = math.floor(world.random(3, 6.999))
		world.give(p, "Starglass shard", shards)
		local got = string.format("the Hush's antler and %d starglass shards", shards)
		if world.random() < 0.5 then
			world.give(p, "Evensteel ingot", 1)
			got ..= " and an evensteel ingot"
		end
		if not crowns[p.name] then
			crowns[p.name] = true
			world.give(p, CROWN, 1)
			got ..= " and a Hush crown"
		end
		ui.ask(p, { title = "The Hush is beaten", text = "The court is still. You won " .. got .. ".\nIn time it gathers again, for another chime." }, function() end)
	end
	store.set("crowns", crowns)
	if #who > 0 then
		local all = {}
		for k, p in who do
			if k <= 3 then
				table.insert(all, p.name)
			end
		end
		world.say("The Hush is beaten, by " .. table.concat(all, ", ") .. (if #who > 3 then " and friends" else "") .. ".")
	end
	self:remove()
end

function Hush:hit(player, shot)
	local i = self.court
	local c = if i then courts[i] else nil
	if not c or not self.most then
		return
	end
	if world.pockets(player) == nil then
		tell(player, "The Hush fights only players in survival.")
		return
	end
	local now = world.time()
	if now - (last_hit[player.id] or -10) < COOL then
		return
	end
	last_hit[player.id] = now
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	if stars(c) > 0 then
		bop *= 0.25
		if not self.told_veil then
			self.told_veil = true
			for _, p in fighters(c) do
				tell(p, "Starlight shields it. Break the star crystals!")
			end
		end
	else
		self.told_veil = false
	end
	if self.state == "daze" then
		bop *= 1.5
	end
	self.health -= bop
	hitters[i] = hitters[i] or {}
	hitters[i][player.name] = true
	show_meter(player, self)
	if self.health <= 0 then
		beaten(self, c)
		return
	end
	local share = self.health / self.most
	if self.phase == 1 and share <= STAR then
		self.phase = 2
		self.cold_in = 6
		regrow(c, 2)
		self.told_veil = false
		sound.play("roar", { at = self, volume = 1 })
		for _, p in fighters(c) do
			tell(p, "The stars gather, and the cold with them. Stay by a light.")
		end
	elseif self.phase == 2 and share <= RAGE then
		self.phase = 3
		regrow(c, 3)
		self.told_veil = false
		sound.play("roar", { at = self, volume = 1, pitch = 0.8 })
		for _, p in fighters(c) do
			tell(p, "The Hush rages!")
		end
	else
		sound.play("gore", { at = self, volume = 0.5, pitch = 0.6, caption = "The Hush is struck" })
	end
end

Charging.tick = Hush.tick
Charging.hit = Hush.hit

-- ---- the altar, the crystals and the chime ----

world.on("block_used", function(player, at: vector, block: string)
	if block ~= ALTAR then
		return
	end
	local i = nearest_court(at, 4)
	local c = if i then courts[i] else nil
	if not i or not c then
		return
	end
	if world.pockets(player) == nil then
		tell(player, "The Hush wakes only for players in survival.")
	elseif danger().health == 0 or not knobs.on then
		tell(player, "The court is silent. The Hush never wakes on Peaceful.")
	elseif (awake[i] and not stale(i)) or waking[i] then
		return
	elseif (resting[i] or 0) > world.time() then
		tell(player, "The court is still. Nothing stirs yet.")
	elseif c.chime or (world.held(player) == CHIME and world.take(player, CHIME, 1)) then
		c.chime = true
		save()
		sound.play("chime", { at = at, volume = 1 })
		waking[i] = true
		if stale(i) then
			world.spawn(Still, bed(c))
			stirred[i] = world.time()
		end
	else
		tell(player, "A hollow in the shape of a chime. A Star chime rings here.")
	end
end)

world.on("block_broken", function(player, at: vector, block: string)
	if block ~= CRYSTAL then
		return
	end
	-- the whole column goes, whichever block of it was broken
	for dy = -2, 2 do
		if world.block(at + v(0, dy, 0)) == CRYSTAL then
			world.set_block(at + v(0, dy, 0), "Air")
		end
	end
	local i = nearest_court(at, R + 2)
	if i and awake[i] and not stale(i) then
		sound.play("crack", { at = at, volume = 1 })
		local left = stars(courts[i])
		for _, p in fighters(courts[i]) do
			tell(p, if left == 0 then "The starlight is gone. Now hit it!" else string.format("%d star crystals left.", left))
		end
	end
end)

-- the chime hums toward the nearest court
world.on("item_used", function(player, item: string?, _aim)
	if item ~= CHIME then
		return
	end
	local best, best_d = nil, math.huge
	for _, c in courts do
		local d = vector.magnitude(c.at - player.position)
		if d < best_d then
			best, best_d = c, d
		end
	end
	sound.play_for(player, "chime", { volume = 0.5 })
	if not best then
		tell(player, "The chime is silent. Look for dark glass spires in the Long Night.")
		return
	end
	local to = best.at - player.position
	local ways = { "east", "south-east", "south", "south-west", "west", "north-west", "north", "north-east" }
	local a = math.atan2(to.z, to.x)
	local way = ways[(math.floor(a / (math.pi / 4) + 0.5) % 8) + 1]
	if best_d < R + 2 then
		tell(player, "The chime rings clear. Ring it at the altar.")
	else
		tell(player, "The chime hums " .. way .. ".")
	end
end)

world.on("player_left", function(p)
	shown[p.id] = nil
	metered[p.id] = nil
	last_hit[p.id] = nil
end)

-- ---- watching players ----

local turn = 0
world.every(0.1, function()
	if #work > 0 then
		step()
		return
	end
	turn += 1
	if turn % 10 ~= 0 then
		return
	end
	local players = world.players()
	if #players == 0 then
		return
	end
	-- a court for one player a second
	look(players[(turn // 10) % #players + 1])
	if not knobs.on or danger().health == 0 then
		return
	end
	for i, c in courts do
		if c.built and stale(i) and (resting[i] or 0) <= world.time() and world.nearest_player(c.at, NEAR) then
			world.spawn(Still, bed(c))
			stirred[i] = world.time()
		end
	end
end)

-- a court left half built (the world stopped mid-way) is built on
for i, c in courts do
	if not c.built then
		building = i
		plan(i)
		break
	end
end

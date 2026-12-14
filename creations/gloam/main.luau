--!strict
-- The Gloam: a great beast of the dark that drinks the light, bound long
-- ago by the old stone people in a hollow under their moonsilver vaults.
--
-- The hollow is a prison with three keepers, met in turn, each woken with
-- its own Moon bell:
--   0. The Hollow Warden, the stone watchman: slams, and at 55% snuffs the
--      lamps (shielded until they're lit again). Leaves a Warden's helm.
--   1. The Gloam Sovereign, what the vault holds: everything below, and it
--      steps through shadow at whoever keeps back. Leaves its heart and a
--      dawn cloak.
--   2. The Bellwright, who forged the bell that locked it, and rings it:
--      a toll that hurts everything close (and cracks the bell, so strike
--      then), a charge with its shoulder, and the Sovereign's dark. The
--      toughest. Leaves the mended bell, and the dawn stone on the Green.
-- After the Bellwright the hollow starts over with the Sovereign.
--
-- When a player stands in a vault's sanctum (the Moonsilver Vaults
-- creation's, behind its moon seal), the wall behind the coffer gives way
-- to a stair down to the Gloam's hollow: a round cave floored with
-- gloamstone, eight pillars round it each with a moon lamp, and the Gloam
-- altar in the middle. In a world without the vaults a hollow opens on its
-- own near a player far down instead.
--
-- Whoever is bound sleeps at the hollow's north end. Ring a Moon bell (made at a
-- workbench from moonsilver and what the night's creatures leave) at the
-- altar and it wakes, and fights in three parts:
--   1. It slams: it swipes at whoever's close and now and then rears up
--      and slams down (get back when it rears).
--   2. At 62% it drinks the light: the lamps go out, shades come for you
--      and shards of night fly. While fewer than half the lamps are lit it
--      takes only a quarter of every blow, so light them again (use them).
--   3. At 32% it rages: quicker, harder, slamming more, and at 15% it
--      drinks the light once more.
-- Beat each and everyone who fought gets its prizes: the Sovereign's heart
-- (a relic for the Curator), moonsilver, XP, and the first time each, a
-- dawn cloak, a Warden's helm and a mended bell; the first time in a world
-- the Bellwright falls a dawn stone goes up on the Green, with the names of
-- whoever beat it. The bell stays in the altar until its keeper is beaten,
-- so a fight that goes badly can be tried again.
--
-- How tough it is and how hard it hits go by the world's danger (and grow
-- with every player who fights it). It never wakes on a Peaceful world,
-- and fights only players in survival.

local world = require("@potluck/world@0.40")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	on = { true, label = "The Gloam sleeps under the vaults", order = 1 },
	health = { 240, min = 40, max = 900, label = "How much it takes to beat (Normal, one player)", order = 2 },
	hits = { 4, min = 0, max = 12, label = "How hard it swipes", order = 3 },
	shades = { 3, min = 0, max = 8, label = "Shades it sends", order = 4 },
	apart = { 300, min = 100, max = 1200, label = "How far apart hollows are without vaults", order = 5 },
	eyes = { "#e4d8ff", label = "Eye color", order = 6 },
	hide = { "#1c1826", label = "Hide color", order = 7 },
}

-- How tough it is, how hard it hits and how many shades, by the danger.
local DANGER: { [string]: { health: number, hurt: number, shades: number, speed: number } } = {
	peaceful = { health = 0, hurt = 0, shades = 0, speed = 0 },
	gentle = { health = 0.6, hurt = 0.5, shades = 0.67, speed = 0.85 },
	normal = { health = 1, hurt = 1, shades = 1, speed = 1 },
	hard = { health = 1.4, hurt = 1.5, shades = 1.34, speed = 1.2 },
}
local function danger()
	return DANGER[world.danger()] or DANGER.gentle
end

-- The three keepers: how tough, how hard they hit, how fast, and what they're
-- called (stage 0 the Warden, 1 the Sovereign, 2 the Bellwright)
local STAGES: { [number]: { name: string, health: number, hurt: number, speed: number } } = {
	[0] = { name = "The Hollow Warden", health = 0.5, hurt = 0.8, speed = 0.9 },
	[1] = { name = "The Gloam", health = 1, hurt = 1, speed = 1.1 },
	[2] = { name = "The Bellwright", health = 1.5, hurt = 1.3, speed = 0.9 },
}

local SWORDS: { [string]: number } = {
	["Wooden sword"] = 2,
	["Stone sword"] = 3,
	["Copper sword"] = 3,
	["Iron sword"] = 4,
	["Moonsilver sword"] = 5,
}

-- What's in hand bops this hard: a sword, another creation's weapon by its
-- power, or a hand.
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

local STONE, ALTAR, LAMP, SNUFFED = "Gloamstone", "Gloam altar", "Moon lamp", "Snuffed moon lamp"
local BELL, HEART, CLOAK, INGOT = "Moon bell", "Gloam's heart", "Dawn cloak", "Moonsilver ingot"
local HELM, MENDED = "Warden's helm", "Mended Moon bell"
local MOONSTONE, WALL, PILLAR, STAIR = "Moonstone", "Slate", "Polished basalt", "Slate stairs"
local LIGHTS: { [string]: boolean } = { Torch = true, Lantern = true, Candle = true, Brazier = true }

local R, H = 11, 9 -- the hollow's radius and its height in the middle
local LAMPS = 8 -- pillars round it, each with a lamp
local MOST = 24 -- hollows a world keeps track of
local BELOW = -82 -- vaults (and hollows) are only below this
local DEEP = 8 -- with this much rock over them
local LOWEST = -114 -- no hollow floor lower than this
local NEAR, GONE = 40, 56 -- the sleeper comes with a player this close, and goes with none
local REST = 60 -- seconds before a beaten Gloam gathers again
local SETTLE = 15 -- seconds with nobody fighting before it settles
local COOL = 0.45 -- a player's blows count at most this often
local RAGE, DRINK, BURST = 0.32, 0.62, 0.15
local METER = "#b48cff"
local UP = vector.create(0, 1, 0)

-- what may be dug
local NATURAL: { [string]: boolean } = {
	Stone = true, Dirt = true, Gravel = true, Sand = true, Slate = true, Sandstone = true, Cobblestone = true,
	Granite = true, Marble = true, Basalt = true, Water = true,
	["Coal ore"] = true, ["Copper ore"] = true, ["Iron ore"] = true, ["Gold ore"] = true, ["Crystal ore"] = true, ["Moonsilver ore"] = true,
	Glowcap = true,
}
-- and what it may put its own blocks over while it builds
local OURS: { [string]: boolean } = {
	Air = true, [STONE] = true, [ALTAR] = true, [LAMP] = true, [SNUFFED] = true, [PILLAR] = true, [STAIR] = true,
}

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function cell(at: vector): vector
	return v(math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether a block is in this world (the vaults' are the Moonsilver Vaults
-- creation's): only a yes is kept, since that creation may start later.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if not here[name] and pcall(world.kind, name) then
		here[name] = true
	end
	return here[name] == true
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "gloam", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "gloam")
		end
	end)
end

-- ---- what's kept ----

-- each hollow: the altar's cell (its middle on the floor), where the way in
-- starts, how many stairs it has, whether it's built, whether a bell is in
-- its altar, how many times its Gloam was beaten, and which keeper is next
-- (0 to 2; one with none is a hollow from before the Warden: the Sovereign)
type Hollow = { at: vector, from: vector, stairs: number, sanctum: boolean, built: boolean, bell: boolean, beaten: number, stage: number?, belfry: boolean? }
local hollows: { Hollow } = store.get("hollows") or {}
-- who has had a dawn cloak, by name
local cloaks: { [string]: boolean } = store.get("cloaks") or {}
-- players told of the Gloam on their first dark night, by name
local heard: { [string]: boolean } = store.get("heard") or {}
-- the dawn stone on the Green: where, and who beat the Gloam
type Dawn = { at: vector?, names: { string } }
local dawn: Dawn = store.get("dawn") or { names = {} }

local function save()
	store.set("hollows", hollows)
end

-- ---- where things are in a hollow ----

-- how high the hollow is (in blocks of air) this far out, by the square
local function height(d2: number, top: number?): number
	return (top or H) - math.floor(d2 / ((R + 0.5) * (R + 0.5)) * 4)
end

local BELFRY = v(0, 0, 46) -- the Bellwright's arena lies this far south of the hollow
local TALL = H + 12 -- and its roof is this high in the middle, so the bell hangs well clear of the Bellwright

-- where a hollow's fight is: the hollow itself, or for the Bellwright, the
-- belfry, a round hall of its own further off, with its great bell hung
-- over the altar
local function site(h: Hollow): vector
	return if h.stage == 2 then h.at + BELFRY else h.at
end

local function lamp_ring(c: vector): { vector }
	local out = {}
	for k = 0, LAMPS - 1 do
		local a = (k + 0.5) * 2 * math.pi / LAMPS
		table.insert(out, c + v(math.floor(math.cos(a) * 8 + 0.5), 2, math.floor(math.sin(a) * 8 + 0.5)))
	end
	return out
end

local function lamp_cells(h: Hollow): { vector }
	return lamp_ring(site(h))
end

-- where the Gloam sleeps: the hall's north end
local function bed(h: Hollow): vector
	return site(h) + v(0.5, 0, -4.5)
end

local function nearest_hollow(at: vector, within: number): number?
	local best, best_d = nil, within
	for i, h in hollows do
		local d = vector.magnitude(at - h.at)
		if h.belfry then
			d = math.min(d, vector.magnitude(at - (h.at + BELFRY)))
		end
		if d < best_d then
			best, best_d = i, d
		end
	end
	return best
end

local function in_hollow(h: Hollow, at: vector): boolean
	local c = site(h)
	return flat(at, c + v(0.5, 0, 0.5)) < R + 1 and at.y > c.y - 2 and at.y < c.y + (if h.stage == 2 then TALL else H)
end

-- the players in survival in a hollow
local function fighters(h: Hollow)
	local out = {}
	for _, p in world.players() do
		if world.pockets(p) ~= nil and in_hollow(h, p.position) then
			table.insert(out, p)
		end
	end
	return out
end

-- ---- building it ----

-- what's left to put down: a place, a block ("" to dig), the way a stair
-- faces, and whether it may go through the vault's moonstone
type Work = { at: vector, name: string, facing: string?, force: boolean? }
local work: { Work } = {}
local done = 0
local building: number? = nil
local building_belfry = false

local function plan(i: number, belfry: boolean?)
	local h = hollows[i]
	local c = if belfry then h.at + BELFRY else h.at
	local top = if belfry then TALL else H
	work, done = {}, 0
	local function put(at: vector, name: string, facing: string?, force: boolean?)
		table.insert(work, { at = at, name = name, facing = facing, force = force })
	end
	-- the hollow: a gloamstone floor under a dome of slate
	local inner, outer = (R + 0.5) * (R + 0.5), (R + 1.5) * (R + 1.5)
	for dx = -R - 1, R + 1 do
		for dz = -R - 1, R + 1 do
			local d2 = dx * dx + dz * dz
			if d2 <= outer then
				local within = d2 <= inner
				local up = if within then height(d2, top) else 0
				put(c + v(dx, -1, dz), if within then STONE else WALL)
				for dy = 0, top do
					put(c + v(dx, dy, dz), if dy < up then "" else WALL)
				end
			end
		end
	end
	-- the pillars, each with its lamp
	for _, lamp in lamp_ring(c) do
		local base = lamp - v(0, 2, 0)
		local d = base - c
		for dy = 0, height(d.x * d.x + d.z * d.z, top) - 1 do
			put(base + v(0, dy, 0), if dy == 2 then LAMP else PILLAR)
		end
	end
	put(c, ALTAR)
	if belfry then
		-- the great bell, hung over the altar from the roof by a chain, a
		-- cracked bell of moonstone (slate where there is none) rimmed in basalt
		local hide = if exists(MOONSTONE) then MOONSTONE else WALL
		for dy = 16, 20 do
			put(c + v(0, dy, 0), PILLAR)
		end
		local rings = { { 15, 1 }, { 14, 2 }, { 13, 2 }, { 12, 3 }, { 11, 3 } }
		for _, ring in rings do
			local dy, r = ring[1], ring[2]
			for dx = -r, r do
				for dz = -r, r do
					if dx * dx + dz * dz <= r * r + 1 then
						put(c + v(dx, dy, dz), hide)
					end
				end
			end
		end
		for dx = -3, 3 do
			for dz = -3, 3 do
				if dx * dx + dz * dz <= 10 and dx * dx + dz * dz >= 5 then
					put(c + v(dx, 10, dz), PILLAR)
				end
			end
		end
		return
	end
	-- the way in, from its start north to the hollow: a stair, then two
	-- level steps; its first row (through the vault's wall) last of all,
	-- so nobody walks in before it's done
	local s, n = h.from, h.stairs
	local function row(j: number, floor: number, stair: boolean)
		local z = s.z - j
		for x = -2, 2 do
			local at = v(s.x + x, floor, z)
			if math.abs(x) == 2 then
				for dy = -1, 3 do
					put(at + v(0, dy, 0), WALL)
				end
			else
				put(at - UP, WALL)
				-- a stair's high side toward the start, so it goes down north
				put(at, if stair then STAIR else "", if stair then "south" else nil)
				put(at + UP, "")
				put(at + UP * 2, "")
				if stair then
					put(at + UP * 3, "")
				end
				put(at + UP * (if stair then 4 else 3), WALL)
			end
		end
	end
	for j = 1, n do
		row(j, s.y - j, true)
	end
	for j = n + 1, n + 2 do
		row(j, s.y - n, false)
	end
	if h.sanctum then
		-- through the sanctum's back wall, keeping its moonstone floor
		for x = -1, 1 do
			for dy = 0, 2 do
				put(s + v(x, dy, 0), "", nil, true)
			end
		end
	else
		row(0, s.y, false)
	end
end

-- puts down a few hundred blocks a tick
local function step()
	local last = math.min(done + 250, #work)
	for k = done + 1, last do
		local w = work[k]
		local b = world.block(w.at)
		if w.force or NATURAL[b] or OURS[b] or b == WALL then
			local name = if w.name == "" then "Air" else w.name
			if b ~= name then
				if w.facing then
					world.set_block(w.at, name, w.facing)
				else
					world.set_block(w.at, name)
				end
			end
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		local i = building
		local belfry = building_belfry
		building, building_belfry = nil, false
		if i and belfry then
			hollows[i].belfry = true
			save()
		elseif i then
			local h = hollows[i]
			h.built = true
			save()
			for _, p in world.players() do
				if vector.magnitude(p.position - h.from) < 10 then
					tell(p, if h.sanctum then "Behind the coffer, the stone gives way to a stair." else "Something vast breathes, just north of here.")
				end
			end
		end
	end
end

-- nothing cuts the hollow's floor, altar or lamps
for _, b in { STONE, ALTAR, LAMP, SNUFFED } do
	world.drops(b, { gives = false, level = 9 })
end

-- ---- finding a place ----

-- Where the way down starts if a player stands in a vault's sanctum: the
-- middle of its back wall, at the floor. A sanctum is floored and roofed in
-- moonstone three blocks over the floor, with walls two either side of its
-- middle and its back wall north.
local function sanctum_at(p): vector?
	local at = cell(p.position)
	local function stone(dx: number, dy: number, dz: number): boolean
		return world.block(at + v(dx, dy, dz)) == MOONSTONE
	end
	if not stone(0, -1, 0) or not stone(0, 3, 0) or stone(0, 0, 0) then
		return nil
	end
	local back = nil
	for dz = 1, 3 do
		if stone(0, 0, -dz) then
			back = dz
			break
		end
	end
	local west, east = nil, nil
	for dx = 1, 3 do
		if not west and stone(-dx, 0, 0) then
			west = dx
		end
		if not east and stone(dx, 0, 0) then
			east = dx
		end
	end
	if not back or not west or not east or west + east ~= 4 then
		return nil
	end
	return at + v(east - 2, 0, -back)
end

local function far_from_others(at: vector, apart: number): boolean
	for _, h in hollows do
		if flat(h.at, at) < apart then
			return false
		end
	end
	return true
end

local function open(from: vector, stairs: number, sanctum: boolean)
	local floor = from.y - stairs
	local h: Hollow = {
		at = v(from.x, floor, from.z - stairs - 2 - R),
		from = from,
		stairs = stairs,
		sanctum = sanctum,
		built = false,
		bell = false,
		beaten = 0,
		stage = 0,
	}
	table.insert(hollows, h)
	building = #hollows
	plan(#hollows)
	save()
end

-- Whether a hollow should open for a player: behind a vault's sanctum, or
-- where there are no vaults, near anyone far enough down.
local function look(p)
	local pos = p.position
	-- the Long Dusk has finds of its own
	if world.place(pos) == "dusk" then
		return
	end
	if pos.y > BELOW or #hollows >= MOST then
		return
	end
	if exists("Moonsilver coffer") then
		local s = sanctum_at(p)
		if s and far_from_others(s, 40) then
			open(s, math.clamp(s.y - LOWEST, 0, 8), true)
		end
	elseif world.top(pos.x, pos.z) >= pos.y + DEEP and pos.y > LOWEST and far_from_others(pos, knobs.apart) then
		open(cell(pos), 0, false)
	end
end

-- ---- the lamps ----

local function lit(h: Hollow): number
	local n = 0
	for _, at in lamp_cells(h) do
		if world.block(at) == LAMP then
			n += 1
		end
	end
	return n
end

local function relight_all(h: Hollow)
	for _, at in lamp_cells(h) do
		if world.block(at) == SNUFFED then
			world.set_block(at, LAMP)
		end
	end
end

local function snuff(h: Hollow)
	for _, at in lamp_cells(h) do
		if world.block(at) == LAMP then
			world.set_block(at, SNUFFED)
		end
	end
	sound.play("snuff", { at = h.at, volume = 1 })
end

-- ---- the Gloam ----

local HIDE, DARK, VEIN = knobs.hide, "#0c0a12", "#7a58c8"
local EYE, PUPIL, MAW, BONE = knobs.eyes, "#120a1e", "#5a3a9a", "#d8d0e8"

-- The keepers' bodies are painted Blockbench models (warden.bbmodel,
-- sovereign.bbmodel and bellwright.bbmodel, made by
-- tools/bosses/make_bosses.py: cubes laid out as in the boss mockups, every
-- face painted, glowing parts on cubes named "glow"). Each has the arm and
-- leg on each side the game wants for its clips: the limbs are cut at the
-- elbows and knees and move by the big characters' baked clips (KayKit's
-- Rig_Large, tools/anim/bake_kaykit.py). A cube's name says what it is: the
-- ones for limbs swing, "plate_" ones are only there while the Warden has
-- its plates, "bare_" ones only once they're off.
local LIMBS = { "^arm", "^hand", "^thigh", "^shin", "^foot", "^knee" }
local GLOWS = { "eye", "core", "rim", "rib", "tip" }

local function dimmed(color: string, by: number): string
	local r, g, b = tonumber(string.sub(color, 2, 3), 16) or 0, tonumber(string.sub(color, 4, 5), 16) or 0, tonumber(string.sub(color, 6, 7), 16) or 0
	return string.format("#%02x%02x%02x", math.floor(r * by), math.floor(g * by), math.floor(b * by))
end

-- a model's cubes as a body, keeping those `keep` says yes to; `dim` darkens
-- what doesn't glow
local function from_model(file: string, scale: number, keep: (string) -> boolean, dim: number?)
	local out = {}
	for _, part in world.model(file, scale) :: { any } do
		local name = part[1] :: string
		if keep(name) then
			for _, pattern in LIMBS do
				if string.find(name, pattern) then
					part.leg = true
				end
			end
			if part.glow then
				for _, word in GLOWS do
					if string.find(name, word) then
						part.light = 0.4
					end
				end
			elseif dim then
				part.color = dimmed(part.color, dim)
			end
			table.insert(out, part)
		end
	end
	return out
end

-- The Hollow Warden: an armored colossus, slate plates over a hollow chest
-- with a cold core where the vault's lamps hung, a tower slab on its left
-- forearm and a tiny horned helm with one slit eye. `bare`: its plates burst
-- off and the core is open.
local function warden_body(bare: boolean)
	return from_model("warden.bbmodel", 0.85, function(name)
		return not string.find(name, if bare then "^plate" else "^bare")
	end)
end

-- The Gloam Sovereign: tall and thin, arms nearly to the ground, a pale
-- skull mask on a black body, ribs lit through a torn chest, a crown of
-- black glass antlers and a ragged cloak. `veil`: the Dusk Veil, all of it
-- dark but its eyes.
local function sovereign_body(veil: boolean)
	return from_model("sovereign.bbmodel", 0.78, function(name)
		return not (veil and (string.find(name, "rib") or string.find(name, "tip")))
	end, if veil then 0.25 else nil)
end

-- The Bellwright: a hunched brute, rock hide veined with moonsilver, an
-- iron mask with amber eyes, one huge fist and one small arm hauling a
-- rope, and the cracked moonsilver bell on its back.
local function bellwright_body()
	return from_model("bellwright.bbmodel", 0.85, function(_name)
		return true
	end)
end

-- The keepers' resting places, a stone heap with a dim core, and the dust
local function heap_body()
	return {
		{ "mass", size = { 4.4, 1.5, 3.4 }, at = { 0, 0.75, 0.3 }, color = "#262b37" },
		{ "shoulder_l", size = { 1.6, 1.0, 1.8 }, at = { -1.6, 1.8, 0.2 }, color = "#303644" },
		{ "shoulder_r", size = { 1.6, 1.0, 1.8 }, at = { 1.6, 1.8, 0.2 }, color = "#303644" },
		{ "head", size = { 1.1, 0.9, 1.1 }, at = { 0, 1.4, -1.6 }, color = "#15181f" },
		{ "slit", size = { 0.7, 0.08, 0.06 }, at = { 0, 1.5, -2.17 }, color = "#6a7a8a", glow = true },
		{ "core", size = { 0.8, 0.5, 0.3 }, at = { 0, 1.1, -1.4 }, color = "#cff6ff", glow = true },
		{ "arm_l", size = { 0.9, 0.8, 2.0 }, at = { -2.1, 0.5, -0.9 }, color = "#363c4b" },
		{ "arm_r", size = { 0.9, 0.8, 2.0 }, at = { 2.1, 0.5, -0.9 }, color = "#363c4b" },
	}
end

local Asleep = world.creature {
	name = "The Gloam (asleep)",
	speed = 0.5,
	count = 0,
	home = "here",
	size = { 2.8, 1.6, 2.8 },
	behaviors = { wander = false },
	body = {
		{ "body", size = { 2.8, 1.3, 2.6 }, at = { 0, 0.65, 0.2 }, color = HIDE },
		{ "veins", size = { 2.84, 0.1, 1.9 }, at = { 0, 0.95, 0.3 }, color = VEIN, glow = true },
		{ "mane", size = { 2.4, 0.5, 1.4 }, at = { 0, 1.45, -0.2 }, color = DARK },
		{ "tail", size = { 2.2, 0.45, 0.5 }, at = { 0.2, 0.23, 1.6 }, color = DARK },
		{ "head", size = { 1.4, 0.9, 1.1 }, at = { -0.3, 0.45, -1.45 }, color = HIDE },
		{ "lid_left", size = { 0.4, 0.06, 0.05 }, at = { -0.66, 0.6, -2.02 }, color = MAW, glow = true },
		{ "lid_right", size = { 0.4, 0.06, 0.05 }, at = { 0.06, 0.6, -2.02 }, color = MAW, glow = true },
		{ "horn_left", size = { 0.2, 0.2, 0.7 }, at = { -0.9, 0.9, -1.2 }, color = BONE },
		{ "horn_right", size = { 0.2, 0.2, 0.7 }, at = { 0.3, 0.9, -1.2 }, color = BONE },
		{ "claws", size = { 1.8, 0.3, 0.6 }, at = { 0.4, 0.15, -1.6 }, color = BONE },
	},
}

local AsleepStone = world.creature {
	name = "The keeper (asleep)",
	speed = 0.5,
	count = 0,
	home = "here",
	size = { 3.4, 2.4, 3.4 },
	behaviors = { wander = false },
	body = heap_body(),
}

local function keeper(name: string, size: { number }, body: any, speed: number?, clip: string?)
	return world.creature {
		name = name,
		speed = speed or 0.1,
		count = 0,
		home = "here",
		size = size,
		behaviors = { wander = false },
		body = body,
		clip = clip,
	}
end

local W_SIZE, S_SIZE, B_SIZE = { 3.2, 5.4, 3.2 }, { 2.0, 6.4, 2.0 }, { 3.6, 5.2, 3.6 }
local w_plated, w_bare, s_body, s_veil, b_body = warden_body(false), warden_body(true), sovereign_body(false), sovereign_body(true), bellwright_body()

-- every form a keeper takes: standing, up for its slam (`rear`), and the
-- rest by clip: the Warden feeding on the lamps, then shedding its plates;
-- the Sovereign sunk into a pool of shadow or wrapped in its veil; the
-- Bellwright ringing its bell and changing as it cracks
local forms: { [number]: { [string]: any } } = {
	[0] = {
		stand = keeper("The Hollow Warden", W_SIZE, w_plated, 1.4),
		rear = keeper("The Hollow Warden (slamming)", W_SIZE, w_plated, nil, "slam"),
		feed = keeper("The Hollow Warden (feeding)", W_SIZE, w_plated, nil, "flex"),
		burst = keeper("The Hollow Warden (breaking)", W_SIZE, w_bare, nil, "transform"),
		bare = keeper("The Hollow Warden (bare)", W_SIZE, w_bare, 1.4),
		barerear = keeper("The Hollow Warden (bare, slamming)", W_SIZE, w_bare, nil, "slam"),
	},
	[1] = {
		stand = keeper("The Gloam", S_SIZE, s_body, 1.4),
		rear = keeper("The Gloam (sweeping)", S_SIZE, s_body, nil, "slash"),
		veil = keeper("The Gloam (veiled)", S_SIZE, s_veil, 1.4, "transform"),
		pool = keeper("The Gloam (in shadow)", { 1.4, 0.5, 1.4 }, {
			{ "pool", size = { 3.2, 0.12, 3.2 }, at = { 0, 0.06, 0 }, color = "#06050a" },
			{ "pool_in", size = { 2.2, 0.16, 2.2 }, at = { 0, 0.08, 0 }, color = "#120c1e" },
			{ "eye_l", size = { 0.34, 0.12, 0.14 }, at = { -0.36, 0.2, -0.5 }, color = EYE, glow = true, light = 0.3 },
			{ "eye_r", size = { 0.34, 0.12, 0.14 }, at = { 0.36, 0.2, -0.5 }, color = EYE, glow = true, light = 0.3 },
		}, 1.4),
	},
	[2] = {
		stand = keeper("The Bellwright", B_SIZE, b_body, 1.4),
		rear = keeper("The Bellwright (haymaker)", B_SIZE, b_body, nil, "punch"),
		toll = keeper("The Bellwright (tolling)", B_SIZE, b_body, nil, "slam"),
		change = keeper("The Bellwright (cracking)", B_SIZE, b_body, nil, "transform"),
	},
}
-- what they become when beaten (spawned in place, so the beaten keeper's own
-- code is done with)
local dying: { [number]: any } = {
	[0] = keeper("The Hollow Warden (falling)", W_SIZE, w_bare, nil, "death"),
	[1] = keeper("The Gloam (falling)", S_SIZE, s_body, nil, "death"),
	[2] = keeper("The Bellwright (falling)", B_SIZE, b_body, nil, "death"),
}
-- the Warden's plates burst off in its last part
local BARE_OF: { [string]: string } = { stand = "bare", rear = "barerear" }

-- where a keeper's slam, sweep or toll will land: a square on the floor
local function ring_body(half: number)
	local parts = {}
	local long = half
	for _, sg in { -1, 1 } do
		for _, at in { -0.5, 0.5 } do
			table.insert(parts, { "edge", size = { long, 0.1, 0.3 }, at = { at * long, 0.06, sg * half }, color = "#ffd28a", glow = true })
			table.insert(parts, { "edge", size = { 0.3, 0.1, long }, at = { sg * half, 0.06, at * long }, color = "#ffd28a", glow = true })
		end
	end
	return parts
end
local Mark = world.creature {
	name = "Danger mark",
	speed = 0.1,
	count = 0,
	home = "here",
	size = { 1, 0.2, 1 },
	behaviors = { wander = false },
	body = ring_body(5.5),
}

-- the Warden's chain: eight links and a hook, out along its way
local function chain_body()
	local parts = {}
	for i = 0, 7 do
		table.insert(parts, { "link", size = { 0.34, 0.34, 0.9 }, at = { 0, 2.0, -(0.5 + i) }, color = if i % 2 == 0 then "#8a94a8" else "#cfd8e8", glow = i % 2 == 1 })
	end
	table.insert(parts, { "hook", size = { 0.8, 0.8, 0.8 }, at = { 0, 2.0, -8.4 }, color = "#aee8ff", glow = true })
	return parts
end
local Chain = world.creature {
	name = "The Warden's chain",
	speed = 0.1,
	count = 0,
	home = "here",
	size = { 1.4, 1.2, 1.4 },
	behaviors = { wander = false },
	body = chain_body(),
}

-- a keeper in its present form, by what it's doing; the Warden's last part
-- has no plates
local function reform(self, how: string)
	local stage = self.stage or 1
	if stage == 0 and self.bare then
		how = BARE_OF[how] or how
	end
	if self.how ~= how then
		self.how = how
		self:become(forms[stage][how] or forms[stage].stand)
	end
end

-- the kinds an awake keeper can be in
local awake_kinds = {}
for _, set in forms do
	for _, k in set do
		table.insert(awake_kinds, k)
	end
end

-- where a keeper sleeps
local function sleeper(stage: number)
	return if stage == 1 then Asleep else AsleepStone
end

-- the Sovereign's standing form holds the handlers the others share
local Gloam = forms[1].stand

local Shade = world.creature {
	name = "Gloam shade",
	speed = 2.4,
	count = 0,
	home = "here",
	flies = true,
	size = { 0.6, 0.9, 0.6 },
	behaviors = { wander = false },
	body = {
		{ "wisp", size = { 0.52, 0.6, 0.52 }, at = { 0, 0.55, 0 }, color = "#120e1a", head = true },
		{ "tail", size = { 0.3, 0.32, 0.3 }, at = { 0, 0.16, 0.06 }, color = "#241c34" },
		{ "eye_left", size = { 0.17, 0.19, 0.03 }, at = { -0.12, 0.66, -0.27 }, color = EYE, glow = true, head = true },
		{ "pupil_left", size = { 0.08, 0.1, 0.03 }, at = { -0.11, 0.65, -0.29 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.17, 0.19, 0.03 }, at = { 0.12, 0.66, -0.27 }, color = EYE, glow = true, head = true },
		{ "pupil_right", size = { 0.08, 0.1, 0.03 }, at = { 0.11, 0.65, -0.29 }, color = PUPIL, head = true },
	},
}

-- the fight in each hollow, outside the creatures so their kinds can share
-- it: when the Gloam last stirred, a count that changes when a fight ends
-- (so its shades go), a bell just rung, who hit it, and when it may come
-- back after it was beaten
local stirred: { [number]: number } = {}
local awake: { [number]: boolean } = {}
local fights: { [number]: number } = {}
local waking: { [number]: boolean } = {}
local hitters: { [number]: { [string]: boolean } } = {}
local resting: { [number]: number } = {}
local metered: { [number]: boolean } = {}
local last_hit: { [number]: number } = {}
-- the rubble the ceiling has dropped in a fight: floor and block cells
local rubble: { [number]: { vector } } = {}
-- where a beaten keeper falls facing
local fall_to: vector? = nil

local function stale(i: number): boolean
	return world.time() - (stirred[i] or -10) > 2
end

local function show_meter(p, self)
	ui.meter(p, "gloam_meter", math.clamp(self.health / self.most, 0, 1), { color = METER })
	metered[p.id] = true
end

local function hide_meters(h: Hollow)
	for _, p in world.players() do
		if metered[p.id] and vector.magnitude(p.position - h.at) < 80 then
			metered[p.id] = nil
			ui.meter(p, "gloam_meter", nil)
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

function Asleep:spawned()
	self.hollow = nearest_hollow(self.position, 30)
	self.breath_in = world.random(2, 5)
end

local function wake(self, h: Hollow)
	local d = danger()
	local crew = math.max(#fighters(h), 1)
	self.stage = h.stage or 1
	self.how, self.bare = nil, false
	reform(self, "stand")
	self.phase = 1
	self.crew = crew
	self.most = knobs.health * d.health * STAGES[self.stage].health * (1 + 0.6 * (crew - 1))
	self.health = self.most
	self.slam_in, self.swipe_in, self.throw_in, self.look_in = 5, 1, 3, 0
	self.alone = 0
	self.rearing = 0
	self.burst = false
	self.cracked, self.tolling, self.ramming, self.dashing = 0, 0, 0, 0
	self.step_in, self.toll_in, self.ram_in = 3, 8, 6
	self.busy, self.chain_in, self.chaining, self.rock_in, self.rest = 0, 9, 0, 3, 0
	fights[self.hollow] = (fights[self.hollow] or 0) + 1
	awake[self.hollow] = true
	hitters[self.hollow] = {}
	relight_all(h)
	sound.play("roar", { at = self, volume = 1 })
	for _, p in fighters(h) do
		tell(p, STAGES[self.stage].name .. " wakes! The violet bar is its strength.")
		show_meter(p, self)
	end
end

function Asleep:tick(dt: number)
	local i = self.hollow
	local h = if i then hollows[i] else nil
	if not i or not h or not knobs.on or danger().health == 0 or not world.nearest_player(self.position, GONE) then
		self:remove()
		return
	end
	stirred[i] = world.time()
	self:stop()
	if waking[i] then
		waking[i] = nil
		wake(self, h)
		return
	end
	self.breath_in -= dt
	if self.breath_in <= 0 then
		self.breath_in = world.random(5, 8)
		sound.play("breath", { at = self, volume = 0.7 })
	end
end

-- shards of night, at whoever keeps back
local function shard(self, p, d)
	self:throw({ at = p.position + v(0, 1.2, 0), look = "stone", speed = 14, drop = 0.3, power = 3 }, function(_at, _block, _creature, player)
		if player and world.pockets(player) ~= nil then
			world.hurt(player, 3 * d.hurt, { from = self.position })
		end
	end)
end

local function send_shades(self, h: Hollow)
	local d = danger()
	local n = math.min(8, math.floor(knobs.shades * d.shades + 0.5) + (self.crew or 1) - 1 + (if self.stage == 2 then 1 else 0))
	local lamps = lamp_cells(h)
	local c = site(h)
	for k = 1, n do
		local lamp = lamps[(k * 3) % #lamps + 1]
		world.spawn(Shade, c + (lamp - c) * 0.6 + v(0.5, 0.5, 0.5))
	end
end

-- rubble the ceiling dropped stays until the fight is over
local function clear_rubble(i: number)
	for _, at in rubble[i] or {} do
		if world.block(at) == "Cobblestone" then
			world.set_block(at, "Air")
		end
	end
	rubble[i] = {}
end

local function settle(self, h: Hollow)
	fights[self.hollow] = (fights[self.hollow] or 0) + 1
	awake[self.hollow] = nil
	relight_all(h)
	hide_meters(h)
	clear_rubble(self.hollow)
	h.bell = true
	save()
	for _, p in world.players() do
		if vector.magnitude(p.position - site(h)) < 30 then
			tell(p, "The Gloam settles back to sleep. The bell stays.")
		end
	end
	self.how = nil
	self:become(sleeper(self.stage or 1))
	self.breath_in = 3
end

-- whether `a` is within a square of half-width `half` round `b`: how the
-- danger marks are drawn
local function within(a: vector, b: vector, half: number): boolean
	return math.abs(a.x - b.x) < half and math.abs(a.z - b.z) < half and math.abs(a.y - b.y) < 3
end
local MARK = 5.7 -- slams, sweeps and tolls reach this far each way, as the marks show

-- the floor marks where a blow will land
local function mark(at: vector)
	world.spawn(Mark, at)
end

-- the toll's shockwave: three rings of light run out over the floor, one
-- after another, as far as the toll reaches
local function ring_kind(name: string, r: number, dots: number)
	local parts = {}
	for k = 0, dots - 1 do
		local a = k * 2 * math.pi / dots
		table.insert(parts, { "dot", size = { 0.7, 0.18, 0.7 }, at = { math.cos(a) * r, 0.12, math.sin(a) * r }, color = "#aee8ff", glow = true })
	end
	return world.creature {
		name = name,
		speed = 0.1,
		count = 0,
		home = "here",
		size = { 1, 0.2, 1 },
		behaviors = { wander = false },
		body = parts,
	}
end
local TollRings = { ring_kind("Toll ring near", 2.2, 12), ring_kind("Toll ring mid", 4.2, 20), ring_kind("Toll ring far", 6.2, 28) }
for _, k in TollRings do
	function k:tick(dt: number)
		self.age = (self.age or 0) + dt
		if self.age > 0.55 then
			self:remove()
		end
	end
end
local function toll_rings(at: vector)
	for i, k in TollRings do
		world.after((i - 1) * 0.14, function()
			world.spawn(k, at)
		end)
	end
end

function Mark:tick(dt: number)
	self.age = (self.age or 0) + dt
	if self.age > 1.5 then
		self:remove()
	end
end

-- the slam landing: everyone close is hurt, so step back when it rears
local function slam(self, h: Hollow, d)
	reform(self, "stand")
	sound.play("slam", { at = self, volume = 1 })
	for _, p in fighters(h) do
		if within(p.position, self.position, MARK) and knobs.hits > 0 then
			world.hurt(p, knobs.hits * 1.6 * d.hurt * STAGES[self.stage].hurt * (if self.phase == 3 then 1.25 else 1), { from = self.position })
		end
	end
	self.slam_in = if self.phase == 3 then 4.5 else 7
	-- the Warden's fists stay planted: a free blow
	if self.stage == 0 then
		self.cracked = 0.8
	end
end

-- rock falls from the roof: squares of floor light up, then the ceiling
-- comes down on them and some of it stays
local function rockfall(self, h: Hollow, target)
	local i = self.hollow
	local c = site(h)
	local at = target.position + v(world.random(-2, 2), 0, world.random(-2, 2))
	local off = vector.create(at.x - c.x, 0, at.z - c.z)
	if vector.magnitude(off) > R - 3 then
		off = vector.normalize(off) * (R - 3)
	end
	local mid = v(math.floor(c.x + off.x), c.y, math.floor(c.z + off.z))
	local floor = {}
	for dx = -1, 1 do
		for dz = -1, 1 do
			local cellp = mid + v(dx, -1, dz)
			if world.block(cellp) == STONE then
				world.set_block(cellp, LAMP)
				table.insert(floor, cellp)
			end
		end
	end
	sound.play("rumble", { at = mid, volume = 1, caption = "The roof shakes" })
	local d = danger()
	world.after(1.6, function()
		for _, cellp in floor do
			if world.block(cellp) == LAMP then
				world.set_block(cellp, STONE)
			end
		end
		sound.play("slam", { at = mid, volume = 1, caption = "Rock falls" })
		local mine = hollows[i]
		if not mine then
			return
		end
		for _, q in fighters(mine) do
			if within(q.position, mid, 2.4) and knobs.hits > 0 then
				world.hurt(q, knobs.hits * 1.0 * d.hurt, { from = self.position })
			end
		end
		rubble[i] = rubble[i] or {}
		for _, lump in { mid, mid + UP, mid + v(1, 0, 0), mid + v(-1, 0, 1) } do
			if world.block(lump) == "Air" and #(rubble[i] :: { vector }) < 14 then
				world.set_block(lump, "Cobblestone")
				table.insert(rubble[i] :: { vector }, lump)
			end
		end
	end)
end

-- the Warden's chain: it flies out along the floor, and after a breath the
-- one it caught is hauled in, unless it was struck or got away
local chain_to: vector? = nil
local chain_cut: { [number]: boolean } = {}

function Chain:spawned()
	self.hollow = nearest_hollow(self.position, 60)
	self.dies = world.time() + 1.2
	if chain_to then
		self:face(chain_to)
	end
end

function Chain:tick(_dt: number)
	self:stop()
	if world.time() > self.dies then
		self:remove()
	end
end

function Chain:hit(player, _shot)
	local i = self.hollow
	if i then
		chain_cut[i] = true
	end
	sound.play("swipe", { at = self, volume = 1, pitch = 1.4, caption = "The chain is struck" })
	if world.pockets(player) ~= nil then
		tell(player, "The chain breaks!")
	end
	self:remove()
end

local function throw_chain(self, p)
	local from = self.position
	local dir = vector.create(p.position.x - from.x, 0, p.position.z - from.z)
	chain_to = from + vector.normalize(dir) * 8
	chain_cut[self.hollow] = false
	world.spawn(Chain, from + vector.normalize(dir) * 0.8)
	sound.play("swipe", { at = self, volume = 1, pitch = 0.5, caption = "A chain rattles" })
	tell(p, "The Warden throws its chain! Strike it, or run!")
end

function Gloam:tick(dt: number)
	local i = self.hollow
	local h = if i then hollows[i] else nil
	local d = danger()
	if not i or not h or not knobs.on or d.health == 0 then
		if h then
			hide_meters(h)
			relight_all(h)
			clear_rubble(i)
		end
		if i then
			awake[i] = nil
		end
		self:remove()
		return
	end
	stirred[i] = world.time()
	awake[i] = true
	-- who's fighting, every half second
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = 0.5
		local all = fighters(h)
		if #all == 0 then
			self.alone += 0.5
			if self.alone >= SETTLE then
				settle(self, h)
				return
			end
		else
			self.alone = 0
		end
		-- more players coming to the fight make it tougher
		if #all > self.crew then
			local more = knobs.health * d.health * STAGES[self.stage].health * 0.6 * (#all - self.crew)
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
		self.lit = lit(h)
	end
	local p = by_id(self.target)
	if not p then
		self:stop()
		return
	end
	local st = STAGES[self.stage]
	local speed = 1.4 * d.speed * st.speed * (if self.phase == 3 then 1.5 else 1)
	-- changing: feeding on the lamps, shedding plates, the bell cracking
	if self.busy > 0 then
		self.busy -= dt
		self:stop()
		self:face(p.position)
		if self.busy <= 0 then
			reform(self, "stand")
		end
		return
	end
	-- the ceiling comes down in the last part, on whoever stands still
	if self.phase == 3 and self.stage ~= 1 then
		self.rock_in -= dt
		if self.rock_in <= 0 then
			self.rock_in = 3.5
			rockfall(self, h, p)
		end
	end
	-- the cracked bell: winded, and open to blows
	if self.cracked > 0 then
		self.cracked -= dt
		self:stop()
		return
	end
	-- the toll: it lifts the bell, then everything close is struck
	if self.tolling > 0 then
		self.tolling -= dt
		self:stop()
		if self.tolling <= 0 then
			sound.play("bell", { at = self, volume = 1, pitch = 0.5, caption = "The great bell tolls" })
			toll_rings(self.position)
			for _, q in fighters(h) do
				if within(q.position, self.position, MARK) and knobs.hits > 0 then
					world.hurt(q, knobs.hits * 1.2 * d.hurt * st.hurt, { from = self.position })
				end
			end
			-- the last toll calls a shade out of the wall
			if self.phase == 3 then
				send_shades(self, h)
			end
			if self.again then
				-- from the bell's cracking on, tolls come in pairs
				self.again = false
				self.tolling = 0.9
				mark(self.position)
				return
			end
			reform(self, "stand")
			self.cracked = 3
			for _, q in fighters(h) do
				tell(q, "The bell cracks! Strike now!")
			end
		end
		return
	end
	-- the charge: it lowers its shoulder, then runs where you were
	if self.ramming > 0 then
		local before = self.ramming
		self.ramming -= dt
		if before > 0.9 then
			self:stop()
			self:face(p.position)
		else
			if not self.ram_to then
				self.ram_to = p.position
			end
			self:walk_to(self.ram_to, 8 * d.speed)
		end
		if self.ramming <= 0 then
			self.ram_to = nil
			self:stop()
			sound.play("slam", { at = self, volume = 1 })
			for _, q in fighters(h) do
				if flat(q.position, self.position) < 3.2 and knobs.hits > 0 then
					world.hurt(q, knobs.hits * 1.8 * d.hurt * st.hurt, { from = self.position })
				end
			end
			self.cracked = 2
		end
		return
	end
	-- rearing up: it slams when it lands
	if self.rearing > 0 then
		self.rearing -= dt
		self:stop()
		if self.rearing <= 0 then
			slam(self, h, d)
		end
		return
	end
	-- the chain: out, a breath, then the haul
	if self.chaining > 0 then
		self.chaining -= dt
		self:stop()
		self:face(p.position)
		if self.chaining <= 0 then
			if not chain_cut[i] and flat(p.position, self.position) <= 12 then
				local dir = vector.create(p.position.x - self.position.x, 0, p.position.z - self.position.z)
				world.send(p, self.position + vector.normalize(dir) * 3.8, "the Warden's grip")
				world.hurt(p, 1.5 * knobs.hits * d.hurt * st.hurt, { from = self.position })
				sound.play("slam", { at = self, volume = 1 })
				-- and its fists come down
				self.slam_in = math.min(self.slam_in, 1.2)
			else
				tell(p, "The chain falls slack.")
			end
		end
		return
	end
	local veiled = self.phase >= 2 and (self.lit or LAMPS) * 2 < LAMPS
	local dist = flat(p.position, self.position)
	-- the Dusk Veil: all of it dark but its eyes
	if self.stage == 1 and (self.how == "stand" or self.how == "veil") then
		reform(self, if veiled then "veil" else "stand")
	end
	-- shards of night once it has drunk the light
	if self.phase >= 2 and self.stage >= 1 then
		self.throw_in -= dt
		if self.throw_in <= 0 then
			self.throw_in = if self.phase == 3 then 2 else 3
			local all = fighters(h)
			local q = all[math.floor(world.random(1, #all + 0.999))]
			if q and flat(q.position, self.position) > 4 then
				self:face(q.position)
				shard(self, q, d)
			end
		end
	end
	if veiled and self.stage >= 1 then
		-- wrapped in the dark, it keeps to its bed and throws
		local home = bed(h)
		if flat(self.position, home) > 1 then
			self:walk_to(home, speed)
		else
			self:stop()
			self:face(p.position)
		end
		return
	end
	if self.stage == 0 then
		self.chain_in -= dt
		if self.chain_in <= 0 and dist > 5 and dist < 9 then
			self.chain_in = if self.phase == 3 then 9 else 14
			self.chaining = 1.1
			self:stop()
			self:face(p.position)
			throw_chain(self, p)
			return
		end
	elseif self.stage == 1 then
		-- the Sovereign sinks into shadow and runs at whoever keeps back,
		-- rising behind them; ground that is lit stops it short
		self.step_in -= dt
		if self.dashing > 0 then
			self.dashing -= dt
			speed *= 4.5
			local short = world.find_light(self.position, 2.5) ~= nil
			if short then
				self.dashing = 0
			end
			if self.dashing <= 0 then
				reform(self, "stand")
				sound.play("whisper", { at = self, volume = 1, pitch = 0.8 })
				if not short and dist < 5 and knobs.hits > 0 then
					world.hurt(p, knobs.hits * d.hurt * st.hurt, { from = self.position })
				elseif short then
					tell(p, "The light stops it short.")
				end
			end
		elseif self.step_in <= 0 and dist > 6 then
			self.step_in = if self.phase == 3 then 6 else 8
			self.dashing = 0.9
			self:face(p.position)
			reform(self, "pool")
			sound.play("whisper", { at = self, volume = 1, pitch = 0.6, caption = "The Gloam slips through shadow" })
		end
	elseif self.stage == 2 then
		self.toll_in -= dt
		self.ram_in -= dt
		if self.toll_in <= 0 then
			self.toll_in = if self.phase == 3 then 7 else 10
			self.tolling = 1.2
			self.again = self.phase >= 2
			self:stop()
			reform(self, "toll")
			mark(self.position)
			sound.play("bell", { at = self, volume = 1, pitch = 0.7, caption = "The Bellwright lifts its bell" })
			for _, q in fighters(h) do
				tell(q, "It lifts the bell! Get back!")
			end
			return
		elseif self.ram_in <= 0 and dist > 5 then
			self.ram_in = if self.phase == 3 then 8 else 11
			self.ramming = 1.7
			self.ram_to = nil
			self:face(p.position)
			sound.play("rumble", { at = self, volume = 1, caption = "The Bellwright lowers its shoulder" })
			return
		end
	end
	self.slam_in -= dt
	if self.slam_in <= 0 and dist < 7 then
		self.rearing = 1.1
		self:stop()
		self:face(p.position)
		reform(self, "rear")
		mark(self.position)
		sound.play("rumble", { at = self, volume = 1 })
		return
	end
	if dist < 4 then
		self:stop()
		self:face(p.position)
		self.swipe_in -= dt
		if self.swipe_in <= 0 then
			self.swipe_in = if self.phase == 3 then 1.1 else 1.6
			sound.play("swipe", { at = self, volume = 1 })
			if knobs.hits > 0 and math.abs(p.position.y - self.position.y) < 3 then
				world.hurt(p, knobs.hits * d.hurt * st.hurt * (if self.phase == 3 then 1.25 else 1), { from = self.position })
			end
		end
	else
		-- after them, but never out of its hollow
		local to = p.position
		local c = site(h) + v(0.5, 0, 0.5)
		if flat(to, c) > R - 2 then
			local off = vector.create(to.x - c.x, 0, to.z - c.z)
			to = c + vector.normalize(off) * (R - 2)
		end
		self:walk_to(to, speed)
	end
end

-- a beaten keeper falls, lies a moment and is gone
for _, kind in dying do
	kind.spawned = function(self)
		self.age = 0
		if fall_to then
			self:face(fall_to)
		end
	end
	kind.tick = function(self, dt: number)
		self:stop()
		self.age += dt
		if self.age > 3.6 then
			sound.play("relight", { at = self, volume = 0.6, pitch = 0.6 })
			self:remove()
		end
	end
end

-- beaten: the dark breaks into light, and everyone who fought is rewarded
local function beaten(self, h: Hollow)
	local i = self.hollow
	local stage = self.stage or 1
	fights[i] = (fights[i] or 0) + 1
	awake[i] = nil
	sound.play("dawn", { at = self, volume = 1 })
	relight_all(h)
	hide_meters(h)
	clear_rubble(i)
	h.bell = false
	h.beaten += 1
	-- who fought: in the hall now, or hit it and still near
	local who = {}
	local names = hitters[i] or {}
	for _, p in world.players() do
		if world.pockets(p) ~= nil and (in_hollow(h, p.position) or (names[p.name] and vector.magnitude(p.position - site(h)) < 40)) then
			table.insert(who, p)
		end
	end
	-- it falls where it stood
	fall_to = self.position + v(0, 0, 1) * 2
	local target = by_id(self.target)
	if target then
		fall_to = target.position
	end
	world.spawn(dying[stage], self.position)
	-- the next keeper, and after the Bellwright the Sovereign again; the
	-- Bellwright's hall is the belfry, so whoever's there is sent back up
	h.stage = if stage >= 2 then 1 else stage + 1
	resting[i] = world.time() + (if stage >= 2 then REST else 6)
	save()
	if stage >= 2 then
		for _, p in who do
			world.after(3, function()
				world.send(p, h.at + v(0.5, 0.2, 6.5), "the hollow")
			end)
		end
	end
	local first = dawn.at == nil and stage == 2
	for _, p in who do
		world.reward(p, if stage == 0 then 40 else 100)
		local ingots = if stage == 0 then math.floor(world.random(1, 2.999)) elseif stage == 1 then math.floor(world.random(3, 5.999)) else math.floor(world.random(4, 6.999))
		world.give(p, INGOT, ingots)
		local got = string.format("%d moonsilver ingots", ingots)
		if stage == 0 and not cloaks["helm:" .. p.name] then
			cloaks["helm:" .. p.name] = true
			world.give(p, HELM, 1)
			got ..= " and a Warden's helm"
		elseif stage == 1 then
			world.give(p, HEART, 1)
			got = "the Gloam's heart, " .. got
			if not cloaks[p.name] then
				cloaks[p.name] = true
				world.give(p, CLOAK, 1)
				got ..= " and a dawn cloak"
			end
		elseif stage == 2 and not cloaks["bell:" .. p.name] then
			cloaks["bell:" .. p.name] = true
			world.give(p, MENDED, 1)
			got ..= " and the mended bell"
		end
		local text, title
		if stage == 0 then
			title = "The Warden is beaten"
			text = "The stone watchman crumbles. You won " .. got .. ".\nThe vault's prisoner stirs. Ring another moon bell."
		elseif stage == 1 then
			title = "The Gloam is beaten"
			text = "The dark breaks into light. You won " .. got .. ".\nThe bell cracks, and something far below tolls. Ring another moon bell at the altar to go down to it."
		else
			title = "The Bellwright is beaten"
			text = "The great bell falls silent, mended at last. You won " .. got .. "."
			if first then
				text ..= "\nA dawn stone now stands on the Green with your name on it."
			end
			text ..= "\nIn time the prisoner gathers in the dark again, for another moon bell."
		end
		ui.ask(p, { title = title, text = text }, function() end)
		if #dawn.names < 12 and not table.find(dawn.names, p.name) then
			table.insert(dawn.names, p.name)
		end
	end
	store.set("cloaks", cloaks)
	if first and #who > 0 then
		local green = world.spot("green")
		if green then
			local x, z = math.floor(green.x) + 5, math.floor(green.z) + 5
			local y = world.top(x, z) + 1
			-- only over air and plants, so nothing built is lost
			local function free(at: vector, name: string)
				local b = world.block(at)
				if b == "Air" or world.kind(b) == "plant" then
					world.set_block(at, name)
				end
			end
			for dx = -1, 1 do
				for dz = -1, 1 do
					free(v(x + dx, y, z + dz), STONE)
				end
			end
			free(v(x, y + 1, z), STONE)
			free(v(x, y + 2, z), STONE)
			free(v(x, y + 3, z), LAMP)
			dawn.at = v(x, y, z)
			local all = {}
			for k, p in who do
				if k <= 3 then
					table.insert(all, p.name)
				end
			end
			local by = table.concat(all, ", ") .. (if #who > 3 then " and friends" else "")
			world.say("The Bellwright is beaten, by " .. by .. ". A dawn stone stands on the Green.")
		end
	end
	store.set("dawn", dawn)
	self:remove()
end

function Gloam:hit(player, shot)
	local i = self.hollow
	local h = if i then hollows[i] else nil
	if not h or not self.most then
		return
	end
	if world.pockets(player) == nil then
		tell(player, STAGES[self.stage or 1].name .. " fights only players in survival.")
		return
	end
	local now = world.time()
	if now - (last_hit[player.id] or -10) < COOL then
		return
	end
	last_hit[player.id] = now
	local bop = if shot then shot.power else bops(world.held(player)) * world.might(player)
	local veiled = self.phase >= 2 and lit(h) * 2 < LAMPS
	if veiled then
		bop *= 0.25
		if not self.told_veil then
			self.told_veil = true
			for _, p in fighters(h) do
				tell(p, "The dark shields it. Light the lamps again!")
			end
		end
	end
	if self.cracked and self.cracked > 0 and not veiled then
		bop *= 2
	end
	-- while the Warden feeds, and once its plates are off, its core takes more
	if self.stage == 0 and (self.how == "feed" or self.bare) then
		bop *= 1.5
	end
	self.health -= bop
	hitters[i] = hitters[i] or {}
	hitters[i][player.name] = true
	show_meter(player, self)
	if self.health <= 0 then
		beaten(self, h)
		return
	end
	local share = self.health / self.most
	local stage = self.stage or 1
	if stage == 0 and self.phase == 1 and share <= 0.55 then
		-- the Warden eats the lamps, with no shades or shards
		self.phase = 2
		self.told_veil = false
		self.rearing = 0
		self.chaining = 0
		self.busy = 2.4
		reform(self, "feed")
		snuff(h)
		sound.play("roar", { at = self, volume = 1, pitch = 1.2 })
		for _, p in fighters(h) do
			tell(p, "It eats the light! Use the lamps to light them.")
		end
	elseif stage == 0 and self.phase == 2 and share <= RAGE then
		-- its plates burst off and the core is open
		self.phase = 3
		self.rearing, self.chaining = 0, 0
		self.bare = true
		self.rock_in = 0.5
		self.busy = 1.8
		reform(self, "burst")
		sound.play("roar", { at = self, volume = 1, pitch = 0.8 })
		for _, p in fighters(h) do
			tell(p, "Its plates burst off! The core is open, but the roof is coming down.")
		end
	elseif stage >= 1 and self.phase == 1 and share <= DRINK then
		self.phase = 2
		self.told_veil = false
		self.rearing = 0
		self.tolling, self.ramming = 0, 0
		if stage == 2 then
			self.busy = 1.8
			reform(self, "change")
		else
			reform(self, "stand")
		end
		snuff(h)
		send_shades(self, h)
		sound.play("roar", { at = self, volume = 1 })
		for _, p in fighters(h) do
			tell(p, "It drinks the light! Use the lamps to light them.")
		end
	elseif stage >= 1 and self.phase == 2 and share <= RAGE then
		self.phase = 3
		if stage == 2 then
			self.tolling, self.ramming, self.rearing = 0, 0, 0
			self.rock_in = 0.5
			self.busy = 1.8
			reform(self, "change")
		end
		sound.play("roar", { at = self, volume = 1, pitch = 0.8 })
		for _, p in fighters(h) do
			tell(p, if stage == 2 then "The bell cracks again! Each toll calls a shade, and the roof is coming down." else "The Gloam rages!")
		end
	elseif stage >= 1 and self.phase == 3 and not self.burst and share <= BURST then
		self.burst = true
		self.told_veil = false
		snuff(h)
		send_shades(self, h)
		for _, p in fighters(h) do
			tell(p, "It drinks the light again!")
		end
	else
		sound.play("swipe", { at = self, volume = 0.5, pitch = 0.6, caption = "The Gloam is struck" })
	end
end

for _, kind in awake_kinds do
	if kind ~= Gloam then
		kind.tick = Gloam.tick
		kind.hit = Gloam.hit
	end
end
for _, kind in { AsleepStone } do
	kind.spawned = Asleep.spawned
	kind.tick = Asleep.tick
end

-- ---- its shades ----

function Shade:spawned()
	self.hollow = nearest_hollow(self.position, 30)
	self.fight = if self.hollow then fights[self.hollow] else nil
	self.nip_in = 1
	self.look_in = 0
	sound.play("whisper", { at = self, volume = 0.8 })
end

local function fade(self)
	sound.play("relight", { at = self, volume = 0.5, pitch = 0.7, caption = "A shade fades" })
	self:remove()
end

function Shade:tick(dt: number)
	local i = self.hollow
	local h = if i then hollows[i] else nil
	if not i or not h or fights[i] ~= self.fight or stale(i) then
		self:remove()
		return
	end
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = 0.4
		-- light drives them off: a lit lamp, or one in hand
		if world.find_light(self.position, 2.5) then
			fade(self)
			return
		end
		local best, best_d = nil, math.huge
		for _, p in fighters(h) do
			local dist = vector.magnitude(p.position - self.position)
			local held = world.held(p)
			if held and LIGHTS[held] and dist < 3 then
				fade(self)
				return
			end
			if dist < best_d then
				best, best_d = p, dist
			end
		end
		self.target = if best then best.id else nil
		if world.random() < 0.1 then
			sound.play("whisper", { at = self, volume = 0.6 })
		end
	end
	local p = by_id(self.target)
	if not p then
		self:stop()
		self:climb(0)
		return
	end
	local head = p.position + v(0, 1.4, 0)
	self:climb(math.clamp((head.y - self.position.y) * 1.5, -2, 2))
	self.nip_in -= dt
	if vector.magnitude(head - self.position) < 1.5 then
		self:stop()
		if self.nip_in <= 0 then
			self.nip_in = 1.5
			sound.play("whisper", { at = self, volume = 1, pitch = 1.3 })
			world.hurt(p, 2 * danger().hurt, { from = self.position })
		end
	else
		self:walk_to(v(p.position.x, self.position.y, p.position.z), 2.4 * danger().speed)
	end
end

function Shade:hit(player, shot)
	self.bopped = (self.bopped or 0) + 1
	if self.bopped >= 2 then
		world.reward(player, 1)
		fade(self)
	else
		sound.play("whisper", { at = self, volume = 0.8, pitch = 1.6 })
	end
end

-- ---- the altar, the lamps and the dawn stone ----

world.on("block_used", function(player, at: vector, block: string)
	if block == ALTAR then
		local i = nearest_hollow(at, 4)
		local h = if i then hollows[i] else nil
		if not i or not h then
			return
		end
		if world.pockets(player) == nil then
			tell(player, "The Gloam wakes only for players in survival.")
		elseif danger().health == 0 or not knobs.on then
			tell(player, "The Gloam sleeps on. It never wakes on Peaceful.")
		elseif (awake[i] and not stale(i)) or waking[i] then
			return
		elseif (resting[i] or 0) > world.time() then
			tell(player, "The hollow is still. Nothing stirs yet.")
		elseif h.stage == 2 and not h.belfry then
			tell(player, "The bell is cracked. A way down is still being cut. Try again in a moment.")
		elseif h.bell or (world.held(player) == BELL and world.take(player, BELL, 1)) then
			h.bell = true
			save()
			sound.play("bell", { at = at, volume = 1 })
			if h.stage == 2 and flat(at, h.at) < 3 then
				-- the cracked bell tolls down to the belfry: everyone close
				-- is taken there, and the Bellwright wakes when they arrive
				for _, q in world.players() do
					if world.pockets(q) ~= nil and flat(q.position, h.at) < R + 1 then
						world.send(q, site(h) + v(0.5, 0.2, 7.5), "the Belfry")
					end
				end
				waking[i] = true
				world.after(2.5, function()
					if stale(i) then
						world.spawn(sleeper(2), bed(h))
						stirred[i] = world.time()
					end
				end)
				world.after(10, function()
					waking[i] = nil
				end)
			else
				waking[i] = true
				if stale(i) then
					world.spawn(sleeper(h.stage or 1), bed(h))
					stirred[i] = world.time()
				end
			end
		else
			tell(player, "A bell-shaped hollow. A Moon bell rings here.")
		end
	elseif block == SNUFFED then
		local i = nearest_hollow(at, R + 4)
		if i then
			world.set_block(at, LAMP)
			sound.play("relight", { at = at, volume = 1 })
		end
	elseif (block == STONE or block == LAMP) and dawn.at and vector.magnitude(at - (dawn.at :: vector)) < 4 then
		local names = dawn.names
		local by = if #names > 0 then table.concat(names, ", ") else "someone"
		ui.ask(player, { title = "The dawn stone", text = "Here the Gloam was beaten, by " .. by .. "." }, function() end)
	end
end)

-- the bell hums toward the nearest hollow
world.on("item_used", function(player, item: string?, _aim)
	if item ~= BELL then
		return
	end
	local best, best_d = nil, math.huge
	for _, h in hollows do
		local d = vector.magnitude(h.at - player.position)
		if d < best_d then
			best, best_d = h, d
		end
	end
	sound.play_for(player, "bell", { volume = 0.5 })
	if not best then
		tell(player, "The bell hums toward the deep. Find a moonsilver vault.")
		return
	end
	local to = best.at - player.position
	local ways = { "east", "south-east", "south", "south-west", "west", "north-west", "north", "north-east" }
	local a = math.atan2(to.z, to.x)
	local way = ways[(math.floor(a / (math.pi / 4) + 0.5) % 8) + 1]
	if best_d < R + 2 then
		tell(player, "The bell rings clear. Ring it at the altar.")
	elseif to.y < -20 then
		tell(player, "The bell hums " .. way .. ", far below.")
	else
		tell(player, "The bell hums " .. way .. ".")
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
	-- a way down for one player a second
	look(players[(turn // 10) % #players + 1])
	if not knobs.on or danger().health == 0 then
		return
	end
	-- the sleeper, wherever someone's near a hollow it isn't in
	for i, h in hollows do
		if h.built and (h.stage ~= 2 or h.belfry) and stale(i) and (resting[i] or 0) <= world.time() and world.nearest_player(site(h), NEAR) then
			world.spawn(sleeper(h.stage or 1), bed(h))
			stirred[i] = world.time()
		end
		-- once the Sovereign is beaten, the belfry is built below
		if h.built and h.stage == 2 and not h.belfry and not building then
			building, building_belfry = i, true
			plan(i, true)
		end
	end
	-- on their first dark night, players hear it
	if turn % 100 == 0 and world.daylight() < 0.15 then
		for _, p in players do
			if world.pockets(p) ~= nil and not heard[p.name] and not shown[p.id] then
				heard[p.name] = true
				store.set("heard", heard)
				sound.play_for(p, "breath", { volume = 0.6 })
				tell(p, "Far under the island, something vast breathes.")
			end
		end
	end
end)

-- a hollow left half built (the world stopped mid-way) is built on
for i, h in hollows do
	if not h.built then
		building = i
		plan(i)
		break
	end
end

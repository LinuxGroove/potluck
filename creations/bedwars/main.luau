--!strict
-- Bed Wars: four teams on islands in the sky, each with a bed. While your
-- bed stands you come back after a fall; once it's broken, a fall is your
-- last. Your island's forge makes iron and gold, the islands between make
-- diamonds and the middle makes emeralds: spend them at your island's
-- shopkeeper on blocks to bridge with, swords, armor and tools, and at the
-- quartermaster on upgrades for your whole team. Break the others' beds,
-- knock them into the void and be the last team standing.
--
-- It runs only in a world that asks for it (a server's
-- `base = "only"` with `base_only = ["bedwars"]`, or a kept world's
-- `[creations] enable`), and takes that world over: the map is built in
-- the sky over the sea north of the island, players wait in a glass room
-- over it, and after each round `arena.reset` puts back every block that
-- was changed.

local world = require("@potluck/world@0.54")
local ui = require("@potluck/ui@0.3")
local game = require("@potluck/game@0.2")
local sound = require("@potluck/sound@0.2")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.1")
local holo = require("@potluck/holo@0.1")
local round = require("./round")

local knobs = tweak {
	min = { 2, min = 2, max = 32, label = "Players needed to start", order = 1 },
	max = { 16, min = 2, max = 32, label = "Most players in a round", order = 2 },
	size = { 2, min = 1, max = 4, label = "Players on a team", order = 7 },
	wait = { 30, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	respawn = { 5, min = 1, max = 15, label = "Seconds before coming back", order = 4 },
	beds_go = { 25, min = 5, max = 60, label = "Minutes before every bed goes", order = 5 },
	draw = { 40, min = 10, max = 90, label = "Minutes before it's a draw", order = 6 },
}

-- tools dig as the base game's Tools creation has them (it doesn't run here)
for i, tier in { "Wooden", "Stone", "Iron", "Moonsilver" } do
	world.digging(tier .. " pickaxe", { hard = 1.5 + 1.5 * i, level = i })
	world.digging(tier .. " axe", { wood = 1.5 + 1.5 * i, level = i })
end
world.digging("Shears", { soft = 5, level = 1 })

-- ---- the map ----

local C = vector.create(192, 76, -560) -- the middle island's floor
local BASE_OUT = 46 -- from the middle to each team's island
local GEM_OUT = 30 -- to each diamond island, between two team islands
local VOID = C.y - 28 -- below this you've fallen out
local LOBBY = C + vector.create(0, 38, 0)
local WATCH = C + vector.create(0, 22, 0)

export type Team = {
	name: string,
	color: string, -- the blocks' color word
	hex: string,
	dir: vector, -- from the middle out to the island
	center: vector,
	spawn: vector,
	bed: vector,
	forge: vector,
	shop: vector,
	upgrades: vector,
	-- in a round
	members: { number },
	bed_alive: boolean,
	out: boolean,
	sharp: boolean,
	protection: number,
	haste: number,
	forge_level: number,
	heal_pool: boolean,
	alarm: boolean,
	iron: number,
	gold: number,
	iron_at: number,
	gold_at: number,
}

-- a spot in whole blocks (islands sit on the grid, whatever way they face)
local function snap(v: vector): vector
	return vector.create(math.floor(v.x + 0.5), math.floor(v.y + 0.5), math.floor(v.z + 0.5))
end

local function team(name: string, color: string, hex: string, dir: vector): Team
	local center = snap(C + dir * BASE_OUT)
	local side = vector.create(dir.z, 0, -dir.x) -- to the island's left, facing in
	return {
		name = name,
		color = color,
		hex = hex,
		dir = dir,
		center = center,
		spawn = center + vector.create(0, 1, 0),
		bed = snap(center - dir * 4 + vector.create(0, 1, 0)),
		forge = snap(center + dir * 5 + vector.create(0, 1, 0)),
		shop = snap(center + side * 4 + vector.create(0, 1, 0)),
		upgrades = snap(center - side * 4 + vector.create(0, 1, 0)),
		members = {},
		bed_alive = true,
		out = false,
		sharp = false,
		protection = 0,
		haste = 0,
		forge_level = 0,
		heal_pool = false,
		alarm = false,
		iron = 0,
		gold = 0,
		iron_at = 0,
		gold_at = 0,
	}
end

-- the eight islands round the middle, clockwise from the north. Neighbors
-- differ, and so do the ones that are used when there are fewer teams (two:
-- Orange and White; four: Orange, Yellow, White and Green). The colors are
-- Okabe-Ito's, picked to stay apart for colorblind players; every team's
-- name is on its island, in notes and on the scoreboard too.
local SLOTS = 8
local TEAM_LOOKS = {
	{ "Orange", "Orange", "#e69f00" },
	{ "Light blue", "Light blue", "#56b4e9" },
	{ "Yellow", "Yellow", "#f0e442" },
	{ "Blue", "Blue", "#2f7fd0" },
	{ "White", "White", "#f2f2f2" },
	{ "Magenta", "Magenta", "#cc79a7" },
	{ "Green", "Green", "#00a97f" },
	{ "Black", "Black", "#555555" },
}
local function ring_dir(i: number, offset: number): vector
	local a = ((i - 1) + offset) / SLOTS * math.pi * 2
	return vector.create(math.sin(a), 0, -math.cos(a))
end
local TEAMS: { Team } = {}
for i, l in TEAM_LOOKS do
	table.insert(TEAMS, team(l[1], l[2], l[3], ring_dir(i, 0)))
end

-- which islands a round of `n` teams uses, spread evenly round the ring
local function slots_for(n: number): { number }
	local out = {}
	for k = 1, n do
		table.insert(out, math.floor((k - 1) * SLOTS / n) + 1)
	end
	return out
end

local GEMS: { { at: vector, kind: string, pile: number, next: number } } = {}
for i = 1, SLOTS do
	table.insert(GEMS, { at = snap(C + ring_dir(i, 0.5) * GEM_OUT + vector.create(0, 1, 0)), kind = "Diamond", pile = 0, next = 0 })
end
table.insert(GEMS, { at = C + vector.create(3, 4, 0), kind = "Emerald", pile = 0, next = 0 })
table.insert(GEMS, { at = C + vector.create(-3, 4, 0), kind = "Emerald", pile = 0, next = 0 })

local function bed_name(t: Team): string
	return t.color .. " bed"
end

-- the way a bed faces: the side of the compass the direction leans to
local function facing_of(d: vector): string
	if math.abs(d.z) >= math.abs(d.x) - 0.01 then
		return if d.z < 0 then "north" else "south"
	end
	return if d.x > 0 then "east" else "west"
end

-- a round island: `r` blocks out at the top, narrowing as it goes down
local function island(at: vector, r: number, top: string, under: string)
	for dy = 0, 3 do
		local rr = r - dy * 2
		if rr < 1 then
			break
		end
		arena.fill(at + vector.create(-rr, -dy, -rr), at + vector.create(rr, -dy, rr), if dy == 0 then top else under)
	end
	-- trim the corners round
	for _, sx in { -1, 1 } do
		for _, sz in { -1, 1 } do
			world.set_block(at + vector.create(sx * r, 0, sz * r), "Air")
		end
	end
end

local function build_team(t: Team)
	island(t.center, 7, t.color .. " concrete", "Stone")
	-- the forge: a pad of iron blocks
	arena.fill(t.forge + vector.create(-1, -1, -1), t.forge + vector.create(1, -1, 1), "Stone bricks")
	world.set_block(t.bed, bed_name(t), facing_of(-t.dir))
	-- a tree at the back corner, for cover
	local side = vector.create(t.dir.z, 0, -t.dir.x)
	local tree = snap(t.center - t.dir * 4 + side * 4)
	arena.fill(tree + vector.create(-2, 3, -2), tree + vector.create(2, 4, 2), "Oak leaves")
	arena.fill(tree + vector.create(-1, 5, -1), tree + vector.create(1, 5, 1), "Oak leaves")
	arena.fill(tree + vector.create(0, 1, 0), tree + vector.create(0, 4, 0), "Oak log")
	holo.title("team " .. t.name, { style = "voxel", text = t.name, at = t.center + vector.create(0, 8, 0), width = 8, color = t.hex })
	holo.title("forge " .. t.name, { style = "glyph", text = "Forge", at = t.forge + vector.create(0, 2, 0), width = 3, color = "#ffd27a" })
end

-- the waiting room, up before the map so players wait in it
local function room()
	round.waiting_room(LOBBY, round.ROOM, "Glass", "Glass")
	arena.keep("waiting")
	holo.title("name", { style = "graffiti", text = "Bed Wars", line2 = "Break their beds", at = LOBBY + vector.create(0, 9, -8), width = 16, color = "#e0443a" })
end

local function build_map(done: () -> ())
	arena.area("map", { min = C + vector.create(-76, -30, -76), max = C + vector.create(76, 30, 76), rule = "placed", breaks = (function()
		local out = {}
		for _, t in TEAMS do
			table.insert(out, bed_name(t))
		end
		return out
	end)() })
	arena.area("waiting", { min = LOBBY + vector.create(-8, -1, -8), max = LOBBY + vector.create(8, 7, 8), rule = "all" })
	-- clear the sky first, a piece a tick (in case a round was cut short)
	round.clear(C + vector.create(-76, -30, -76), C + vector.create(76, 39, 76), LOBBY, function()
		for _, t in TEAMS do
			build_team(t)
		end
		for _, g in GEMS do
			local base = g.at - vector.create(0, 1, 0)
			if g.kind == "Diamond" then
				island(base, 3, "Stone", "Stone")
				world.set_block(base, "Glass")
			end
		end
		island(C, 9, "Stone bricks", "Stone")
		-- the middle steps up three tiers to the emerald forges, a jump at a time
		for step = 1, 3 do
			local r = 6 - step
			arena.fill(C + vector.create(-r, step, -r), C + vector.create(r, step, r), if step == 3 then "Smooth stone" else "Stone bricks")
		end
		holo.title("middle", { style = "glyph", text = "Emeralds", at = C + vector.create(0, 9, 0), width = 6, color = "#3ae07a" })
		arena.keep("map")
		done()
	end)
end

-- ---- people ----

local SHOPKEEPER_BODY = {
	{ "leg_left", size = { 0.2, 0.62, 0.22 }, at = { -0.12, 0.31, 0 }, color = "#2e2a26", leg = true },
	{ "leg_right", size = { 0.2, 0.62, 0.22 }, at = { 0.12, 0.31, 0 }, color = "#2e2a26", leg = true },
	{ "body", size = { 0.5, 0.66, 0.3 }, at = { 0, 0.95, 0 }, color = "#7a5a34" },
	{ "apron", size = { 0.42, 0.5, 0.04 }, at = { 0, 0.9, -0.17 }, color = "#e8dcc0" },
	{ "arm_left", size = { 0.14, 0.58, 0.16 }, at = { -0.33, 0.98, 0 }, color = "#7a5a34", leg = true },
	{ "arm_right", size = { 0.14, 0.58, 0.16 }, at = { 0.33, 0.98, 0 }, color = "#7a5a34", leg = true },
	{ "head", size = { 0.42, 0.42, 0.4 }, at = { 0, 1.5, 0 }, color = "#c98f66", head = true },
	{ "cap", size = { 0.46, 0.14, 0.44 }, at = { 0, 1.75, 0 }, color = "#3a3a44", head = true },
	{ "eye_left", size = { 0.06, 0.06, 0.02 }, at = { -0.09, 1.53, -0.21 }, color = "#222", head = true },
	{ "eye_right", size = { 0.06, 0.06, 0.02 }, at = { 0.09, 1.53, -0.21 }, color = "#222", head = true },
}
local QUARTER_BODY = table.clone(SHOPKEEPER_BODY)
QUARTER_BODY[3] = { "body", size = { 0.5, 0.66, 0.3 }, at = { 0, 0.95, 0 }, color = "#2f4a7a" }
QUARTER_BODY[5] = { "arm_left", size = { 0.14, 0.58, 0.16 }, at = { -0.33, 0.98, 0 }, color = "#2f4a7a", leg = true }
QUARTER_BODY[6] = { "arm_right", size = { 0.14, 0.58, 0.16 }, at = { 0.33, 0.98, 0 }, color = "#2f4a7a", leg = true }
QUARTER_BODY[8] = { "cap", size = { 0.46, 0.14, 0.44 }, at = { 0, 1.75, 0 }, color = "#c8a040", head = true }

local Shopkeeper = world.creature { name = "Shopkeeper", speed = 0, count = 0, home = "here", size = { 0.6, 1.85, 0.6 }, body = SHOPKEEPER_BODY }
local Quartermaster = world.creature { name = "Quartermaster", speed = 0, count = 0, home = "here", size = { 0.6, 1.85, 0.6 }, body = QUARTER_BODY }

-- what the forges and generators have made lies where it was made, a
-- little one of each, up to six, taken by standing near
local kept: { [number]: boolean } = {}
local function lump(name: string, color: string, bright: string)
	local kind = world.creature {
		name = name,
		speed = 0,
		count = 0,
		home = "here",
		size = { 0.3, 0.3, 0.3 },
		body = {
			{ "lump", size = { 0.26, 0.2, 0.26 }, at = { 0, 0.12, 0 }, color = color },
			{ "shine", size = { 0.12, 0.05, 0.12 }, at = { 0, 0.24, 0 }, color = bright },
		},
	}
	-- one that's no longer wanted takes itself away
	function kind:tick(_dt: number)
		if not kept[self.id] then
			self:remove()
		end
	end
	return kind
end
local LUMPS: { [string]: any } = {
	["Iron ingot"] = lump("Iron lump", "#a8a8b0", "#e8e8ee"),
	["Gold ingot"] = lump("Gold lump", "#e0a820", "#fff2b0"),
	Diamond = lump("Diamond lump", "#3ab8d8", "#d8faff"),
	Emerald = lump("Emerald lump", "#2fc05a", "#d0ffd8"),
}
local LUMP_AT = { vector.create(-0.5, 0, -0.3), vector.create(0.1, 0, 0.5), vector.create(0.5, 0, -0.2), vector.create(-0.2, 0, 0.1), vector.create(0.3, 0, 0.2), vector.create(-0.4, 0, 0.5) }
local lumps: { [string]: { number } } = {}
local forge_lumps = 2 -- one when eight teams play

-- shows `n` of what lies at `at` (the floor there), under the name `key`
local function show_lumps(key: string, kind: string, at: vector, n: number)
	local list = lumps[key] or {}
	lumps[key] = list
	-- a creation holds 64 creatures: eight teams share what is left after the
	-- shopkeepers, so each pile shows two at most, a diamond island one
	n = math.min(n, if kind == "Diamond" then 1 elseif kind == "Emerald" then 2 else forge_lumps)
	while #list > n do
		local id = table.remove(list)
		if id then
			kept[id] = nil
		end
	end
	while #list < n do
		local id = world.spawn(LUMPS[kind], at + LUMP_AT[#list + 1])
		kept[id] = true
		table.insert(list, id)
	end
end

local function clear_lumps()
	for key in lumps do
		show_lumps(key, "Iron ingot", vector.zero, 0)
	end
end

-- they stand by their tables for good (and come back if the server
-- restarted, since creatures aren't kept)
local function bring_people()
	-- only teams in the round get a shop, so the last round's go first
	for _, kind in { Shopkeeper, Quartermaster } do
		for _, id in world.creatures(kind) do
			local c = world.get_creature(id)
			if c then
				c:remove()
			end
		end
	end
	for _, t in TEAMS do
		if #t.members > 0 then
			world.spawn(Shopkeeper, t.shop)
			world.spawn(Quartermaster, t.upgrades)
		end
	end
end

-- ---- the round's state ----

local team_of: { [number]: Team } = {}
local alive: { [number]: boolean } = {} -- in play right now (not waiting to come back)
local final: { [number]: boolean } = {} -- out for good
local back_at: { [number]: number } = {} -- when they come back
local fell_at: { [number]: number } = {}
local last_hit: { [number]: { by: number, at: number } } = {}
local safe_until: { [number]: number } = {}
local gear: { [number]: { armor: number, pick: number, axe: number, shears: boolean } } = {}
local kills: { [number]: number } = {}
local finals: { [number]: number } = {}
local beds: { [number]: number } = {}
local eggs: { { by: number, at: vector, step: vector, left: number, block: string } } = {}
local r: round.Round

-- ---- stats and boards ----

local function stat(id: number, key: string, add: number)
	-- counts add up on the server's boards, across every copy of this world
	local p = round.player(id)
	local board = ({ wins = "Wins", kills = "Kills", finals = "Final kills", beds = "Beds broken", played = "Games played" })[key]
	if p and board then
		game.add(board, p, add)
	end
end

-- ---- gear ----

local ARMOR = { "Leather", "Copper", "Iron", "Moonsilver" }
local ARMOR_GUARD = { 1.0, 0.8, 0.65, 0.5 }
local PICKS = { "Wooden pickaxe", "Stone pickaxe", "Iron pickaxe", "Moonsilver pickaxe" }
local AXES = { "Wooden axe", "Stone axe", "Iron axe", "Moonsilver axe" }
local SWORDS: { [string]: number } = { ["Wooden sword"] = 2, ["Stone sword"] = 3, ["Iron sword"] = 4, ["Moonsilver sword"] = 6 }

local function dress(id: number)
	local t = team_of[id]
	local g = gear[id]
	if not t or not g then
		return
	end
	local a = ARMOR[g.armor]
	world.wear(id, "head", if g.armor == 1 then "Leather cap" else a .. " helmet")
	world.wear(id, "body", a .. " coat")
	world.wear(id, "legs", a .. " leggings")
	world.wear(id, "feet", a .. " boots")
	world.guard(id, ARMOR_GUARD[g.armor] * (1 - 0.08 * t.protection))
	world.haste(id, 1 + 0.35 * t.haste)
end

local function kit(id: number)
	local g = gear[id]
	if not g then
		return
	end
	world.give(id, "Wooden sword", 1, { pockets = true })
	if g.pick > 0 then
		world.give(id, PICKS[g.pick], 1, { pockets = true })
	end
	if g.axe > 0 then
		world.give(id, AXES[g.axe], 1, { pockets = true })
	end
	if g.shears then
		world.give(id, "Shears", 1, { pockets = true })
	end
	dress(id)
end

local CURRENCY = { "Iron ingot", "Gold ingot", "Diamond", "Emerald" }

local function teammates_text(t: Team): string
	local names = {}
	for _, id in t.members do
		table.insert(names, r.names[id] or "?")
	end
	return table.concat(names, ", ")
end

-- ---- the shop ----

type Offer = { name: string, give: string?, n: number?, cost: number, pay: string, buy: ((id: number) -> boolean)? }

local function team_block(id: number, what: string): string
	local t = team_of[id]
	-- the game's white wool is just "Wool"
	if t and t.color == "White" and what == "wool" then
		return "Wool"
	end
	return (if t then t.color else "Cream") .. " " .. what
end

local function upgrade_tool(list: { string }, field: string): (id: number) -> boolean
	return function(id)
		local g = gear[id] :: any
		if g[field] >= #list then
			ui.show(id, "note", "That's the best there is.", { at = "bottom" })
			return false
		end
		if g[field] > 0 then
			world.take(id, list[g[field]])
		end
		g[field] += 1
		world.give(id, list[g[field]], 1, { pockets = true })
		return true
	end
end

local function armor_to(tier: number): (id: number) -> boolean
	return function(id)
		local g = gear[id]
		if g.armor >= tier then
			ui.show(id, "note", "You've armor as good already.", { at = "bottom" })
			return false
		end
		g.armor = tier
		dress(id)
		return true
	end
end

local SHOP: { { title: string, offers: { Offer } } } = {
	{ title = "Blocks", offers = {
		{ name = "16 wool", give = "wool", n = 16, cost = 4, pay = "Iron ingot" },
		{ name = "16 terracotta", give = "terracotta", n = 16, cost = 12, pay = "Iron ingot" },
		{ name = "4 glass (fireproof)", give = "stained glass", n = 4, cost = 12, pay = "Iron ingot" },
		{ name = "12 duskstone", give = "Duskstone", n = 12, cost = 24, pay = "Iron ingot" },
		{ name = "16 oak planks", give = "Planks", n = 16, cost = 4, pay = "Gold ingot" },
		{ name = "8 ladders", give = "Ladder", n = 8, cost = 4, pay = "Iron ingot" },
	} },
	{ title = "Swords", offers = {
		{ name = "Stone sword", give = "Stone sword", n = 1, cost = 10, pay = "Iron ingot" },
		{ name = "Iron sword", give = "Iron sword", n = 1, cost = 7, pay = "Gold ingot" },
		{ name = "Moonsilver sword", give = "Moonsilver sword", n = 1, cost = 4, pay = "Emerald" },
	} },
	{ title = "Armor (kept)", offers = {
		{ name = "Copper armor", cost = 24, pay = "Iron ingot", buy = armor_to(2) },
		{ name = "Iron armor", cost = 12, pay = "Gold ingot", buy = armor_to(3) },
		{ name = "Moonsilver armor", cost = 6, pay = "Emerald", buy = armor_to(4) },
	} },
	{ title = "Tools (kept)", offers = {
		{ name = "Better pickaxe", cost = 10, pay = "Iron ingot", buy = upgrade_tool(PICKS, "pick") },
		{ name = "Better axe", cost = 10, pay = "Iron ingot", buy = upgrade_tool(AXES, "axe") },
		{ name = "Shears", cost = 20, pay = "Iron ingot", buy = function(id)
			gear[id].shears = true
			world.give(id, "Shears", 1, { pockets = true })
			return true
		end },
	} },
	{ title = "Handy things", offers = {
		{ name = "Gold apple (heals)", give = "Gold apple", n = 1, cost = 3, pay = "Gold ingot" },
		{ name = "Fireball", give = "Fireball", n = 1, cost = 40, pay = "Iron ingot" },
		{ name = "Bridge egg", give = "Bridge egg", n = 1, cost = 1, pay = "Emerald" },
		{ name = "Bed alarm (team)", cost = 1, pay = "Diamond", buy = function(id)
			team_of[id].alarm = true
			return true
		end },
	} },
}

local function short(pay: string): string
	return ({ ["Iron ingot"] = "iron", ["Gold ingot"] = "gold", Diamond = "diamond", Emerald = "emerald" })[pay] or pay
end

local function buy(id: number, o: Offer)
	if world.has(id, o.pay) < o.cost then
		ui.show(id, "note", string.format("%s costs %d %s.", o.name, o.cost, short(o.pay)), { at = "bottom" })
		sound.play_for(id, "buzz", { volume = 0.5 })
		return
	end
	local ok = true
	if o.buy then
		ok = o.buy(id)
	elseif o.give then
		local thing = o.give
		if thing == "wool" or thing == "terracotta" or thing == "stained glass" then
			thing = team_block(id, thing)
		end
		local got = world.give(id, thing, o.n or 1, { pockets = true })
		ok = got > 0
		if not ok then
			ui.show(id, "note", "Your pockets are full.", { at = "bottom" })
		end
	end
	if ok then
		world.take(id, o.pay, o.cost)
		sound.play_for(id, "ding")
		ui.show(id, "note", "Bought " .. o.name .. ".", { at = "bottom" })
	end
end

local function shop(player: any, page: number?)
	if not alive[player.id] then
		return
	end
	if not page then
		local choices = {}
		for _, s in SHOP do
			table.insert(choices, s.title)
		end
		local have = {}
		for _, c in CURRENCY do
			local n = world.has(player.id, c)
			if n > 0 and n < math.huge then
				table.insert(have, string.format("%d %s", n, short(c)))
			end
		end
		ui.ask(player, { title = "Shop", text = "You have: " .. (if #have > 0 then table.concat(have, ", ") else "nothing yet. Stand on your forge."), choices = choices }, function(p, choice)
			if choice then
				shop(p, choice)
			end
		end)
		return
	end
	local s = SHOP[page]
	local choices = {}
	for _, o in s.offers do
		table.insert(choices, string.format("%s: %d %s", o.name, o.cost, short(o.pay)))
	end
	table.insert(choices, "Back")
	ui.ask(player, { title = s.title, choices = choices }, function(p, choice)
		if not choice then
			return
		end
		if choice > #s.offers then
			shop(p)
			return
		end
		buy(p.id, s.offers[choice])
		shop(p, page)
	end)
end

local UPGRADES = {
	{ name = "Sharp swords", cost = function(t: Team) return if t.sharp then nil else 4 end, buy = function(t: Team) t.sharp = true end },
	{ name = "Reinforced armor", cost = function(t: Team) return if t.protection >= 4 then nil else 2 ^ (t.protection + 1) end, buy = function(t: Team) t.protection += 1 end },
	{ name = "Quick miner", cost = function(t: Team) return if t.haste >= 2 then nil else 2 + 2 * t.haste end, buy = function(t: Team) t.haste += 1 end },
	{ name = "Better forge", cost = function(t: Team) return if t.forge_level >= 4 then nil else 2 + 2 * t.forge_level end, buy = function(t: Team) t.forge_level += 1 end },
	{ name = "Healing pool", cost = function(t: Team) return if t.heal_pool then nil else 1 end, buy = function(t: Team) t.heal_pool = true end },
}

local function upgrades(player: any)
	local t = team_of[player.id]
	if not t or not alive[player.id] then
		return
	end
	local choices = {}
	for _, u in UPGRADES do
		local c = u.cost(t)
		table.insert(choices, if c then string.format("%s: %d diamonds", u.name, c) else u.name .. ": done")
	end
	ui.ask(player, { title = "Team upgrades", text = string.format("For all of %s. You have %d diamonds.", t.name, world.has(player.id, "Diamond")), choices = choices }, function(p, choice)
		if not choice then
			return
		end
		local u = UPGRADES[choice]
		local c = u.cost(t)
		if not c then
			return
		end
		if world.has(p.id, "Diamond") < c then
			ui.show(p.id, "note", string.format("%s costs %d diamonds.", u.name, c), { at = "bottom" })
			return
		end
		world.take(p.id, "Diamond", c)
		u.buy(t)
		for _, id in t.members do
			if alive[id] then
				dress(id)
			end
			ui.show(id, "note", (r.names[p.id] or "Someone") .. " bought " .. u.name .. ".", { at = "bottom" })
		end
		sound.play_for(p, "sparkle")
		upgrades(p)
	end)
end

function Shopkeeper:used(player)
	shop(player)
end
function Quartermaster:used(player)
	upgrades(player)
end
function Shopkeeper:spawned()
	self:say("Shop")
end
function Quartermaster:spawned()
	self:say("Upgrades")
end

-- ---- teams in and out ----

local function teams_left(): { Team }
	local out = {}
	for _, t in TEAMS do
		if #t.members > 0 and not t.out then
			table.insert(out, t)
		end
	end
	return out
end

local function check_team(t: Team)
	if t.out or #t.members == 0 then
		return
	end
	for _, id in t.members do
		if not final[id] then
			return
		end
	end
	t.out = true
	world.say(t.name .. " is out!")
	sound.play("thud", { volume = 0.6 })
	local left = teams_left()
	if #left == 1 then
		local w = left[1]
		for _, id in w.members do
			stat(id, "wins", 1)
		end
		round.finish(r, w.name .. " wins! " .. teammates_text(w))
		sound.play("fanfare")
	elseif #left == 0 then
		round.finish(r, "Nobody's left: a draw.")
	end
end

local function out_for_good(id: number)
	final[id] = true
	alive[id] = nil
	back_at[id] = nil
	round.watch(r, id)
	local t = team_of[id]
	if t then
		check_team(t)
	end
end

local function fell(id: number)
	if not alive[id] then
		return
	end
	alive[id] = nil
	local t = team_of[id]
	local now = world.time()
	-- the one who knocked them off gets the credit, and their ingots
	local h = last_hit[id]
	local by = if h and now - h.at < 12 then h.by else nil
	local carried = world.pockets(id) or {}
	if by and alive[by] then
		for _, c in CURRENCY do
			if (carried[c] or 0) > 0 then
				world.give(by, c, math.min(64, carried[c]), { pockets = true })
			end
		end
	end
	round.empty(id)
	last_hit[id] = nil
	local name = r.names[id] or "Someone"
	local last = not (t and t.bed_alive)
	if by then
		local killer = r.names[by] or "Someone"
		world.say(name .. " was knocked out by " .. killer .. (if last then ". FINAL KILL!" else "."))
		stat(by, if last then "finals" else "kills", 1)
		if last then
			finals[by] = (finals[by] or 0) + 1
		else
			kills[by] = (kills[by] or 0) + 1
		end
	else
		world.say(name .. " fell" .. (if last then ". Out for good!" else "."))
	end
	-- tools go down a step, as they do on a fall
	local g = gear[id]
	if g then
		g.pick = math.max(if g.pick > 0 then 1 else 0, g.pick - 1)
		g.axe = math.max(if g.axe > 0 then 1 else 0, g.axe - 1)
	end
	if last then
		out_for_good(id)
		return
	end
	fell_at[id] = now
	back_at[id] = now + knobs.respawn
	round.watch(r, id)
	ui.show(id, "note", string.format("Back in %d seconds...", knobs.respawn), { at = "bottom" })
end

local function come_back(id: number)
	local t = team_of[id]
	if not t then
		return
	end
	back_at[id] = nil
	alive[id] = true
	arena.mode(id, "survival")
	world.heal(id, 20)
	world.send(id, t.spawn, t.name .. " island")
	kit(id)
	ui.hide(id, "note")
end

-- ---- what players do ----

world.on("player_fell", function(player, _at)
	fell(player.id)
end)

world.on("player_hit", function(attacker, victim)
	if r.phase ~= "playing" or not alive[attacker.id] or not alive[victim.id] then
		return
	end
	local ta, tv = team_of[attacker.id], team_of[victim.id]
	if ta == tv then
		return
	end
	local now = world.time()
	if (safe_until[victim.id] or 0) > now then
		return
	end
	local held = world.held(attacker)
	local power = (if held and SWORDS[held] then SWORDS[held] else 1) + (if ta and ta.sharp then 1 else 0)
	if world.hurt(victim, power, { from = attacker.position }) then
		safe_until[victim.id] = now + 0.5
		last_hit[victim.id] = { by = attacker.id, at = now }
		sound.play("thud", { at = victim.position, volume = 0.7 })
	end
end)

world.on("block_broken", function(player, at, block)
	if r.phase ~= "playing" then
		return
	end
	for _, t in TEAMS do
		if block == bed_name(t) then
			local mine = team_of[player.id]
			if mine == t or not t.bed_alive or #t.members == 0 then
				-- your own bed is put straight back
				world.set_block(t.bed, bed_name(t), facing_of(-t.dir))
				ui.show(player.id, "note", "You can't break your own bed!", { at = "bottom" })
				return
			end
			t.bed_alive = false
			world.take(player.id, bed_name(t), 1)
			stat(player.id, "beds", 1)
			beds[player.id] = (beds[player.id] or 0) + 1
			world.say(string.format("%s's bed was broken by %s!", t.name, r.names[player.id] or "someone"))
			sound.play("shatter")
			for _, id in t.members do
				ui.show(id, "note", "Your bed is gone: a fall now is your last!", { at = "bottom" })
				sound.play_for(id, "beep", { pitch = 0.7 })
			end
			return
		end
	end
end)

-- an alarm when someone from another team steps onto your island
local alarmed: { [Team]: number } = {}
local function watch_islands(now: number)
	for _, t in TEAMS do
		if t.alarm and t.bed_alive and (alarmed[t] or 0) < now then
			for id in alive do
				local p = round.player(id)
				if p and team_of[id] ~= t and vector.magnitude(p.position - t.center) < 9 then
					alarmed[t] = now + 20
					t.alarm = false
					for _, m in t.members do
						ui.show(m, "note", (r.names[id] or "Someone") .. " is on your island!", { at = "bottom" })
						sound.play_for(m, "beep", { pitch = 1.4 })
					end
					break
				end
			end
		end
	end
end

world.aims("Fireball")
world.aims("Bridge egg")
world.on("item_used", function(player, item, aim)
	if r.phase ~= "playing" or not alive[player.id] then
		return
	end
	if item == "Gold apple" then
		if world.take(player.id, "Gold apple") then
			world.heal(player.id, 8)
			world.absorb(player.id, 4, 30)
			sound.play_for(player, "sparkle")
		end
	elseif item == "Fireball" then
		if not world.take(player.id, "Fireball") then
			return
		end
		local by = player.id
		world.shoot(player, { aim = aim, look = "stone", speed = 20, drop = 0.05, power = 3 }, function(at, _block, _creature, _hit)
			sound.play("thud", { at = at })
			-- breaks what players put down nearby, but not glass
			for dx = -2, 2 do
				for dy = -2, 2 do
					for dz = -2, 2 do
						local p = at + vector.create(dx, dy, dz)
						if dx * dx + dy * dy + dz * dz <= 5 and arena.placed(p) and world.kind(world.block(p)) ~= "glass" then
							world.set_block(p, "Air")
						end
					end
				end
			end
			for id in alive do
				local p = round.player(id)
				if p and vector.magnitude(p.position - at) < 3.5 then
					if team_of[id] ~= team_of[by] then
						last_hit[id] = { by = by, at = world.time() }
						world.hurt(id, 3, { from = at })
					else
						world.hurt(id, 1, { from = at })
					end
				end
			end
		end)
	elseif item == "Bridge egg" then
		if not world.take(player.id, "Bridge egg") then
			return
		end
		local flat = vector.create(aim.x, 0, aim.z)
		if vector.magnitude(flat) < 0.1 then
			flat = vector.create(0, 0, -1)
		end
		flat = vector.normalize(flat)
		table.insert(eggs, { by = player.id, at = player.position - vector.create(0, 1, 0) + flat * 2, step = flat, left = 28, block = team_block(player.id, "wool") })
		sound.play("whoosh", { at = player.position })
	end
end)

-- ---- the round ----

local beds_gone = false

-- what happens next and when, so everyone can plan for it
local function next_event(): string?
	local played = world.time() - r.started
	if played < 360 then
		return "Gems II in " .. round.clock(360 - played)
	elseif played < 720 then
		return "Gems III in " .. round.clock(720 - played)
	elseif not beds_gone and played < knobs.beds_go * 60 then
		return "Beds go in " .. round.clock(knobs.beds_go * 60 - played)
	elseif played < knobs.draw * 60 then
		return "Game ends in " .. round.clock(knobs.draw * 60 - played)
	end
	return nil
end

local function lines(): { string }
	local out = {}
	local nxt = next_event()
	if nxt and r.phase == "playing" then
		table.insert(out, nxt)
	end
	local marks: { string } = {}
	for _, t in TEAMS do
		if #t.members > 0 then
			local mark = if t.out then "out" elseif t.bed_alive then "bed" else string.format("%d left", (function()
				local n = 0
				for _, id in t.members do
					if not final[id] then
						n += 1
					end
				end
				return n
			end)())
			table.insert(marks, string.format("%s: %s", t.name, mark))
		end
	end
	-- a player's screen holds eight pieces: teams share lines, two to a line
	for i = 1, #marks, 2 do
		table.insert(out, if marks[i + 1] then marks[i] .. " | " .. marks[i + 1] else marks[i])
	end
	return out
end

local function start(ids: { number })
	-- shuffle, then deal into as many teams as make sense
	for i = #ids, 2, -1 do
		local j = math.floor(world.random(1, i + 0.999))
		ids[i], ids[j] = ids[j], ids[i]
	end
	local n_teams = math.clamp(math.ceil(#ids / math.max(1, knobs.size)), 2, SLOTS)
	local used = slots_for(n_teams)
	for _, t in TEAMS do
		t.members = {}
		t.bed_alive = true
		t.out = false
		t.sharp, t.protection, t.haste, t.forge_level, t.heal_pool, t.alarm = false, 0, 0, 0, false, false
		t.iron, t.gold, t.iron_at, t.gold_at = 0, 0, 0, 0
	end
	team_of, alive, final, back_at, last_hit, gear, kills, finals, beds, eggs = {}, {}, {}, {}, {}, {}, {}, {}, {}, {}
	local side = round.share_out(ids, n_teams)
	for _, id in ids do
		local t = TEAMS[used[side[id]]]
		table.insert(t.members, id)
		team_of[id] = t
		gear[id] = { armor = 1, pick = 0, axe = 0, shears = false }
		stat(id, "played", 1)
	end
	-- empty islands have no bed to fight for
	for _, t in TEAMS do
		if #t.members == 0 then
			t.bed_alive = false
			world.set_block(t.bed, "Air")
		end
	end
	clear_lumps()
	for _, g in GEMS do
		g.pile, g.next = 0, world.time() + (if g.kind == "Diamond" then 30 else 60)
	end
	forge_lumps = if n_teams > 4 then 1 else 2
	bring_people()
	for _, id in ids do
		local t = team_of[id]
		come_back(id)
		ui.show(id, "note", string.format("You're on %s with %s. Protect your bed!", t.name, teammates_text(t)), { at = "bottom" })
	end
	sound.play("fanfare", { volume = 0.6 })
	world.say("Bed Wars has begun! Stand on your forge for iron and gold.")
end

local sent_back: { [number]: number } = {}
local gem_shown: { [number]: number } = {}
local function tick(dt: number)
	local now = world.time()
	local played = now - r.started
	-- coming back
	for id, at in back_at do
		if now >= at then
			come_back(id)
		else
			-- waiting to come back: nobody drifts off past the islands
			local p = round.player(id)
			if p and vector.magnitude(p.position - WATCH) > 80 and now - (sent_back[id] or -10) > 1 then
				sent_back[id] = now
				world.send(id, WATCH, "Bed Wars")
			end
		end
	end
	-- the void
	for id in alive do
		local p = round.player(id)
		if p and p.position.y < VOID then
			world.hurt(id, 20, { guarded = false })
			fell(id)
		end
	end
	-- forges: iron every second (faster with upgrades), gold every 8
	for _, t in TEAMS do
		if #t.members > 0 and not t.out then
			local speed = 1 + 0.5 * t.forge_level
			if now >= t.iron_at then
				t.iron = math.min(48, t.iron + 1)
				t.iron_at = now + 1 / speed
			end
			if now >= t.gold_at then
				t.gold = math.min(12, t.gold + 1)
				t.gold_at = now + 8 / speed
			end
			for _, id in t.members do
				local p = if alive[id] then round.player(id) else nil
				if p and vector.magnitude(p.position - t.forge) < 2.3 then
					if t.iron > 0 then
						t.iron -= world.give(id, "Iron ingot", t.iron, { pockets = true })
					end
					if t.gold > 0 then
						t.gold -= world.give(id, "Gold ingot", t.gold, { pockets = true })
					end
				end
				if p and t.heal_pool and vector.magnitude(p.position - t.center) < 9 then
					world.heal(id, dt * 0.5)
				end
			end
		end
	end
	for _, t in TEAMS do
		show_lumps("iron " .. t.name, "Iron ingot", t.forge + vector.create(-0.8, -0.0, 0), if t.out then 0 else t.iron)
		show_lumps("gold " .. t.name, "Gold ingot", t.forge + vector.create(0.8, 0, 0), if t.out then 0 else t.gold)
	end
	-- diamonds and emeralds: faster as the round goes on
	local tier = if played > 720 then 3 elseif played > 360 then 2 else 1
	for i, g in GEMS do
		if now >= g.next then
			g.pile = math.min(if g.kind == "Diamond" then 4 else 2, g.pile + 1)
			local every = if g.kind == "Diamond" then ({ 30, 23, 15 })[tier] else ({ 60, 45, 30 })[tier]
			g.next = now + every
		end
		for id in alive do
			local p = round.player(id)
			if p and g.pile > 0 and vector.magnitude(p.position - g.at) < 2.3 then
				g.pile -= world.give(id, g.kind, g.pile, { pockets = true })
			end
		end
		show_lumps("gem " .. i, g.kind, g.at, g.pile)
		if now - (gem_shown[i] or 0) >= 3 then
			gem_shown[i] = now
			holo.title("gem " .. i, { style = "glyph", text = string.format("%s %d", g.kind, g.pile), line2 = string.format("%ds", math.ceil(g.next - now)), at = g.at + vector.create(0, 3, 0), width = 4, color = if g.kind == "Diamond" then "#7ae0ff" else "#3ae07a" })
		end
	end
	watch_islands(now)
	-- every bed goes after a while, then it's a draw
	if not beds_gone and played > knobs.beds_go * 60 then
		beds_gone = true
		for _, t in TEAMS do
			if t.bed_alive then
				t.bed_alive = false
				world.set_block(t.bed, "Air")
			end
		end
		world.say("Every bed is gone: the next fall is everyone's last!")
	end
	if played > knobs.draw * 60 then
		round.finish(r, "Time's up: a draw.")
	end
	for _, t in TEAMS do
		check_team(t)
	end
end

-- bridge eggs lay a block a tenth of a second
world.every(0.1, function()
	for i = #eggs, 1, -1 do
		local e = eggs[i]
		e.at += e.step
		local p = vector.create(math.floor(e.at.x), math.floor(e.at.y), math.floor(e.at.z))
		if world.block(p) == "Air" then
			world.set_block(p, e.block)
		end
		e.left -= 1
		if e.left <= 0 or r.phase ~= "playing" then
			table.remove(eggs, i)
		end
	end
end)

local function reset()
	clear_lumps()
	arena.reset("map")
	for _, t in TEAMS do
		world.set_block(t.bed, bed_name(t), facing_of(-t.dir))
	end
	arena.keep("map")
	beds_gone = false
	for id in round.here() do
		world.guard(id, 1)
		world.haste(id, 1)
		for _, slot in { "head", "body", "legs", "feet" } do
			world.wear(id, slot, nil)
		end
	end
	team_of = {}
end

r = round.new {
	name = "Bed Wars",
	min = math.min(knobs.min, knobs.max),
	max = knobs.max,
	wait = knobs.wait,
	full_wait = 10,
	ending = 10,
	lobby = LOBBY,
	room = room,
	watch = WATCH,
	build = build_map,
	start = start,
	tick = tick,
	reset = reset,
	lines = lines,
	left = function(id)
		if team_of[id] and not final[id] then
			out_for_good(id)
		end
	end,
}

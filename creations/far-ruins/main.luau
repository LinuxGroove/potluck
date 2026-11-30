--!strict
-- Far Ruins: finds out in the far lands. Walk far enough in a land and
-- you'll come upon what its people left, built where you can see it:
--   the Glare     a sun shrine: four pillars of duskstone round a sun lamp
--   the Gold      a lamplighter's rest: a duskwood hut with a lantern lit
--   the Gloaming  a starwatch: a tower of duskstone with starglass on top
--   the Long Night a frozen cairn: a snow brick hut under a pile of snow
--   rainforest    a vine shrine: mossy stone pillars and a roof of moss
--   swamp         a bog hut: a cypress hut on stilts
-- Each keeps a ruin cache. Use it for what's in it (by the land: ore and
-- ingots, starglass, food, lamps) and a relic for the Curator, once.
-- Ruins are built a little way from a player in survival, a long way from
-- each other, and only built over natural ground, plants and leaves.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	on = { true, label = "Ruins in the far lands", order = 1 },
	apart = { 260, min = 80, max = 1000, label = "How far apart ruins are", order = 2 },
	prizes = { 1, min = 0.5, max = 3, label = "How generous the caches are", order = 3 },
}

local CACHE = "Ruin cache"
local MOST = 60 -- ruins a world keeps track of
local EDGE = 29000

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if not here[name] and pcall(world.kind, name) then
		here[name] = true
	end
	return here[name] == true
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "ruins", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "ruins")
		end
	end)
end

world.on("player_left", function(p)
	shown[p.id] = nil
end)

-- ---- what's in the caches ----

type Prize = { thing: string, chance: number, least: number, most: number }
type Land = { biome: string, name: string, xp: number, relic: string, prizes: { Prize } }
local LANDS: { [string]: Land } = {
	glare = {
		biome = "glare", name = "sun shrine", xp = 10, relic = "Salt idol",
		prizes = {
			{ thing = "Sunstone", chance = 0.7, least = 1, most = 3 },
			{ thing = "Gold ingot", chance = 0.7, least = 1, most = 3 },
			{ thing = "Iron ingot", chance = 0.6, least = 2, most = 5 },
			{ thing = "Sun lamp", chance = 0.6, least = 1, most = 2 },
			{ thing = "Glint scale", chance = 0.5, least = 1, most = 3 },
			{ thing = "Bread", chance = 0.5, least = 1, most = 3 },
			{ thing = "Crystal", chance = 0.3, least = 1, most = 2 },
		},
	},
	gold = {
		biome = "gold", name = "lamplighter's rest", xp = 8, relic = "Lamplighter's pin",
		prizes = {
			{ thing = "Ember fruit", chance = 0.9, least = 2, most = 5 },
			{ thing = "Torch", chance = 0.8, least = 3, most = 8 },
			{ thing = "Gold ingot", chance = 0.5, least = 1, most = 3 },
			{ thing = "Sun lamp", chance = 0.5, least = 1, most = 3 },
			{ thing = "Lantern", chance = 0.5, least = 1, most = 2 },
			{ thing = "Sunstone", chance = 0.25, least = 1, most = 2 },
			{ thing = "Bread", chance = 0.6, least = 1, most = 3 },
		},
	},
	gloaming = {
		biome = "gloaming", name = "starwatch", xp = 12, relic = "Star plate",
		prizes = {
			{ thing = "Starglass shard", chance = 0.8, least = 2, most = 5 },
			{ thing = "Crystal", chance = 0.6, least = 1, most = 3 },
			{ thing = "Moonsilver ingot", chance = 0.35, least = 1, most = 2 },
			{ thing = "Sunstone", chance = 0.4, least = 1, most = 2 },
			{ thing = "Hush silk", chance = 0.3, least = 1, most = 2 },
			{ thing = "Brass compass", chance = 0.25, least = 1, most = 1 },
			{ thing = "Evensteel ingot", chance = 0.1, least = 1, most = 1 },
		},
	},
	long_night = {
		biome = "long_night", name = "frozen cairn", xp = 14, relic = "Frozen bell",
		prizes = {
			{ thing = "Hush silk", chance = 0.7, least = 1, most = 3 },
			{ thing = "Starglass shard", chance = 0.7, least = 2, most = 4 },
			{ thing = "Moonsilver ingot", chance = 0.4, least = 1, most = 2 },
			{ thing = "Iron ingot", chance = 0.5, least = 2, most = 4 },
			{ thing = "Torch", chance = 0.6, least = 3, most = 6 },
			{ thing = "Evensteel ingot", chance = 0.12, least = 1, most = 1 },
		},
	},
	rainforest = {
		biome = "rainforest", name = "vine shrine", xp = 9, relic = "Vine idol",
		prizes = {
			{ thing = "Seeds", chance = 0.8, least = 3, most = 8 },
			{ thing = "Gold ingot", chance = 0.6, least = 1, most = 3 },
			{ thing = "Crystal", chance = 0.5, least = 1, most = 3 },
			{ thing = "Iron ingot", chance = 0.5, least = 2, most = 4 },
			{ thing = "Bread", chance = 0.5, least = 1, most = 3 },
			{ thing = "Moonsilver ingot", chance = 0.1, least = 1, most = 1 },
			{ thing = "Gnome music box", chance = 0.1, least = 1, most = 1 },
		},
	},
	swamp = {
		biome = "swamp", name = "bog hut", xp = 8, relic = "Bog lantern",
		prizes = {
			{ thing = "Brown mushroom", chance = 0.8, least = 2, most = 6 },
			{ thing = "Coal", chance = 0.7, least = 2, most = 6 },
			{ thing = "Raw copper", chance = 0.5, least = 1, most = 4 },
			{ thing = "Iron ingot", chance = 0.4, least = 1, most = 3 },
			{ thing = "Bucket", chance = 0.3, least = 1, most = 1 },
			{ thing = "Potatoes", chance = 0.4, least = 1, most = 3 },
			{ thing = "Gold ingot", chance = 0.3, least = 1, most = 2 },
		},
	},
}

-- ---- what's kept ----

-- each ruin: its land, the cache's cell, whether it's built, and who has
-- opened it (the cache goes when it's opened, so this is only the built
-- flag and where)
type Ruin = { land: string, at: vector, built: boolean }
local ruins: { Ruin } = store.get("ruins") or {}
-- caches still shut, by place: their land
local caches: { [string]: string } = store.get("caches") or {}
-- who has found each land's relic, by name and land
local relics: { [string]: boolean } = store.get("relics") or {}

local function save()
	store.set("ruins", ruins)
	store.set("caches", caches)
end

-- ---- building them ----

type Work = { at: vector, name: string, force: boolean? }
local work: { Work } = {}
local done = 0
local building: Ruin? = nil

-- what a ruin may be put over
local GROUND: { [string]: boolean } = {
	Air = true, Grass = true, Dirt = true, Sand = true, Stone = true, Gravel = true, Snow = true, Rime = true,
	["Salt crust"] = true, Duskstone = true, Glarestone = true, ["Dusk grass"] = true, ["Gloam grass"] = true,
	Mud = true, ["Red sand"] = true, Vines = true, ["Hanging moss"] = true, ["Dry bush"] = true,
}
local function free(b: string): boolean
	if GROUND[b] then
		return true
	end
	if string.find(b, "leaves") or string.find(b, "fronds") or string.find(b, "needles") or string.find(b, "blossom") or string.find(b, " log") then
		return true
	end
	return world.kind(b) == "plant"
end

local function lamp_block(): string
	return if exists("Sun lamp") then "Sun lamp" else "Lantern"
end

-- the ground under a column: down through the canopy, trunks and plants
local function ground(x: number, z: number): number
	local y = world.top(x, z)
	for _ = 1, 40 do
		local b = world.block(v(x, y, z))
		if b == "Air" or string.find(b, "leaves") or string.find(b, "log") or string.find(b, "fronds") or string.find(b, "needles")
			or string.find(b, "blossom") or b == "Vines" or b == "Hanging moss" or world.kind(b) == "plant" then
			y -= 1
		else
			break
		end
	end
	return y
end

-- the plans: each puts blocks relative to the cache (0, 0, 0), standing on
-- a platform at y = -1
local function plan(r: Ruin)
	work, done = {}, 0
	local c = r.at
	local function put(dx: number, dy: number, dz: number, name: string, force: boolean?)
		table.insert(work, { at = c + v(dx, dy, dz), name = name, force = force })
	end
	local function box(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number, name: string)
		-- a doorway's air is forced: it clears the plan's own walls too
		for x = x0, x1 do
			for y = y0, y1 do
				for z = z0, z1 do
					put(x, y, z, name, name == "Air")
				end
			end
		end
	end
	-- a square of floor, with its ground under it and air over it
	local function platform(half: number, floor: string, air: number)
		for x = -half, half do
			for z = -half, half do
				local under = ground(c.x + x, c.z + z)
				for y = math.max(under + 1, c.y - 8), c.y - 2 do
					put(x, y - c.y, z, floor)
				end
				put(x, -1, z, floor)
				for y = 0, air do
					put(x, y, z, "Air")
				end
			end
		end
	end
	local land = r.land
	if land == "glare" then
		platform(3, "Duskstone bricks", 6)
		for _, s in { -3, 3 } do
			for _, t in { -3, 3 } do
				box(s, 0, t, s, 3, t, "Duskstone")
				put(s, 4, t, lamp_block())
			end
		end
		box(-1, 0, -1, 1, 0, 1, "Salt crust")
		put(0, 0, 0, CACHE)
		put(0, 1, 0, lamp_block())
	elseif land == "gold" then
		platform(3, "Duskwood planks", 5)
		for _, s in { -3, 3 } do
			for _, t in { -3, 3 } do
				box(s, 0, t, s, 3, t, "Duskwood log")
			end
		end
		for x = -2, 2 do
			for y = 0, 2 do
				put(x, y, -3, "Duskwood planks")
				put(x, y, 3, "Duskwood planks")
				put(-3, y, x, "Duskwood planks")
				put(3, y, x, "Duskwood planks")
			end
		end
		box(0, 0, 3, 0, 1, 3, "Air") -- the doorway
		box(-3, 3, -3, 3, 3, 3, "Duskwood planks")
		put(0, 0, 0, CACHE)
		put(-2, 0, -2, "Lantern")
		put(2, 0, 4, lamp_block())
	elseif land == "gloaming" then
		platform(3, "Duskstone bricks", 12)
		for x = -2, 2 do
			for z = -2, 2 do
				if math.abs(x) == 2 or math.abs(z) == 2 then
					box(x, 0, z, x, 8, z, "Duskstone bricks")
				end
			end
		end
		box(0, 0, 2, 0, 1, 2, "Air") -- the doorway
		box(-2, 9, -2, 2, 9, 2, "Duskstone bricks")
		for _, s in { -2, 2 } do
			for _, t in { -2, 2 } do
				put(s, 10, t, "Starglass")
			end
		end
		put(0, 10, 0, lamp_block())
		put(0, 0, 0, CACHE)
	elseif land == "long_night" then
		platform(3, "Snow bricks", 5)
		for x = -1, 1 do
			for z = -1, 1 do
				if x ~= 0 or z ~= 0 then
					box(x, 0, z, x, 1, z, "Snow bricks")
				end
				put(x, 2, z, "Snow bricks")
			end
		end
		box(0, 0, 1, 0, 1, 1, "Air") -- the way in
		for x = -2, 2 do
			for z = -2, 2 do
				if (math.abs(x) == 2 or math.abs(z) == 2) and not (x == 0 and z == 2) then
					put(x, 0, z, "Snow")
				end
			end
		end
		put(0, 0, 0, CACHE)
		put(1, 1, 2, "Lantern")
		put(0, 3, 0, "Starglass")
	elseif land == "rainforest" then
		platform(3, "Mossy cobblestone", 6)
		for _, s in { -3, 3 } do
			for _, t in { -3, 3 } do
				box(s, 0, t, s, 3, t, "Mossy cobblestone")
			end
		end
		box(-3, 4, -3, 3, 4, 3, "Mossy cobblestone")
		for x = -3, 3, 2 do
			put(x, 3, -3 + 6 * ((x + 3) // 2 % 2), "Hanging moss")
		end
		for x = -2, 2 do
			for z = -2, 2 do
				if x ~= 0 or z ~= 0 then
					put(x, 0, z, "Mossy brick")
				end
			end
		end
		put(0, 0, 0, CACHE)
		put(2, 1, 2, "Orchid")
	else
		-- a bog hut on stilts
		platform(3, "Cypress planks", 5)
		for _, s in { -3, 3 } do
			for _, t in { -3, 3 } do
				box(s, -4, t, s, 2, t, "Cypress log")
			end
		end
		for x = -2, 2 do
			for y = 0, 2 do
				put(x, y, -3, "Cypress planks")
				put(x, y, 3, "Cypress planks")
				put(-3, y, x, "Cypress planks")
				put(3, y, x, "Cypress planks")
			end
		end
		box(0, 0, 3, 0, 1, 3, "Air")
		box(-3, 3, -3, 3, 3, 3, "Cypress planks")
		put(0, 0, 0, CACHE)
		put(2, 0, -2, "Lantern")
		put(-2, 0, 2, "Brown mushroom")
	end
end

-- puts down a few hundred blocks a tick
local function step()
	local last = math.min(done + 250, #work)
	for k = done + 1, last do
		local w = work[k]
		local b = world.block(w.at)
		-- a plan's air only clears; its blocks go over ground and plants
		if b ~= w.name and (w.force or free(b) or b == "Water" and w.name ~= "Air") then
			if w.name == CACHE then
				caches[key(w.at)] = building and building.land or "glare"
			end
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		local r = building
		building = nil
		if r then
			r.built = true
			save()
		end
	end
end

-- ---- finding places ----

local function far_from_others(at: vector, apart: number): boolean
	for _, r in ruins do
		if flat(r.at, at) < apart then
			return false
		end
	end
	return true
end

-- level dry ground near a player, in the same land, or nil
local function site_near(p, land: string): vector?
	local a = world.random() * math.pi * 2
	local d = world.random(22, 42)
	local x, z = math.floor(p.position.x + math.cos(a) * d), math.floor(p.position.z + math.sin(a) * d)
	if math.abs(x) > EDGE or math.abs(z) > EDGE then
		return nil
	end
	local lo, hi = math.huge, -math.huge
	-- the whole floor and its lamps must be dry; a swamp's hut stands on stilts
	local reach, gap = 4, 2
	if land == "swamp" then
		reach, gap = 3, 3
	end
	for dx = -reach, reach, gap do
		for dz = -reach, reach, gap do
			local top = ground(x + dx, z + dz)
			local b = world.block(v(x + dx, top, z + dz))
			if b == "Water" or b == "Ice" or (dx == 0 and dz == 0 and world.biome(v(x, 0, z)) ~= land) then
				return nil
			end
			lo, hi = math.min(lo, top), math.max(hi, top)
		end
	end
	if hi - lo > 3 or hi < 10 then
		return nil
	end
	return v(x, hi + 1, z)
end

local function look(p)
	if #ruins >= MOST or world.pockets(p) == nil then
		return
	end
	local land = world.biome(p.position)
	if not LANDS[land] then
		return
	end
	if not far_from_others(p.position, knobs.apart) then
		return
	end
	local at = site_near(p, land)
	if at and far_from_others(at, knobs.apart) then
		local r: Ruin = { land = land, at = at, built = false }
		table.insert(ruins, r)
		building = r
		plan(r)
		save()
	end
end

-- ---- the caches ----

type Find = { thing: string, n: number }
local left: { [string]: { Find } } = {}

local function roll(land: string): { Find }
	local out: { Find } = {}
	for _, p in LANDS[land].prizes do
		if exists(p.thing) and world.random() < math.min(1, p.chance * knobs.prizes) then
			local n = math.floor(world.random(p.least, p.most + 0.999) * knobs.prizes)
			table.insert(out, { thing = p.thing, n = math.clamp(n, 1, 64) })
		end
	end
	if #out == 0 then
		table.insert(out, { thing = "Coal", n = 3 })
	end
	return out
end

-- as many as fit on a line (60 letters), then "and more"
local function found(finds: { Find }): string
	local parts = {}
	for _, f in finds do
		table.insert(parts, f.n .. " " .. string.lower(f.thing))
	end
	for n = #parts, 1, -1 do
		local line = if n < #parts
			then table.concat(parts, ", ", 1, n) .. " and more"
			elseif n == 1 then parts[1]
			else table.concat(parts, ", ", 1, n - 1) .. " and " .. parts[n]
		line = "You found " .. line .. "."
		if #line <= 60 or n == 1 then
			return line
		end
	end
	return "You found something."
end

local function open(player, at: vector)
	local k = key(at)
	local land = caches[k]
	if not land or not LANDS[land] then
		tell(player, "It's empty.")
		return
	end
	if world.pockets(player) == nil then
		tell(player, "Ruin caches hold prizes for survival.")
		return
	end
	local finds = left[k]
	if not finds then
		finds = roll(land)
		local relic = LANDS[land].relic
		if not relics[player.name .. "/" .. land] and exists(relic) then
			table.insert(finds, { thing = relic, n = 1 })
		end
	end
	local still: { Find } = {}
	local got: { Find } = {}
	for _, f in finds do
		local n = world.give(player, f.thing, f.n)
		if n > 0 then
			table.insert(got, { thing = f.thing, n = n })
			if f.thing == LANDS[land].relic then
				relics[player.name .. "/" .. land] = true
			end
		end
		if n < f.n then
			table.insert(still, { thing = f.thing, n = f.n - n })
		end
	end
	if #still > 0 then
		left[k] = still
		tell(player, "Your pockets are full.")
		return
	end
	left[k] = nil
	caches[k] = nil
	save()
	store.set("relics", relics)
	world.reward(player, LANDS[land].xp)
	world.set_block(at, "Air")
	sound.play("sparkle", { at = at, caption = "A ruin cache opens" })
	tell(player, found(got))
end

world.on("block_used", function(player, at: vector, block: string)
	if block == CACHE then
		open(player, at)
	end
end)

-- a cache broken open gives nothing
world.drops(CACHE, { gives = false })
world.on("block_broken", function(_player, at: vector, block: string)
	if block == CACHE and caches[key(at)] then
		caches[key(at)] = nil
		left[key(at)] = nil
		save()
	end
end)

-- ---- watching players ----

local turn = 0
world.every(0.1, function()
	if #work > 0 then
		step()
		return
	end
	turn += 1
	if turn % 20 ~= 0 or not knobs.on then
		return
	end
	local players = world.players()
	if #players == 0 then
		return
	end
	look(players[(turn // 20) % #players + 1])
end)

-- a ruin left half built (the world stopped mid-way) is built on
for _, r in ruins do
	if not r.built then
		building = r
		plan(r)
		break
	end
end

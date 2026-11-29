--!strict
-- Sea wrecks: what the sea keeps.
--
-- Round a player out over deep water, now and then a shipwreck settles on
-- the sea floor (a broken hull of planks with its mast stump, barrels and a
-- stern cabin) or a sunken ruin appears (a mossy platform with broken
-- columns and coral). Each holds a sunken chest: Interact to open it, in
-- survival, for pearls, metal and old things, some of them relics for the
-- Curator. A pirate map from a chest leads to treasure buried on the land:
-- use it on nothing to see the way, and at the cross a chest is buried
-- under your feet. Everything is kept with @potluck/store, so each site is
-- built once and its chest is opened once.

local world = require("@potluck/world@0.34")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	apart = { 140, min = 40, max = 600, label = "How far apart wrecks and ruins are", order = 1 },
	prizes = { 1, min = 0.25, max = 3, label = "How much a chest holds", order = 2 },
	maps = { true, label = "Pirate maps lead to buried chests", order = 3 },
}

local CHEST = "Sunken chest"
local MOST = 64
local SEA = 19 -- the sea's level; ground above SEA + 2 is land
local MIN_DEPTH, MAX_DEPTH = 6, 30

type Prize = { thing: string, chance: number, least: number, most: number }
local PRIZES: { [string]: { Prize } } = {
	wreck = {
		{ thing = "Iron ingot", chance = 0.7, least = 1, most = 4 },
		{ thing = "Copper ingot", chance = 0.7, least = 2, most = 5 },
		{ thing = "Gold ingot", chance = 0.5, least = 1, most = 3 },
		{ thing = "Coal", chance = 0.6, least = 2, most = 6 },
		{ thing = "Bread", chance = 0.4, least = 1, most = 3 },
		{ thing = "Pearl", chance = 0.5, least = 1, most = 3 },
		{ thing = "Pirate map", chance = 0.6, least = 1, most = 1 },
		{ thing = "Hammer", chance = 0.2, least = 1, most = 1 },
		{ thing = "Ship's bell", chance = 0.15, least = 1, most = 1 },
	},
	ruin = {
		{ thing = "Pearl", chance = 0.9, least = 2, most = 5 },
		{ thing = "Gold ingot", chance = 0.8, least = 2, most = 5 },
		{ thing = "Crystal", chance = 0.7, least = 1, most = 3 },
		{ thing = "Moonsilver ingot", chance = 0.25, least = 1, most = 2 },
		{ thing = "Pirate map", chance = 0.4, least = 1, most = 1 },
		{ thing = "Tide glass", chance = 0.3, least = 1, most = 1 },
	},
	buried = {
		{ thing = "Gold ingot", chance = 0.8, least = 2, most = 5 },
		{ thing = "Iron ingot", chance = 0.7, least = 2, most = 5 },
		{ thing = "Pearl", chance = 0.7, least = 2, most = 4 },
		{ thing = "Crystal", chance = 0.5, least = 1, most = 3 },
		{ thing = "Moonsilver ingot", chance = 0.2, least = 1, most = 2 },
		{ thing = "Ship's bell", chance = 0.12, least = 1, most = 1 },
		{ thing = "Pirate map", chance = 0.25, least = 1, most = 1 },
	},
}
local XP: { [string]: number } = { wreck = 6, ruin = 10, buried = 10 }

-- ---- what's kept ----

-- each site: its kind, where its floor is, which way it lies and whether it's built
type Site = { kind: string, at: vector, dir: number, built: boolean }
local sites: { Site } = store.get("sites") or {}
-- chests that are still shut, by place: which PRIZES they hold
local chests: { [string]: string } = store.get("chests") or {}
-- each player's map, by their name: where its cross is
local crosses: { [string]: vector } = store.get("crosses") or {}

local function save()
	store.set("sites", sites)
	store.set("chests", chests)
	store.set("crosses", crosses)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

local function hash(x: number, y: number, z: number): number
	local h = (math.floor(x) * 73856093 + math.floor(y) * 19349663 + math.floor(z) * 83492791) % 1000003
	return (h * 7919 % 1000003) / 1000003
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "sea-wrecks", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(4, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "sea-wrecks")
		end
	end)
end

local function way(dx: number, dz: number): string
	local a = math.deg(math.atan2(dx, -dz)) % 360
	local names = { "north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west" }
	return names[math.floor((a + 22.5) / 45) % 8 + 1]
end

-- ---- building, a few hundred blocks a tick ----

-- what a build may replace: the sea itself and what grows in it
local SOFT: { [string]: boolean } = {
	Water = true, Kelp = true, ["Sea grass"] = true, ["Pink coral branch"] = true, ["Orange coral branch"] = true,
	["Purple coral branch"] = true, ["Yellow coral branch"] = true, Air = true,
}

type Work = { at: vector, name: string }
local work: { Work } = {}
local done = 0

-- where a site's own cells go: `u` along its length, `v` across, `h` up
-- from the first block over the floor
local function cell(s: Site, u: number, v: number, h: number): vector
	if s.dir == 0 then
		return s.at + vector.create(u, h, v)
	end
	return s.at + vector.create(v, h, u)
end

local function plan_wreck(s: Site, depth: number, out: { Work })
	local wood = ({ "Planks", "Pine planks", "Maple planks", "Mahogany planks", "Redwood planks" })[math.floor(hash(s.at.x, 1, s.at.z) * 5) + 1]
	local log = if wood == "Planks" then "Oak log" elseif wood == "Pine planks" then "Pine log" elseif wood == "Maple planks" then "Maple log" elseif wood == "Mahogany planks" then "Mahogany log" else "Redwood log"
	local function put(u: number, v: number, h: number, name: string)
		table.insert(out, { at = cell(s, u, v, h), name = name })
	end
	for u = 0, 8 do
		local w = if u == 0 then 0 elseif u <= 2 then 1 else 2
		for v = -w, w do
			local at = cell(s, u, v, 1)
			-- holes in the bottom, more toward the bow
			if hash(at.x, at.y, at.z) > (if u < 3 then 0.25 else 0.12) then
				put(u, v, 1, wood)
			end
			if math.abs(v) == w then
				for h = 2, 3 do
					local c = cell(s, u, v, h)
					if hash(c.x, c.y + h, c.z) > 0.28 + 0.2 * (h - 2) then
						put(u, v, h, wood)
					end
				end
			end
		end
	end
	put(0, 0, 2, log)
	put(0, 0, 3, log)
	-- the stern cabin's wall
	for v = -2, 2 do
		local c = cell(s, 8, v, 2)
		if hash(c.x, c.y, c.z) > 0.2 then
			put(8, v, 2, wood)
		end
		if hash(c.x, c.y + 7, c.z) > 0.5 then
			put(8, v, 3, wood)
		end
	end
	-- the mast stump, never up through the surface
	for h = 2, math.min(5, depth - 2) do
		put(3, 0, h, log)
	end
	if hash(s.at.x, 2, s.at.z) > 0.4 and depth > 5 then
		put(5, 1, 2, "Barrel")
	end
	put(5, -1, 2, "Cobblestone")
	table.insert(out, { at = cell(s, 7, 0, 2), name = CHEST })
end

local function plan_ruin(s: Site, depth: number, out: { Work })
	local function put(u: number, v: number, h: number, name: string)
		table.insert(out, { at = cell(s, u, v, h), name = name })
	end
	for u = -3, 3 do
		for v = -3, 3 do
			local c = cell(s, u, v, 1)
			local r = hash(c.x, c.y, c.z)
			if r > 0.15 then
				put(u, v, 1, if r > 0.6 then "Stone bricks" elseif r > 0.35 then "Mossy brick" else "Mossy cobblestone")
			end
		end
	end
	for _, uv in { { -3, -3 }, { 3, -3 }, { -3, 3 }, { 3, 3 } } do
		local c = cell(s, uv[1], uv[2], 2)
		local height = 1 + math.floor(hash(c.x, 5, c.z) * 4)
		for h = 2, math.min(1 + height, depth - 2) do
			put(uv[1], uv[2], h, "Column")
		end
	end
	put(0, 0, 2, "Marble bricks")
	put(0, 0, 3, CHEST)
	table.insert(out, { at = cell(s, 0, 0, 3), name = CHEST })
	for _, uv in { { -2, 0 }, { 2, 0 }, { 0, -2 }, { 0, 2 }, { 1, 1 }, { -1, -1 } } do
		local c = cell(s, uv[1], uv[2], 2)
		local r = hash(c.x, c.y, c.z)
		put(uv[1], uv[2], 2, if r > 0.75 then "Pink coral branch" elseif r > 0.5 then "Orange coral branch" elseif r > 0.25 then "Purple coral branch" else "Kelp")
	end
end

local function depth_at(x: number, z: number): (number, number)
	local top = world.top(x, z)
	local n = 0
	while n < MAX_DEPTH + 2 and world.block(vector.create(x, top + 1 + n, z)) == "Water" do
		n += 1
	end
	return top, n
end

local function queue(s: Site)
	local _, depth = depth_at(s.at.x, s.at.z)
	if s.kind == "wreck" then
		plan_wreck(s, math.max(depth, MIN_DEPTH), work)
	else
		plan_ruin(s, math.max(depth, MIN_DEPTH), work)
	end
end

local function step()
	if #work == 0 then
		return
	end
	local last = math.min(done + 250, #work)
	for i = done + 1, last do
		local w = work[i]
		local b = world.block(w.at)
		if w.name == CHEST then
			local k = key(w.at)
			if not chests[k] and SOFT[b] or b == "Sand" or b == "Gravel" then
				world.set_block(w.at, CHEST)
				local site = nil
				for _, s in sites do
					if vector.magnitude(s.at - w.at) < 8 then
						site = s
					end
				end
				chests[k] = if site then site.kind else "wreck"
			end
		elseif SOFT[b] or b == "Sand" or b == "Gravel" then
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		for _, s in sites do
			s.built = true
		end
		save()
	end
end

-- ---- finding a place ----

-- Whether a site can go at this floor spot: deep enough, not too deep, a
-- level floor and clear water over it, and away from the others.
local function fits(x: number, z: number): vector?
	local top, depth = depth_at(x, z)
	if depth < MIN_DEPTH or depth > MAX_DEPTH then
		return nil
	end
	for _, d in { { 5, 0 }, { -5, 0 }, { 0, 5 }, { 0, -5 } } do
		local t, n = depth_at(x + d[1], z + d[2])
		if n < MIN_DEPTH - 1 or math.abs(t - top) > 2 then
			return nil
		end
	end
	local at = vector.create(math.floor(x), top, math.floor(z))
	for _, s in sites do
		if vector.magnitude(vector.create(s.at.x - at.x, 0, s.at.z - at.z)) < knobs.apart then
			return nil
		end
	end
	return at
end

local function add(kind: string, at: vector)
	local s: Site = { kind = kind, at = at, dir = if hash(at.x, 9, at.z) > 0.5 then 1 else 0, built = false }
	table.insert(sites, s)
	save()
	queue(s)
end

world.every(8, function()
	if #sites >= MOST or #work > 0 then
		return
	end
	for _, p in world.players() do
		-- the Long Dusk has places of its own
		if world.place(p.position) == "dusk" or world.random() > 0.5 then
			continue
		end
		for _ = 1, 4 do
			local a = world.random(0, 2 * math.pi)
			local r = world.random(14, 40)
			local at = fits(p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r)
			if at then
				add(if world.random() < 0.6 then "wreck" else "ruin", at)
				return
			end
		end
	end
end)

-- a site that's left unbuilt carries on after a restart; and a plan can be
-- left for it in the store (`plan`: { kind, at }), as the tests do
world.after(0.2, function()
	for _, s in sites do
		if not s.built then
			queue(s)
		end
	end
end)

world.every(1, function()
	local plan = store.get("plan")
	if plan and #work == 0 then
		store.set("plan", nil)
		add(plan.kind, plan.at)
	end
	step()
end)
world.every(0.1, step)

-- ---- chests ----

type Find = { thing: string, n: number }
local left: { [string]: { Find } } = {}

local function roll(kind: string): { Find }
	local out: { Find } = {}
	for _, p in PRIZES[kind] or PRIZES.wreck do
		if exists(p.thing) and world.random() < math.min(1, p.chance * knobs.prizes) then
			local n = math.floor(world.random(p.least, p.most + 0.999) * (if p.most > 1 then knobs.prizes else 1))
			table.insert(out, { thing = p.thing, n = math.clamp(n, 1, 64) })
		end
	end
	if #out == 0 then
		table.insert(out, { thing = "Coal", n = 3 })
	end
	return out
end

-- "You found 2 pearls, 1 gold ingot and more.": as many as fit on a line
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
	local kind = chests[k]
	if not kind then
		tell(player, "It's empty.")
		return
	end
	if world.pockets(player) == nil then
		tell(player, "Sunken chests hold prizes for survival.")
		return
	end
	local finds = left[k] or roll(kind)
	local got: { Find } = {}
	local still: { Find } = {}
	for _, f in finds do
		local n = world.give(player, f.thing, f.n)
		if n > 0 then
			table.insert(got, { thing = f.thing, n = n })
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
	chests[k] = nil
	save()
	world.reward(player, XP[kind] or 6)
	world.set_block(at, "Water")
	sound.play("sparkle", { at = at, caption = "A sunken chest opens" })
	tell(player, found(got))
end

world.drops(CHEST, { gives = false })
world.on("block_broken", function(player, at: vector, block: string)
	if block == CHEST and chests[key(at)] then
		chests[key(at)] = nil
		left[key(at)] = nil
		save()
	end
end)

-- ---- pirate maps ----

local function read_map(player)
	if not knobs.maps then
		tell(player, "The map's gone blank.")
		return
	end
	local cross = crosses[player.name]
	if not cross then
		-- somewhere on dry land, a walk away
		for _ = 1, 30 do
			local a = world.random() * math.pi * 2
			local d = world.random(70, 160)
			local x = math.floor(player.position.x + math.cos(a) * d)
			local z = math.floor(player.position.z + math.sin(a) * d)
			if world.top(x, z) >= SEA + 3 then
				cross = vector.create(x, 0, z)
				break
			end
		end
		if not cross then
			tell(player, "The map shows only water here. Try it on the shore.")
			return
		end
		crosses[player.name] = cross
		save()
	end
	local dx, dz = cross.x - player.position.x, cross.z - player.position.z
	local d = math.floor(math.sqrt(dx * dx + dz * dz))
	if d <= 6 then
		tell(player, "The cross is right about here.")
	else
		tell(player, "The map shows a cross about " .. d .. " blocks to the " .. way(dx, dz) .. ".")
	end
end

world.on("item_used", function(player, item: string?, aim: vector)
	if item == "Pirate map" then
		read_map(player)
	end
end)

-- world.on("block_used", ...) for chests
world.on("block_used", function(player, at: vector, block: string)
	if block == CHEST then
		open(player, at)
	end
end)

-- At the cross, a chest is buried under their feet (and the map's used up).
world.every(1, function()
	for _, p in world.players() do
		local cross = crosses[p.name]
		if cross then
			local dx, dz = cross.x - p.position.x, cross.z - p.position.z
			if dx * dx + dz * dz <= 16 then
				local x, z = math.floor(p.position.x), math.floor(p.position.z)
				local y = world.top(x, z)
				crosses[p.name] = nil
				world.take(p, "Pirate map", 1)
				local at = vector.create(x, y - 2, z)
				world.set_block(at, CHEST)
				chests[key(at)] = "buried"
				save()
				sound.play("chime", { at = p.position, caption = "This is the place on the map" })
				tell(p, "This is the place on the map. Dig down!")
			end
		end
	end
end)

world.on("player_left", function(player)
	shown[player.id] = nil
end)

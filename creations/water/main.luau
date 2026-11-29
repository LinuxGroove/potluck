--!strict
-- Buckets and fishing, for survival. Interact on water with something in
-- hand is heard as block_used on "Water" (world 0.17), so:
-- a Bucket used on water fills it into a Water bucket, and a Water bucket
-- used on a block pours the water out on top of it and empties again.
-- A Fishing rod used on water casts its line: keep the rod in hand and
-- stay near, and after a few seconds something bites (SHALLOW, DEEP, JUNK
-- and TREASURE below say what: the Fish creation's fish when it's here, by how deep the water
-- is, some junk and now and then treasure, two of them relics for the
-- Curator). Fish cook into cooked fish in a furnace or on a campfire, and
-- driftwood burns in a furnace.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	bite = { 6, min = 1, max = 30, label = "Seconds to a bite, about", order = 1 },
	pour = { true, label = "A water bucket pours water out", order = 2 },
	casts = { 64, min = 8, max = 256, label = "Catches before a rod wears out", order = 3 },
}

local UP = vector.create(0, 1, 0)
local ROD, BUCKET, FULL = "Fishing rod", "Bucket", "Water bucket"

-- What comes up on a line, each by its chance: mostly fish, which in
-- shallow water (rivers, ponds, the creek) are the Fish creation's perch
-- and trout and out in deep water its mackerel and flounder, when it's
-- here; then junk, and now and then treasure. Anything that isn't in this
-- world is left out, and the rest share its chance.
type Catch = { thing: string, chance: number }
local SHALLOW: { Catch } = {
	{ thing = "Perch", chance = 0.32 },
	{ thing = "Trout", chance = 0.24 },
	{ thing = "Raw fish", chance = 0.28 },
}
local DEEP: { Catch } = {
	{ thing = "Mackerel", chance = 0.34 },
	{ thing = "Flounder", chance = 0.2 },
	{ thing = "Raw fish", chance = 0.3 },
}
local JUNK: { Catch } = {
	{ thing = "Driftwood", chance = 0.08 },
	{ thing = "Flint", chance = 0.04 },
	{ thing = "Silk", chance = 0.02 }, -- a tangle of old line
}
local TREASURE: { Catch } = {
	{ thing = "Iron ingot", chance = 0.02 }, -- somebody dropped it
	{ thing = "Gold ingot", chance = 0.012 },
	{ thing = "Crystal", chance = 0.01 },
	{ thing = "Golden lure", chance = 0.004 },
	{ thing = "Ship in a bottle", chance = 0.004 },
}
local IS_TREASURE: { [string]: boolean } = {}
for _, c in TREASURE do
	IS_TREASURE[c.thing] = true
end
-- how many blocks of water count as deep
local DEEP_WATER = 5
-- what a catch is called when it's told
local SAID: { [string]: string } = {
	["Raw fish"] = "a fish",
	Driftwood = "some driftwood",
	Silk = "a tangle of old line",
	Flint = "a lump of flint",
	Crystal = "a crystal",
}

-- Blocks other creations use, which a water bucket leaves alone so using
-- them still works: a remix can add its own.
local KEEP_DRY: { [string]: boolean } = {
	Table = true, Furnace = true, ["Lit furnace"] = true, Campfire = true, Anvil = true,
	Crate = true, Barrel = true, ["Old chest"] = true, Kiln = true, Farmland = true,
}

-- one line for a few seconds, for each player
local shown: { [number]: number } = {}
local function tell(player, text: string, seconds: number?)
	ui.show(player, "water", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(seconds or 3, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "water")
		end
	end)
end

-- swaps one thing in hand for another, or says why not
local function swap(player, from: string, to: string): boolean
	if not world.take(player, from, 1) then
		return false
	end
	if world.give(player, to, 1) == 0 then
		world.give(player, from, 1)
		tell(player, "Your pockets are full.")
		return false
	end
	return true
end

-- Fishing: who's waiting for a bite, where, and how long till it comes.
type Line = { at: vector, left: number }
local lines: { [number]: Line } = {}
local caught: { [number]: number } = {} -- catches on each player's rod

local function exists(name: string): boolean
	return (pcall(world.kind, name))
end

-- how deep the water is at a spot on it
local function depth_at(at: vector): number
	local x, z = at.x, at.z
	local y, n = world.top(x, z) + 1, 0
	while n < 12 and world.block(vector.create(x, y + n, z)) == "Water" do
		n += 1
	end
	return n
end

-- `luck` (world.perk) makes treasure turn up half as often again, a level
-- at a time
local function catch(at: vector, luck: number): string
	local list: { Catch } = {}
	local total = 0
	for _, group in { if depth_at(at) >= DEEP_WATER then DEEP else SHALLOW, JUNK, TREASURE } do
		for _, c in group do
			if exists(c.thing) then
				local chance = if IS_TREASURE[c.thing] then c.chance * (1 + 1.5 * luck) else c.chance
				table.insert(list, { thing = c.thing, chance = chance })
				total += chance
			end
		end
	end
	local roll = world.random() * total
	for _, c in list do
		roll -= c.chance
		if roll <= 0 then
			return c.thing
		end
	end
	return "Raw fish"
end

local function said(thing: string): string
	if SAID[thing] then
		return SAID[thing]
	end
	local name = string.lower(thing)
	return (if string.find(name, "^[aeiou]") then "an " else "a ") .. name
end

world.on("block_used", function(player, at: vector, block: string)
	if world.pockets(player) == nil then
		return
	end
	local held = world.held(player)
	if block == "Water" then
		if held == BUCKET then
			if swap(player, BUCKET, FULL) then
				sound.play("splash", { at = at, volume = 0.6 })
			end
		elseif held == ROD and not lines[player.id] then
			lines[player.id] = { at = at, left = knobs.bite * world.random(0.6, 1.6) }
			sound.play("cast", { at = at, volume = 0.7 })
			tell(player, "Fishing. Keep the rod in hand and wait for a bite.", 4)
		elseif held == ROD then
			-- reeled in before anything bit
			lines[player.id] = nil
			ui.hide(player, "water")
		end
	elseif held == FULL and knobs.pour and not KEEP_DRY[block] and block ~= "Air" then
		local above = at + UP
		if world.block(above) == "Air" and swap(player, FULL, BUCKET) then
			world.set_block(above, "Water")
			sound.play("splash", { at = above })
		end
	end
end)

world.every(0.25, function()
	local here = {}
	for _, p in world.players() do
		here[p.id] = p
	end
	for id, line in lines do
		local p = here[id]
		if not p or world.held(p) ~= ROD or vector.magnitude(p.position - line.at) > 12 then
			lines[id] = nil
			continue
		end
		line.left -= 0.25
		if line.left <= 0 then
			lines[id] = nil
			local thing = catch(line.at, world.perk(p, "luck"))
			if world.give(p, thing, 1) == 0 then
				tell(p, "Something bit, but your pockets are full.")
				continue
			end
			sound.play("bite", { at = line.at })
			if IS_TREASURE[thing] then
				sound.play_for(p, "sparkle", { caption = "Treasure!" })
				world.reward(p, 4)
			end
			local what = said(thing)
			tell(p, "You caught " .. what .. (if IS_TREASURE[thing] then "!" else "."))
			-- every catch wears the rod a little
			caught[id] = (caught[id] or 0) + 1
			if caught[id] >= math.floor(knobs.casts) then
				caught[id] = 0
				if world.take(p, ROD, 1) then
					tell(p, "You caught " .. what .. ", and your fishing rod broke.")
					sound.play_for(p, "crack", { pitch = 1.3, caption = "A rod breaks" })
				end
			end
		end
	end
end)

world.on("player_left", function(p)
	lines[p.id] = nil
	caught[p.id] = nil
	shown[p.id] = nil
end)

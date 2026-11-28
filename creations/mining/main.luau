--!strict
-- Mining, for survival. Each ore breaks into what it holds (world.drops),
-- once you hold a pickaxe of its level or better: wooden pickaxes are
-- level 1, stone 2, copper 3, iron 4 and moonsilver 5 (the tools creation
-- says so). So coal needs a wooden pickaxe, copper a stone one, iron a
-- copper one, and gold, crystal and moonsilver an iron one. ORES below
-- says what each gives and needs.
--
-- Old chests are left in old workings underground. Use one and it gives
-- you its prizes and falls apart; the deeper it was, the better they are.
-- PRIZES below says what can be in one.
--
-- Breaking gravel turns up flint now and then, for a flint and steel, and
-- breaking stone or slate deep down a fossil shell now and then: a relic
-- (an item of this creation's, world 0.26) that the Curator on the Green
-- collects. Old chests sometimes hold the Curator's old coins.
--
-- Mining ore and opening old chests give XP (world.reward), the rarer the
-- more.

local world = require("@potluck/world@0.26")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.1")

local knobs = tweak {
	levels = { true, label = "Ores need the right pickaxe", order = 1 },
	more = { 1, min = 1, max = 3, label = "How much each ore gives", order = 2 },
	prizes = { 1, min = 0.5, max = 3, label = "How generous old chests are", order = 3 },
	flint = { 0.15, min = 0, max = 1, label = "Chance gravel turns up flint", order = 4 },
	fossils = { 0.004, min = 0, max = 0.1, label = "Chance deep stone turns up a fossil", order = 5 },
}

-- where fossils are: stone and slate below this height
local FOSSILS_BELOW = 0

type Ore = { gives: string, least: number, most: number, level: number, xp: number }

-- What each ore gives, from least to most of it, the level of pickaxe it
-- needs, and the XP for mining it.
local ORES: { [string]: Ore } = {
	["Coal ore"] = { gives = "Coal", least = 1, most = 2, level = 1, xp = 1 },
	["Copper ore"] = { gives = "Raw copper", least = 1, most = 3, level = 2, xp = 2 },
	["Iron ore"] = { gives = "Raw iron", least = 1, most = 1, level = 3, xp = 3 },
	["Gold ore"] = { gives = "Raw gold", least = 1, most = 1, level = 4, xp = 5 },
	["Crystal ore"] = { gives = "Crystal", least = 1, most = 2, level = 4, xp = 4 },
	["Moonsilver ore"] = { gives = "Raw moonsilver", least = 1, most = 1, level = 4, xp = 8 },
}

for name, o in ORES do
	world.drops(name, {
		gives = o.gives,
		count = { math.floor(o.least * knobs.more), math.floor(o.most * knobs.more) },
		level = if knobs.levels then o.level else 0,
	})
end

type Prize = { thing: string, least: number, most: number, chance: number, below: number? }

-- What an old chest can hold: each prize is in a chest by its chance,
-- from least to most of it, but only in chests deeper than `below` (a
-- height; the sea is at 19).
local PRIZES: { Prize } = {
	{ thing = "Coal", least = 2, most = 6, chance = 0.6 },
	{ thing = "Lantern", least = 1, most = 2, chance = 0.45 },
	{ thing = "Candle", least = 1, most = 3, chance = 0.3 },
	{ thing = "Carrots", least = 2, most = 5, chance = 0.3 },
	{ thing = "Glowcap", least = 1, most = 3, chance = 0.25 },
	{ thing = "Stone pickaxe", least = 1, most = 1, chance = 0.2 },
	{ thing = "Stone sword", least = 1, most = 1, chance = 0.15 },
	{ thing = "Flint", least = 1, most = 3, chance = 0.3 },
	{ thing = "Bread", least = 1, most = 3, chance = 0.25 },
	{ thing = "Flint and steel", least = 1, most = 1, chance = 0.1 },
	{ thing = "Raw copper", least = 1, most = 4, chance = 0.5, below = 60 },
	{ thing = "Copper pickaxe", least = 1, most = 1, chance = 0.15, below = 20 },
	{ thing = "Raw iron", least = 1, most = 4, chance = 0.45, below = 20 },
	{ thing = "Iron ingot", least = 1, most = 3, chance = 0.25, below = 0 },
	{ thing = "Raw gold", least = 1, most = 3, chance = 0.35, below = -10 },
	{ thing = "Iron pickaxe", least = 1, most = 1, chance = 0.12, below = -20 },
	{ thing = "Iron sword", least = 1, most = 1, chance = 0.1, below = -40 },
	{ thing = "Crystal", least = 1, most = 3, chance = 0.3, below = -40 },
	{ thing = "Raw moonsilver", least = 1, most = 2, chance = 0.15, below = -80 },
	-- the Curator's, when she's in this world
	{ thing = "Old coin", least = 1, most = 2, chance = 0.15 },
	{ thing = "Wooden music box", least = 1, most = 1, chance = 0.06, below = 0 },
}

type Find = { thing: string, n: number }

-- what's still in chests players' pockets were too full for, by place
local left: { [string]: { Find } } = {}

-- XP for opening an old chest
local CHEST_XP = 5

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether a thing is in this world: the Curator's coins are hers.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

-- A chest's prizes at height y: each by its chance, and always something.
local function roll(y: number): { Find }
	local out: { Find } = {}
	for _, p in PRIZES do
		if (p.below == nil or y < p.below) and exists(p.thing) and world.random() < math.min(1, p.chance * knobs.prizes) then
			local n = math.floor(world.random(p.least, p.most + 0.999) * knobs.prizes)
			table.insert(out, { thing = p.thing, n = math.clamp(n, 1, 64) })
		end
	end
	if #out == 0 then
		table.insert(out, { thing = "Coal", n = 3 })
	end
	return out
end

-- "4 coal, 1 lantern and 1 stone pickaxe"
-- "You found 2 raw gold, 1 crystal and 3 glass.": as many as fit on a line
-- (60 letters), then "and more"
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

local shown: { [number]: number } = {}

-- one line above the hotbar for a few seconds, for each player
local function tell(player, text: string)
	ui.show(player, "found", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(4, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "found")
		end
	end)
end

world.on("player_left", function(p)
	shown[p.id] = nil
end)

-- flint, now and then, as well as the gravel, a fossil from deep stone,
-- and XP for ore
world.on("block_broken", function(player, at: vector, block: string)
	if block == "Gravel" and world.pockets(player) ~= nil and world.random() < knobs.flint then
		world.give(player, "Flint", 1)
	end
	if (block == "Stone" or block == "Slate") and at.y < FOSSILS_BELOW and world.pockets(player) ~= nil and world.random() < knobs.fossils then
		if world.give(player, "Fossil shell", 1) > 0 then
			tell(player, "There's a fossil shell in the stone!")
			sound.play("sparkle", { at = at, volume = 0.5, caption = "Something in the stone" })
		end
	end
	local ore = ORES[block]
	if ore then
		world.reward(player, ore.xp)
	end
end)

world.on("block_used", function(player, at: vector, block: string)
	if block ~= "Old chest" then
		return
	end
	if world.pockets(player) == nil then
		tell(player, "Old chests hold prizes for survival.")
		return
	end
	local k = key(at)
	local finds = left[k] or roll(at.y)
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
	world.reward(player, CHEST_XP)
	world.set_block(at, "Air")
	sound.play("sparkle", { at = at, caption = "An old chest opens" })
	tell(player, found(got))
end)

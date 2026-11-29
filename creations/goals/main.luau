--!strict
-- Goals: things worth doing (data in goals.luau), listed with world.goals so
-- the Goals screen can show them, and handed out with world.achieve as
-- players do them. Most are heard from what players do to blocks; carrying
-- something, where you stand and your level are looked at every couple of
-- seconds. Every goal can be done in any order: `after` only decides what the
-- screen shows as locked.

local world = require("@potluck/world@0.36")
local data = require("./goals")

type Goal = data.Goal

local goals: { Goal } = data
world.goals(goals :: any)

-- whether a name matches a pattern: equal, or "* bed" for the end of one
local function same(pattern: string, name: string): boolean
	if string.sub(pattern, 1, 1) == "*" then
		local tail = string.sub(pattern, 2)
		return #name >= #tail and string.sub(name, -#tail) == tail
	end
	return pattern == name
end

local function among(list: { string }?, name: string): boolean
	if not list then
		return false
	end
	for _, p in list do
		if same(p, name) then
			return true
		end
	end
	return false
end

-- the goals that are done by what a player does to a block
local function heard(player: any, block: string, field: string)
	for _, g in goals do
		local names = (g :: any)[field] :: { string }?
		if names and among(names, block) then
			world.achieve(player, g.id)
		end
	end
end

world.on("block_used", function(player, _at, block)
	heard(player, block, "used")
end)
world.on("block_broken", function(player, _at, block)
	heard(player, block, "broke")
end)
world.on("block_placed", function(player, _at, block)
	heard(player, block, "placed")
end)

-- whether what a player carries meets a goal
local function carries(g: Goal, pockets: { [string]: number }): boolean
	local need = g.kinds or 1
	local each = g.count or 1
	local have = 0
	local seen: { [string]: boolean } = {}
	for name, n in pockets do
		if n >= each and among(g.any, name) and not seen[name] then
			seen[name] = true
			have += 1
		end
	end
	if have >= need then
		return true
	end
	if g.relic then
		for name, n in pockets do
			if n > 0 then
				local it = world.item(name) :: any
				if it and it.relic then
					return true
				end
			end
		end
	end
	return false
end

-- whether where a player is, or how far they've come, meets a goal
local function here(g: Goal, player: any, level: number): boolean
	local at: vector = player.position
	if g.below and at.y <= g.below then
		return true
	end
	if g.above and at.y >= g.above then
		return true
	end
	if g.level and level >= g.level then
		return true
	end
	if g.place and world.place(at) == g.place then
		return true
	end
	if g.biome and world.biome(at) == g.biome then
		return true
	end
	return false
end

local function look()
	for _, player in world.players() do
		local pockets = world.pockets(player)
		local _, level = world.xp(player)
		for _, g in goals do
			if not world.achieved(player, g.id) then
				local done = false
				if g.any or g.relic then
					done = pockets ~= nil and carries(g, pockets)
				else
					done = (g.below or g.above or g.level or g.place or g.biome) ~= nil and here(g, player, level)
				end
				if done then
					world.achieve(player, g.id)
				end
			end
		end
	end
end

world.every(2, look)

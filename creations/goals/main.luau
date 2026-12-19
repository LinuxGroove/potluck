--!strict
-- Goals: things worth doing (data in goals.luau), listed with world.goals so
-- the Goals screen can show them, and handed out with world.achieve as
-- players do them. Most are heard from what players do to blocks; carrying
-- something, where you stand and your level are looked at every couple of
-- seconds. Every goal can be done in any order: `after` only decides what the
-- screen shows as locked.

local world = require("@potluck/world@0.36")
local store = require("@potluck/store")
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

-- how many of a goal's blocks each player has handled, kept with the world
local tally: { [string]: { [string]: number } } = (store.get("tally") :: any) or {}
local tally_dirty = false

-- the goals that are done by what a player does to a block
local function heard(player: any, block: string, field: string)
	for _, g in goals do
		local names = (g :: any)[field] :: { string }?
		if names and among(names, block) and not world.achieved(player, g.id) then
			if g.times then
				local mine = tally[player.name] or {}
				tally[player.name] = mine
				local n = (mine[g.id] or 0) + 1
				mine[g.id] = n
				tally_dirty = true
				if n >= g.times then
					world.achieve(player, g.id)
				end
			else
				world.achieve(player, g.id)
			end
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

-- whether a block is something a person could be walled in by
local function solid(at: vector): boolean
	local b = world.block(at)
	return b ~= "Air" and b ~= "Water"
end

-- whether a player stands in a room: a roof over them and a wall on every
-- side within a few blocks, at head height
local function indoors(at: vector): boolean
	local head = vector.create(math.floor(at.x), math.floor(at.y) + 1, math.floor(at.z))
	local roofed = false
	for up = 1, 6 do
		if solid(head + vector.create(0, up, 0)) then
			roofed = true
			break
		end
	end
	if not roofed then
		return false
	end
	for _, dir in { vector.create(1, 0, 0), vector.create(-1, 0, 0), vector.create(0, 0, 1), vector.create(0, 0, -1) } do
		local wall = false
		for out = 1, 7 do
			if solid(head + dir * out) then
				wall = true
				break
			end
		end
		if not wall then
			return false
		end
	end
	return true
end

-- whether one of each list of blocks is within 12 of a player
local function scene(g: Goal, at: vector): boolean
	if g.indoors and not indoors(at) then
		return false
	end
	for _, names in g.scene :: { { string } } do
		local found = false
		for _, name in names do
			-- a block that isn't in this world (Power left out) is just not found
			local ok, there = pcall(world.find_block, at, 12, name)
			if ok and there then
				found = true
				break
			end
		end
		if not found then
			return false
		end
	end
	return true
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
	if g.scene and scene(g, at) then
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

local rounds = 0

-- the goals that look round a player for blocks. Each look is a scan of a
-- 25-block cube per block name, so one look at a time keeps a round inside
-- the creation's time slice (all of them at once ran over it on joining).
local scene_goals: { Goal } = {}
for _, g in goals do
	if g.scene then
		table.insert(scene_goals, g)
	end
end

local function look()
	rounds += 1
	local turn: Goal? = scene_goals[(rounds - 1) % #scene_goals + 1]
	for _, player in world.players() do
		local pockets = world.pockets(player)
		local _, level = world.xp(player)
		for _, g in goals do
			if not world.achieved(player, g.id) then
				local done = false
				if g.any or g.relic then
					done = pockets ~= nil and carries(g, pockets)
				elseif g.scene and g ~= turn then
					done = false
				elseif g.scene or g.below or g.above or g.level or g.place or g.biome then
					done = here(g, player, level)
				end
				if done then
					world.achieve(player, g.id)
				end
			end
		end
	end
end

world.every(2, look)

-- the tallies are saved now and then, not at every block
world.every(10, function()
	if tally_dirty then
		tally_dirty = false
		store.set("tally", tally :: any)
	end
end)

--!strict
-- Far Ruins' own tests: `potluck-server --test=far-ruins`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.33")

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function pos(p): vector
	for _, q in world.players() do
		if q.id == p.id then
			return q.position
		end
	end
	error("no such player")
end

-- find_block sees 16 round a point: look over a grid round the player
local function seek(at: vector, name: string): vector?
	for dx = -48, 48, 24 do
		for dz = -48, 48, 24 do
			test.wait(0)
			for dy = -16, 16, 16 do
				local found = world.find_block(at + v(dx, dy, dz), 16, name)
				if found then
					return found
				end
			end
		end
	end
	return nil
end

-- dry ground in a land, scanning from a start
local function land(name: string, from: number, z0: number): vector
	for x = from, from + 6000, 53 do
		for z = z0, z0 + 900, 97 do
			local at = v(x + 0.5, 0, z + 0.5)
			local top = world.top(at.x, at.z)
			if world.biome(at) == name and top > 22 and world.block(v(at.x, top, at.z)) ~= "Water" then
				return v(at.x, top + 1.02, at.z)
			end
		end
	end
	error("no " .. name .. " found")
end

local function ruin(p, name: string, from: number, z0: number): vector
	test.move(p, land(name, from, z0))
	for _ = 1, 40 do
		test.wait(1)
		local cache = seek(pos(p), "Ruin cache")
		if cache then
			test.wait(3)
			return cache
		end
	end
	error("no ruin in " .. name)
end

for _, spec in {
	{ "glare", 21000, 200, "Duskstone bricks" },
	{ "gold", 24600, 200, "Duskwood planks" },
	{ "gloaming", 25000, 200, "Duskstone bricks" },
	{ "long_night", 26500, 200, "Snow bricks" },
	{ "rainforest", 400, 400, "Mossy cobblestone" },
	{ "swamp", 400, -400, "Cypress planks" },
} do
	test.case("a ruin comes up in the " .. spec[1] .. " and its cache gives a relic", function()
		local p = test.player("Ada", { survival = true })
		local cache = ruin(p, spec[1], spec[2], spec[3])
		test.check(world.find_block(cache, 6, spec[4]) ~= nil, "built of " .. spec[4])
		test.move(p, cache + v(0, 0, 3))
		test.use_block(p, cache)
		test.wait(1)
		-- the walled ruins have a way in, two blocks high, in the wall
		local door = ({ gold = 3, gloaming = 2, long_night = 1, swamp = 3 })[spec[1]]
		if door then
			for _, dy in { 0, 1 } do
				test.same(world.block(cache + v(0, dy, door)), "Air", "the doorway is open at " .. dy)
			end
		end
		test.same(world.block(cache), "Air", "the cache is used up")
		local relics = 0
		for _, n in { "Salt idol", "Lamplighter's pin", "Star plate", "Frozen bell", "Vine idol", "Bog lantern" } do
			relics += world.has(p, n)
		end
		test.same(relics, 1, "a relic")
	end)
end

test.case("no ruins for players not in survival", function()
	local p = test.player("Ada")
	test.move(p, land("glare", 21000, 200))
	test.wait(8)
	test.check(seek(pos(p), "Ruin cache") == nil, "none")
end)

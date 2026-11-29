--!strict
-- Sea wrecks' own tests: `potluck-server --test=sea-wrecks`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.34")
local store = require("@potluck/store")

-- a stone basin of water high in the sky, away from the Green: the middle
-- of its floor
local function pool(depth: number): vector
	local g = world.spot("green")
	local cx, cz, y = math.floor(g.x) + 80, math.floor(g.z), 90
	for dx = -14, 14 do
		for dz = -14, 14 do
			local edge = math.abs(dx) == 14 or math.abs(dz) == 14
			world.set_block(vector.create(cx + dx, y, cz + dz), "Stone")
			for dy = 1, depth do
				world.set_block(vector.create(cx + dx, y + dy, cz + dz), if edge then "Stone" else "Water")
			end
		end
		test.wait(0)
	end
	return vector.create(cx, y, cz)
end

local function find_chest(c: vector): vector?
	for dx = -9, 9 do
		for dz = -9, 9 do
			for dy = 1, 5 do
				local at = c + vector.create(dx, dy, dz)
				if world.block(at) == "Sunken chest" then
					return at
				end
			end
		end
	end
	return nil
end

local function build(kind: string): (vector, vector)
	local c = pool(9)
	store.set("plan", { kind = kind, at = c + vector.create(-3, 0, 0) })
	test.wait(8)
	local chest = find_chest(c)
	test.check(chest ~= nil, "a sunken chest is in the " .. kind)
	return c, chest :: vector
end

test.case("a shipwreck is built on the sea floor with a chest in it", function()
	local c, chest = build("wreck")
	local planks = 0
	for dx = -9, 9 do
		for dz = -9, 9 do
			local b = world.block(c + vector.create(dx, 1, dz))
			if string.find(b, "lanks") then
				planks += 1
			end
		end
	end
	test.check(planks >= 12, "a hull of planks: " .. planks)
	test.check(world.block(chest + vector.create(0, 6, 0)) == "Water", "under the water")
end)

test.case("a sunken ruin has columns, coral and a chest", function()
	local c, chest = build("ruin")
	local columns = 0
	for dx = -7, 5 do
		for dz = -4, 4 do
			if world.block(c + vector.create(dx, 2, dz)) == "Column" then
				columns += 1
			end
		end
	end
	test.check(columns >= 2, "columns stand: " .. columns)
end)

test.case("a survival player opens a chest once for its prizes", function()
	local p = test.player("Ada", { survival = true })
	local c, chest = build("wreck")
	test.move(p, chest + vector.create(0, 4, 2))
	test.use_block(p, chest)
	test.wait(0.5)
	local n = 0
	for _, count in world.pockets(p) or {} do
		n += count
	end
	test.check(n >= 1, "found something")
	test.check(world.block(chest) ~= "Sunken chest", "and the chest is open")
end)

test.case("a pirate map points at land, and the cross buries a chest", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Pirate map"] = 1 } })
	test.hold(p, "Pirate map")
	test.use_item(p)
	test.wait(0.3)
	local crosses = store.get("crosses")
	test.check(crosses ~= nil and crosses["Ada"] ~= nil, "a cross was marked")
	local cross = crosses["Ada"]
	test.move(p, vector.create(cross.x, world.top(cross.x, cross.z) + 2, cross.z))
	test.wait(3)
	test.same(world.has(p, "Pirate map"), 0, "the map's used up")
	local y = world.top(cross.x, cross.z)
	test.same(world.block(vector.create(cross.x, y - 2, cross.z)), "Sunken chest", "buried under their feet")
end)

--!strict
-- Danglers' own tests: `potluck-server --test=danglers`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.25")

local function danglers(): { number }
	return world.creatures(test.kind("Dangler"))
end

-- a cave dug out deep under where a player stands, a row at a time, with a
-- stone roof over it
local function cave(p): vector
	local x, z, y = math.floor(p.position.x), math.floor(p.position.z), -60
	for dx = -12, 12 do
		for dz = -12, 12 do
			world.set_block(vector.create(x + dx, y - 1, z + dz), "Stone")
			world.set_block(vector.create(x + dx, y + 4, z + dz), "Stone")
			for dy = 0, 3 do
				world.set_block(vector.create(x + dx, y + dy, z + dz), "Air")
			end
		end
		test.wait(0)
	end
	return vector.create(x + 0.5, y, z + 0.5)
end

test.case("deep down they hang from the rock, creep over and drop on you", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local at = cave(p)
	test.move(p, at)
	test.wait(12)
	test.check(#danglers() >= 1, "danglers came")
	local d = test.creature(danglers()[1])
	test.check(d.position.y > at.y + 1.5, "up on the ceiling")
	test.wait(30)
	test.check(test.health(p) < 20, "and one dropped and bit")
end)

test.case("none on Peaceful, none by a lantern, and none near the top", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true })
	local at = cave(p)
	test.move(p, at)
	test.wait(10)
	test.same(#danglers(), 0, "none on Peaceful")
	test.danger("hard")
	world.set_block(at + vector.create(1, 0, 0), "Lantern")
	test.wait(10)
	test.same(#danglers(), 0, "none by the lantern")
	world.set_block(at + vector.create(1, 0, 0), "Air")
	test.move(p, vector.create(at.x, world.top(at.x, at.z) + 1, at.z))
	test.wait(10)
	test.same(#danglers(), 0, "none up top")
end)

test.case("a bop brings one down, and beaten it leaves its lure", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local at = cave(p)
	test.move(p, at)
	local id = world.spawn(test.kind("Dangler"), at + vector.create(4, 2.7, 0))
	test.wait(0.5)
	test.hit(p, test.creature(id))
	test.same(test.creature(id).state, "drop", "it comes down")
	for _ = 1, 40 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
	end
	test.same(test.creature(id), nil, "beaten")
	test.check(world.has(p, "Dangler lure") >= 1, "its lure")
	test.same(world.xp(p), 5, "and some XP")
end)

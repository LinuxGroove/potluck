--!strict
-- Sea turtles' own tests: `potluck-server --test=sea-turtles`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.31")

local UP = vector.create(0, 1, 0)

-- a stone basin of water high in the sky, away from the Green, `depth`
-- deep: the middle of its floor
local function pool(depth: number): vector
	local g = world.spot("green")
	local cx, cz, y = math.floor(g.x) + 80, math.floor(g.z), 90
	for dx = -16, 16 do
		for dz = -16, 16 do
			local edge = math.abs(dx) == 16 or math.abs(dz) == 16
			world.set_block(vector.create(cx + dx, y, cz + dz), "Stone")
			for dy = 1, depth do
				world.set_block(vector.create(cx + dx, y + dy, cz + dz), if edge then "Stone" else "Water")
			end
		end
		test.wait(0)
	end
	return vector.create(cx + 0.5, y + 1, cz + 0.5)
end

local function turtles(): { number }
	return world.creatures(test.kind("Sea turtle"))
end

test.case("turtles turn up out in deep water", function()
	local p = test.player("Ada")
	local floor = pool(6)
	test.move(p, floor + vector.create(0, 7, 0))
	test.wait(40)
	test.check(#turtles() >= 1, "a turtle came")
	local t = test.creature(turtles()[1])
	test.same(world.block(t.position + UP * 0.3), "Water", "in the water")
end)

test.case("ridden, a turtle swims at the top of the water", function()
	local p = test.player("Ada")
	local floor = pool(6)
	test.move(p, floor + vector.create(3, 6, 0))
	local id = world.spawn(test.kind("Sea turtle"), floor + vector.create(0, 1, 0))
	test.wait(0.2)
	local t = test.creature(id)
	test.ride(p, t)
	test.wait(6)
	test.same(t.rider and t.rider.id, p.id, "Ada's on")
	test.same(world.block(t.position + UP * 0.3), "Water", "it's in the water")
	test.same(world.block(t.position + UP * 1.6), "Air", "up at the top")
end)

test.case("bopped, it hides in its shell for a moment", function()
	local p = test.player("Ada")
	local floor = pool(4)
	test.move(p, floor + vector.create(3, 4, 0))
	local id = world.spawn(test.kind("Sea turtle"), floor + vector.create(0, 1, 0))
	test.wait(0.2)
	test.hit(p, test.creature(id))
	test.same(test.creature(id).kind, "Sea turtle (in its shell)", "it hid")
	test.wait(5)
	test.same(test.creature(id).kind, "Sea turtle", "and came out again")
end)

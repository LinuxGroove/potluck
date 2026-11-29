--!strict
-- Boats' own tests: `potluck-server --test=boats`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.35")

-- a stone basin of water high in the sky, away from the Green, `depth`
-- deep: the middle of its floor
local function pool(depth: number): vector
	local g = world.spot("green")
	local cx, cz, y = math.floor(g.x) + 80, math.floor(g.z), 90
	for dx = -12, 12 do
		for dz = -12, 12 do
			local edge = math.abs(dx) == 12 or math.abs(dz) == 12
			world.set_block(vector.create(cx + dx, y, cz + dz), "Stone")
			for dy = 1, depth do
				world.set_block(vector.create(cx + dx, y + dy, cz + dz), if edge then "Stone" else "Water")
			end
		end
		test.wait(0)
	end
	return vector.create(cx + 0.5, y + 1, cz + 0.5)
end

local function boats(wood: string): { number }
	return world.creatures(test.kind(wood .. " boat"))
end

test.case("a boat set on the water floats at the top, still, and is picked up again", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Pine boat"] = 1 } })
	local floor = pool(5)
	test.move(p, floor + vector.create(0, 6, 0))
	test.hold(p, "Pine boat")
	test.use_block(p, floor + vector.create(0, 3, 0))
	test.wait(0.5)
	test.same(#boats("Pine"), 1, "afloat")
	test.same(world.has(p, "Pine boat"), 0, "it left her pockets")
	test.wait(6)
	local b = test.creature(boats("Pine")[1])
	local top = floor.y + 5
	test.check(math.abs(b.position.y - (top - 0.36)) < 0.1, "at the top of the water, not " .. b.position.y)
	local y1 = b.position.y
	test.wait(2)
	test.check(math.abs(test.creature(boats("Pine")[1]).position.y - y1) < 0.02, "and not bobbing")
	test.move(p, b.position + vector.create(1.5, 0, 0))
	test.hit(p, b)
	test.wait(0.3)
	test.same(#boats("Pine"), 0, "picked up")
	test.same(world.has(p, "Pine boat"), 1, "and back in her pockets")
end)

test.case("ridden, a boat carries its rider at the top of the water", function()
	local p = test.player("Ada")
	local floor = pool(4)
	test.move(p, floor + vector.create(0, 5, 0))
	test.hold(p, "Oak boat")
	test.use_block(p, floor + vector.create(0, 2, 0))
	test.wait(3)
	local b = test.creature(boats("Oak")[1])
	test.move(p, b.position + vector.create(1.5, 0, 0))
	test.ride(p, b)
	test.check(b.rider ~= nil, "aboard")
	test.wait(4)
	test.check(math.abs(b.position.y - (floor.y + 4 - 0.36)) < 0.15, "still at the top")
end)

test.case("boats stay out of the dry", function()
	local p = test.player("Ada")
	test.hold(p, "Oak boat")
	local g = world.spot("green")
	test.use_block(p, vector.create(g.x, world.top(g.x, g.z), g.z))
	test.wait(0.3)
	test.same(#boats("Oak"), 0, "no boat on land")
end)

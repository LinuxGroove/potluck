--!strict
-- Moon jellies' own tests: `potluck-server --test=moon-jellies`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.31")

local UP = vector.create(0, 1, 0)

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
	return vector.create(cx + 0.5, y + 1, cz + 0.5)
end

local function jellies(): { number }
	return world.creatures(test.kind("Moon jelly"))
end

test.case("jellies drift in deep water at night, and stay in it", function()
	test.daytime(0)
	local p = test.player("Ada")
	local floor = pool(6)
	test.move(p, floor + vector.create(0, 7, 0))
	test.wait(15)
	test.check(#jellies() >= 2, "jellies came")
	for _, id in jellies() do
		local j = test.creature(id)
		test.same(world.block(j.position + UP * 0.3), "Water", "in the water")
	end
end)

test.case("swim into one and it stings, but not too much", function()
	local p = test.player("Ada", { survival = true })
	local floor = pool(5)
	test.move(p, floor + vector.create(4, 2, 0))
	local id = world.spawn(test.kind("Moon jelly"), floor + vector.create(0, 2, 0))
	test.wait(0.2)
	for _ = 1, 20 do
		local j = test.creature(id)
		test.move(p, j.position - UP * 0.4)
		test.wait(0.5)
	end
	test.check(test.health(p) < 20, "it stung")
	test.check(test.health(p) >= 6, "but never below six")
	test.check(test.heard("sting") >= 1, "with a fizz")
end)

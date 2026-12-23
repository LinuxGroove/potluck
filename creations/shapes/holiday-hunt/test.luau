local test = require("@potluck/test@0.18")
local world = require("@potluck/world@0.54")

local C = vector.create(192, 70, -560)

-- walks to each treat of a kind until none are left
local function find_all(p, name: string)
	for _ = 1, 60 do
		local t = test.creature(world.creatures(test.kind(name))[1])
		if not t then
			break
		end
		test.move(p, t.position)
		test.wait(0.3)
	end
end

test.case("at Christmas it's candy canes in the snow, and finding them all wins", function()
	test.holiday("christmas")
	local p = test.player("Ada", { survival = true })
	test.wait(25)
	test.same(world.block(C + vector.create(8, 0, 0)), "Snow", "the ground")
	test.check(vector.magnitude(p.position - C) < 12, "Ada's in the square")
	test.same(#world.creatures(test.kind("Candy cane")), 16, "sixteen hidden")
	for _, id in world.creatures(test.kind("Candy cane")) do
		local t = test.creature(id)
		test.same(world.block(t.position), "Air", "each stands in the open")
	end
	find_all(p, "Candy cane")
	test.same(#world.creatures(test.kind("Candy cane")), 0, "none left")
end)

test.case("on an ordinary day it's balloons, and time runs out", function()
	test.holiday("")
	test.player("Ada", { survival = true })
	test.wait(25)
	test.check(#world.creatures(test.kind("Party balloon")) > 0, "balloons are out")
	test.wait(150)
	test.same(#world.creatures(test.kind("Party balloon")), 0, "put away at the end")
end)

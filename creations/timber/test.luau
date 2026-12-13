--!strict
-- Timber's own tests: `potluck-server --test=timber`.

local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.43")

test.case("a trunk's top falls and lands as logs on the ground", function()
	local p = test.player("Ada", { survival = true })
	local base = vector.create(200, 80, 200)
	for y = 0, 5 do
		world.set_block(base + vector.create(0, y, 0), "Oak log")
	end
	for dx = -7, 7 do
		for dz = -7, 7 do
			world.set_block(base + vector.create(dx, -1, dz), "Stone")
		end
	end
	test.move(p, base + vector.create(-6, 0, -6))
	test.dig(p, base)
	test.wait(3)
	local top = 0
	for y = 1, 5 do
		if world.block(base + vector.create(0, y, 0)) == "Oak log" then
			top += 1
		end
	end
	test.same(top, 0, "the trunk above the cut is gone")
	local fallen = 0
	for dx = -6, 6 do
		for dz = -6, 6 do
			if world.block(base + vector.create(dx, 0, dz)) == "Oak log" then
				fallen += 1
			end
		end
	end
	test.check(fallen >= 3, "the logs lie on the ground: " .. fallen)
end)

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
	world.set_block(base + vector.create(0, 6, 0), "Oak leaves")
	world.set_block(base + vector.create(1, 5, 0), "Oak leaves")
	test.move(p, base + vector.create(-6, 0, -6))
	test.dig(p, base)
	test.wait(3)
	test.same(world.block(base + vector.create(0, 6, 0)), "Air", "the leaves come down with it")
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

test.case("a log of a fallen tree breaks without toppling again", function()
	local p = test.player("Ada", { survival = true })
	local base = vector.create(200, 80, 200)
	for dx = -9, 9 do
		for dz = -9, 9 do
			world.set_block(base + vector.create(dx, -1, dz), "Stone")
		end
	end
	for y = 0, 5 do
		world.set_block(base + vector.create(0, y, 0), "Oak log")
	end
	test.move(p, base + vector.create(-6, 0, -6))
	test.dig(p, base)
	test.wait(4)
	local function logs(): number
		local n = 0
		for dx = -9, 9 do
			for dz = -9, 9 do
				for dy = 0, 3 do
					if world.block(base + vector.create(dx, dy, dz)) == "Oak log" then
						n += 1
					end
				end
			end
		end
		return n
	end
	local before = logs()
	local at
	for dx = 1, 7 do
		if world.block(base + vector.create(dx, 0, 0)) == "Oak log" or world.block(base + vector.create(-dx, 0, 0)) == "Oak log" or world.block(base + vector.create(0, 0, dx)) == "Oak log" or world.block(base + vector.create(0, 0, -dx)) == "Oak log" then
			at = dx
			break
		end
	end
	test.check(before >= 3 and at ~= nil, "the tree lies on the ground: " .. before)
	for _, d in { vector.create(at, 0, 0), vector.create(-at, 0, 0), vector.create(0, 0, at), vector.create(0, 0, -at) } do
		if world.block(base + d) == "Oak log" then
			test.move(p, base + d + vector.create(-3, 0, -3))
			test.dig(p, base + d)
			break
		end
	end
	test.wait(4)
	test.same(logs(), before - 1, "only the one log came away")
end)

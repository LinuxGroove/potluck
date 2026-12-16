--!strict
-- Puffcaps' own tests: `potluck-server --test=puffcaps`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.31")

local function puffcaps(): { number }
	return world.creatures(test.kind("Puffcap"))
end

-- a cave dug out under where a player stands, a row at a time
local function cave(p): vector
	local x, z, y = math.floor(p.position.x), math.floor(p.position.z), -24
	for dx = -14, 14 do
		for dz = -14, 14 do
			world.set_block(vector.create(x + dx, y - 1, z + dz), "Stone")
			for dy = 0, 4 do
				world.set_block(vector.create(x + dx, y + dy, z + dz), "Air")
			end
			world.set_block(vector.create(x + dx, y + 5, z + dz), "Stone")
		end
		test.wait(0)
	end
	return vector.create(x + 0.5, y, z + 0.5)
end

test.case("in a dark cave, puffcaps keep their distance and lob spores", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local at = cave(p)
	test.move(p, at)
	test.wait(12)
	test.check(#puffcaps() >= 1, "puffcaps came")
	test.wait(30)
	test.check(test.heard("puff") >= 1, "they puffed")
	test.check(test.health(p) < 20, "and the spores stung")
	for _, id in puffcaps() do
		local c = test.creature(id)
		test.check(vector.magnitude(c.position - p.position) > 3, "they keep their distance")
	end
end)

test.case("none on Peaceful, and none up top", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true })
	local at = cave(p)
	test.move(p, at)
	test.wait(10)
	test.same(#puffcaps(), 0, "none on Peaceful")
	test.danger("hard")
	test.move(p, vector.create(at.x, world.top(at.x, at.z) + 1, at.z))
	test.wait(10)
	test.same(#puffcaps(), 0, "none up top")
end)

test.case("bopped by hand it puffs in your face, and popped it leaves a puffcap", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local at = cave(p)
	test.move(p, at)
	local id = world.spawn(test.kind("Puffcap"), at + vector.create(2, 0, 0))
	test.wait(0.2)
	test.hit(p, test.creature(id))
	test.wait(0.2)
	test.check(test.health(p) < 20, "a face full of spores")
	for _ = 1, 40 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
	end
	test.same(test.creature(id), nil, "popped")
	test.check(world.has(p, "Puffcap") >= 1, "a puffcap")
end)

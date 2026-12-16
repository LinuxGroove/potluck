--!strict
-- Bogles' own tests: `potluck-server --test=bogles`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.25")

-- a grassy field high in the sky, well away from the Green and its lights:
-- where a player stands on it
local function field(): vector
	local g = world.spot("green")
	local cx, cz, y = math.floor(g.x) + 90, math.floor(g.z), 90
	for dx = -24, 24 do
		for dz = -24, 24 do
			world.set_block(vector.create(cx + dx, y, cz + dz), "Grass")
		end
		test.wait(0)
	end
	return vector.create(cx + 0.5, y + 1, cz + 0.5)
end

local function bogles(): { number }
	local out = {}
	for _, k in { "Bogle", "Bogle (rising)" } do
		for _, id in world.creatures(test.kind(k)) do
			table.insert(out, id)
		end
	end
	return out
end

test.case("on a dark night bogles rise, come for you, and sink at sunrise", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	test.move(p, field())
	test.wait(12)
	test.check(#bogles() >= 1, "bogles rose")
	-- hit at some point (it may be hit again and again, and be back on its feet)
	local hurt = false
	for _ = 1, 25 do
		test.wait(1)
		if test.health(p) < 20 then
			hurt = true
		end
	end
	test.check(hurt, "and one hit")
	test.daytime(0.4)
	test.wait(6)
	test.same(#bogles(), 0, "gone at sunrise")
end)

test.case("none by a lantern, none on Peaceful", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local at = field()
	test.move(p, at)
	world.set_block(at + vector.create(1, 0, 0), "Lantern")
	test.wait(16)
	test.same(#bogles(), 0, "none rose by the lantern")
	world.set_block(at + vector.create(1, 0, 0), "Air")
	test.danger("peaceful")
	test.wait(12)
	test.same(#bogles(), 0, "none on Peaceful")
end)

test.case("a shovel breaks one up faster, and it leaves peat", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true, carrying = { ["Stone shovel"] = 1 } })
	local at = field()
	test.move(p, at)
	local id = world.spawn(test.kind("Bogle"), at + vector.create(2, 0, 0))
	test.wait(0.2)
	test.hold(p, nil)
	test.hit(p, test.creature(id))
	test.hit(p, test.creature(id))
	test.check(test.creature(id) ~= nil, "two bops by hand don't do it")
	test.hold(p, "Stone shovel")
	for _ = 1, 40 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
	end
	test.same(test.creature(id), nil, "a shovel does")
	test.check(world.has(p, "Peat") >= 1, "peat")
	test.same(world.xp(p), 5, "and some XP")
end)

--!strict
-- Pilferlings' own tests: `potluck-server --test=pilferlings`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.26")

local function pilferlings(): { number }
	return world.creatures(test.kind("Pilferling"))
end

-- a grassy field high in the sky, away from the Green and its lights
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

test.case("at night one creeps up, takes something and runs, and caught gives it back", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true, carrying = { Cobblestone = 10 } })
	test.move(p, field())
	for _ = 1, 30 do
		test.wait(2)
		if world.has(p, "Cobblestone") < 10 then
			break
		end
	end
	test.check(world.has(p, "Cobblestone") < 10, "it took some cobblestone")
	local ids = pilferlings()
	test.check(#ids >= 1, "and it's still about")
	local thief = test.creature(ids[1])
	for _ = 1, 30 do
		if test.creature(ids[1]) == nil then
			break
		end
		test.hit(p, thief)
	end
	test.same(test.creature(ids[1]), nil, "caught")
	test.same(world.has(p, "Cobblestone"), 10, "and it all came back")
end)

test.case("it never takes tools or gear", function()
	test.danger("hard")
	test.daytime(0)
	local p = test.player("Ada", { survival = true, carrying = { ["Iron sword"] = 1, ["Iron helmet"] = 1 } })
	local at = field()
	test.move(p, at)
	world.spawn(test.kind("Pilferling"), at + vector.create(3, 0, 0))
	test.wait(6)
	test.same(world.has(p, "Iron sword"), 1, "the sword's still there")
	test.same(world.has(p, "Iron helmet"), 1, "and the helmet")
end)

test.case("none on Peaceful, and they're gone by day", function()
	test.danger("peaceful")
	test.daytime(0)
	local p = test.player("Ada", { survival = true, carrying = { Cobblestone = 10 } })
	local at = field()
	test.move(p, at)
	test.wait(20)
	test.same(#pilferlings(), 0, "none on Peaceful")
	test.danger("normal")
	world.spawn(test.kind("Pilferling"), at + vector.create(8, 0, 0))
	test.daytime(0.4)
	test.wait(1)
	test.same(#pilferlings(), 0, "gone by day")
end)

--!strict
-- Duskwasps' own tests: `potluck-server --test=duskwasps`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

local function all(kind: string): { number }
	return world.creatures(test.kind(kind))
end

-- a grassy glade high in the sky under a roof of leaves, away from the
-- Green and its lights: where a player stands in it
local function glade(): vector
	local g = world.spot("green")
	local cx, cz, y = math.floor(g.x) + 90, math.floor(g.z), 90
	for dx = -16, 16 do
		for dz = -16, 16 do
			world.set_block(vector.create(cx + dx, y, cz + dz), "Grass")
			world.set_block(vector.create(cx + dx, y + 5, cz + dz), "Oak leaves")
		end
		test.wait(0)
	end
	return vector.create(cx + 0.5, y + 1, cz + 0.5)
end

test.case("at night a nest hangs under the leaves, and its wasps sting whoever comes close", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local at = glade()
	test.move(p, at)
	test.wait(12)
	local nests = all("Duskwasp nest")
	test.check(#nests >= 1, "a nest")
	test.check(#all("Duskwasp") >= 1, "with wasps")
	local nest = test.creature(nests[1])
	test.move(p, vector.create(nest.position.x, at.y, nest.position.z))
	test.wait(10)
	test.check(test.health(p) < 20, "they stung")
	test.daytime(0.4)
	test.wait(2)
	test.same(#all("Duskwasp nest") + #all("Duskwasp"), 0, "gone by day")
end)

test.case("knocking a nest down leaves dusk wax, and a wasp pops with a bop", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local at = glade()
	test.move(p, at)
	local wasp = world.spawn(test.kind("Duskwasp"), at + vector.create(2, 1, 0))
	local nest = world.spawn(test.kind("Duskwasp nest"), at + vector.create(0, 3.1, 3))
	test.wait(0.2)
	test.hit(p, test.creature(wasp))
	test.same(test.creature(wasp), nil, "one bop pops a wasp")
	for _ = 1, 3 do
		test.hit(p, test.creature(nest))
	end
	test.check(test.creature(nest) ~= nil, "three bops don't knock a nest down")
	for _ = 1, 40 do
		if test.creature(nest) == nil then
			break
		end
		test.hit(p, test.creature(nest))
	end
	test.same(test.creature(nest), nil, "more do")
	test.check(world.has(p, "Dusk wax") >= 1, "dusk wax")
	test.same(world.xp(p), 7, "and some XP")
end)

test.case("none on Peaceful", function()
	test.danger("peaceful")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local at = glade()
	test.move(p, at)
	test.wait(12)
	test.same(#all("Duskwasp nest"), 0, "none on Peaceful")
end)

--!strict
-- The goals' own tests: `potluck-server --test=goals`.

local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.36")

test.case("mining a coal ore and using a table are done by what the player does", function()
	local p = test.player("Ada")
	local at = vector.create(p.position.x + 3, world.top(p.position.x + 3, p.position.z) + 1, p.position.z)
	test.check(not world.achieved(p, "coal"), "not yet")
	test.place(p, at, "Coal ore")
	test.dig(p, at)
	test.wait(0.5)
	test.check(world.achieved(p, "coal"), "breaking coal ore is a goal")
	test.use_block(p, at)
	test.place(p, at, "Table")
	test.use_block(p, at)
	test.wait(0.5)
	test.check(world.achieved(p, "table"), "using a table is a goal")
	test.check(not world.achieved(p, "iron"), "iron is still to do")
end)

test.case("a wildcard matches any color of bed", function()
	local p = test.player("Bea")
	local at = vector.create(p.position.x + 3, world.top(p.position.x + 3, p.position.z) + 1, p.position.z)
	test.place(p, at, "Red bed")
	test.use_block(p, at)
	test.wait(0.5)
	test.check(world.achieved(p, "bed"), "any bed")
end)

test.case("what a survival player carries is looked at", function()
	local p = test.player("Cy", { survival = true, carrying = { ["Iron ingot"] = 1, ["Oak log"] = 2 } })
	test.wait(3)
	test.check(world.achieved(p, "iron_ingot"), "an iron ingot")
	test.check(world.achieved(p, "timber"), "a log")
	test.check(not world.achieved(p, "copper_ingot"), "no copper ingot")
end)

test.case("cutting down a tree and picking up a log is Timber", function()
	local p = test.player("Gus", { survival = true })
	local base = vector.create(p.position.x + 3, world.top(p.position.x + 3, p.position.z) + 1, p.position.z)
	for i = 0, 3 do
		world.set_block(base + vector.create(0, i, 0), "Oak log")
	end
	test.check(not world.achieved(p, "timber"), "not yet")
	test.dig(p, base)
	test.wait(6)
	test.check(world.has(p, "Oak log", 1), "a log was picked up")
	test.check(world.achieved(p, "timber"), "Timber is done")
end)

test.case("where a player is counts, and a goal is only done once", function()
	local p = test.player("Di")
	test.move(p, vector.create(p.position.x, -40, p.position.z))
	test.wait(3)
	test.check(world.achieved(p, "cave"), "below 30")
	test.check(not world.achieved(p, "vault_depth"), "not below 80")
	test.check(not world.achieve(p, "cave"), "the second time says nothing new")
end)

test.case("a survival player gets the goal's XP once", function()
	local p = test.player("Eli", { survival = true })
	local before = world.xp(p)
	test.check(world.achieve(p, "level5") == true, "done")
	local after = world.xp(p)
	test.check(after - before == 10, "XP given: " .. tostring(after - before))
	world.achieve(p, "level5")
	test.same(world.xp(p), after, "not twice")
end)

test.case("a goal that counts needs all of them", function()
	local p = test.player("Fay")
	local at = vector.create(p.position.x + 3, world.top(p.position.x + 3, p.position.z) + 1, p.position.z)
	for i = 1, 3 do
		test.place(p, at + vector.create(0, 0, i), "Chest")
	end
	test.wait(0.5)
	test.check(not world.achieved(p, "storeroom"), "three chests aren't four")
	test.place(p, at + vector.create(0, 0, 4), "Chest")
	test.wait(0.5)
	test.check(world.achieved(p, "storeroom"), "the fourth")
end)

test.case("a house is walls, a roof, a door, a bed and a light round you", function()
	local p = test.player("Gus")
	local x, z = math.floor(p.position.x) + 6, math.floor(p.position.z)
	local y = world.top(x, z) + 1
	-- a 5 x 5 room, three high, with a roof
	for dx = -2, 2 do
		for dz = -2, 2 do
			test.place(p, vector.create(x + dx, y + 3, z + dz), "Stone")
			if math.abs(dx) == 2 or math.abs(dz) == 2 then
				for dy = 0, 2 do
					test.place(p, vector.create(x + dx, y + dy, z + dz), "Stone")
				end
			end
		end
	end
	test.move(p, vector.create(x, y, z))
	test.wait(12)
	test.check(not world.achieved(p, "house"), "a bare room isn't a house")
	test.place(p, vector.create(x + 1, y, z + 1), "Red bed")
	test.place(p, vector.create(x - 1, y, z + 1), "Torch")
	test.place(p, vector.create(x + 2, y + 1, z), "Oak door")
	test.wait(12)
	test.check(world.achieved(p, "house"), "now it is")
end)

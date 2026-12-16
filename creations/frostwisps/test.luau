--!strict
-- Frostwisps' own tests: `potluck-server --test=frostwisps`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

local function wisps(): { number }
	return world.creatures(test.kind("Frostwisp"))
end

-- somewhere out past the island whose land is one of these
local function find(lands: { [string]: boolean }): vector
	local g = world.spot("green")
	for r = 400, 4000, 150 do
		for i = 0, 31 do
			local a = i / 32 * 2 * math.pi
			local at = vector.create(math.floor(g.x + math.cos(a) * r) + 0.5, 0, math.floor(g.z + math.sin(a) * r) + 0.5)
			if lands[world.biome(at)] then
				return at
			end
		end
	end
	error("no such land near the island")
end

-- a player in survival standing on the ground out there
local function out_in(p, lands: { [string]: boolean }): vector
	local at = find(lands)
	test.move(p, vector.create(at.x, world.top(at.x, at.z) + 1, at.z))
	local there = vector.create(at.x, world.top(at.x, at.z) + 1.02, at.z)
	test.move(p, there)
	return there
end

test.case("on a cold night frostwisps come, chill you and melt at sunrise", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	out_in(p, { snowfield = true })
	test.wait(14)
	test.check(#wisps() >= 1, "frostwisps came")
	test.wait(30)
	test.check(test.health(p) < 20, "and one touched")
	test.daytime(0.4)
	test.wait(3)
	test.same(#wisps(), 0, "melted at sunrise")
end)

test.case("none by a lantern, none in warm lands, none on Peaceful", function()
	test.danger("hard")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local at = out_in(p, { snowfield = true })
	world.set_block(at + vector.create(1, 0, 0), "Lantern")
	test.wait(14)
	test.same(#wisps(), 0, "none by the lantern")
	world.set_block(at + vector.create(1, 0, 0), "Air")
	test.danger("peaceful")
	test.wait(10)
	test.same(#wisps(), 0, "none on Peaceful")
	test.danger("hard")
	out_in(p, { desert = true })
	test.wait(14)
	test.same(#wisps(), 0, "none in the desert")
end)

test.case("enough bops pop one, and it leaves a frost shard", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local at = out_in(p, { snowfield = true })
	local id = world.spawn(test.kind("Frostwisp"), at + vector.create(2, 1.5, 0))
	test.wait(0.2)
	test.hit(p, test.creature(id))
	test.check(test.creature(id) ~= nil, "one bop doesn't")
	for _ = 1, 40 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
	end
	test.same(test.creature(id), nil, "enough do")
	test.check(world.has(p, "Frost shard") >= 1, "a frost shard")
	test.same(world.xp(p), 4, "and some XP")
end)

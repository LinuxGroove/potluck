--!strict
-- Crystal Grottos' own tests: `potluck-server --test=crystal-grottos`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.26")
local store = require("@potluck/store")

-- the tools creation gives pickaxes their levels; these tests don't run it
world.digging("Iron pickaxe", { hard = 3, glass = 3, level = 4 })

-- a little cave dug in the rock under the island, far from the Green, for
-- a player to stand in
local function cave(p, y: number): vector
	local g = world.spot("green") :: vector
	local x, z = math.floor(g.x) - 100, math.floor(g.z) + 30
	for dx = -2, 2 do
		for dz = -2, 2 do
			for dy = 0, 2 do
				world.set_block(vector.create(x + dx, y + dy, z + dz), "Air")
			end
			world.set_block(vector.create(x + dx, y - 1, z + dz), "Stone")
		end
	end
	local at = vector.create(x + 0.5, y, z + 0.5)
	test.move(p, at)
	return at
end

local function wait_for(what: string, n: number?): any
	for _ = 1, 40 do
		test.wait(1)
		local list = store.get(what) :: { any }?
		if list and #list >= (n or 1) and (what ~= "grottos" or list[1].built) then
			-- let it finish
			test.wait(1)
			return list[1]
		end
	end
	return nil
end

test.case("a geode forms in the rock beside a cave, lined with crystal around a hollow", function()
	local p = test.player("Ada")
	cave(p, -12)
	local c = wait_for("geodes") :: vector?
	test.check(c ~= nil, "a geode formed")
	local at = c :: vector
	test.same(world.block(at), "Air", "it's hollow")
	test.same(world.block(at - vector.create(0, 2, 0)), "Grotto crystal", "lined with crystal")
	local shell = 0
	for _, d in { vector.create(3, 0, 0), vector.create(-3, 0, 0), vector.create(0, 3, 0), vector.create(0, -3, 0), vector.create(0, 0, 3), vector.create(0, 0, -3) } do
		if world.block(at + d) == "Slate" then
			shell += 1
		end
	end
	test.check(shell >= 4, "in a shell of slate: " .. shell)
end)

test.case("a crystal bud breaks into crystal with an iron pickaxe", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Iron pickaxe"] = 1 } })
	local x, z = p.position.x + 2, p.position.z
	local y = world.top(x, z) + 1
	world.set_block(vector.create(x, y, z), "Grotto crystal")
	local bud = vector.create(x, y + 1, z)
	world.set_block(bud, "Crystal bud")
	test.check(not test.dig(p, bud), "not by hand")
	test.hold(p, "Iron pickaxe")
	test.check(test.dig(p, bud), "it breaks")
	local got = world.has(p, "Crystal")
	test.check(got >= 1 and got <= 2, "1 or 2 crystal, not " .. got)
	test.same(world.has(p, "Crystal bud"), 0, "not the bud itself")
end)

test.case("glimmer seeds grow into a bloom that glows, which gives a seed back", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Glimmer seeds"] = 2 } })
	test.hold(p, "Glimmer seeds")
	local x, z = p.position.x + 2, p.position.z
	local y = world.top(x, z) + 1
	local soil = vector.create(x, y, z)
	world.set_block(soil, "Dirt")
	test.use_block(p, soil)
	local at = soil + vector.create(0, 1, 0)
	test.same(world.block(at), "Fern", "planted: a little green shoot")
	test.same(world.has(p, "Glimmer seeds"), 1, "a seed used")
	test.wait(4 * 60 + 6)
	test.same(world.block(at), "Glimmer bloom", "grown")
	test.check(test.dig(p, at), "picked")
	test.same(world.has(p, "Glimmer bloom"), 1, "the bloom")
	test.same(world.has(p, "Glimmer seeds"), 2, "and a seed back")
end)

test.case("a glimmer shoot dug up gives its seed back, and a wild fern doesn't", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Glimmer seeds"] = 1 } })
	test.hold(p, "Glimmer seeds")
	local x, z = p.position.x + 2, p.position.z
	local soil = vector.create(x, world.top(x, z) + 1, z)
	world.set_block(soil, "Dirt")
	test.use_block(p, soil)
	local at = soil + vector.create(0, 1, 0)
	test.same(world.has(p, "Glimmer seeds"), 0, "planted")
	test.check(test.dig(p, at), "dug up")
	test.same(world.has(p, "Glimmer seeds"), 1, "the seed back")
	local wild = soil + vector.create(0, 1, 2)
	world.set_block(wild - vector.create(0, 1, 0), "Dirt")
	world.set_block(wild, "Fern")
	test.check(test.dig(p, wild), "a wild fern picked")
	test.same(world.has(p, "Glimmer seeds"), 1, "no seed in a wild fern")
end)

test.case("far deeper, a whole grotto opens near a player, walled with crystal and full of buds", function()
	local p = test.player("Ada")
	cave(p, -70)
	local g = wait_for("grottos")
	test.check(g ~= nil, "a grotto opened")
	test.same(world.block(g.at), "Air", "it's dug")
	test.same(world.block(g.at + vector.create(0, -4, 0)), "Grotto crystal", "a floor of crystal")
	local buds = 0
	for dx = -7, 7 do
		for dz = -7, 7 do
			if world.block(g.at + vector.create(dx, -3, dz)) == "Crystal bud" then
				buds += 1
			end
		end
	end
	test.check(buds >= 8, "buds on its floor: " .. buds)
end)

test.case("the singing crystal is a relic, with its story", function()
	local it = world.item("Singing crystal") :: any
	test.check(it ~= nil and it.by == "crystal-grottos", "an item of the grottos'")
	test.check(type(it.relic) == "string" and #it.relic > 20, "its story")
end)

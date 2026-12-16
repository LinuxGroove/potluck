--!strict
-- The Long Dusk's own tests: `potluck-server --test=long-dusk`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.33")

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- where a player is now
local function pos(p): vector
	for _, q in world.players() do
		if q.id == p.id then
			return q.position
		end
	end
	error("no such player")
end

-- dry ground in one of the Long Dusk's lands, from west of it eastward
local function land(name: string, from: number): vector
	for x = from, from + 3000, 37 do
		local at = v(x + 0.5, 0, 140.5)
		local top = world.top(at.x, at.z)
		if world.biome(at) == name and top > 20 then
			return v(at.x, top + 1.02, at.z)
		end
	end
	error("no " .. name .. " found")
end

local function count(kind: string): number
	return #world.creatures(test.kind(kind))
end

test.case("a mirror at home goes to the Gold, and the one there comes back", function()
	local g = world.spot("green")
	local p = test.player("Ada", { survival = true, carrying = { ["Dusk mirror"] = 1 } })
	local at = v(math.floor(g.x) + 6, world.top(g.x + 6, g.z) + 1, math.floor(g.z))
	test.move(p, at + v(0.5, 0, 2.5))
	test.place(p, at, "Dusk mirror", "north")
	test.use_block(p, at)
	test.wait(1)
	local there = pos(p)
	test.same(world.place(there), "dusk", "through to the Long Dusk")
	test.same(world.biome(there), "gold", "out in the Gold")
	test.check(world.daylight(there) > 0.2, "where the sun is up")
	local m = world.find_block(there, 4, "Dusk mirror")
	test.check(m, "a mirror to go back by")
	test.check(world.find_block(there, 5, "Sun lamp"), "with sun lamps by it")
	test.check(test.shown(p, "dusk") ~= nil, "and the land's name said")
	if not m then
		return
	end
	test.use_block(p, m)
	test.wait(1)
	local back = pos(p)
	test.same(world.place(back), "home", "home again")
	test.check(vector.magnitude(back - at) < 3, "by the mirror they went through")
	-- and the same pair the next time
	test.use_block(p, at)
	test.wait(1)
	test.check(vector.magnitude(pos(p) - there) < 3, "through to the same mirror")
end)

test.case("a mirror put down in the dusk goes to the Green", function()
	local p = test.player("Ada")
	local at = land("gold", 24000)
	test.move(p, at)
	local m = at + v(2, 0, 0)
	test.place(p, m, "Dusk mirror")
	test.use_block(p, m)
	test.wait(1)
	test.same(world.place(pos(p)), "home", "home")
	test.check(vector.magnitude(pos(p) - world.spot("green")) < 4, "on the Green")
end)

test.case("sunstone, starglass and nightglass need their pickaxes", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Evensteel pickaxe"] = 1 } })
	local at = land("glare", 21000)
	test.move(p, at)
	local here = pos(p)
	for i, name in { "Sunstone ore", "Starglass", "Nightglass" } do
		local b = here + v(1, 0, i - 2)
		world.set_block(b, name)
		test.hold(p, nil)
		test.check(not test.dig(p, b), name .. " doesn't break by hand")
		test.hold(p, "Evensteel pickaxe")
		test.check(test.dig(p, b), name .. " breaks under evensteel")
	end
	test.check(world.has(p, "Sunstone") >= 1, "sunstone given")
	test.check(world.has(p, "Starglass shard") >= 1, "starglass shards given")
	test.check(world.has(p, "Nightglass") >= 1, "nightglass given")
	local ember = here + v(-1, 1, 0)
	world.set_block(ember, "Ember pod")
	test.dig(p, ember)
	test.check(world.has(p, "Ember fruit") >= 1, "an ember pod gives ember fruit")
end)

test.case("glints wait on the salt and bite whoever comes near", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	test.move(p, land("glare", 21000))
	test.wait(8)
	local ids = world.creatures(test.kind("Glint"))
	test.check(#ids >= 1, "glints came")
	local g = test.creature(ids[1])
	if not g then
		return
	end
	test.move(p, g.position + v(2, 0.5, 0))
	test.wait(6)
	test.check((test.health(p) or 20) < 20, "and one bit")
	g = test.creature(ids[1])
	if g then
		for _ = 1, 30 do
			if test.creature(ids[1]) == nil then
				break
			end
			test.hit(p, g)
		end
		test.check(world.has(p, "Glint scale") >= 1, "a broken one leaves its scales")
	end
	test.danger("peaceful")
	test.wait(4)
	test.same(count("Glint"), 0, "none on Peaceful")
end)

test.case("hushers come in the Long Night's dark and keep off light", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local at = land("long_night", 26000)
	test.move(p, at)
	test.check(world.daylight(at) < 0.1, "the Long Night is dark")
	test.wait(10)
	test.check(count("Husher") >= 1, "hushers came")
	test.wait(25)
	test.check((test.health(p) or 20) < 20, "and one touched")
	world.set_block(pos(p) + v(1, 0, 0), "Lantern")
	test.wait(8)
	for _, id in world.creatures(test.kind("Husher")) do
		local h = test.creature(id)
		test.check(not h or vector.magnitude(h.position - pos(p)) > 4, "they keep off the lantern")
	end
	local hurt = test.health(p) or 20
	test.wait(10)
	test.same(test.health(p) or 20, hurt, "and touch nobody by it")
end)

test.case("lanternbacks graze in the Gold, and none come home", function()
	local p = test.player("Ada")
	test.move(p, land("gold", 24000))
	test.wait(8)
	test.check(count("Lanternback") >= 1, "lanternbacks in the Gold")
	local g = world.spot("green")
	test.move(p, v(g.x, world.top(g.x, g.z) + 1, g.z))
	test.wait(30)
	test.same(count("Lanternback"), 0, "they stay in the Long Dusk")
end)

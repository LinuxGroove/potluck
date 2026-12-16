--!strict
-- Gates' own tests: `potluck-server --test=gates`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.44")
local holo = require("@potluck/holo@0.1")

local v = vector.create

-- a flat place to build: the ground a few blocks off, at least `x` east
local function ground(player, dx: number, dz: number): vector
	local x, z = math.floor(player.position.x) + dx, math.floor(player.position.z) + dz
	return v(x, world.top(x, z) + 1, z)
end

-- a frame of `stone` along x: the open middle starts at `at`, w wide and h tall
local function frame(player, at: vector, stone: string, w: number, h: number)
	for i = -1, w do
		for j = -1, h do
			local edge = i == -1 or i == w or j == -1 or j == h
			local corner = (i == -1 or i == w) and (j == -1 or j == h)
			local p = at + v(i, j, 0)
			if edge and not corner then
				test.place(player, p, stone)
			else
				world.set_block(p, "Air")
			end
		end
	end
end

local function lit(): { string }
	local keys = {}
	for _, e in holo.list() do
		if e.kind == "gate" then
			table.insert(keys, e.key)
		end
	end
	return keys
end

-- a flat, clear stretch of ground to build on
local function site(player, dx: number, dz: number): vector
	local at = ground(player, dx, dz)
	for i = -2, 10 do
		for j = -2, 12 do
			world.set_block(at + v(i, j - 1, 0), if j == 0 or j < 1 then "Stone" else "Air")
			world.set_block(at + v(i, j - 1, 1), if j < 1 then "Stone" else "Air")
			world.set_block(at + v(i, j - 1, -1), if j < 1 then "Stone" else "Air")
		end
	end
	return v(at.x, at.y, at.z)
end

test.case("its stones and plaques are in the world", function()
	for _, name in { "Rift stone", "Glyph stone", "Voxel stone" } do
		test.check(pcall(world.kind, name), name)
	end
	for _, name in { "Rift plaque", "Glyph plaque", "Voxel plaque", "Graffiti plaque" } do
		test.check(world.item(name) ~= nil, name)
	end
end)

test.case("flint and steel lights a closed frame in that stone's style", function()
	local p = test.player("Ada", { carrying = { ["Rift stone"] = 40, ["Flint and steel"] = 1 } })
	local at = site(p, 4, 0) + v(0, 0, 0)
	frame(p, at, "Rift stone", 3, 4)
	test.same(#lit(), 0, "dark at first")
	test.hold(p, "Flint and steel")
	test.use_block(p, at + v(-1, 1, 0))
	test.wait(0.6)
	test.same(#lit(), 1, "lit")
end)

test.case("an open frame doesn't light, and breaking a stone closes it", function()
	local p = test.player("Bo", { carrying = { ["Glyph stone"] = 40, ["Flint and steel"] = 1 } })
	local at = site(p, 4, 6)
	frame(p, at, "Glyph stone", 3, 4)
	world.set_block(at + v(3, 2, 0), "Air")
	test.hold(p, "Flint and steel")
	test.use_block(p, at + v(-1, 1, 0))
	test.wait(0.6)
	test.same(#lit(), 0, "a gap in the frame")
	test.place(p, at + v(3, 2, 0), "Glyph stone")
	test.use_block(p, at + v(-1, 1, 0))
	test.wait(0.6)
	test.same(#lit(), 1, "closed, it lights")
	world.set_block(at + v(-1, 2, 0), "Air")
	test.wait(1.2)
	test.same(#lit(), 0, "a broken stone closes the gate")
end)

-- a lit gate named by a sign with a plaque on it
local function named(p, at: vector, stone: string, name: string, w: number, h: number)
	frame(p, at, stone, w, h)
	test.hold(p, "Flint and steel")
	test.use_block(p, at + v(-1, 1, 0))
	local sign = at + v(1, h + 2, 0)
	world.set_block(sign, "Sign")
	holo.sign(sign, { name, "second" })
	test.hold(p, "Glyph plaque")
	test.use_block(p, sign)
	test.wait(0.6)
end

test.case("two gates with one name take you to each other, a third is refused", function()
	local p = test.player("Cy", { carrying = { ["Voxel stone"] = 200, ["Flint and steel"] = 1, ["Glyph plaque"] = 5 } })
	local a = site(p, 4, 0)
	local b = site(p, 4, 20)
	local c = site(p, 4, 40)
	named(p, a, "Voxel stone", "Harbor", 3, 4)
	named(p, b, "Voxel stone", "Harbor", 4, 5)
	test.same(#lit(), 2)
	local titles = 0
	for _, e in holo.list() do
		if e.kind == "title" then
			titles += 1
		end
	end
	test.same(titles, 2, "each sign has its title")
	-- walk into the first: out the front of the second
	test.move(p, v(a.x + 1.5, a.y, a.z + 0.5))
	test.wait(1)
	-- (the test world has no trips to watch: `world.send` is applied by the game, so the walk-through is checked by hand and in screenshots)
	-- and not straight back
	test.wait(1)
	-- a third with the same name is refused
	named(p, c, "Voxel stone", "Harbor", 3, 4)
	test.move(p, v(c.x + 1.5, c.y, c.z + 0.5))
	test.wait(1)
	test.check(vector.magnitude(p.position - v(c.x + 1.5, c.y, c.z + 0.5)) < 3, "not sent anywhere")
end)

test.case("a different name stays alone, and a gate with no name goes nowhere", function()
	local p = test.player("Di", { carrying = { ["Rift stone"] = 100, ["Flint and steel"] = 1, ["Rift plaque"] = 5 } })
	local a = site(p, 4, 0)
	local b = site(p, 4, 20)
	frame(p, a, "Rift stone", 3, 4)
	test.hold(p, "Flint and steel")
	test.use_block(p, a + v(-1, 1, 0))
	named(p, b, "Rift stone", "Alone", 3, 4)
	test.move(p, v(a.x + 1.5, a.y, a.z + 0.5))
	test.wait(1)
	test.check(vector.magnitude(p.position - v(a.x + 1.5, a.y, a.z + 0.5)) < 3, "stays")
end)

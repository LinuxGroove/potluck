--!strict
-- Sandsnappers' own tests: `potluck-server --test=sandsnappers`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

local function snappers(): { number }
	local out = {}
	for _, k in { "Sandsnapper", "Sandsnapper (buried)" } do
		for _, id in world.creatures(test.kind(k)) do
			table.insert(out, id)
		end
	end
	return out
end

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

-- a player in survival on a patch of sand in the desert, in the open
local function on_the_sand(p): vector
	local at = find({ desert = true })
	test.move(p, vector.create(at.x, world.top(at.x, at.z) + 1, at.z))
	local y = world.top(at.x, at.z)
	for dx = -16, 16 do
		for dz = -16, 16 do
			local c = vector.create(at.x + dx, y, at.z + dz)
			world.set_block(c, "Sand")
			for dy = 1, 4 do
				world.set_block(c + vector.create(0, dy, 0), "Air")
			end
		end
		test.wait(0)
	end
	local there = vector.create(at.x, y + 1.02, at.z)
	test.move(p, there)
	return there
end

test.case("at night they come under the sand, burst out and snap", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	on_the_sand(p)
	test.wait(14)
	test.check(#snappers() >= 1, "sandsnappers came")
	test.wait(30)
	test.check(test.health(p) < 20, "and one snapped")
	test.daytime(0.4)
	test.wait(4)
	test.same(#snappers(), 0, "gone by day")
end)

test.case("none on Peaceful, and none on the island's grass", function()
	test.danger("peaceful")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	on_the_sand(p)
	test.wait(12)
	test.same(#snappers(), 0, "none on Peaceful")
	test.danger("hard")
	local g = world.spot("green")
	test.move(p, vector.create(g.x + 40, world.top(g.x + 40, g.z) + 1, g.z))
	test.wait(12)
	test.same(#snappers(), 0, "none on the grass")
end)

test.case("blows glance off one under the sand, but a shovel digs it out", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true, carrying = { ["Stone shovel"] = 1, ["Stone sword"] = 1 } })
	local at = on_the_sand(p)
	local id = world.spawn(test.kind("Sandsnapper (buried)"), at + vector.create(7, 0, 0))
	test.wait(0.2)
	test.hold(p, "Stone sword")
	test.hit(p, test.creature(id))
	test.same(test.creature(id).kind, "Sandsnapper (buried)", "a sword glances off")
	test.hold(p, "Stone shovel")
	test.hit(p, test.creature(id))
	test.same(test.creature(id).kind, "Sandsnapper", "a shovel digs it out")
	test.hold(p, "Stone sword")
	test.hit(p, test.creature(id))
	test.check(test.creature(id) ~= nil, "still going")
	for _ = 1, 40 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
	end
	test.same(test.creature(id), nil, "beaten")
	test.check(world.has(p, "Snapper shell") >= 1, "its shell")
	test.same(world.xp(p), 6, "and some XP")
end)

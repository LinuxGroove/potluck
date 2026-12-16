--!strict
-- Fenlures' own tests: `potluck-server --test=fenlures`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

local function lures(): { number }
	local out = {}
	for _, k in { "Fenlure", "Fenlure (open)" } do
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

-- a player in survival on a patch of firm ground out in these lands
local function out_in(p, lands: { [string]: boolean }): vector
	local at = find(lands)
	test.move(p, vector.create(at.x, world.top(at.x, at.z) + 1, at.z))
	local y = world.top(at.x, at.z)
	for dx = -6, 6 do
		for dz = -6, 6 do
			local c = vector.create(at.x + dx, y, at.z + dz)
			world.set_block(c, "Grass")
			for dy = 1, 3 do
				world.set_block(c + vector.create(0, dy, 0), "Air")
			end
		end
	end
	local there = vector.create(at.x, y + 1.02, at.z)
	test.move(p, there)
	return there
end

test.case("at night lights bob over the marsh, and one bites when you catch up", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local at = out_in(p, { marsh = true })
	test.wait(14)
	local ids = lures()
	test.check(#ids >= 1, "fenlures came")
	local l = test.creature(ids[1])
	test.move(p, vector.create(l.position.x + 1, at.y, l.position.z))
	test.wait(4)
	test.check(test.health(p) < 20, "and one bit")
	test.daytime(0.4)
	test.wait(2)
	test.same(#lures(), 0, "gone by day")
end)

test.case("a bop opens one up, and beaten it leaves its glow", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true, carrying = { ["Stone sword"] = 1 } })
	local at = out_in(p, { marsh = true })
	local id = world.spawn(test.kind("Fenlure"), at + vector.create(4, 1.2, 0))
	test.wait(0.2)
	test.hit(p, test.creature(id))
	test.same(test.creature(id).kind, "Fenlure (open)", "it opens up")
	test.hold(p, "Stone sword")
	for _ = 1, 40 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
	end
	test.same(test.creature(id), nil, "beaten")
	test.check(world.has(p, "Fen glow") >= 1, "its glow")
	test.same(world.xp(p), 5, "and some XP")
end)

test.case("none on Peaceful, and none away from the marsh", function()
	test.danger("peaceful")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	out_in(p, { marsh = true })
	test.wait(10)
	test.same(#lures(), 0, "none on Peaceful")
	test.danger("hard")
	out_in(p, { desert = true })
	test.wait(10)
	test.same(#lures(), 0, "none in the desert")
end)

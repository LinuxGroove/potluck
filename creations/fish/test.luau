--!strict
-- Fish's own tests: `potluck-server --test=fish`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.31")

local UP = vector.create(0, 1, 0)

-- a stone basin of water high in the sky, away from the Green, `depth`
-- deep: the middle of its floor
local function pool(depth: number): vector
	local g = world.spot("green")
	local cx, cz, y = math.floor(g.x) + 80, math.floor(g.z), 90
	for dx = -12, 12 do
		for dz = -12, 12 do
			local edge = math.abs(dx) == 12 or math.abs(dz) == 12
			world.set_block(vector.create(cx + dx, y, cz + dz), "Stone")
			for dy = 1, depth do
				world.set_block(vector.create(cx + dx, y + dy, cz + dz), if edge then "Stone" else "Water")
			end
		end
		test.wait(0)
	end
	return vector.create(cx + 0.5, y + 1, cz + 0.5)
end

local function all(): { number }
	local out = {}
	for _, kind in { "Perch", "Trout", "Mackerel", "Flounder" } do
		for _, id in world.creatures(test.kind(kind)) do
			table.insert(out, id)
		end
	end
	return out
end

local function count(kind: string): number
	return #world.creatures(test.kind(kind))
end

local function wet(id: number): boolean
	local c = test.creature(id)
	return c ~= nil and world.block(c.position + UP * 0.1) == "Water"
end

test.case("deep water brings mackerel and flounder, and they stay in it", function()
	local p = test.player("Ada")
	local floor = pool(7)
	test.move(p, floor + vector.create(0, 8, 0))
	test.wait(12)
	test.check(count("Mackerel") + count("Flounder") >= 1, "deep water fish came")
	test.same(count("Perch") + count("Trout"), 0, "and no shallows fish")
	test.wait(20)
	local fish = all()
	test.check(#fish >= 1, "they're still here")
	for _, id in fish do
		test.check(wet(id), "every one is still in the water")
	end
end)

test.case("shallow water brings perch and trout", function()
	local p = test.player("Ada")
	local floor = pool(2)
	test.move(p, floor + vector.create(0, 3, 0))
	test.wait(12)
	test.check(count("Perch") + count("Trout") >= 1, "shallows fish came")
	test.same(count("Mackerel") + count("Flounder"), 0, "and no deep water fish")
end)

test.case("a hand only scares one off; a spear catches it", function()
	local p = test.player("Ada", { survival = true, carrying = { Spear = 1 } })
	local floor = pool(3)
	test.move(p, floor + vector.create(2, 3, 0))
	local id = world.spawn(test.kind("Trout"), floor + vector.create(0, 1, 0))
	test.wait(0.2)
	test.hold(p, nil)
	test.hit(p, test.creature(id))
	test.check(test.creature(id) ~= nil, "still swimming")
	test.hold(p, "Spear")
	test.hit(p, test.creature(id))
	test.same(test.creature(id), nil, "caught")
	test.same(world.has(p, "Trout"), 1, "a trout")
end)

test.case("swimming close sends them darting off", function()
	local p = test.player("Ada")
	local floor = pool(4)
	local id = world.spawn(test.kind("Perch"), floor + vector.create(0, 1.5, 0))
	test.wait(0.5)
	local c = test.creature(id)
	test.move(p, c.position - UP * 0.8 + vector.create(1, 0, 0))
	test.wait(2)
	test.check(vector.magnitude(c.position - p.position) > 2.5, "it darted away")
	test.check(wet(id), "and is still in the water")
end)

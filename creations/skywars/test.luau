local test = require("@potluck/test@0.15")
local world = require("@potluck/world@0.44")

local C = vector.create(192, 80, -560)
local LOBBY = C + vector.create(0, 34, 0)
local SEAT1 = C + vector.create(0, 0, -34)

-- the waiting room goes up on the first tick, then the map a piece a tick,
-- the middle island last
local function ready()
	for _ = 1, 60 do
		if world.block(LOBBY) == "Glass" and world.block(C) == "Smooth stone" then
			return
		end
		test.wait(0.5)
	end
end

local function two()
	local a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0), survival = true })
	local b = test.player("Bo", { at = LOBBY + vector.create(2, 1, 0), survival = true })
	return a, b
end

test.case("the islands, crates and waiting room are built", function()
	ready()
	local _a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0) })
	test.wait(2)
	test.same(world.block(SEAT1), "Grass", "an island")
	test.check(world.find_block(SEAT1 + vector.create(0, 1, 0), 6, "Loot crate") ~= nil, "a crate on it")
	test.same(world.block(LOBBY), "Glass", "the waiting room's floor")
end)

test.case("a crate gives loot once", function()
	ready()
	local a, _b = two()
	test.wait(37)
	test.move(a, SEAT1 + vector.create(0, 1, 0))
	local crate = world.find_block(SEAT1 + vector.create(0, 1, 0), 6, "Loot crate")
	test.check(crate ~= nil, "a crate")
	if crate then
		test.use_block(a, crate)
		test.wait(0.2)
		test.same(world.block(crate), "Opened crate")
		local n = 0
		for _ in world.pockets(a) or {} do
			n += 1
		end
		test.check(n > 0, "got something")
	end
end)

test.case("the last one standing wins", function()
	ready()
	local a, b = two()
	test.wait(37)
	test.same(test.shown(a, "line3"), "Players left: 2")
	world.hurt(b, 20, { guarded = false })
	test.wait(1)
	test.check(string.find(test.shown(a, "line2") or "", "wins", 1, true) ~= nil, "a winner: " .. tostring(test.shown(a, "line2")))
end)

test.case("nobody gets hurt in the cages", function()
	ready()
	local a, b = two()
	test.wait(31)
	test.hit(a, b)
	test.wait(0.5)
	test.same(test.health(b), 20)
end)

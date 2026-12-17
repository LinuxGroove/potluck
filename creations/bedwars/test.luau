local test = require("@potluck/test@0.15")
local world = require("@potluck/world@0.44")

local C = vector.create(192, 76, -560)
local LOBBY = C + vector.create(0, 38, 0)
local RED_BED = C + vector.create(0, 1, -42)
local BLUE_BED = C + vector.create(42, 1, 0)
local RED_FORGE = C + vector.create(0, 1, -51)
local BLUE_FORGE = C + vector.create(51, 1, 0)

-- the waiting room goes up on the first tick, then the map a piece a tick,
-- the middle island last
local function ready()
	for _ = 1, 60 do
		if world.block(LOBBY) == "Glass" and world.block(C) == "Stone bricks" then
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

test.case("the islands, beds and waiting room are built", function()
	ready()
	local _a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0) })
	test.wait(2)
	test.same(world.block(RED_BED), "Red bed", "Red's bed")
	test.same(world.block(BLUE_BED), "Blue bed", "Blue's bed")
	test.same(world.block(LOBBY), "Glass", "the waiting room's floor")
	test.same(world.block(C), "Stone bricks", "the middle island")
end)

test.case("two players make a round of two teams", function()
	ready()
	local a, _b = two()
	test.wait(34)
	test.same(test.shown(a, "line1"), "BED WARS")
	test.check(string.find(test.shown(a, "line4") or "", "Red: bed", 1, true) ~= nil, "Red's line: " .. tostring(test.shown(a, "line4")))
	test.check(string.find(test.shown(a, "line5") or "", "Blue: bed", 1, true) ~= nil, "Blue's line: " .. tostring(test.shown(a, "line5")))
end)

test.case("players break only what players put down, and beds", function()
	ready()
	local a, b = two()
	test.wait(34)
	test.check(test.dig(a, C) == false, "the map's own blocks stay")
	local spot = C + vector.create(0, 1, -12)
	test.same(world.block(spot), "Air")
	world.give(a, "Red wool", 4, { pockets = true })
	test.wait(0.5)
	test.check(test.place(a, spot, "Red wool") ~= false, "wool goes down")
	test.check(test.dig(b, spot) == true, "and comes up again")
	-- one of them is on Blue: the other breaks Blue's bed
	test.dig(a, BLUE_BED)
	test.dig(b, BLUE_BED)
	test.wait(1)
	test.check(string.find(test.shown(a, "line5") or "", "left", 1, true) ~= nil, "Blue lost its bed: " .. tostring(test.shown(a, "line5")))
end)

test.case("a team's forge makes iron for whoever stands on it", function()
	ready()
	local a, b = two()
	test.wait(34)
	test.move(a, RED_FORGE)
	test.move(b, BLUE_FORGE)
	test.wait(3)
	test.move(a, BLUE_FORGE)
	test.move(b, RED_FORGE)
	test.wait(3)
	test.check(world.has(a, "Iron ingot") + world.has(b, "Iron ingot") > 0, "someone got iron")
end)

test.case("falling into the void with your bed standing brings you back", function()
	ready()
	local a, _b = two()
	test.wait(34)
	test.move(a, C + vector.create(0, -40, -20))
	test.wait(1)
	test.check(test.health(a) > 0, "whole again")
	test.check(string.find(test.shown(a, "note") or "", "Back in", 1, true) ~= nil, "told when they're back: " .. tostring(test.shown(a, "note")))
end)

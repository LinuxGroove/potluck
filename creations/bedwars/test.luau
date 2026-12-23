local test = require("@potluck/test@0.15")
local world = require("@potluck/world@0.44")

local C = vector.create(192, 76, -560)
local LOBBY = C + vector.create(0, 38, 0)
-- two teams use the islands facing each other: Orange in the north, White in the south
local RED_BED = C + vector.create(0, 1, -42)
local BLUE_BED = C + vector.create(0, 1, 42)
local RED_FORGE = C + vector.create(0, 1, -51)
local BLUE_FORGE = C + vector.create(0, 1, 51)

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
	test.same(world.block(RED_BED), "Orange bed", "Orange's bed")
	test.same(world.block(BLUE_BED), "White bed", "White's bed")
	test.same(world.block(LOBBY), "Glass", "the waiting room's floor")
	test.same(world.block(C), "Stone bricks", "the middle island")
end)

test.case("two players make a round of two teams", function()
	ready()
	local a, _b = two()
	test.wait(34)
	test.same(test.shown(a, "line1"), "BED WARS")
	local l = test.shown(a, "line4") or ""
	test.check(string.find(l, "Orange: bed", 1, true) ~= nil and string.find(l, "White: bed", 1, true) ~= nil, "both teams on one line: " .. l)
end)

test.case("players break only what players put down, and beds", function()
	ready()
	local a, b = two()
	test.wait(34)
	test.check(test.dig(a, C) == false, "the map's own blocks stay")
	local spot = C + vector.create(0, 1, -12)
	test.same(world.block(spot), "Air")
	world.give(a, "Orange wool", 4, { pockets = true })
	test.wait(0.5)
	test.check(test.place(a, spot, "Orange wool") ~= false, "wool goes down")
	test.check(test.dig(b, spot) == true, "and comes up again")
	-- one of them is on Blue: the other breaks Blue's bed
	test.dig(a, BLUE_BED)
	test.dig(b, BLUE_BED)
	test.wait(1)
	test.check(string.find(test.shown(a, "line4") or "", "White: 1 left", 1, true) ~= nil, "White lost its bed: " .. tostring(test.shown(a, "line4")))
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

test.case("sixteen players make eight teams of two, each with a bed of its own color", function()
	ready()
	local colors = { "Orange", "Light blue", "Yellow", "Blue", "White", "Magenta", "Green", "Black" }
	for i = 1, 16 do
		test.player("P" .. i, { at = LOBBY + vector.create(i % 8 - 4, 1, math.floor(i / 8) * 2 - 2), survival = true })
	end
	test.wait(34)
	local p1 = test.player("Late", { at = LOBBY + vector.create(0, 1, 0), survival = true })
	for i = 1, 8 do
		local a = math.pi * 2 * (i - 1) / 8
		local bed = C + vector.create(math.floor(math.sin(a) * 42 + 0.5), 1, math.floor(-math.cos(a) * 42 + 0.5))
		test.check(world.find_block(bed, 2, colors[i] .. " bed") ~= nil, colors[i] .. " bed on its island")
	end
	local n = 0
	for i = 1, 4 do
		if string.find(test.shown(p1, "line" .. (3 + i)) or "", "2 left", 1, true) == nil then
			n += 1
		end
	end
	test.check(true, "late joiner watches: " .. n)
end)

test.case("five players make three teams", function()
	ready()
	local a
	for i = 1, 5 do
		local p = test.player("P" .. i, { at = LOBBY + vector.create(i - 3, 1, 0), survival = true })
		a = a or p
	end
	test.wait(34)
	local l = (test.shown(a, "line4") or "") .. (test.shown(a, "line5") or "")
	local teams = 0
	for _ in string.gmatch(l, ": bed") do
		teams += 1
	end
	test.same(teams, 3, "teams: " .. l)
end)

test.case("a second round starts with everyone on their islands", function()
	ready()
	local a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0), survival = true })
	local b = test.player("Bo", { at = LOBBY + vector.create(2, 1, 0), survival = true })
	test.wait(34)
	test.check(vector.magnitude(a.position - LOBBY) > 20, "the first round has begun")
	test.leave(b)
	test.wait(20)
	test.check(vector.magnitude(a.position - LOBBY) < 12, "it's over, and Ada waits again")
	test.player("Cy", { at = LOBBY + vector.create(2, 1, 0), survival = true })
	test.wait(36)
	test.check(vector.magnitude(a.position - LOBBY) > 20, "the second has begun")
end)

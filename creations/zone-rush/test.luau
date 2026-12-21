local test = require("@potluck/test@0.16")
local world = require("@potluck/world@0.44")

local C = vector.create(192, 70, -560)
local LOBBY = C + vector.create(0, 40, 0)

-- the map is built a piece a tick from the first tick
local function ready()
	for _ = 1, 60 do
		if world.block(LOBBY) == "Lime wool" and world.block(C) == "Yellow wool" then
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

test.case("the platform, the zone and the waiting room are built", function()
	ready()
	test.same(world.block(C), "Yellow wool", "the zone")
	test.same(world.block(C + vector.create(-14, 0, 0)), "Red wool", "red's end")
	test.same(world.block(C + vector.create(14, 0, 0)), "Blue wool", "blue's end")
	test.same(world.block(LOBBY), "Lime wool", "the waiting room's floor")
end)

test.case("the countdown waits while the host is sharing", function()
	ready()
	test.sharing(true)
	local a = two()
	test.wait(33)
	test.same(test.shown(a, "team"), nil, "nothing has started")
	test.sharing(false)
	test.wait(33)
	test.check(test.shown(a, "team") ~= nil, "it starts once the host is done")
end)

test.case("two players are split into teams, and holding the zone alone scores", function()
	ready()
	local a, b = two()
	test.wait(33)
	local ta, tb = test.shown(a, "team") or "", test.shown(b, "team") or ""
	local red_a, red_b = string.find(ta, "Red", 1, true) ~= nil, string.find(tb, "Red", 1, true) ~= nil
	test.check(red_a ~= red_b and ta ~= "" and tb ~= "", "one team each: " .. ta .. " / " .. tb)
	test.check(test.place(a, C + vector.create(0, 1, 0), "Stone") == false, "nobody changes the platform")
	test.move(a, C + vector.create(0, 1, 0))
	test.wait(8)
	local mine = if red_a then "line4" else "line5"
	local line = test.shown(a, mine) or ""
	test.check(string.find(line, ": 0 /", 1, true) == nil, "alone in the zone scores: " .. line)
	test.move(b, C + vector.create(1, 1, 0))
	test.wait(2)
	local before = test.shown(a, mine)
	test.wait(3)
	test.same(test.shown(a, mine), before, "sharing the zone scores nothing")
end)

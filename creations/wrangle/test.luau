local test = require("@potluck/test@0.15")
local world = require("@potluck/world@0.44")

local C = vector.create(192, 70, -560)
local LOBBY = C + vector.create(0, 40, 0)
local RED_PEN = vector.create(174, 71, -560) -- inside the red pen, standing height
local BLUE_PEN = vector.create(210, 71, -560)

-- the map is built a piece a tick from the first tick
local function ready()
	for _ = 1, 60 do
		if world.block(LOBBY) == "Lime wool" and world.block(BLUE_PEN - vector.create(0, 1, 0)) == "Blue wool" then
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

local function animals(): number
	local n = 0
	for _, k in { "Wrangle woolly", "Wrangle goat", "Wrangle hen", "Golden alpaca" } do
		n += #world.creatures(test.kind(k))
	end
	return n
end

test.case("the meadow, the pens and the waiting room are built", function()
	ready()
	local _a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0) })
	test.wait(1)
	test.same(world.block(C), "Grass", "the meadow")
	test.same(world.block(RED_PEN - vector.create(0, 1, 0)), "Red wool", "the red pen's floor")
	test.same(world.block(BLUE_PEN - vector.create(0, 1, 0)), "Blue wool", "the blue pen's floor")
	test.same(world.block(vector.create(180, 71, -560)), "Air", "the red pen's gate is open")
	test.same(world.block(vector.create(180, 71, -563)), "Fence", "and fenced either side")
	test.same(world.block(LOBBY), "Lime wool", "the waiting room's floor")
end)

test.case("a round hands out grain, splits the teams and fills the meadow", function()
	ready()
	local a, b = two()
	test.wait(33)
	test.same(world.has(a, "Grain"), 1, "Ada has grain to lure with")
	local ta, tb = test.shown(a, "team") or "", test.shown(b, "team") or ""
	local red_a, red_b = string.find(ta, "Red", 1, true) ~= nil, string.find(tb, "Red", 1, true) ~= nil
	test.check(red_a ~= red_b and ta ~= "" and tb ~= "", "one team each: " .. ta .. " / " .. tb)
	test.check(animals() >= 10, "the meadow has its herd: " .. animals())
	test.check(test.place(a, C + vector.create(0, 1, 0), "Stone") == false, "nobody changes the meadow")
end)

test.case("an animal in a pen counts for that team, and the team with more wins", function()
	ready()
	local a, _b = two()
	test.wait(33)
	world.spawn(test.kind("Wrangle woolly"), RED_PEN)
	world.spawn(test.kind("Golden alpaca"), RED_PEN + vector.create(2, 0, 2))
	test.wait(2)
	test.same(test.shown(a, "line4"), "Red pen: 4", "a woolly and a golden alpaca")
	test.same(test.shown(a, "line5"), "Blue pen: 0", "nothing in blue's")
	test.wait(180)
	local line = test.shown(a, "line2") or ""
	test.check(string.find(line, "Red wins", 1, true) ~= nil, "red wins: " .. line)
end)

test.case("a bopped animal runs, and one led by a player follows", function()
	ready()
	local a, _b = two()
	test.wait(33)
	local id = world.spawn(test.kind("Wrangle goat"), C + vector.create(0, 1, 6))
	test.wait(0.5)
	local g = test.creature(id)
	test.check(g ~= nil, "a goat")
	test.move(a, C + vector.create(0, 1, 4))
	local before = g.position
	test.hit(a, g)
	test.wait(3)
	test.check(vector.magnitude(g.position - before) > 3, "it bolted")
	test.use(a, g)
	test.move(a, C + vector.create(-8, 1, 0))
	test.wait(5)
	test.check(vector.magnitude(g.position - a.position) < 5, "it followed Ada")
end)

test.case("someone who comes mid-round and drops below the map is brought back to watch", function()
	ready()
	local _a, _b = two()
	test.wait(33)
	local c = test.player("Cy", { at = LOBBY + vector.create(0, 1, 0), survival = true })
	test.wait(1)
	-- as if their trip to the watching spot was lost while they arrived
	test.move(c, C + vector.create(0, -150, 0))
	test.wait(4)
	local at = vector.zero
	for _, p in world.players() do
		if p.id == c.id then
			at = p.position
		end
	end
	local d = at - C
	test.check(d.y >= -2 and math.abs(d.x) < 40 and math.abs(d.z) < 40, "Cy is back over the meadow: " .. tostring(at))
end)

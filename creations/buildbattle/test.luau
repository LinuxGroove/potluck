local test = require("@potluck/test@0.15")
local world = require("@potluck/world@0.44")

local C = vector.create(192, 70, -560)
local LOBBY = C + vector.create(0, 40, 0)
-- the first two plots' middles
local P1 = vector.create(192 - 54, 70, -560 - 36)
local P2 = vector.create(192 - 18, 70, -560 - 36)

-- the map is built a piece a tick from the first tick; the waiting room's
-- glass floor goes down last
local function ready()
	for _ = 1, 60 do
		if world.block(LOBBY) == "Glass" then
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

test.case("the plots and waiting room are built", function()
	ready()
	local _a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0) })
	-- the plots go up a piece a tick once the sky is cleared
	for _ = 1, 120 do
		if world.block(P1) == "Grass" then
			break
		end
		test.wait(0.5)
	end
	test.same(world.block(P1), "Grass", "a plot's floor")
	test.same(world.block(P1 + vector.create(14, 0, 0)), "Smooth stone", "its rim")
	test.same(world.block(LOBBY), "Glass", "the waiting room's floor")
end)

test.case("everyone votes on three themes, then builds only on their own plot", function()
	ready()
	local a, b = two()
	test.wait(28)
	local q = test.asked(a)
	for _ = 1, 20 do
		if q then
			break
		end
		test.wait(0.5)
		q = test.asked(a)
	end
	test.check(q ~= nil and #q.choices == 3, "three themes")
	test.answer(a, 1)
	test.answer(b, 1)
	test.wait(15)
	test.check(string.find(test.shown(a, "line3") or "", "Theme: ", 1, true) ~= nil, "the theme's shown")
	local ok = 0
	for _, at in { P1 + vector.create(0, 1, 0), P2 + vector.create(0, 1, 0) } do
		if test.place(a, at, "Stone") ~= false then
			ok += 1
		end
	end
	test.same(ok, 1, "Ada builds on one plot")
	test.check(test.place(a, C + vector.create(0, 1, 0), "Stone") == false, "and not between them")
end)

test.case("after building, builds are rated and someone wins", function()
	ready()
	local a, b = two()
	test.wait(31)
	test.wait(16)
	test.wait(301)
	-- rating plot 1, then plot 2
	for _ = 1, 2 do
		for _, p in { a, b } do
			if test.asked(p) then
				test.answer(p, 6)
			end
		end
		test.wait(19)
	end
	test.wait(1)
	test.check(string.find(test.shown(a, "line2") or "", "wins", 1, true) ~= nil, "a winner: " .. tostring(test.shown(a, "line2")))
end)

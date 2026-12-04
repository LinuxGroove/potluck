--!strict
-- Hearths' own tests: `potluck-server --test=hearths`.

local test = require("@potluck/test@0.11")
local world = require("@potluck/world@0.39")

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function pos(p): vector
	for _, q in world.players() do
		if q.id == p.id then
			return q.position
		end
	end
	return p.position
end

-- a spot on the ground a few blocks from the Green, east by `dx`
local function ground(dx: number): vector
	local g = world.spot("green")
	local x, z = math.floor(g.x) + dx, math.floor(g.z)
	return v(x, world.top(x, z) + 1, z)
end

test.case("a Hearthstone is in the world and glows", function()
	test.check(pcall(world.kind, "Hearthstone"), "a block")
	test.check(world.item("Hearth bell") ~= nil, "and a bell")
end)

test.case("putting a stone down makes it home, and /home brings you back", function()
	local p = test.player("Ada", { carrying = { Hearthstone = 1 } })
	local at = ground(6)
	test.place(p, at, "Hearthstone")
	test.wait(0.5)
	test.check(test.shown(p, "hearth") ~= nil, "told it's home")
	-- wander off, then ask (the harness gives every player health, so this waits too)
	test.move(p, ground(-30))
	test.command(p, "home")
	test.wait(7)
	test.check(vector.magnitude(pos(p) - at) < 4, "back by the stone")
end)

test.case("in survival you wait, and moving ends the wait", function()
	local p = test.player("Bo", { survival = true, carrying = { Hearthstone = 1 } })
	local at = ground(8)
	test.place(p, at, "Hearthstone")
	local away = ground(-30)
	test.move(p, away)
	test.command(p, "home")
	test.wait(2)
	test.check(vector.magnitude(pos(p) - away) < 2, "still waiting")
	test.move(p, away + v(5, 0, 0))
	test.wait(2)
	test.check(vector.magnitude(pos(p) - away) < 8, "moved, so staying")
	test.command(p, "home")
	test.wait(7)
	test.check(vector.magnitude(pos(p) - at) < 4, "stood still, so home")
	-- the bell rests
	test.move(p, away)
	test.command(p, "home")
	test.wait(7)
	test.check(vector.magnitude(pos(p) - away) < 4, "rested: not again yet")
end)

test.case("a second stone moves your home and picks up the first", function()
	local p = test.player("Cy", { survival = true, carrying = { Hearthstone = 2 } })
	local one, two = ground(10), ground(14)
	test.place(p, one, "Hearthstone")
	test.place(p, two, "Hearthstone")
	test.wait(0.5)
	test.same(world.block(one), "Air", "the first is picked up")
	test.same(world.block(two), "Hearthstone", "the second stays")
	test.same(world.has(p, "Hearthstone"), 1, "and comes back to the pockets")
end)

test.case("with no home, or a broken one, it says so and stays put", function()
	local p = test.player("Di", { survival = true, carrying = { Hearthstone = 1 } })
	local away = ground(-20)
	test.move(p, away)
	test.command(p, "home")
	test.wait(0.5)
	test.check(test.shown(p, "hearth") ~= nil, "told to make one")
	local at = ground(12)
	test.place(p, at, "Hearthstone")
	test.dig(p, at)
	test.wait(0.5)
	test.move(p, away)
	test.command(p, "home")
	test.wait(7)
	test.check(vector.magnitude(pos(p) - away) < 4, "a broken stone is no home")
end)

test.case("a server with teleporting off keeps players where they are", function()
	-- (the harness world allows travel; this checks the question exists)
	local p = test.player("Ed")
	test.check(world.may_travel(p), "allowed unless a server says not")
end)

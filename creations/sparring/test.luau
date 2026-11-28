--!strict
-- Sparring's own tests: `potluck-server --test=sparring`.

local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.28")

local function two()
	local a = test.player("Ada", { survival = true })
	local b = test.player("Bo", { survival = true, at = a.position + vector.create(1.5, 0, 0) })
	return a, b
end

test.case("where the rules don't let players hurt each other, a hit only says so", function()
	local a, b = two()
	test.same(world.rule("pvp"), false, "players can't hurt each other unless the rules say")
	test.hit(a, b)
	test.same(test.health(b), 20, "unhurt")
	test.same(test.shown(a, "sparring"), "Players can't hurt each other in this world.")
end)

test.case("where they do, a fist hurts a little and a sword more", function()
	test.rule("pvp", true)
	local a, b = two()
	test.hit(a, b)
	test.same(test.health(b), 19, "a fist")
	test.wait(1)
	test.hold(a, "Iron sword")
	test.hit(a, b)
	test.same(test.health(b), 15, "an iron sword")
end)

test.case("a moment's grace after each hit", function()
	test.rule("pvp", true)
	local a, b = two()
	test.hold(a, "Stone sword")
	test.hit(a, b)
	test.hit(a, b)
	test.same(test.health(b), 17, "only the first of two quick hits")
	test.wait(1)
	test.hit(a, b)
	test.same(test.health(b), 14, "then another")
end)

test.case("nobody in creative is hurt", function()
	test.rule("pvp", true)
	local a = test.player("Ada", { survival = true })
	local b = test.player("Bo", { at = a.position + vector.create(1.5, 0, 0) })
	test.hit(a, b)
	test.same(test.health(b) or 20, 20, "creative")
end)

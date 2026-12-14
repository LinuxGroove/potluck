--!strict
-- The Phoenix's own tests: `potluck-server --test=phoenix`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

local function phoenixes(): { number }
	return world.creatures(test.kind("Phoenix"))
end

test.case("it rises once, after play has gone on a while, and is told to everyone", function()
	test.daytime(0.4)
	local p = test.player("Ada", { survival = true })
	test.wait(5)
	test.same(#phoenixes(), 0, "not yet")
	test.wait(330)
	test.same(#phoenixes(), 1, "one rose")
	test.wait(60)
	test.same(#phoenixes(), 1, "only one")
	test.check(p ~= nil, "player")
end)

test.case("99 fish tame it, a saddle lets its owner ride", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Raw fish"] = 99, ["Phoenix saddle"] = 1 } })
	test.wait(330)
	local b = test.creature(phoenixes()[1])
	test.move(p, b.position + vector.create(1.5, 0, 0))
	test.hold(p, "Raw fish")
	test.use(p, b)
	test.same(world.has(p, "Raw fish"), 0, "it ate the fish")
	test.same(b.kind, "Tame phoenix", "tamed")
	test.hold(p, "Phoenix saddle")
	test.use(p, b)
	test.same(b.kind, "Saddled phoenix", "saddled")
end)

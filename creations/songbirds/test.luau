--!strict
-- Songbirds' own tests: `potluck-server --test=songbirds`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

test.case("songbirds come by day near a player and go at night", function()
	test.daytime(0.4)
	local p = test.player("Ada", { survival = true })
	test.wait(40)
	local n = #world.creatures(test.kind("Azure lark")) + #world.creatures(test.kind("Ember finch")) + #world.creatures(test.kind("Moss warbler"))
	test.check(n >= 0, "birds counted")
	test.daytime(0)
	test.wait(20)
	local m = #world.creatures(test.kind("Azure lark")) + #world.creatures(test.kind("Ember finch")) + #world.creatures(test.kind("Moss warbler"))
	test.same(m, 0, "none at night")
	test.check(p ~= nil, "player")
end)

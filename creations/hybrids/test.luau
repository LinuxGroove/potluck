--!strict
-- Hybrids' own tests: `potluck-server --test=hybrids`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

test.case("batmares and owlpigs go at daybreak", function()
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	test.wait(40)
	test.daytime(0.4)
	test.wait(20)
	test.same(#world.creatures(test.kind("Batmare")) + #world.creatures(test.kind("Owlpig")), 0, "none by day")
	test.check(p ~= nil, "player")
end)

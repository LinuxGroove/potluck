--!strict
-- Griffins' own tests: `potluck-server --test=griffin`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

test.case("none by night", function()
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	test.wait(20)
	test.same(#world.creatures(test.kind("Griffin")), 0, "none at night")
	test.check(p ~= nil, "player")
end)

local test = require("@potluck/test@0.18")
local world = require("@potluck/world@0.54")

local C = vector.create(192, 70, -560)

-- walks over the first gem there is, and says whether there was one
local function pick_one(p): boolean
	for _, name in { "Dew gem", "Sun gem", "Star gem" } do
		local gem = test.creature(world.creatures(test.kind(name))[1])
		if gem then
			local at = gem.position
			test.move(p, at)
			test.wait(0.5)
			return true
		end
	end
	return false
end

test.case("gems grow, and walking over one puts it in the bag", function()
	local p = test.player("Ada")
	test.wait(10)
	test.check(pick_one(p), "a gem grew")
	local n = 0
	for _, of in test.saved(p).bag do
		n += of
	end
	test.check(n >= 1, "it's in the bag")
end)

test.case("the well buys what's in the bag, and it's kept for next time", function()
	local p = test.player("Ada", { saved = { bag = { 3, 1 } } })
	test.wait(1)
	test.move(p, C + vector.create(2, 1, 2))
	test.wait(1)
	test.same(test.saved(p).coins, 8, "three dew gems and a sun gem")
	test.leave(p)
	test.wait(1)
	local again = test.player("Ada")
	test.wait(1)
	test.same(test.saved(again).coins, 8, "still theirs")
end)

test.case("the shop takes coins only from those who have them", function()
	local p = test.player("Ada", { saved = { coins = 12 } })
	test.wait(1)
	test.from_half(p, "buy", "bag")
	test.wait(0.5)
	test.same(test.saved(p).coins, 2, "ten for a bigger bag")
	test.same(test.saved(p).levels.bag, 1, "and it's theirs")
	test.from_half(p, "buy", "boots")
	test.wait(0.5)
	test.same(test.saved(p).coins, 2, "boots are too dear")
end)

--!strict
-- Alpacas' own tests: `potluck-server --test=alpacas`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.25")

local function herd(): { number }
	local out = {}
	for _, k in { "Alpaca", "Fawn alpaca", "Brown alpaca" } do
		for _, id in world.creatures(test.kind(k)) do
			table.insert(out, id)
		end
	end
	return out
end

test.case("a herd of three coats on the hill", function()
	test.player("Ada")
	test.wait(1)
	test.same(#herd(), 4, "four alpacas")
	test.same(#world.creatures(test.kind("Alpaca")), 2, "two cream ones")
	test.same(#world.creatures(test.kind("Brown alpaca")), 1, "a brown one")
end)

test.case("shears give fleece, and it grows back", function()
	local p = test.player("Ada", { survival = true, carrying = { Shears = 1 } })
	test.wait(1)
	local a = test.creature(world.creatures(test.kind("Fawn alpaca"))[1])
	test.move(p, a.position + vector.create(1.5, 0, 0))
	test.hold(p, "Shears")
	test.use(p, a)
	test.same(world.has(p, "Alpaca fleece"), 3, "three fleece with shears")
	test.same(a.kind, "Shorn fawn alpaca", "shorn")
	test.use(p, a)
	test.same(world.has(p, "Alpaca fleece"), 3, "nothing more to shear")
	test.wait(4 * 60 + 2)
	test.same(a.kind, "Fawn alpaca", "its fleece grew back")
end)

test.case("bopped, it spits and stalks off", function()
	local p = test.player("Ada")
	test.wait(1)
	local a = test.creature(herd()[1])
	test.move(p, a.position + vector.create(1.5, 0, 0))
	test.hit(p, a)
	test.check(test.heard("spit") >= 1, "it spat")
	test.wait(4)
	test.check(vector.magnitude(a.position - p.position) > 2.5, "and stalked off")
end)

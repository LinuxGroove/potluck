--!strict
-- Ponies' own tests: `potluck-server --test=ponies`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.25")
local store = require("@potluck/store")

local function ponies(): { number }
	return world.creatures(test.kind("Pony"))
end

test.case("feed one three times, saddle it and ride", function()
	local p = test.player("Ada", { survival = true, carrying = { Apple = 3, Saddle = 1 } })
	test.wait(1)
	test.same(#ponies(), 3, "a herd in the paddock")
	local pony = test.creature(ponies()[1])
	test.move(p, pony.position + vector.create(1.5, 0, 0))
	test.hold(p, "Saddle")
	test.use(p, pony)
	test.same(pony.kind, "Pony", "it won't take a saddle from a stranger")
	test.same(world.has(p, "Saddle"), 1, "the saddle's still Ada's")
	test.hold(p, "Apple")
	for _ = 1, 3 do
		test.use(p, pony)
	end
	test.same(world.has(p, "Apple"), 0, "it ate the apples")
	test.hold(p, "Saddle")
	test.use(p, pony)
	test.same(pony.kind, "Saddled pony", "saddled")
	test.same(world.has(p, "Saddle"), 0, "the saddle's on it")
	test.ride(p, pony)
	test.check(pony.rider ~= nil, "Ada's riding")
	test.wait(1.5)
	test.same(store.get("saddled"), 1, "kept with the world")
end)

test.case("bopped, a pony shies away and gives nothing", function()
	local p = test.player("Ada", { survival = true })
	test.wait(1)
	local pony = test.creature(ponies()[1])
	test.move(p, pony.position + vector.create(1.5, 0, 0))
	test.hit(p, pony)
	test.wait(2)
	test.check(vector.magnitude(pony.position - p.position) > 3, "it shied away")
	local n = 0
	for _ in world.pockets(p) or {} do
		n += 1
	end
	test.same(n, 0, "and gave nothing")
end)

--!strict
-- The pup's own tests: wild ones keep to themselves, tamed ones follow and stay when asked.

local test = require("@potluck/test@0.1")
local world = require("@potluck/world@0.10")

local function pups(): { any }
	local all = {}
	for _, id in world.creatures(test.kind("Pup")) do
		table.insert(all, test.creature(id))
	end
	return all
end

local function far(a: vector, b: vector): number
	return vector.magnitude(vector.create(a.x - b.x, 0, a.z - b.z))
end

local function beside(p: any, s: any, dx: number): any
	local x, z = s.position.x + dx, s.position.z
	return test.move(p, vector.create(x, world.top(x, z) + 1, z))
end

test.case("wild pups don't come to a player standing nearby", function()
	local p = test.player("Ada")
	local s = pups()[1]
	p = beside(p, s, 8)
	local start = far(s.position, p.position)
	test.wait(10)
	for _, pup in pups() do
		test.check(far(pup.position, p.position) > 3, "a wild pup crowded in")
	end
	test.check(start > 3)
end)

test.case("a treat tames one, then it follows and stays when asked", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Cooked meat"] = 2 } })
	local s = pups()[1]
	p = beside(p, s, 3)
	test.hold(p, "Cooked meat")
	test.use(p, s)
	test.hold(p, nil)
	-- tamed and following: it keeps up
	p = beside(p, s, 12)
	test.wait(10)
	test.check(far(test.creature(s.id).position, p.position) < 4.5, "it didn't follow")
	-- asked to stay, it stays
	test.use(p, test.creature(s.id))
	local here = test.creature(s.id).position
	p = beside(p, test.creature(s.id), 14)
	test.wait(8)
	test.check(far(test.creature(s.id).position, here) < 1.5, "it didn't stay")
	-- asked again, it comes
	test.use(p, test.creature(s.id))
	test.wait(10)
	test.check(far(test.creature(s.id).position, p.position) < 4.5, "it didn't follow again")
end)

test.case("another player's pup ignores them", function()
	local ada = test.player("Ada", { survival = true, carrying = { ["Cooked meat"] = 1 } })
	local s = pups()[1]
	ada = beside(ada, s, 3)
	test.hold(ada, "Cooked meat")
	test.use(ada, s)
	local bo = test.player("Bo")
	bo = beside(bo, s, 10)
	test.use(bo, test.creature(s.id))
	test.wait(8)
	test.check(far(test.creature(s.id).position, bo.position) > 3, "it followed someone else")
end)

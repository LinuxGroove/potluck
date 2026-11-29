--!strict
-- Glimmerflies' own tests: `potluck-server --test=glimmerfly`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.27")

local SKY = vector.create(0, 1, 0)

-- a player well away from the Green's lanterns, with a cocoon in hand
local function out_with_cocoon(name: string, n: number?)
	local x, z = 200, 200
	local p = test.player(name, { at = vector.create(x, world.top(x, z) + 1, z), survival = true, carrying = { ["Glimmer cocoon"] = n or 1 } })
	test.hold(p, "Glimmer cocoon")
	return p
end

local function flies()
	return world.creatures(test.kind("Glimmerfly"))
end

test.case("a cocoon used in hand hatches a glimmerfly", function()
	local p = out_with_cocoon("Ada")
	test.use_item(p, SKY)
	test.wait(0.3)
	test.same(#flies(), 1, "one glimmerfly")
	test.same(world.has(p, "Glimmer cocoon"), 0, "the cocoon's used")
	test.same(test.shown(p, "glimmer"), "A glimmerfly comes out of the cocoon to light your way.")
	test.same(test.creature(flies()[1]).owner, "Ada", "it's hers")
end)

test.case("it lights the dark around it", function()
	local p = out_with_cocoon("Ada")
	test.use_item(p, SKY)
	test.wait(1)
	local fly = test.creature(flies()[1])
	local light = world.find_light(fly.position, 4)
	test.check(light ~= nil, "a light is found")
	test.check(vector.magnitude((light :: vector) - fly.position) < 1, "and it's the glimmerfly's")
	test.same(world.find_light(fly.position + vector.create(9, 0, 0), 4), nil, "not far off")
end)

test.case("it follows its player, a little over their head", function()
	local p = out_with_cocoon("Ada")
	test.use_item(p, SKY)
	test.wait(1)
	local to = p.position + vector.create(8, 0, 0)
	to = vector.create(to.x, world.top(to.x, to.z) + 1, to.z)
	test.move(p, to)
	test.wait(6)
	local fly = test.creature(flies()[1])
	local off = fly.position - p.position
	test.check(vector.magnitude(vector.create(off.x, 0, off.z)) < 2.5, "it came along")
	test.check(off.y > 0.8 and off.y < 3, "over their head")
end)

test.case("left far behind, it finds its player again", function()
	local p = out_with_cocoon("Ada")
	test.use_item(p, SKY)
	test.wait(0.5)
	local to = p.position + vector.create(0, 0, 60)
	to = vector.create(to.x, world.top(to.x, to.z) + 1, to.z)
	test.move(p, to)
	test.wait(0.5)
	local all = flies()
	test.same(#all, 1, "still one")
	test.check(vector.magnitude(test.creature(all[1]).position - p.position) < 4, "by them again")
end)

test.case("used, it stays and lights the spot; used again, it follows", function()
	local p = out_with_cocoon("Ada")
	test.use_item(p, SKY)
	test.wait(1)
	local fly = test.creature(flies()[1])
	test.use(p, fly)
	test.same(test.shown(p, "glimmer"), "Your glimmerfly stays here. Use it again to bring it.")
	local spot = fly.position
	local to = p.position + vector.create(10, 0, 0)
	to = vector.create(to.x, world.top(to.x, to.z) + 1, to.z)
	test.move(p, to)
	test.wait(4)
	test.check(vector.magnitude(fly.position - spot) < 1, "it stayed")
	test.use(p, fly)
	test.same(test.shown(p, "glimmer"), "Your glimmerfly follows you again.")
	test.wait(6)
	local off = fly.position - p.position
	test.check(vector.magnitude(vector.create(off.x, 0, off.z)) < 2.5, "and came to them")
end)

test.case("one each: a second cocoon waits", function()
	local p = out_with_cocoon("Ada", 2)
	test.use_item(p, SKY)
	test.wait(0.3)
	test.use_item(p, SKY)
	test.wait(0.3)
	test.same(#flies(), 1, "one glimmerfly")
	test.same(world.has(p, "Glimmer cocoon"), 1, "the second is kept")
	test.same(test.shown(p, "glimmer"), "Your glimmerfly is with you already.")
end)

test.case("someone else's glimmerfly says whose it is", function()
	local p = out_with_cocoon("Ada")
	test.use_item(p, SKY)
	test.wait(1)
	local q = test.player("Bo", { at = p.position + vector.create(1, 0, 0) })
	local fly = test.creature(flies()[1])
	test.use(q, fly)
	test.same(test.shown(q, "glimmer"), "Ada's glimmerfly.")
	test.same(fly.owner, "Ada", "still hers")
end)

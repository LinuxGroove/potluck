--!strict
local test = require("@potluck/test@0.10")
local world = require("@potluck/world@0.38")

-- effort enough for this many points of food and saturation (4 for each)
local function tire(p, points: number)
	local left = points * 4
	while left > 0 do
		local n = math.min(left, 8)
		test.exert(p, n)
		left -= n
		test.wait(1)
	end
end

test.case("the bar starts full with some saturation", function()
	local p = test.player("Ada", { survival = true })
	test.wait(2)
	local food, sat = test.food(p)
	test.same(food, 20, "food")
	test.same(sat, 5, "saturation")
end)

test.case("effort uses saturation before food", function()
	local p = test.player("Ada", { survival = true })
	test.wait(1)
	tire(p, 3)
	local food, sat = test.food(p)
	test.same(food, 20, "food is untouched")
	test.same(sat, 2, "saturation went first")
	tire(p, 4)
	food, sat = test.food(p)
	test.same(sat, 0, "no saturation left")
	test.same(food, 18, "then food")
end)

test.case("nothing to do tires nobody", function()
	local p = test.player("Ada", { survival = true })
	test.wait(30)
	local food, sat = test.food(p)
	test.same(food, 20, "food as it was")
	test.same(sat, 5, "saturation as it was")
end)

test.case("food is never eaten for you", function()
	local p = test.player("Ada", { survival = true, carrying = { Bread = 3 } })
	test.wait(1)
	tire(p, 5 + 12)
	test.wait(10)
	test.same(world.has(p, "Bread"), 3, "the bread is still all there")
	local food = test.food(p)
	test.same(food, 8, "and they're hungry")
end)

test.case("using food in hand eats a bite, and some saturation comes with it", function()
	local p = test.player("Ada", { survival = true, carrying = { Bread = 3 } })
	test.wait(1)
	tire(p, 5 + 9)
	test.wait(1)
	test.hold(p, "Bread")
	test.use_item(p)
	test.wait(1)
	local food, sat = test.food(p)
	test.same(world.has(p, "Bread"), 2, "one loaf eaten")
	test.same(food, 11 + 8, "food after the bread")
	test.check(sat > 0 and sat <= food, "bread's saturation, never more than the food")
end)

test.case("a full player doesn't eat", function()
	local p = test.player("Ada", { survival = true, carrying = { Bread = 1 } })
	test.wait(1)
	test.hold(p, "Bread")
	test.use_item(p)
	test.wait(1)
	test.same(world.has(p, "Bread"), 1, "kept")
end)

test.case("a hurt player heals fast on saturation and then slowly", function()
	test.regen(true)
	local p = test.player("Ada", { survival = true })
	test.wait(1)
	world.hurt(p, 19)
	test.wait(1)
	local base = test.health(p) or 0
	test.check(base >= 1 and base <= 2.5, "hurt: " .. base)
	test.wait(4)
	local quick = (test.health(p) or 0) - base
	test.check(quick >= 3, "saturated: about a point a second, got " .. quick)
	-- its saturation is spent on it
	local sat = 5
	for _ = 1, 10 do
		_, sat = test.food(p)
		if sat == 0 then
			break
		end
		test.wait(1)
	end
	test.same(sat, 0, "healing used the saturation")
	local before = test.health(p) or 0
	test.wait(6)
	local slow = (test.health(p) or 0) - before
	test.check(slow >= 1 and slow <= 2.5, "then a point every 4 seconds, got " .. slow)
	local food = test.food(p)
	test.check((food or 20) < 20, "and it used food")
end)

test.case("too hungry to heal", function()
	test.regen(true)
	local p = test.player("Ada", { survival = true })
	test.wait(1)
	tire(p, 5 + 5)
	world.hurt(p, 10)
	test.wait(1)
	local before = test.health(p) or 0
	test.wait(20)
	test.same(test.health(p), before, "no healing below 18 food")
end)

test.case("starving stops at half health on Gentle", function()
	test.danger("gentle")
	local p = test.player("Ada", { survival = true })
	test.wait(1)
	tire(p, 25)
	test.same((test.food(p)), 0, "empty")
	test.wait(80)
	test.same(test.health(p), 10, "stopped at half")
end)

test.case("starving stops at the last half heart on Normal", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	test.wait(1)
	tire(p, 25)
	test.wait(100)
	test.same(test.health(p), 1, "one point left")
end)

test.case("starving goes on to the end on Hard", function()
	test.danger("hard")
	local p = test.player("Ada", { survival = true })
	test.wait(1)
	tire(p, 25)
	local fell = false
	world.on("player_fell", function()
		fell = true
	end)
	test.wait(100)
	test.check(fell, "they were starved to death")
end)

test.case("nobody starves on Peaceful", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true })
	test.wait(1)
	tire(p, 10)
	local food = test.food(p)
	test.same(food, 20, "food stays full")
end)

test.case("creative players have no bar", function()
	local p = test.player("Ada", { survival = false })
	test.wait(2)
	local food = test.food(p)
	test.same(food, nil, "no bar")
end)

test.case("a golden apple heals and gives gold hearts that take hurts first", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Golden apple"] = 1 } })
	test.wait(1)
	world.hurt(p, 10)
	test.hold(p, "Golden apple")
	test.use_item(p)
	test.wait(2)
	test.same(world.has(p, "Golden apple"), 0, "eaten")
	test.same(test.absorbed(p), 8, "four gold hearts")
	test.check((test.health(p) or 0) >= 14, "and it healed")
	local hp = test.health(p) or 0
	world.hurt(p, 5)
	test.wait(1)
	test.same(test.absorbed(p), 3, "the gold took the hurt")
	test.check((test.health(p) or 0) >= hp, "health wasn't touched")
end)

test.case("it keeps the golden apple until it's needed", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Golden apple"] = 1 } })
	test.wait(30)
	test.same(world.has(p, "Golden apple"), 1, "kept")
end)

--!strict
local test = require("@potluck/test@0.7")
local world = require("@potluck/world@0.22")

local function boars(): { number }
	return world.creatures(test.kind("Bramble Boar"))
end

-- a grassy wood high in the sky, well away from the Green: where it
-- stands, for a player to stand
local function wood(): vector
	local g = world.spot("green")
	local cx, cz, y = math.floor(g.x) + 90, math.floor(g.z), 90
	for dx = -20, 20 do
		for dz = -20, 20 do
			world.set_block(vector.create(cx + dx, y, cz + dz), "Grass")
			if dx % 8 == 4 and dz % 8 == 4 then
				for dy = 1, 3 do
					world.set_block(vector.create(cx + dx, y + dy, cz + dz), "Oak log")
				end
			end
		end
		test.wait(0)
	end
	return vector.create(cx + 0.5, y + 1, cz + 0.5)
end

test.case("boars root about in the woods by day", function()
	local p = test.player("Ada")
	local at = wood()
	test.move(p, at)
	test.wait(14)
	test.check(#boars() >= 1, "a boar turned up")
end)

test.case("a boar leaves you be until it's bopped, then charges for a while, then calms down", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local at = wood()
	test.move(p, at)
	local id = world.spawn(test.kind("Bramble Boar"), at + vector.create(3, 0, 0))
	test.wait(12)
	test.same(test.health(p), 20, "not charged unprovoked")
	test.hit(p, test.creature(id))
	-- angry now: it charges, rests a moment, and charges again
	local hurt = 20
	local charges = 0
	for _ = 1, 160 do
		test.wait(0.25)
		local h = test.health(p)
		if h < hurt then
			charges += 1
			hurt = h
		end
		if charges >= 2 then
			break
		end
	end
	test.check(charges >= 2, "it charged more than once")
	-- and a good while later it has calmed down
	test.wait(30)
	local calm = test.health(p)
	test.wait(15)
	test.same(test.health(p), calm, "no more charges once it calmed")
end)

test.case("on a Peaceful world they never charge", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true })
	local at = wood()
	test.move(p, at)
	local id = world.spawn(test.kind("Bramble Boar"), at + vector.create(2, 0, 0))
	test.wait(6)
	test.same(test.health(p), 20, "not charged")
	test.hit(p, test.creature(id))
	test.wait(3)
	test.same(test.health(p), 20, "not even when bopped")
end)

test.case("beaten, one leaves leather, bristles and meat", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true, carrying = { ["Iron sword"] = 1 } })
	local at = wood()
	test.move(p, at)
	test.hold(p, "Iron sword")
	local id = world.spawn(test.kind("Bramble Boar"), at + vector.create(2, 0, 0))
	test.wait(0.2)
	for _ = 1, 5 do
		test.hit(p, test.creature(id))
		test.wait(0.3)
	end
	test.check(test.creature(id) ~= nil, "tough")
	test.hit(p, test.creature(id))
	test.same(test.creature(id), nil, "beaten with six good bops")
	test.check(world.has(p, "Leather") >= 1, "leather")
	test.check(world.has(p, "Bristles") >= 1, "bristles")
	test.check(world.has(p, "Raw meat") >= 1, "meat")
	test.same(world.xp(p), 5, "and some XP")
end)

test.case("a pickaxe beats one too, with enough bops", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true, carrying = { ["Iron pickaxe"] = 1 } })
	local at = wood()
	test.move(p, at)
	test.hold(p, "Iron pickaxe")
	local id = world.spawn(test.kind("Bramble Boar"), at + vector.create(2, 0, 0))
	test.wait(0.2)
	for _ = 1, 30 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
		test.wait(0.3)
	end
	test.same(test.creature(id), nil, "a pickaxe in hand still bops it down")
end)

--!strict
-- Snapjaw eels' own tests: `potluck-server --test=eels`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.31")

local UP = vector.create(0, 1, 0)

local function pool(depth: number): vector
	local g = world.spot("green")
	local cx, cz, y = math.floor(g.x) + 80, math.floor(g.z), 90
	for dx = -16, 16 do
		for dz = -16, 16 do
			local edge = math.abs(dx) == 16 or math.abs(dz) == 16
			world.set_block(vector.create(cx + dx, y, cz + dz), "Stone")
			for dy = 1, depth do
				world.set_block(vector.create(cx + dx, y + dy, cz + dz), if edge then "Stone" else "Water")
			end
		end
		test.wait(0)
	end
	return vector.create(cx + 0.5, y + 1, cz + 0.5)
end

local function eels(): { number }
	return world.creatures(test.kind("Snapjaw eel"))
end

test.case("at night, eels come for a swimmer and snap", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local floor = pool(6)
	test.move(p, floor + UP * 2)
	test.wait(12)
	test.check(#eels() >= 1, "eels came")
	test.wait(20)
	test.check(test.health(p) < 20, "and one snapped")
	for _, id in eels() do
		test.same(world.block(test.creature(id).position + UP * 0.15), "Water", "in the water")
	end
end)

test.case("none by day up top, none on Peaceful, none for someone dry", function()
	test.danger("normal")
	test.daytime(0.5)
	local p = test.player("Ada", { survival = true })
	local floor = pool(6)
	test.move(p, floor + UP * 2)
	test.wait(10)
	test.same(#eels(), 0, "none by day")
	test.daytime(0)
	test.danger("peaceful")
	test.wait(10)
	test.same(#eels(), 0, "none on Peaceful")
	test.danger("hard")
	test.move(p, floor + vector.create(0, 8, 0))
	test.wait(10)
	test.same(#eels(), 0, "none for someone out of the water")
end)

test.case("enough bops beat one, and it leaves an eel", function()
	test.danger("normal")
	test.daytime(0)
	local p = test.player("Ada", { survival = true })
	local floor = pool(4)
	test.move(p, floor + UP * 2)
	local id = world.spawn(test.kind("Snapjaw eel"), floor + vector.create(2, 1, 0))
	test.wait(0.2)
	for _ = 1, 40 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
	end
	test.same(test.creature(id), nil, "beaten")
	test.same(world.has(p, "Eel"), 1, "an eel")
	test.same(world.xp(p), 3, "and some XP")
end)

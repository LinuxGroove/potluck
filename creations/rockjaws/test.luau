--!strict
-- Rockjaws' own tests: `potluck-server --test=rockjaws`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.25")

-- a cave dug out under where a player stands, a row at a time
local function cave(p): vector
	local x, z, y = math.floor(p.position.x), math.floor(p.position.z), -24
	for dx = -14, 14 do
		for dz = -14, 14 do
			world.set_block(vector.create(x + dx, y - 1, z + dz), "Stone")
			for dy = 0, 4 do
				world.set_block(vector.create(x + dx, y + dy, z + dz), "Air")
			end
			world.set_block(vector.create(x + dx, y + 5, z + dz), "Stone")
		end
		test.wait(0)
	end
	return vector.create(x + 0.5, y, z + 0.5)
end

local function all(): { number }
	local out = {}
	for _, k in { "Rockjaw", "Rockjaw (still)" } do
		for _, id in world.creatures(test.kind(k)) do
			table.insert(out, id)
		end
	end
	return out
end

test.case("they lie in wait in caves, still as rock", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local at = cave(p)
	test.move(p, at)
	test.wait(16)
	local list = all()
	test.check(#list >= 1, "a rockjaw lies about")
	local c = test.creature(list[1])
	local was = c.position
	test.wait(3)
	if c.kind == "Rockjaw (still)" then
		test.check(vector.magnitude(c.position - was) < 0.1, "it doesn't move")
	end
end)

test.case("come close and one wakes and bites, then settles again", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local at = cave(p)
	test.move(p, at + vector.create(-8, 0, 0))
	local id = world.spawn(test.kind("Rockjaw (still)"), at + vector.create(4, 0, 0))
	test.wait(1)
	test.same(test.creature(id).kind, "Rockjaw (still)", "still")
	test.move(p, at + vector.create(2, 0, 0))
	test.wait(1)
	test.same(test.creature(id).kind, "Rockjaw", "it woke")
	test.wait(4)
	test.check(test.health(p) < 20, "and bit")
	-- off to the cave's far corner, out of its reach
	test.move(p, at + vector.create(-12, 0, -12))
	test.wait(16)
	test.same(test.creature(id).kind, "Rockjaw (still)", "it settled again")
end)

test.case("a pickaxe beats one faster, and it leaves flint", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Iron pickaxe"] = 1 } })
	local at = cave(p)
	test.move(p, at)
	local id = world.spawn(test.kind("Rockjaw"), at + vector.create(2, 0, 0))
	test.wait(0.2)
	test.hold(p, "Iron pickaxe")
	for _ = 1, 40 do
		if test.creature(id) == nil then
			break
		end
		test.hit(p, test.creature(id))
	end
	test.same(test.creature(id), nil, "beaten")
	test.check(world.has(p, "Flint") >= 1, "flint")
	test.same(world.xp(p), 6, "and some XP")
end)

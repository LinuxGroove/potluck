--!strict
-- The Gloam's own tests: `potluck-server --test=gloam`. Only this creation
-- runs, so with no Moonsilver Vaults here its hollow opens on its own near
-- a player far down. When the vaults' blocks are known (other creations'
-- tests made them, in the same game), it waits for a sanctum, so the tests
-- build one out of moonstone (a Rust test opens one behind a real vault).
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.30")

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function kind(name: string): { number }
	return world.creatures(test.kind(name))
end

local vaults = (pcall(world.kind, "Moonsilver coffer"))

-- a little cave far down under where a player stands
local function cave(p): vector
	local x, z, y = math.floor(p.position.x), math.floor(p.position.z), -100
	for dx = -4, 4 do
		for dz = -4, 4 do
			world.set_block(v(x + dx, y - 1, z + dz), "Stone")
			world.set_block(v(x + dx, y + 3, z + dz), "Stone")
			for dy = 0, 2 do
				world.set_block(v(x + dx, y + dy, z + dz), "Air")
			end
		end
		test.wait(0)
	end
	if vaults then
		-- a vault's sanctum: moonstone floor and roof, walls two either side
		-- and the back wall three north, open to the south
		for dx = -2, 2 do
			for dz = -3, 0 do
				for dy = -1, 3 do
					local wall = dy == -1 or dy == 3 or math.abs(dx) == 2 or dz == -3
					world.set_block(v(x + dx, y + dy, z + dz), if wall then "Moonstone" else "Air")
				end
			end
		end
	end
	return v(x + 0.5, y, z + 0.5)
end

-- waits for the hollow to open near a player there, and finds its altar:
-- just north, or behind the sanctum at the foot of its stair
local function hollow(p, at: vector): vector
	test.move(p, at)
	for _ = 1, 30 do
		test.wait(1)
		local altar = world.find_block(at, 16, "Gloam altar") or world.find_block(at + v(0, -8, -22), 16, "Gloam altar")
		if altar then
			test.wait(1)
			return altar
		end
	end
	error("no hollow opened")
end

-- into the hollow south of the altar, and the bell rung
local function ring(p, altar: vector)
	test.move(p, altar + v(0, 0, 5))
	test.wait(2)
	test.hold(p, "Moon bell")
	test.use_block(p, altar)
	test.wait(0.5)
end

test.case("far down a hollow opens, and a Moon bell at its altar wakes the Gloam", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1 } })
	local altar = hollow(p, cave(p))
	test.same(world.block(altar - v(0, 1, 0)), "Gloamstone", "a gloamstone floor")
	test.check(world.find_block(altar, 12, "Moon lamp") ~= nil, "lamps round it")
	test.move(p, altar + v(0, 0, 5))
	test.wait(2)
	test.same(#kind("The Gloam (asleep)"), 1, "it sleeps")
	ring(p, altar)
	test.same(#kind("The Gloam"), 1, "it wakes")
	test.same(world.has(p, "Moon bell"), 0, "the bell rang")
	test.check(test.heard("roar") >= 1, "with a roar")
	local lowest = 20
	for _ = 1, 20 do
		test.wait(0.5)
		lowest = math.min(lowest, test.health(p))
	end
	test.check(lowest < 20, "and it fights")
end)

test.case("beaten in three parts: the lamps go out, it's shielded till they're lit, and it leaves its heart", function()
	test.danger("gentle")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1, ["Iron sword"] = 1 } })
	local altar = hollow(p, cave(p))
	ring(p, altar)
	test.hold(p, "Iron sword")
	local id = kind("The Gloam")[1]
	test.check(id ~= nil, "awake")
	local dark, shades, shielded, raged = false, 0, false, false
	for _ = 1, 400 do
		local g = test.creature(id)
		if not g then
			break
		end
		world.heal(p, 20)
		raged = raged or g.phase == 3
		local snuffed = world.find_block(altar, 12, "Snuffed moon lamp")
		if snuffed then
			if not dark then
				dark = true
				shades = #kind("Gloam shade")
				-- while it's dark a blow does a quarter as much
				local before = g.health
				test.hit(p, g)
				local drop = before - test.creature(id).health
				shielded = drop > 0.5 and drop < 1.5
				test.wait(0.5)
			end
			test.use_block(p, snuffed)
		else
			test.hit(p, g)
			test.wait(0.5)
		end
	end
	test.same(test.creature(id), nil, "beaten")
	test.check(dark, "it drank the light")
	test.check(shades >= 1, "and sent its shades")
	test.check(shielded, "shielded while the lamps were out")
	test.check(raged, "and raged at the end")
	test.same(#kind("Gloam shade"), 0, "its shades go with it")
	test.same(world.has(p, "Gloam's heart"), 1, "its heart")
	test.same(world.has(p, "Dawn cloak"), 1, "a dawn cloak")
	test.check(world.has(p, "Moonsilver ingot") >= 3, "and moonsilver")
	test.check(world.xp(p) >= 100, "and XP")
	local card = test.asked(p)
	test.same(card and card.title, "The Gloam is beaten", "a card says so")
	local g = world.spot("green")
	local x, z = math.floor(g.x) + 5, math.floor(g.z) + 5
	test.check(world.find_block(v(x, world.top(x, z), z), 4, "Moon lamp") ~= nil, "a dawn stone on the Green")
	-- and the hollow rests a while before it gathers again
	test.wait(3)
	test.same(#kind("The Gloam (asleep)"), 0, "nothing stirs yet")
end)

test.case("it settles when you go, and the bell stays in the altar", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1 } })
	local at = cave(p)
	local altar = hollow(p, at)
	ring(p, altar)
	test.same(#kind("The Gloam"), 1, "awake")
	test.move(p, at)
	test.wait(17)
	test.same(#kind("The Gloam"), 0, "it settles")
	test.same(#kind("The Gloam (asleep)"), 1, "back to sleep")
	test.move(p, altar + v(0, 0, 5))
	test.hold(p, nil)
	test.use_block(p, altar)
	test.wait(0.5)
	test.same(#kind("The Gloam"), 1, "the bell in the altar wakes it again")
end)

test.case("never on Peaceful", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1 } })
	local altar = hollow(p, cave(p))
	ring(p, altar)
	test.wait(2)
	test.same(#kind("The Gloam (asleep)"), 0, "nothing sleeps there")
	test.same(#kind("The Gloam"), 0, "nothing wakes")
	test.same(world.has(p, "Moon bell"), 1, "the bell's kept")
end)

test.case("the bell hums toward the hollow", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1 } })
	test.hold(p, "Moon bell")
	test.use_item(p, v(0, 1, 0))
	test.check(string.find(test.shown(p, "gloam") or "", "Find a moonsilver vault", 1, true) ~= nil, "no hollow yet")
	local at = cave(p)
	hollow(p, at)
	test.move(p, at + v(0, 0, 40))
	test.use_item(p, v(0, 1, 0))
	test.check(string.find(test.shown(p, "gloam") or "", "hums north", 1, true) ~= nil, test.shown(p, "gloam") or "nothing")
end)

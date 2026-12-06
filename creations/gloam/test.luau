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

-- how many sleepers there are: the Sovereign's, or a stone keeper's
local function sleepers(): number
	return #kind("The Gloam (asleep)") + #kind("The keeper (asleep)")
end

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

test.case("far down a hollow opens, and a Moon bell at its altar wakes the Hollow Warden", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1 } })
	local altar = hollow(p, cave(p))
	test.same(world.block(altar - v(0, 1, 0)), "Gloamstone", "a gloamstone floor")
	test.check(world.find_block(altar, 12, "Moon lamp") ~= nil, "lamps round it")
	test.move(p, altar + v(0, 0, 5))
	test.wait(2)
	test.same(sleepers(), 1, "it sleeps")
	ring(p, altar)
	test.same(#kind("The Hollow Warden"), 1, "the watchman wakes first")
	test.same(#kind("The Gloam"), 0, "not the Gloam yet")
	test.same(world.has(p, "Moon bell"), 0, "the bell rang")
	test.check(test.heard("roar") >= 1, "with a roar")
	local lowest = 20
	for _ = 1, 20 do
		test.wait(0.5)
		lowest = math.min(lowest, test.health(p))
	end
	test.check(lowest < 20, "and it fights")
end)

local NAMES = { "The Hollow Warden", "The Gloam", "The Bellwright" }

-- rings a bell and fights whoever wakes with a moonsilver sword, relighting
-- the lamps as they go out; says what happened along the way
local function fight(p, hall: vector, belfry: boolean?)
	world.might(p, 1.2)
	ring(p, hall)
	-- the Bellwright is fought in the belfry, south of the hollow: the game
	-- sends players there, and a test walks them
	local altar = if belfry then hall + v(0, 0, 46) else hall
	if belfry then
		test.wait(3)
	end
	test.move(p, altar + v(0, 0, 9))
	test.hold(p, "Moonsilver sword")
	local id, name = nil, ""
	for _, n in NAMES do
		local found = kind(n)[1]
		if found then
			id, name = found, n
		end
	end
	test.check(id ~= nil, "something woke")
	local waited = 0
	local s = { name = name, dark = false, shades = 0, shielded = false, raged = false, cracked = false, dashed = false, charged = false, rubble = false, chained = false, pooled = false, veiled = false }
	for _ = 1, 500 do
		local g = test.creature(id)
		if not g then
			break
		end
		world.heal(p, 20)
		s.raged = s.raged or g.phase == 3
		s.cracked = s.cracked or (g.cracked or 0) > 0
		s.dashed = s.dashed or (g.dashing or 0) > 0
		s.charged = s.charged or (g.ramming or 0) > 0
		s.rubble = s.rubble or world.find_block(altar, 11, "Cobblestone") ~= nil
		s.chained = s.chained or #kind("The Warden's chain") > 0
		s.pooled = s.pooled or #kind("The Gloam (in shadow)") > 0
		s.veiled = s.veiled or #kind("The Gloam (veiled)") > 0
		local snuffed = world.find_block(altar, 12, "Snuffed moon lamp")
		if snuffed then
			if not s.dark then
				s.dark = true
				s.shades = #kind("Gloam shade")
				-- while it's dark a blow does a quarter as much (6 a blow)
				local before = g.health
				test.hit(p, g)
				local drop = before - test.creature(id).health
				s.shielded = drop > 0.7 and drop < 3
				test.wait(0.5)
			end
			test.use_block(p, snuffed)
		elseif s.raged and not s.rubble and name ~= "The Gloam" and waited < 12 then
			-- let the roof come down once
			waited += 1
			test.wait(0.5)
		else
			test.hit(p, g)
			test.wait(0.5)
		end
	end
	test.same(test.creature(id), nil, name .. " beaten")
	return s
end

test.case("the Warden snuffs the lamps but sends no shades, and leaves a helm", function()
	test.danger("gentle")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1, ["Moonsilver sword"] = 1 } })
	local altar = hollow(p, cave(p))
	local s = fight(p, altar)
	test.same(s.name, "The Hollow Warden", "the watchman")
	test.check(s.rubble, "rubble falls from the roof in its last part")
	test.same(#kind("The Hollow Warden (falling)") + #kind("The Hollow Warden"), 1, "it falls where it stood")
	test.check(s.dark, "it ate the light")
	test.same(s.shades, 0, "with no shades")
	test.check(s.shielded, "shielded while the lamps were out")
	test.check(s.raged, "and its plates burst off in the last part")
	test.same(world.has(p, "Warden's helm"), 1, "a Warden's helm")
	test.same(world.has(p, "Gloam's heart"), 0, "no heart yet")
	test.check(world.xp(p) >= 40, "and XP")
	local card = test.asked(p)
	test.same(card and card.title, "The Warden is beaten", "a card says so")
end)

test.case("the ladder: the Warden, then the Gloam that steps through shadow, then the Bellwright", function()
	test.danger("gentle")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 3, ["Moonsilver sword"] = 1 } })
	local altar = hollow(p, cave(p))
	local first = fight(p, altar)
	test.same(first.name, "The Hollow Warden", "first")
	test.wait(7)
	local second = fight(p, altar)
	test.same(second.name, "The Gloam", "then the Sovereign")
	test.check(second.dark and second.shades >= 1 and second.shielded and second.raged, "it drinks the light, sends shades, shielded, and rages")
	test.check(second.dashed, "and steps through shadow")
	test.check(second.pooled, "as a pool of it")
	test.check(second.veiled, "and wears the dusk veil with the lamps out")
	test.same(world.has(p, "Gloam's heart"), 1, "its heart")
	test.same(world.has(p, "Dawn cloak"), 1, "a dawn cloak")
	local g = world.spot("green")
	local x, z = math.floor(g.x) + 5, math.floor(g.z) + 5
	test.check(world.find_block(v(x, world.top(x, z), z), 4, "Moon lamp") == nil, "no dawn stone yet")
	test.wait(7)
	-- the cracked bell tolls down to the belfry, which the game builds
	local belfry = world.find_block(altar + v(0, 0, 46), 4, "Gloam altar")
	for _ = 1, 60 do
		if belfry then
			break
		end
		test.wait(1)
		belfry = world.find_block(altar + v(0, 0, 46), 4, "Gloam altar")
	end
	test.check(belfry ~= nil, "the belfry is built")
	test.check(world.find_block(altar + v(0, 0, 46), 12, "Moon lamp") ~= nil, "with lamps round it")
	local third = fight(p, altar, true)
	test.same(third.name, "The Bellwright", "then the Bellwright")
	test.check(third.cracked, "its toll cracks the bell")
	test.check(third.charged, "it charges")
	test.same(world.has(p, "Mended Moon bell"), 1, "the mended bell")
	test.same(world.has(p, "Gloam's heart"), 1, "no second heart")
	test.check(world.xp(p) >= 200, "XP for all three")
	local card = test.asked(p)
	test.same(card and card.title, "The Bellwright is beaten", "a card says so")
	test.check(world.find_block(v(x, world.top(x, z), z), 4, "Moon lamp") ~= nil, "a dawn stone on the Green")
	-- the hollow rests a while, then starts over with the Gloam
	test.wait(3)
	test.same(sleepers(), 0, "nothing stirs yet")
	test.wait(60)
	test.same(sleepers(), 1, "it gathers again")
	test.move(p, altar + v(0, 0, 5))
	test.hold(p, nil)
	test.use_block(p, altar)
	test.wait(0.5)
	test.same(#kind("The Gloam"), 0, "no bell, no Gloam")
end)

test.case("it settles when you go, and the bell stays in the altar", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1 } })
	local at = cave(p)
	local altar = hollow(p, at)
	ring(p, altar)
	test.same(#kind("The Hollow Warden"), 1, "awake")
	test.move(p, at)
	test.wait(17)
	test.same(#kind("The Hollow Warden"), 0, "it settles")
	test.same(sleepers(), 1, "back to sleep")
	test.move(p, altar + v(0, 0, 5))
	test.hold(p, nil)
	test.use_block(p, altar)
	test.wait(0.5)
	test.same(#kind("The Hollow Warden"), 1, "the bell in the altar wakes it again")
end)

test.case("never on Peaceful", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true, carrying = { ["Moon bell"] = 1 } })
	local altar = hollow(p, cave(p))
	ring(p, altar)
	test.wait(2)
	test.same(sleepers(), 0, "nothing sleeps there")
	test.same(#kind("The Hollow Warden"), 0, "nothing wakes")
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

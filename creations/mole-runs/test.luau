--!strict
-- Mole Runs' own tests: `potluck-server --test=mole-runs`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.26")
local store = require("@potluck/store")

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- an open meadow far from the Green, levelled so the moles have room: grass
-- over earth over stone, clear sky over it, with the player in the middle
-- (a row at a time, so no one moment takes too long)
local function meadow(p): vector
	local g = world.spot("green") :: vector
	local x0, z0 = math.floor(g.x) - 100, math.floor(g.z) - 40
	local h = math.max(world.top(x0, z0), 24)
	for dx = -32, 32 do
		for dz = -32, 32 do
			local x, z = x0 + dx, z0 + dz
			for y = h + 1, math.max(world.top(x, z), h + 1) do
				world.set_block(v(x, y, z), "Air")
			end
			world.set_block(v(x, h, z), "Grass")
			for y = h - 4, h - 1 do
				world.set_block(v(x, y, z), "Dirt")
			end
			for y = h - 8, h - 5 do
				world.set_block(v(x, y, z), "Stone")
			end
		end
		test.wait(0.05)
	end
	local at = v(x0 + 0.5, h + 1, z0 + 0.5)
	test.move(p, at)
	return at
end

local function wait_for_run(): any
	for _ = 1, 40 do
		test.wait(1)
		local list = store.get("runs") :: { any }?
		if list and list[1] and list[1].built then
			return list[1]
		end
	end
	return nil
end

test.case("molehills turn up in a meadow near a player, over a run that leads to a den with a hoard", function()
	local p = test.player("Ada")
	meadow(p)
	local r = wait_for_run()
	test.check(r ~= nil, "a mole run")
	test.same(#r.hills, 6, "six hills")
	for _, h in r.hills :: { vector } do
		test.same(world.block(h + v(0, 1, 0)), "Molehill", "a hill on the grass")
		test.same(world.block(h), "Dirt", "loose earth under it")
		test.same(world.block(h - v(0, 1, 0)), "Air", "then down")
		test.same(world.block(h - v(0, 3, 0)), "Air", "to the run")
	end
	local den = r.at :: vector
	test.same(world.block(den), "Hay", "the hoard's nest in the den")
	test.same(world.block(den + v(1, 1, 0)), "Air", "a room round it")
	test.same(world.block(den + v(2, 0, 0)), "Glowcap", "lit by glowcaps")
	test.same(world.block(den - v(0, 1, 0)), "Dirt", "on an earth floor")
	-- the run joins the hills to the den: walk it, under the first hill to the den
	local first = (r.hills :: { vector })[1] - v(0, 3, 0)
	local seen, todo, found = { [tostring(first)] = true }, { first }, false
	while #todo > 0 do
		local c = table.remove(todo) :: vector
		if vector.magnitude(c - den) < 2.5 then
			found = true
			break
		end
		for _, d in { v(1, 0, 0), v(-1, 0, 0), v(0, 0, 1), v(0, 0, -1), v(0, 1, 0), v(0, -1, 0) } do
			local q = c + d
			local b = world.block(q)
			if not seen[tostring(q)] and (b == "Air" or b == "Hay" or b == "Glowcap") and vector.magnitude(q - den) < 40 and q.y < den.y + 5 then
				seen[tostring(q)] = true
				table.insert(todo, q)
			end
		end
	end
	test.check(found, "the run goes from the first hill to the den")
	-- and the hills tell whoever comes on them
	test.move(p, (r.hills :: { vector })[3] + v(0.5, 2, 0.5))
	test.wait(1.5)
	test.same(test.shown(p, "moles"), "Fresh molehills. There's a mole run under here.")
	test.wait(5)
	test.same(#(store.get("runs") :: { any }), 1, "only one")
end)

test.case("the hoard gives its things once, and two moles live in the den", function()
	local p = test.player("Ada", { survival = true })
	meadow(p)
	local r = wait_for_run()
	test.check(r ~= nil, "a mole run")
	local den = r.at :: vector
	test.move(p, den + v(1.5, 0, 1.5))
	test.wait(1.5)
	test.same(#world.creatures(test.kind("Den mole")), 2, "two moles at home")
	local before = 0
	for _, n in world.pockets(p) or {} do
		before += n
	end
	test.use_block(p, den)
	local after = 0
	for _, n in world.pockets(p) or {} do
		after += n
	end
	test.check(after > before, "something in their pockets")
	test.same(test.shown(p, "moles"), "You've found the moles' hoard.")
	test.answer(p, 1)
	test.use_block(p, den)
	test.same(test.shown(p, "moles"), "Just old hay now.")
end)

test.case("a den mole given a berry fetches something, then not again for a while", function()
	local p = test.player("Ada", { survival = true, carrying = { Berries = 3 } })
	meadow(p)
	local r = wait_for_run()
	test.check(r ~= nil, "a mole run")
	test.move(p, r.at + v(1.5, 0, 1.5))
	test.wait(1.5)
	local mole = world.creatures(test.kind("Den mole"))[1]
	test.check(mole ~= nil, "a mole")
	test.hold(p, "Berries")
	test.use(p, mole)
	test.same(world.has(p, "Berries"), 2, "it takes a berry")
	test.wait(3.5)
	local text = test.shown(p, "moles") or ""
	test.check(string.find(text, "The mole brings you", 1, true) == 1, text)
	test.use(p, mole)
	test.same(world.has(p, "Berries"), 2, "not hungry again yet")
	test.same(test.shown(p, "moles"), "The mole's full of berries for now.")
end)

test.case("the moles leave with nobody near", function()
	local p = test.player("Ada")
	local at = meadow(p)
	local r = wait_for_run()
	test.check(r ~= nil, "a mole run")
	test.move(p, r.at + v(1.5, 0, 1.5))
	test.wait(1.5)
	test.same(#world.creatures(test.kind("Den mole")), 2, "home")
	test.move(p, at + v(90, 0, 0))
	test.wait(3)
	test.same(#world.creatures(test.kind("Den mole")), 0, "gone")
end)

test.case("the lost ring is a relic, with its story", function()
	local it = world.item("Lost ring") :: any
	test.check(it ~= nil and it.by == "mole-runs", "an item of the runs'")
	test.check(type(it.relic) == "string" and #it.relic > 20, "its story")
end)

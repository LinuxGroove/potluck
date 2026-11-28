--!strict
-- Gloom Hollow's own tests: `potluck-server --test=gloom-hollow`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.26")
local store = require("@potluck/store")

local function sleepers(): { number }
	return world.creatures(test.kind("Sleeping gloomling"))
end

-- Takes a player deep under the island, far from the Green, into a little
-- room dug in the rock, and waits for a hollow to open near them and its
-- gloomlings to settle in it. Says the hollow.
local function down_deep(p): any
	local g = world.spot("green") :: vector
	local x, y, z = math.floor(g.x) + 110, -30, math.floor(g.z) + 20
	for dx = -2, 2 do
		for dz = -2, 2 do
			for dy = 0, 2 do
				world.set_block(vector.create(x + dx, y + dy, z + dz), "Air")
			end
			world.set_block(vector.create(x + dx, y - 1, z + dz), "Stone")
		end
	end
	test.move(p, vector.create(x + 0.5, y, z + 0.5))
	for _ = 1, 30 do
		test.wait(1)
		local hollows = store.get("hollows") :: { any }?
		if hollows and hollows[1] and hollows[1].built and #sleepers() > 0 then
			return hollows[1]
		end
	end
	return nil
end

test.case("a hollow opens deep in the rock near a player, with moss, nests and sleepers", function()
	local p = test.player("Ada")
	local h = down_deep(p)
	test.check(h ~= nil, "a hollow opened and its gloomlings came")
	test.same(world.block(h.at), "Air", "it's dug")
	test.same(world.block(h.at + vector.create(0, -3, 0)), "Gloom moss", "on a floor of moss")
	local nests = 0
	for k in (store.get("nests") or {}) :: { [string]: number } do
		local a, b, c = string.match(k, "(-?%d+),(-?%d+),(-?%d+)")
		test.same(world.block(vector.create(tonumber(a) :: number, tonumber(b) :: number, tonumber(c) :: number)), "Gloom nest")
		nests += 1
	end
	test.check(nests >= 1, "nests in it")
	test.same(#sleepers(), 4, "four asleep")
	-- no more right next to it
	test.wait(6)
	test.same(#(store.get("hollows") :: { any }), 1, "only one")
end)

test.case("bring a light and the sleepers fade away", function()
	local p = test.player("Ada", { survival = true, carrying = { Lantern = 1 } })
	local h = down_deep(p)
	test.check(h ~= nil, "a hollow")
	test.hold(p, "Lantern")
	-- in the middle, on the moss
	test.move(p, vector.create(h.at.x + 0.5, h.at.y - 2, h.at.z + 0.5))
	test.wait(2)
	test.same(#sleepers(), 0, "they've gone")
	test.same(#world.creatures(test.kind("Woken gloomling")), 0, "none woke")
	test.same((store.get("hollows") :: { any })[1].sleeping, 0, "and they don't come back")
	test.same(test.health(p), 20, "nobody nipped")
end)

test.case("creep in without one and they wake and nip", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true })
	local h = down_deep(p)
	test.check(h ~= nil, "a hollow")
	local c = test.creature(sleepers()[1]) :: any
	test.move(p, c.position + vector.create(1.2, 0, 0))
	for _ = 1, 12 do
		test.wait(0.25)
		if (test.health(p) :: number) < 20 then
			break
		end
	end
	test.check((test.health(p) :: number) < 20, "nipped")
	test.check(string.find(test.shown(p, "hollow") or "", "wakes", 1, true) ~= nil, test.shown(p, "hollow") or "nothing said")
end)

test.case("on a Peaceful world nobody wakes", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true })
	local h = down_deep(p)
	test.check(h ~= nil, "a hollow")
	local c = test.creature(sleepers()[1]) :: any
	test.move(p, c.position + vector.create(1.2, 0, 0))
	test.wait(2)
	test.same(test.health(p), 20, "not nipped")
	test.same(#world.creatures(test.kind("Woken gloomling")), 0, "still asleep")
end)

test.case("a nest gives its shiny things once", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true })
	local h = down_deep(p)
	test.check(h ~= nil, "a hollow")
	local at: vector? = nil
	for k in (store.get("nests") or {}) :: { [string]: number } do
		local a, b, c = string.match(k, "(-?%d+),(-?%d+),(-?%d+)")
		at = vector.create(tonumber(a) :: number, tonumber(b) :: number, tonumber(c) :: number)
		break
	end
	test.check(at ~= nil, "a nest")
	local nest = at :: vector
	test.move(p, nest + vector.create(1.5, 0, 0.5))
	test.use_block(p, nest)
	local got = 0
	for _, n in world.pockets(p) or {} do
		got += n
	end
	test.check(got > 0, "something in their pockets")
	test.check(string.find(test.shown(p, "hollow") or "", "You found", 1, true) ~= nil, test.shown(p, "hollow") or "")
	test.same(world.block(nest), "Air", "the nest's taken")
	test.same((store.get("nests") :: { [string]: number })[string.format("%d,%d,%d", nest.x, nest.y, nest.z)], nil, "and gone from the list")
end)

test.case("the gloom pearl is a relic, with its story", function()
	local it = world.item("Gloom pearl") :: any
	test.check(it ~= nil and it.by == "gloom-hollow", "an item of the hollow's")
	test.check(type(it.relic) == "string" and #it.relic > 20, "its story")
end)

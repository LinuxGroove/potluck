--!strict
-- Lost Workshops' own tests: `potluck-server --test=lost-workshop`. The
-- Circuits creation's blocks aren't here, so the lever and the old wire
-- aren't put down; a Rust test (`lost_workshops_open_with_circuits`) plays
-- the wire, the lever and the vault opening with Circuits running too.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.26")
local store = require("@potluck/store")

-- the tools creation gives pickaxes their levels; these tests don't run it
world.digging("Moonsilver pickaxe", { hard = 8, level = 5 })

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- a little cave dug in the rock under the island, far from the Green, for
-- a player to stand in, and the workshop that opens near them
local function down_deep(p): any
	local g = world.spot("green") :: vector
	local x, y, z = math.floor(g.x) + 140, -20, math.floor(g.z) - 40
	for dx = -2, 2 do
		for dz = -2, 2 do
			for dy = 0, 2 do
				world.set_block(v(x + dx, y + dy, z + dz), "Air")
			end
			world.set_block(v(x + dx, y - 1, z + dz), "Stone")
		end
	end
	test.move(p, v(x + 0.5, y, z + 0.5))
	for _ = 1, 40 do
		test.wait(1)
		local list = store.get("workshops") :: { any }?
		if list and list[1] and list[1].built then
			return list[1]
		end
	end
	return nil
end

test.case("a workshop opens in the rock near a player deep down, its vault walled in riveted iron", function()
	local p = test.player("Ada")
	local w = down_deep(p)
	test.check(w ~= nil, "a workshop opened")
	local at = w.at :: vector
	-- with Circuits in this world (in the base game's own run of every
	-- creation's tests, say), the old wire runs through the middle
	local circuits = pcall(world.kind, "Copper wire") and pcall(world.kind, "Lever")
	test.check(world.block(at) == "Air" or (circuits and world.block(at) == "Copper wire"), "it's dug: " .. world.block(at))
	test.same(world.block(at - v(0, 1, 0)), "Planks", "on a plank floor")
	test.same(world.block(at + v(6, 1, 0)), "Mossy brick", "in mossy brick walls")
	test.same(world.block(at + v(0, 0, -5)), "Vault door", "the vault door")
	test.same(world.block(at + v(0, 1, -5)), "Vault door", "two blocks high")
	test.same(world.block(at + v(0, 0, -7)), "Vault chest", "its chest inside")
	test.same(world.block(at + v(-3 * w.side, 1, 3)), "Clay pot", "the tinker's pot on the table")
	test.same(world.block(at + v(-3 * w.side, 0, 3)), "Table", "the table")
	for _, d in { v(0, 0, -9), v(2, 0, -7), v(-2, 1, -7), v(0, 2, -7), v(0, -1, -7), v(1, 0, -5) } do
		test.same(world.block(at + d), "Riveted iron", "riveted all around")
	end
	if circuits then
		test.same(world.block(at + v(4 * w.side, 0, 2)), "Lever", "a lever, with circuits")
	else
		test.same(world.block(at + v(4 * w.side, 0, 2)), "Air", "no lever without circuits")
	end
	test.same(w.open, false, "shut")
	test.wait(6)
	test.same(#(store.get("workshops") :: { any }), 1, "only one")
end)

test.case("nothing cuts the vault's iron or its door", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Moonsilver pickaxe"] = 1 } })
	test.hold(p, "Moonsilver pickaxe")
	local x, z = p.position.x + 2, p.position.z
	local y = world.top(x, z) + 1
	local iron, door, stone = v(x, y, z), v(x, y, z + 1), v(x, y, z - 1)
	world.set_block(iron, "Riveted iron")
	world.set_block(door, "Vault door")
	world.set_block(stone, "Stone")
	test.check(test.dig(p, stone), "a moonsilver pickaxe breaks stone")
	test.check(not test.dig(p, iron), "but not riveted iron")
	test.check(not test.dig(p, door), "nor the vault door")
	test.same(world.block(door), "Vault door", "still there")
end)

test.case("the tinker's pot gives its wire and goggles once, and the vault chest its prizes once", function()
	local p = test.player("Ada", { survival = true })
	local w = down_deep(p)
	test.check(w ~= nil, "a workshop")
	local at = w.at :: vector
	local box = at + v(-3 * w.side, 1, 3)
	test.move(p, at + v(-3 * w.side + 0.5, 0, 1.5))
	test.use_block(p, box)
	test.same(world.has(p, "Tinker's goggles"), 1, "the goggles")
	local circuits = pcall(world.kind, "Copper wire")
	test.same(test.shown(p, "workshop"), if circuits then "You found 3 copper wire and tinker's goggles." else "You found tinker's goggles.")
	test.wait(0.5)
	test.use_block(p, box)
	test.same(world.has(p, "Tinker's goggles"), 1, "only once")
	test.same(test.shown(p, "workshop"), "The tinker's pot is empty.")
	-- in through the open door (as if it had been opened)
	local chest = at + v(0, 0, -7)
	test.move(p, at + v(0.5, 0, -5.5))
	local before = 0
	for _, n in world.pockets(p) or {} do
		before += n
	end
	test.use_block(p, chest)
	local after = 0
	for _, n in world.pockets(p) or {} do
		after += n
	end
	test.check(after > before, "something in their pockets")
	test.same(test.shown(p, "workshop"), "The vault's treasure is yours.")
	local card = test.asked(p) :: any
	test.check(card ~= nil and string.find(card.text, "You found", 1, true) == 1, "what's in it")
	test.answer(p, 1)
	test.same((store.get("workshops") :: { any })[1].chest, false, "the chest's empty")
	test.use_block(p, chest)
	test.same(test.shown(p, "workshop"), "An empty chest.")
end)

test.case("creative players can look around but find nothing to take", function()
	local p = test.player("Bo")
	local w = down_deep(p)
	test.check(w ~= nil, "a workshop")
	test.move(p, w.at + v(-3 * w.side + 0.5, 0, 1.5))
	test.use_block(p, w.at + v(-3 * w.side, 1, 3))
	test.same(test.shown(p, "workshop"), "Lost workshops hold prizes for survival.")
	test.same((store.get("workshops") :: { any })[1].box, true, "the box keeps its things")
end)

test.case("the clockwork bird is a relic, and sings three notes", function()
	local it = world.item("Clockwork bird") :: any
	test.check(it ~= nil and it.by == "lost-workshop", "an item of the workshops'")
	test.check(type(it.relic) == "string" and #it.relic > 20, "its story")
	local p = test.player("Ada", { survival = true, carrying = { ["Clockwork bird"] = 1 } })
	test.hold(p, "Clockwork bird")
	test.use_item(p)
	test.wait(1.5)
	test.same(test.heard("tweet"), 3, "three notes")
end)

test.case("tinker's goggles are armor for the head", function()
	local it = world.item("Tinker's goggles") :: any
	test.same(it.kind, "armor")
	test.same(it.slot, "head")
	test.same(it.guard, 1)
end)

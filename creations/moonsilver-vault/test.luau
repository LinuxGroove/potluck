--!strict
-- Moonsilver Vaults' own tests: `potluck-server --test=moonsilver-vault`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.26")
local store = require("@potluck/store")

-- the tools creation gives pickaxes their levels; these tests don't run it
world.digging("Moonsilver pickaxe", { hard = 8, level = 5 })

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- a little cave dug far down in the slate, far from the Green, for a player
-- to stand in, and the vault that opens near them
local function down_deep(p): any
	local g = world.spot("green") :: vector
	local x, y, z = math.floor(g.x) - 130, -96, math.floor(g.z) + 60
	for dx = -2, 2 do
		for dz = -2, 2 do
			for dy = 0, 2 do
				world.set_block(v(x + dx, y + dy, z + dz), "Air")
			end
			world.set_block(v(x + dx, y - 1, z + dz), "Slate")
		end
	end
	test.move(p, v(x + 0.5, y, z + 0.5))
	for _ = 1, 40 do
		test.wait(1)
		local list = store.get("vaults") :: { any }?
		if list and list[1] and list[1].built then
			return list[1]
		end
	end
	return nil
end

-- what a player carries, all told
local function carried(p): number
	local n = 0
	for _, c in world.pockets(p) or {} do
		n += c
	end
	return n
end

test.case("a vault opens far down near a player: a pillared hall of moonstone, veined with moonsilver, sealed at its end", function()
	local p = test.player("Ada")
	local w = down_deep(p)
	test.check(w ~= nil, "a vault opened")
	local at = w.at :: vector
	test.same(world.block(at), "Air", "it's dug")
	test.same(world.block(at - v(0, 1, 0)), "Moonstone", "floored with moonstone")
	test.same(world.block(at + v(3, 2, 0)), "Column", "pillars")
	test.same(world.block(at + v(-5, 3, 2)), "Lantern", "lanterns in the walls")
	test.same(world.block(at + v(0, 0, -8)), "Moon seal", "the seal")
	test.same(world.block(at + v(0, 1, -8)), "Moon seal", "two blocks high")
	test.same(world.block(at + v(0, 0, -10)), "Moonsilver coffer", "the coffer behind it")
	for _, d in { v(0, 0, -12), v(2, 0, -10), v(-2, 1, -10), v(0, 3, -10), v(0, -1, -10), v(1, 0, -8) } do
		test.same(world.block(at + d), "Moonstone", "the sanctum's all moonstone")
	end
	local ore = 0
	for x = -5, 5 do
		for z = -8, 8 do
			for y = 0, 5 do
				if world.block(at + v(x, y, z)) == "Moonsilver ore" then
					ore += 1
				end
			end
		end
	end
	test.check(ore >= 6, "moonsilver in the walls, for sentinels to guard: " .. ore)
	test.same(w.open, false, "sealed")
	test.wait(6)
	test.same(#(store.get("vaults") :: { any }), 1, "only one")
end)

test.case("nothing cuts moonstone or the seal", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Moonsilver pickaxe"] = 1 } })
	test.hold(p, "Moonsilver pickaxe")
	local x, z = p.position.x + 2, p.position.z
	local y = world.top(x, z) + 1
	local stone, seal = v(x, y, z), v(x, y, z + 1)
	world.set_block(stone, "Moonstone")
	world.set_block(seal, "Moon seal")
	test.check(not test.dig(p, stone), "not moonstone")
	test.check(not test.dig(p, seal), "nor the seal")
end)

test.case("a sentinel core opens the seal for good, and the coffer gives the best gear once", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Sentinel core"] = 1 } })
	local w = down_deep(p)
	test.check(w ~= nil, "a vault")
	local at = w.at :: vector
	local seal = at + v(0, 0, -8)
	test.move(p, at + v(0.5, 0, -6.5))
	test.wait(1)
	test.same(test.shown(p, "vault"), "A moonsilver vault. The seal at its end is shut.", "a word on coming in")
	-- nothing in hand
	test.use_block(p, seal)
	test.same(test.shown(p, "vault"), "A round hollow, the size of a sentinel core.")
	test.same(world.block(seal), "Moon seal", "still shut")
	test.hold(p, "Sentinel core")
	test.use_block(p, seal)
	test.same(world.block(seal), "Air", "it rolls away")
	test.same(world.block(seal + v(0, 1, 0)), "Air", "both blocks")
	test.same(world.has(p, "Sentinel core"), 0, "taking the core")
	test.same(test.heard("seal"), 1, "with its sound")
	test.same((store.get("vaults") :: { any })[1].open, true, "kept open")
	local before = carried(p)
	test.move(p, at + v(0.5, 0, -8.5))
	test.use_block(p, at + v(0, 0, -10))
	test.check(carried(p) > before, "the coffer's treasure")
	test.same(test.shown(p, "vault"), "The old stone people's treasure is yours.")
	local card = test.asked(p) :: any
	test.check(card ~= nil and string.find(card.text, "You found", 1, true) == 1, "what's in it")
	test.answer(p, 1)
	test.use_block(p, at + v(0, 0, -10))
	test.same(test.shown(p, "vault"), "An empty coffer.")
end)

test.case("on a Peaceful world, three moonsilver ingots open the seal", function()
	test.danger("peaceful")
	local p = test.player("Ada", { survival = true, carrying = { ["Moonsilver ingot"] = 4 } })
	local w = down_deep(p)
	test.check(w ~= nil, "a vault")
	local seal = w.at + v(0, 0, -8)
	test.move(p, w.at + v(0.5, 0, -6.5))
	test.wait(1)
	test.use_block(p, seal)
	test.same(test.shown(p, "vault"), "It wants three moonsilver ingots, or a sentinel core.")
	test.hold(p, "Moonsilver ingot")
	test.use_block(p, seal)
	test.same(world.block(seal), "Air", "open")
	test.same(world.has(p, "Moonsilver ingot"), 1, "three taken")
end)

test.case("the moonblade hits hardest, the moon crown guards best, and the star chart is a relic", function()
	local blade = world.item("Moonblade") :: any
	test.same(blade.kind, "weapon")
	test.check(blade.power > 5, "harder than a moonsilver sword")
	local crown = world.item("Moon crown") :: any
	test.same(crown.kind, "armor")
	test.same(crown.slot, "head")
	test.check(crown.guard > 3 and crown.warm == true, "better than a moonsilver helmet, and warm")
	local chart = world.item("Star chart") :: any
	test.check(chart ~= nil and chart.by == "moonsilver-vault", "an item of the vaults'")
	test.check(type(chart.relic) == "string" and #chart.relic > 20, "its story")
end)

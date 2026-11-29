--!strict
-- The Deep Kitchen's own tests: `potluck-server --test=deep-kitchen`. The
-- Furnaces aren't here, so the hearth is a brazier and there's no pot; a
-- Rust test (`deep_kitchen_cards_teach_the_cooking_pot`) cooks its dishes
-- with the Furnaces running too.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.27")
local store = require("@potluck/store")

local DISHES = { "Glowcap soup", "Miner's pasty", "Honey carrots", "Feast pie", "Potluck stew" }

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- a little cave dug in the rock under the island, far from the Green, for
-- a player to stand in, and the kitchen that opens near them
local function down_deep(p): any
	local g = world.spot("green") :: vector
	local x, y, z = math.floor(g.x) - 150, -24, math.floor(g.z) + 60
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
		local list = store.get("kitchens") :: { any }?
		if list and list[1] and list[1].built then
			return list[1]
		end
	end
	return nil
end

test.case("a feast hall opens deep underground near a player, with a long table and a shelf of recipes", function()
	local p = test.player("Ada")
	local k = down_deep(p)
	test.check(k ~= nil, "a kitchen opened")
	local at = k.at :: vector
	test.same(world.block(at), "Table", "the long table down the middle")
	test.same(world.block(at + v(4, 0, 0)), "Table", "it's long")
	test.same(world.block(at + v(0, 0, 1)), "Stool", "stools along it")
	test.same(world.block(at + v(0, 1, 0)), "Candle", "candles on it")
	test.same(world.block(at - v(0, 1, 0)), "Planks", "on a plank floor")
	test.same(world.block(at + v(8, 1, 0)), "Sandstone bricks", "in sandstone walls")
	for i = 1, 5 do
		test.same(world.block(at + v(-6 + i * 2, 0, -4)), "Bookshelf", "a recipe shelf")
	end
	-- the Furnaces' cooking pot over its campfire when they're in this
	-- world (as when every base creation's tests share one game), else a brazier
	local hearth = if pcall(world.kind, "Cooking pot") then "Cooking pot" else "Brazier"
	test.same(world.block(at + v(7, 0, 0)), hearth, "the hearth")
	test.same(world.block(at + v(-7, 0, -2)), "Barrel", "the larder")
	test.same(#k.cards, 5, "five cards")
	test.move(p, at + v(0.5, 0, -2.5))
	test.wait(1)
	test.same(test.shown(p, "kitchen"), "A feast hall, buried long ago. Its shelf holds old recipes.")
end)

test.case("each shelf gives its recipe card once, and one may hold the first potluck's menu", function()
	local p = test.player("Ada", { survival = true })
	local k = down_deep(p)
	test.check(k ~= nil, "a kitchen")
	local at = k.at :: vector
	local menu = k.menu
	test.move(p, at + v(0.5, 0, -2.5))
	for i = 1, 5 do
		test.use_block(p, at + v(-6 + i * 2, 0, -4))
		local q = test.asked(p)
		test.check(q ~= nil and string.find(q.text, "recipe card", 1, true) ~= nil, "a card on shelf " .. i)
		test.answer(p, 1)
	end
	for _, dish in DISHES do
		test.same(world.has(p, dish .. " recipe"), 1, "the " .. dish .. " card")
	end
	test.same(world.has(p, "First potluck menu"), if menu > 0 then 1 else 0, "the menu, if this kitchen kept one")
	test.check((world.xp(p)) >= 15, "some XP for them")
	test.use_block(p, at + v(-4, 0, -4))
	test.same(test.shown(p, "kitchen"), "Only crumbs and faded pages now.")
	test.same(world.has(p, DISHES[1] .. " recipe"), 1, "only once")
end)

test.case("breaking a shelf gives its card too", function()
	local p = test.player("Ada", { survival = true })
	local k = down_deep(p)
	test.check(k ~= nil, "a kitchen")
	local at = k.at :: vector
	test.move(p, at + v(0.5, 0, -2.5))
	test.check(test.dig(p, at + v(0, 0, -4)), "the middle shelf broken")
	local cards = 0
	for _, dish in DISHES do
		cards += world.has(p, dish .. " recipe")
	end
	test.same(cards, 1, "its card")
	test.same(world.has(p, "Bookshelf"), 1, "and the bookshelf")
end)

test.case("creative players can look around but take no cards", function()
	local p = test.player("Cy")
	local k = down_deep(p)
	test.check(k ~= nil, "a kitchen")
	local at = k.at :: vector
	test.move(p, at + v(0.5, 0, -2.5))
	test.wait(5.5)
	test.use_block(p, at + v(-4, 0, -4))
	test.same(test.shown(p, "kitchen"), "The recipe shelf holds its cards for survival.")
	test.same((store.get("kitchens") :: { any })[1].cards[1], true, "the shelf keeps its card")
end)

test.case("the dishes are food a cooking pot cooks for a cook with the card", function()
	for _, dish in DISHES do
		local it = world.item(dish)
		test.check(it ~= nil and it.kind == "food" and (it.food or 0) >= 8, dish .. " is food")
		test.check(it ~= nil and it.cook ~= nil and it.card == dish .. " recipe", dish .. " cooks with its card")
	end
	local stew = world.item("Potluck stew") :: any
	test.same(stew.makes, 6, "potluck stew feeds a crowd")
	test.same(stew.cook.Glowcap, 1, "with a glowcap in it")
end)

test.case("a card read in hand says what its dish takes", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Glowcap soup recipe"] = 1 } })
	test.hold(p, "Glowcap soup recipe")
	test.use_item(p, v(0, 1, 0))
	local q = test.asked(p)
	test.check(q ~= nil and q.title == "Glowcap soup", "the card")
	test.check(q ~= nil and string.find(q.text, "2 Glowcap", 1, true) ~= nil and string.find(q.text, "1 Milk bucket", 1, true) ~= nil, q and q.text or "")
end)

test.case("the first potluck menu is a relic, with its story", function()
	local it = world.item("First potluck menu") :: any
	test.check(it ~= nil and it.by == "deep-kitchen", "an item of the kitchen's")
	test.check(type(it.relic) == "string" and string.find(it.relic, "stew", 1, true) ~= nil, "its story")
end)

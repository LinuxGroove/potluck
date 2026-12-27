--!strict
-- Workbench: crafting for survival, on a grid. Use any table (Interact while
-- aiming at it) and lay things out on its 3 by 3 squares; what they make
-- shows beside it, and taking it takes what was laid out from your pockets
-- and gives you what you made (world.has, world.take, world.give). The
-- backpack has a 2 by 2 grid of its own, for what fits in it. A recipe with
-- a `shape` is laid out as drawn (letters from its `key`, mirrored works
-- too); one without takes what its `want` says, in any squares. The game
-- draws the grid and matches the squares (world.recipes); this creation says
-- what each recipe is and does the taking and giving.
-- Every recipe is in RECIPES below, so a remix can add its own, change the
-- prices, or craft at a different block. Things other creations make with
-- a recipe of their own ([items.*], world.item) are on the grid too.

local world = require("@potluck/world@0.42")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.1")
local sound = require("@potluck/sound@0.1")

local knobs = tweak {
	generous = { 1, min = 1, max = 3, label = "Makes this many times as much", order = 1 },
	hint = { true, label = "Say so near a table", order = 2 },
}

local BENCH = "Table" -- the block you craft at

-- A recipe: what it takes, what it makes and how many, and the layout it's
-- made in (a `shape` of rows with a `key`), if it has one. A cut (stairs,
-- slabs and walls) takes exactly the block it's cut from. One that's
-- `shown` by something is listed only to players carrying some of it.
type Recipe = { want: { [string]: number }, give: string, n: number, cut: boolean?, shown: string?, shape: { string }?, key: { [string]: string }?, hand: boolean? }

-- Kinds of thing, each with its recipes. A question has eight choices at
-- most, so a longer list comes in pages, seven to a page and More. Tools,
-- swords and the anvil do their work through the Tools creation, hoes
-- through Farming, armor through the Armor creation, bows and the rest
-- through Bows, slings and spears, and a basket fills up into a balloon
-- through the Hot air balloon creation.
local KINDS = { "Building", "Home and lights", "Garden and farm", "Tools", "Weapons and armor", "Travel", "Circuits" }
local RECIPES: { [string]: { Recipe } } = {
	Building = {
		{ want = { ["Oak log"] = 1 }, give = "Planks", n = 4 },
		{ want = { ["Birch log"] = 1 }, give = "Birch planks", n = 4 },
		{ want = { ["Pine log"] = 1 }, give = "Pine planks", n = 4 },
		{ want = { ["Maple log"] = 1 }, give = "Maple planks", n = 4 },
		{ want = { ["Willow log"] = 1 }, give = "Willow planks", n = 4 },
		{ want = { ["Palm log"] = 1 }, give = "Palm planks", n = 4 },
		{ want = { ["Redwood log"] = 1 }, give = "Redwood planks", n = 4 },
		{ want = { ["Mahogany log"] = 1 }, give = "Mahogany planks", n = 4 },
		{ want = { ["Cypress log"] = 1 }, give = "Cypress planks", n = 4 },
		{ want = { ["Plum log"] = 1 }, give = "Plum planks", n = 4 },
		-- the Long Dusk's copper-leaved trees
		{ want = { ["Duskwood log"] = 1 }, give = "Duskwood planks", n = 4 },
		{ want = { Sand = 4 }, give = "Sandstone", n = 1 },
		{ want = { Stone = 4 }, give = "Mossy brick", n = 4 },
		-- cobblestone is for building: it is made from stone, not mined
		{ want = { Stone = 1 }, give = "Cobblestone", n = 1 },
		-- Cave Crawlers' silk, spun
		{ want = { Silk = 4 }, give = "Cream wool", n = 1 },
		-- the Brickworks creation's, when it's in the world
		{ want = { Cobblestone = 8 }, give = "Kiln", n = 1 },
		-- the furnace creation's
		{ want = { Cobblestone = 8 }, give = "Furnace", n = 1 },
		-- the circuits creation's: it opens when powered
		{ want = { ["Copper ingot"] = 2 }, give = "Copper gate", n = 1 },
		-- the tools creation's: it makes iron and moonsilver tools and
		-- mends worn ones
		{ want = { ["Iron ingot"] = 5, Stone = 2 }, give = "Anvil", n = 1 },
	},
	["Home and lights"] = {
		{ want = { Planks = 4 }, give = "Table", n = 1 },
		-- the Long Dusk creation's: sunstone's light in a duskwood frame
		{ want = { Sunstone = 1, ["Duskwood planks"] = 2 }, give = "Sun lamp", n = 2, shown = "Sunstone" },
		{ want = { Planks = 2 }, give = "Stool", n = 1 },
		{ want = { Planks = 6 }, give = "Barrel", n = 1 },
		-- eight planks around a hole, as a chest is made; two side by side
		-- are a double chest (the Storage creation)
		{ want = { Planks = 8 }, give = "Chest", n = 1 },
		{ want = { Planks = 4 }, give = "Crate", n = 1 },
		{ want = { Planks = 6 }, give = "Bookshelf", n = 1 },
		-- cooks pies and stews over a fire (Furnaces and campfires)
		{ want = { ["Iron ingot"] = 3 }, give = "Cooking pot", n = 1 },
		-- puts charms on tools and weapons for XP (the Charms creation)
		{ want = { ["Gold ingot"] = 2, Crystal = 1, Planks = 4 }, give = "Charm table", n = 1 },
		{ want = { Coal = 1, Stick = 1 }, give = "Torch", n = 4 },
		-- beeswax from honey
		{ want = { Honey = 1 }, give = "Candle", n = 2 },
		{ want = { Glass = 1, Cobblestone = 2 }, give = "Lantern", n = 1 },
		{ want = { Cobblestone = 4, ["Oak log"] = 1 }, give = "Brazier", n = 1 },
		{ want = { Candle = 1, ["Cream wool"] = 1 }, give = "Paper lantern", n = 2 },
		-- puts down your home (the Hearths creation)
		{ want = { Cobblestone = 4, Coal = 2, ["Gold ingot"] = 1 }, give = "Hearthstone", n = 1 },
		-- stones for gates you build and light (the Gates creation)
		{ want = { ["Stone bricks"] = 4, Ember = 1 }, give = "Rift stone", n = 4 },
		{ want = { ["Stone bricks"] = 4, Crystal = 1 }, give = "Glyph stone", n = 4 },
		{ want = { ["Stone bricks"] = 4, ["Copper ingot"] = 1 }, give = "Voxel stone", n = 4 },
		{ want = { Planks = 3, Coal = 1 }, give = "Campfire", n = 1 },
	},
	["Garden and farm"] = {
		{ want = { Dirt = 3 }, give = "Clay pot", n = 1 },
		-- nine grain bind into a hay bale, and a bale threshes back to nine
		{ want = { Grain = 9 }, give = "Hay", n = 1 },
		{ want = { Hay = 1 }, give = "Grain", n = 9 },
		-- ripe wheat gives grain: ground into flour, then bread
		{ want = { Grain = 1 }, give = "Flour", n = 1 },
		{ want = { Flour = 3 }, give = "Bread", n = 1 },
		{ want = { Dirt = 4 }, give = "Farmland", n = 4 },
		-- tills a patch at a time (the farming creation)
		{ want = { Planks = 2, Stick = 2 }, give = "Wooden hoe", n = 1 },
		{ want = { Stone = 2, Stick = 2 }, give = "Stone hoe", n = 1 },
		{ want = { ["Copper ingot"] = 2, Stick = 2 }, give = "Copper hoe", n = 1 },
		-- waters crops, and reaps them (farming too)
		{ want = { ["Copper ingot"] = 3 }, give = "Watering can", n = 1 },
		{ want = { ["Copper ingot"] = 2, Stick = 1 }, give = "Sickle", n = 1 },
		-- bees fill it with honey (the Bees creation)
		{ want = { Planks = 4, Hay = 2 }, give = "Beehive", n = 1 },
	},
	Tools = {
		-- handles for every tool
		{ want = { Planks = 2 }, give = "Stick", n = 4 },
		{ want = { Planks = 3, Stick = 2 }, give = "Wooden pickaxe", n = 1 },
		{ want = { Planks = 3, Stick = 2 }, give = "Wooden axe", n = 1 },
		{ want = { Planks = 1, Stick = 2 }, give = "Wooden shovel", n = 1 },
		{ want = { Stone = 3, Stick = 2 }, give = "Stone pickaxe", n = 1 },
		{ want = { Stone = 3, Stick = 2 }, give = "Stone axe", n = 1 },
		{ want = { Stone = 1, Stick = 2 }, give = "Stone shovel", n = 1 },
		-- copper ones here; iron and moonsilver at an anvil
		{ want = { ["Copper ingot"] = 3, Stick = 2 }, give = "Copper pickaxe", n = 1 },
		{ want = { ["Copper ingot"] = 3, Stick = 2 }, give = "Copper axe", n = 1 },
		{ want = { ["Copper ingot"] = 1, Stick = 2 }, give = "Copper shovel", n = 1 },
		-- shears and a hammer (the Tools creation), a bucket and a rod
		-- (Buckets and fishing)
		{ want = { ["Iron ingot"] = 2 }, give = "Shears", n = 1 },
		{ want = { ["Iron ingot"] = 3, Stick = 2 }, give = "Hammer", n = 1 },
		{ want = { ["Iron ingot"] = 3 }, give = "Bucket", n = 1 },
		{ want = { Stick = 3, ["Cream wool"] = 2 }, give = "Fishing rod", n = 1 },
		{ want = { Stick = 3, Silk = 2 }, give = "Fishing rod", n = 1 },
		-- lights fires (the fire creation)
		{ want = { Flint = 1, ["Iron ingot"] = 1 }, give = "Flint and steel", n = 1 },
	},
	["Weapons and armor"] = {
		{ want = { Planks = 1, Stick = 1 }, give = "Wooden sword", n = 1 },
		{ want = { Stone = 2, Stick = 1 }, give = "Stone sword", n = 1 },
		{ want = { ["Copper ingot"] = 2, Stick = 1 }, give = "Copper sword", n = 1 },
		-- shot and thrown (the Bows, slings and spears creation)
		{ want = { Stick = 3, ["Cream wool"] = 2 }, give = "Bow", n = 1 },
		-- silk strings a bow better than wool (Cave Crawlers leave it)
		{ want = { Stick = 3, Silk = 2 }, give = "Bow", n = 1 },
		{ want = { Flint = 1, Stick = 1 }, give = "Arrow", n = 4 },
		{ want = { Flint = 1, Stick = 1, Feather = 1 }, give = "Arrow", n = 8 },
		-- boar bristles fletch them as well as a feather
		{ want = { Flint = 1, Stick = 1, Bristles = 1 }, give = "Arrow", n = 8 },
		{ want = { ["Cream wool"] = 3 }, give = "Sling", n = 1 },
		{ want = { Flint = 1, Stick = 3 }, give = "Spear", n = 1 },
		{ want = { Planks = 6, ["Iron ingot"] = 1 }, give = "Shield", n = 1 },
		-- wool and copper armor here; iron and moonsilver at an anvil
		{ want = { ["Cream wool"] = 5 }, give = "Wool cap", n = 1 },
		{ want = { ["Cream wool"] = 8 }, give = "Wool coat", n = 1 },
		{ want = { ["Cream wool"] = 7 }, give = "Wool leggings", n = 1 },
		{ want = { ["Cream wool"] = 4 }, give = "Wool boots", n = 1 },
		-- leather from Bramble Boars
		{ want = { Leather = 5 }, give = "Leather cap", n = 1 },
		{ want = { Leather = 8 }, give = "Leather coat", n = 1 },
		{ want = { Leather = 7 }, give = "Leather leggings", n = 1 },
		{ want = { Leather = 4 }, give = "Leather boots", n = 1 },
		{ want = { ["Copper ingot"] = 5 }, give = "Copper helmet", n = 1 },
		{ want = { ["Copper ingot"] = 8 }, give = "Copper coat", n = 1 },
		{ want = { ["Copper ingot"] = 7 }, give = "Copper leggings", n = 1 },
		{ want = { ["Copper ingot"] = 4 }, give = "Copper boots", n = 1 },
	},
	-- put down, a basket fills up into a hot air balloon (the balloon
	-- creation); rails and carts are the rails creation's
	Travel = {
		{ want = { ["Cream wool"] = 6, Planks = 4, Lantern = 1 }, give = "Balloon basket", n = 1 },
		{ want = { ["Iron ingot"] = 6, Planks = 1 }, give = "Rail", n = 16 },
		{ want = { ["Gold ingot"] = 6, ["Copper wire"] = 1 }, give = "Powered rail", n = 6 },
		{ want = { ["Iron ingot"] = 5 }, give = "Cart", n = 1 },
		-- the Long Dusk creation's: a mirror that goes there and back
		{ want = { Glass = 4, ["Gold ingot"] = 2, Crystal = 2 }, give = "Dusk mirror", n = 1 },
	},
	-- the circuits creation's parts and machines, and storage's dispensers
	-- and chutes
	Circuits = {
		{ want = { ["Copper ingot"] = 1 }, give = "Copper wire", n = 8 },
		{ want = { Cobblestone = 1, Planks = 1 }, give = "Lever", n = 1 },
		{ want = { Planks = 1 }, give = "Button", n = 1 },
		{ want = { Planks = 2 }, give = "Pressure plate", n = 1 },
		{ want = { Glass = 1, Crystal = 1, Planks = 2 }, give = "Daylight sensor", n = 1 },
		{ want = { ["Copper wire"] = 1, Torch = 1, Stone = 1 }, give = "Inverter", n = 1 },
		{ want = { ["Copper wire"] = 1, Torch = 2, Stone = 2 }, give = "Delay", n = 1 },
		{ want = { ["Copper ingot"] = 1, Glass = 1, Coal = 1 }, give = "Copper lamp", n = 1 },
		{ want = { Planks = 3, Cobblestone = 4, ["Iron ingot"] = 1, ["Copper wire"] = 1 }, give = "Piston", n = 1 },
		{ want = { Planks = 3, Cobblestone = 4, ["Iron ingot"] = 1, ["Copper wire"] = 1 }, give = "Up piston", n = 1 },
		{ want = { Planks = 8, ["Copper wire"] = 1 }, give = "Note block", n = 1 },
		{ want = { Cobblestone = 7, ["Copper wire"] = 1 }, give = "Dispenser", n = 1 },
		{ want = { ["Iron ingot"] = 5, Crate = 1 }, give = "Chute", n = 1 },
		{ want = { ["Copper wire"] = 2, ["Copper ingot"] = 1 }, give = "Grid tap", n = 1 },
		-- the power creation's generators, cable, lamps and meter
		{ want = { ["Copper ingot"] = 2, Planks = 1 }, give = "Power cable", n = 6 },
		{ want = { Stone = 8, ["Copper ingot"] = 6 }, give = "Pity generator", n = 1 },
		{ want = { ["Iron ingot"] = 1, Glass = 1, Torch = 1 }, give = "Street lamp", n = 1 },
		{ want = { ["Copper ingot"] = 2, Glass = 1, ["Iron ingot"] = 1 }, give = "Power meter", n = 1 },
		{ want = { Stone = 12, ["Copper ingot"] = 10, ["Iron ingot"] = 2 }, give = "Basic generator", n = 1 },
		{ want = { Stone = 16, ["Copper ingot"] = 12, ["Iron ingot"] = 8, Glass = 2 }, give = "Intermediate generator", n = 1 },
		{ want = { Stone = 24, ["Copper ingot"] = 12, ["Iron ingot"] = 16, Glass = 4, Crystal = 1 }, give = "Superior generator", n = 1 },
		{ want = { Stone = 2, ["Iron ingot"] = 1 }, give = "Chimney", n = 2 },
		{ want = { ["Copper ingot"] = 4, ["Iron ingot"] = 2, Coal = 2 }, give = "Battery", n = 1 },
		{ want = { ["Iron ingot"] = 2, ["Copper ingot"] = 1 }, give = "Breaker", n = 1 },
		{ want = { ["Iron ingot"] = 1, Glass = 2, ["Copper ingot"] = 1 }, give = "Solar panel", n = 1 },
		{ want = { ["Iron ingot"] = 2, ["Copper ingot"] = 2, Glass = 1 }, give = "Tracker mast", n = 1 },
		{ want = { ["Iron ingot"] = 1, Glass = 2, Torch = 1 }, give = "Wall lantern", n = 2 },
		{ want = { ["Iron ingot"] = 2, Glass = 2, ["Copper ingot"] = 1, Torch = 2 }, give = "Floodlight", n = 1 },
		{ want = { Glass = 2, ["Copper ingot"] = 1, ["Red dye"] = 1 }, give = "Red neon tube", n = 2 },
		{ want = { Glass = 2, ["Copper ingot"] = 1, ["Green dye"] = 1 }, give = "Green neon tube", n = 2 },
		{ want = { Glass = 2, ["Copper ingot"] = 1, ["Blue dye"] = 1 }, give = "Blue neon tube", n = 2 },
		{ want = { Glass = 2, ["Copper ingot"] = 2, ["Pink dye"] = 1 }, give = "Grow lamp", n = 1 },
		{ want = { ["Iron ingot"] = 3, ["Copper ingot"] = 2, Stone = 4 }, give = "Heater", n = 1 },
		{ want = { Stone = 8, ["Iron ingot"] = 2, ["Copper ingot"] = 4 }, give = "Electric furnace", n = 1 },
		{ want = { ["Iron ingot"] = 12, ["Copper ingot"] = 8, Glass = 6, Crystal = 2 }, give = "Beacon tower", n = 1 },
		{ want = { Stone = 16, ["Iron ingot"] = 8, ["Copper ingot"] = 6 }, give = "Rock crusher", n = 1 },
		{ want = { Stone = 16, ["Iron ingot"] = 12, ["Copper ingot"] = 10, Crystal = 1 }, give = "Arc furnace", n = 1 },
		{ want = { ["Iron ingot"] = 3, ["Copper ingot"] = 1, Planks = 4 }, give = "Powered door", n = 1 },
		{ want = { ["Iron ingot"] = 4, ["Copper ingot"] = 3, Stone = 2 }, give = "Lift pad", n = 2 },
		{ want = { ["Iron ingot"] = 4, ["Copper ingot"] = 2, Stone = 4, Glass = 2 }, give = "Pump", n = 1 },
		{ want = { ["Iron ingot"] = 24, ["Copper ingot"] = 12, Crystal = 2 }, give = "Quarry drill", n = 1 },
		{ want = { Glass = 24, ["Iron ingot"] = 6, ["Copper ingot"] = 8, Crystal = 2 }, give = "Greenhouse array", n = 1 },
		{ want = { ["Copper ingot"] = 8, Crystal = 6, Glass = 4 }, give = "Teleport pad", n = 2 },
		{ want = { ["Iron ingot"] = 2, ["Copper ingot"] = 1, Glass = 3 }, give = "Sprinkler", n = 1 },
	},
}

-- Blocks that cut into stairs and slabs, with the word their shapes are
-- named by, and whether they make walls too (stone does, wood doesn't).
-- Six make four stairs, three make six slabs, six make six walls, and two
-- slabs make the block again. They're with Building, but only those of
-- blocks you carry are listed, since there are so many.
local CUTS: { { string } } = {
	{ "Stone", "Stone", "wall" }, { "Cobblestone", "Cobblestone", "wall" }, { "Mossy brick", "Mossy brick", "wall" },
	{ "Sandstone", "Sandstone", "wall" }, { "Sandstone bricks", "Sandstone brick", "wall" }, { "Slate", "Slate", "wall" },
	{ "Stone bricks", "Stone brick", "wall" }, { "Smooth stone", "Smooth stone", "wall" }, { "Granite", "Granite", "wall" },
	{ "Polished granite", "Polished granite", "wall" }, { "Marble", "Marble", "wall" }, { "Marble bricks", "Marble brick", "wall" },
	{ "Basalt", "Basalt", "wall" }, { "Polished basalt", "Polished basalt", "wall" }, { "Red sandstone", "Red sandstone", "wall" },
	{ "Planks", "Oak" }, { "Birch planks", "Birch" }, { "Pine planks", "Pine" }, { "Maple planks", "Maple" },
	{ "Willow planks", "Willow" }, { "Palm planks", "Palm" }, { "Redwood planks", "Redwood" },
	{ "Mahogany planks", "Mahogany" }, { "Cypress planks", "Cypress" }, { "Plum planks", "Plum" },
	{ "Hay", "Hay" }, { "Terracotta", "Terracotta" },
	{ "Mud bricks", "Mud brick", "wall" }, { "Slate bricks", "Slate brick", "wall" }, { "Polished slate", "Polished slate", "wall" },
	{ "Smooth sandstone", "Smooth sandstone", "wall" }, { "Basalt bricks", "Basalt brick", "wall" },
	{ "Snow bricks", "Snow brick", "wall" }, { "Mossy cobblestone", "Mossy cobblestone", "wall" },
	{ "Duskstone", "Duskstone", "wall" }, { "Duskstone bricks", "Duskstone brick", "wall" }, { "Duskwood planks", "Duskwood" },
}

-- Dressed stone: four of a rock make four of its bricks or its polished
-- face, listed for those carrying the rock. Mud bricks take a little hay to
-- bind them, and cobblestone grows mossy with vines or hanging moss.
for _, d in {
	{ "Stone", "Stone bricks" }, { "Stone", "Smooth stone" }, { "Sandstone", "Sandstone bricks" },
	{ "Sandstone", "Smooth sandstone" }, { "Granite", "Polished granite" }, { "Marble", "Marble bricks" },
	{ "Basalt", "Polished basalt" }, { "Basalt", "Basalt bricks" }, { "Slate", "Slate bricks" },
	{ "Slate", "Polished slate" }, { "Snow", "Snow bricks" }, { "Red sand", "Red sandstone" },
	{ "Duskstone", "Duskstone bricks" },
} do
	table.insert(RECIPES.Building, { want = { [d[1]] = 4 }, give = d[2], n = 4, shown = d[1] })
end
table.insert(RECIPES.Building, { want = { Mud = 4, Hay = 1 }, give = "Mud bricks", n = 4, shown = "Mud" })
table.insert(RECIPES.Building, { want = { Cobblestone = 4, Vines = 1 }, give = "Mossy cobblestone", n = 4, shown = "Vines" })
table.insert(RECIPES.Building, { want = { Cobblestone = 4, ["Hanging moss"] = 1 }, give = "Mossy cobblestone", n = 4, shown = "Hanging moss" })
for _, c in CUTS do
	local block, stem = c[1], c[2]
	local building = RECIPES.Building
	table.insert(building, { want = { [block] = 6 }, give = stem .. " stairs", n = 4, cut = true })
	table.insert(building, { want = { [block] = 3 }, give = stem .. " slab", n = 6, cut = true })
	if c[3] then
		table.insert(building, { want = { [block] = 6 }, give = stem .. " wall", n = 6, cut = true })
	end
	table.insert(building, { want = { [stem .. " slab"] = 2 }, give = block, n = 1, cut = true })
end

-- Every wood's door and trapdoor, from its own planks, listed for those
-- carrying them: doors open and shut with Interact, and villagers open
-- them as they go in and out.
local HOME = RECIPES["Home and lights"]
for _, w in { { "Planks", "Oak" }, { "Birch planks", "Birch" }, { "Pine planks", "Pine" }, { "Maple planks", "Maple" }, { "Willow planks", "Willow" }, { "Palm planks", "Palm" }, { "Redwood planks", "Redwood" },
	{ "Mahogany planks", "Mahogany" }, { "Cypress planks", "Cypress" }, { "Plum planks", "Plum" },
	{ "Duskwood planks", "Duskwood" } } do
	table.insert(HOME, { want = { [w[1]] = 6 }, give = w[2] .. " door", n = 3, cut = true })
	table.insert(HOME, { want = { [w[1]] = 6 }, give = w[2] .. " trapdoor", n = 2, cut = true })
end

-- Every wood's fence and fence gate, from its own planks (oak's are plain
-- Fence and Fence gate). Gates open and shut with Interact, and swing
-- away from whoever put them down; nothing steps up over either.
local GARDEN = RECIPES["Garden and farm"]
for _, w in { { "Planks", "" }, { "Birch planks", "Birch " }, { "Pine planks", "Pine " }, { "Maple planks", "Maple " }, { "Willow planks", "Willow " }, { "Palm planks", "Palm " }, { "Redwood planks", "Redwood " },
	{ "Mahogany planks", "Mahogany " }, { "Cypress planks", "Cypress " }, { "Plum planks", "Plum " },
	{ "Duskwood planks", "Duskwood " } } do
	local fence = if w[2] == "" then "Fence" else w[2] .. "fence"
	local gate = if w[2] == "" then "Fence gate" else w[2] .. "fence gate"
	table.insert(GARDEN, { want = { [w[1]] = 3 }, give = fence, n = 2, cut = true })
	table.insert(GARDEN, { want = { [w[1]] = 4 }, give = gate, n = 1, cut = true })
end

-- Ladders climb (move or jump to go up, crouch to hold on), panes and bars
-- join up into a window or a grille
table.insert(HOME, { want = { Planks = 3 }, give = "Ladder", n = 3 })
-- Signs to write on, and things to hold things: a pot for a plant, a frame
-- and a shelf for anything carried
table.insert(HOME, { want = { Planks = 6 }, give = "Sign", n = 3 })
table.insert(HOME, { want = { Terracotta = 1 }, give = "Flower pot", n = 1 })
table.insert(HOME, { want = { Planks = 4, Leather = 1 }, give = "Item frame", n = 1 })
table.insert(HOME, { want = { Planks = 4 }, give = "Shelf", n = 2 })
table.insert(RECIPES.Building, { want = { Glass = 3 }, give = "Glass pane", n = 8 })
table.insert(RECIPES.Building, { want = { ["Iron ingot"] = 3 }, give = "Iron bars", n = 8 })

-- A bed in each color of wool, from three of it and any planks, listed
-- for those carrying that wool. Sleeping in one at night (once everyone
-- does) brings the morning, and you wake there.
local COLORS = {
	"White", "Light gray", "Gray", "Black", "Brown", "Red", "Orange", "Yellow",
	"Lime", "Green", "Cyan", "Light blue", "Blue", "Purple", "Magenta", "Pink",
}
for _, color in COLORS do
	local wool = if color == "White" then "Cream wool" else color .. " wool"
	table.insert(HOME, { want = { [wool] = 3, Planks = 3 }, give = color .. " bed", n = 1, shown = wool })
end

-- Dyes, crushed from flowers and the like or mixed from other dyes, and
-- what they color: wool, plaster (sand and gravel) and rugs (from wool).
-- Each is listed only for those carrying what it's made from, so the lists
-- stay short.
local BUILDING = RECIPES.Building
local function wool_of(color: string): string
	return if color == "White" then "Cream wool" else color .. " wool"
end
for _, d in {
	{ "White flower", "White" }, { "Brown mushroom", "Brown" }, { "Red flower", "Red" }, { "Red mushroom", "Red" },
	{ "Orange flower", "Orange" }, { "Yellow flower", "Yellow" }, { "Clover", "Lime" }, { "Cactus", "Green" },
	{ "Fern", "Green" }, { "Blue flower", "Blue" }, { "Violet flower", "Purple" }, { "Lavender", "Purple" },
	{ "Heather", "Magenta" }, { "Pink flower", "Pink" }, { "Coal", "Black" }, { "Charcoal", "Black" },
	{ "Orchid", "Magenta" }, { "Bluebells", "Light blue" }, { "Fallen petals", "Pink" }, { "Pink coral branch", "Pink" },
	{ "Orange coral branch", "Orange" }, { "Purple coral branch", "Purple" }, { "Yellow coral branch", "Yellow" },
} do
	table.insert(BUILDING, { want = { [d[1]] = 1 }, give = d[2] .. " dye", n = 2, shown = d[1] })
end
for _, mix in {
	{ "Black", "White", "Gray" }, { "Gray", "White", "Light gray" }, { "Red", "Yellow", "Orange" }, { "Green", "White", "Lime" },
	{ "Blue", "Green", "Cyan" }, { "Blue", "White", "Light blue" }, { "Red", "Blue", "Purple" }, { "Purple", "Pink", "Magenta" },
	{ "Red", "White", "Pink" },
} do
	table.insert(BUILDING, { want = { [mix[1] .. " dye"] = 1, [mix[2] .. " dye"] = 1 }, give = mix[3] .. " dye", n = 2, shown = mix[1] .. " dye" })
end
for _, color in COLORS do
	local dye = color .. " dye"
	if color ~= "White" then
		table.insert(BUILDING, { want = { ["Cream wool"] = 1, [dye] = 1 }, give = color .. " wool", n = 1, shown = dye })
	end
	table.insert(BUILDING, { want = { Sand = 4, Gravel = 4, [dye] = 1 }, give = color .. " plaster", n = 8, shown = dye })
	table.insert(HOME, { want = { [wool_of(color)] = 2 }, give = color .. " rug", n = 3, shown = wool_of(color) })
	-- stained glass, glazed tiles (terracotta fired with a glaze) and
	-- candles in every color
	table.insert(BUILDING, { want = { Glass = 8, [dye] = 1 }, give = color .. " stained glass", n = 8, shown = dye })
	table.insert(BUILDING, { want = { ["Glass pane"] = 8, [dye] = 1 }, give = color .. " stained glass pane", n = 8, shown = dye })
	table.insert(BUILDING, { want = { [color .. " stained glass"] = 3 }, give = color .. " stained glass pane", n = 8, shown = color .. " stained glass" })
	-- concrete (cobblestone and sand set hard) and terracotta fired in a color
	table.insert(BUILDING, { want = { Cobblestone = 4, Sand = 4, [dye] = 1 }, give = color .. " concrete", n = 8, shown = dye })
	table.insert(BUILDING, { want = { Terracotta = 8, [dye] = 1 }, give = color .. " terracotta", n = 8, shown = dye })
	table.insert(HOME, { want = { [wool_of(color)] = 6, Planks = 1 }, give = color .. " banner", n = 1, shown = wool_of(color) })
	table.insert(BUILDING, { want = { Terracotta = 4, [dye] = 1 }, give = color .. " glazed tile", n = 4, shown = dye })
	table.insert(HOME, { want = { Candle = 2, [dye] = 1 }, give = color .. " candle", n = 2, shown = dye })
end

-- Where each recipe is laid out on the grid. A recipe with no shape of its
-- own gets one here: tools as a head on sticks, armor, stairs and doors as
-- they're drawn in the games they came from, glass and terracotta round a
-- dye, and one thing alone in the smallest block that holds that many. What
-- takes several things (most machines) has no shape: put them anywhere.
-- Every shape has exactly as many squares of each thing as the recipe takes.
local function squares(rows: { string }, key: { [string]: string }): { [string]: number }
	local have: { [string]: number } = {}
	for _, row in rows do
		for i = 1, #row do
			local ch = string.sub(row, i, i)
			if ch ~= " " then
				local name = key[ch]
				have[name] = (have[name] or 0) + 1
			end
		end
	end
	return have
end

local function fits(r: Recipe, rows: { string }, key: { [string]: string }): boolean
	local have = squares(rows, key)
	for name, n in r.want do
		if have[name] ~= n then
			return false
		end
	end
	for name, n in have do
		if r.want[name] ~= n then
			return false
		end
	end
	return true
end

-- one thing alone, by how many: the shape of a pile of it
local PILES: { { string } } = {
	{ "X" }, { "X", "X" }, { "XXX" }, { "XX", "XX" }, { "XXX", "XX " }, { "XXX", "XXX" }, { "XXX", "XXX", "X  " },
	{ "XXX", "X X", "XXX" }, { "XXX", "XXX", "XXX" },
}
-- other shapes for a pile of the same thing, for recipes that would
-- otherwise be laid out the same as another (four stone make bricks, a
-- smooth face or mossy brick)
local PILE_ALTS: { { { string } } } = {
	[4] = { { " X ", "X X", " X " }, { "XX ", " XX" } },
	[2] = { { "XX" }, { "X ", " X" } },
	[3] = { { "X", "X", "X" }, { "X ", "XX" } },
}
-- the recipes laid out so far, by what they look like on the grid, so no
-- two different things share a layout
local taken: { [string]: string } = {}
local function signature(rows: { string }, key: { [string]: string }): string
	local parts = {}
	for _, row in rows do
		local line = ""
		for i = 1, #row do
			local ch = string.sub(row, i, i)
			line ..= if ch == " " then " " else key[ch] or "?"
			line ..= ","
		end
		table.insert(parts, (string.gsub(line, "^%s+", "")))
	end
	return table.concat(parts, "/")
end
-- what a head makes with sticks: pickaxes, axes, shovels, hoes, swords
local HEADS: { [string]: { { any } } } = {
	pickaxe = { { 3, 2, { "XXX", " S ", " S " } } },
	axe = { { 3, 2, { "XX ", "XS ", " S " } } },
	shovel = { { 1, 2, { "X", "S", "S" } } },
	hoe = { { 2, 2, { "XX", " S", " S" } } },
	sword = { { 1, 1, { "X", "S" } }, { 2, 1, { "X", "X", "S" } } },
}
-- by the end of a name: what it's drawn as, from the one thing it takes
local WORN: { [string]: { string } } = {
	cap = { "XXX", "X X" }, helmet = { "XXX", "X X" }, coat = { "X X", "XXX", "XXX" },
	leggings = { "XXX", "X X", "X X" }, boots = { "X X", "X X" },
}
local CUT_SHAPES: { [string]: { string } } = {
	stairs = { "X  ", "XX ", "XXX" }, slab = { "XXX" }, wall = { "XXX", "XXX" },
}
-- things with a layout of their own, by name: its rows and the one thing
-- ("P", any planks) or a named thing each other letter is
local OWN: { [string]: { rows: { string }, key: { [string]: string } } } = {
	Table = { rows = { "PP", "PP" }, key = { P = "Planks" } },
	Stool = { rows = { "P ", " P" }, key = { P = "Planks" } },
	Barrel = { rows = { "P P", "P P", "P P" }, key = { P = "Planks" } },
	Crate = { rows = { "P P", "   ", "P P" }, key = { P = "Planks" } },
	Bookshelf = { rows = { "PPP", "   ", "PPP" }, key = { P = "Planks" } },
	Ladder = { rows = { "P", "P", "P" }, key = { P = "Planks" } },
	Sign = { rows = { "PPP", "PP ", " P " }, key = { P = "Planks" } },
	Shelf = { rows = { "PP", "  ", "PP" }, key = { P = "Planks" } },
	["Item frame"] = { rows = { " P ", "PLP", " P " }, key = { P = "Planks", L = "Leather" } },
	["Pressure plate"] = { rows = { "PP" }, key = { P = "Planks" } },
	Button = { rows = { "P" }, key = { P = "Planks" } },
	Stick = { rows = { "P", "P" }, key = { P = "Planks" } },
	["Evensteel pickaxe"] = { rows = { "XXX", " P ", " P " }, key = { X = "Evensteel ingot", P = "Duskwood planks" } },
	["Evensteel axe"] = { rows = { "XX ", "XP ", " P " }, key = { X = "Evensteel ingot", P = "Duskwood planks" } },
	["Evensteel leggings"] = { rows = { "XXX", "XSX", "X S" }, key = { X = "Evensteel ingot", S = "Hush silk" } },
	["Evensteel boots"] = { rows = { "X X", "S X" }, key = { X = "Evensteel ingot", S = "Hush silk" } },
	Sickle = { rows = { " X", "X ", "S " }, key = { X = "Copper ingot", S = "Stick" } },
	Shears = { rows = { " X", "X " }, key = { X = "Iron ingot" } },
	Bucket = { rows = { "X X", " X " }, key = { X = "Iron ingot" } },
	["Cooking pot"] = { rows = { "XX", "X " }, key = { X = "Iron ingot" } },
	Cart = { rows = { "X X", "XXX" }, key = { X = "Iron ingot" } },
	Kiln = { rows = { "XXX", "XXX", "X X" }, key = { X = "Cobblestone" } },
	Shield = { rows = { "PIP", "PPP", " P " }, key = { P = "Planks", I = "Iron ingot" } },
	Rail = { rows = { "I I", "IPI", "I I" }, key = { I = "Iron ingot", P = "Planks" } },
	["Powered rail"] = { rows = { "G G", "GWG", "G G" }, key = { G = "Gold ingot", W = "Copper wire" } },
	Piston = { rows = { "PPP", "CIC", "CWC" }, key = { P = "Planks", C = "Cobblestone", I = "Iron ingot", W = "Copper wire" } },
	["Up piston"] = { rows = { "CWC", "CIC", "PPP" }, key = { P = "Planks", C = "Cobblestone", I = "Iron ingot", W = "Copper wire" } },
}
-- what strung things look like: sticks (X) and one other thing (S)
local STRUNG: { [string]: { string } } = {
	Bow = { " XS", "X S", " X " },
	["Fishing rod"] = { "  X", " XS", "X S" },
}

local function layout(r: Recipe)
	if not r.shape then
		local names = {}
		for name in r.want do
			table.insert(names, name)
		end
		table.sort(names)
		local rows, key
		local own = OWN[r.give]
		local word = string.lower(string.match(r.give, "(%a+)$") or "")
		if own then
			rows, key = own.rows, own.key
		elseif #names == 1 then
			-- one thing alone: stairs, slabs, walls, doors and fences as drawn, else a pile
			local main = names[1]
			local n = r.want[main]
			if CUT_SHAPES[word] and r.cut then
				rows = CUT_SHAPES[word]
			elseif word == "door" then
				rows = { "XX", "XX", "XX" }
			elseif word == "trapdoor" then
				rows = { "XXX", "XXX" }
			elseif word == "gate" then
				rows = { "XXX", " X " }
			elseif word == "fence" then
				rows = { "XX", "X " }
			elseif word == "rug" then
				rows = { "XX" }
			elseif WORN[word] then
				rows = WORN[word]
			end
			key = { X = main }
			-- a layout of its own that doesn't fit what it takes, or one another
			-- recipe has, gives way to the plain piles
			local choices = {}
			if rows then
				table.insert(choices, rows)
			end
			if PILES[n] then
				table.insert(choices, PILES[n])
			end
			for _, alt in PILE_ALTS[n] or {} do
				table.insert(choices, alt)
			end
			rows = nil
			for _, c in choices do
				if fits(r, c, key) and (taken[signature(c, key)] or r.give) == r.give then
					rows = c
					break
				end
			end
		elseif #names == 2 and r.want.Stick and HEADS[word] then
			local head = if names[1] == "Stick" then names[2] else names[1]
			for _, h in HEADS[word] do
				if r.want[head] == h[1] and r.want.Stick == h[2] then
					rows, key = h[3], { X = head, S = "Stick" }
				end
			end
		elseif #names == 2 and r.want.Stick == 3 and STRUNG[r.give] then
			local other = if names[1] == "Stick" then names[2] else names[1]
			rows, key = STRUNG[r.give], { X = "Stick", S = other }
		elseif #names == 2 and word == "bed" then
			-- three of a wool over three planks
			local wool = if string.find(names[1], "wool$") then names[1] else names[2]
			rows, key = { "WWW", "PPP" }, { W = wool, P = "Planks" }
		elseif #names == 2 and word == "banner" then
			local wool = if string.find(names[1], "wool$") then names[1] else names[2]
			rows, key = { "WWW", "WWW", " P " }, { W = wool, P = "Planks" }
		elseif #names == 2 and r.want[names[1]] + r.want[names[2]] == 9 and (r.want[names[1]] == 1 or r.want[names[2]] == 1) then
			-- eight round one: stained glass, terracotta, panes
			local dye = if r.want[names[1]] == 1 then names[1] else names[2]
			local ring = if dye == names[1] then names[2] else names[1]
			rows, key = { "RRR", "RDR", "RRR" }, { R = ring, D = dye }
		end
		if rows and key and fits(r, rows, key) then
			r.shape, r.key = rows, key
			taken[signature(rows, key)] = r.give
		end
	end
	-- what fits the backpack's 2 by 2: a shape that does, or four things at most
	if r.shape then
		local top, bottom, left, right = 99, 0, 99, 0
		for i, row in r.shape do
			for j = 1, #row do
				if string.sub(row, j, j) ~= " " then
					top, bottom, left, right = math.min(top, i), math.max(bottom, i), math.min(left, j), math.max(right, j)
				end
			end
		end
		r.hand = bottom - top < 2 and right - left < 2
	else
		local total = 0
		for _, n in r.want do
			total += n
		end
		r.hand = total <= 4
	end
end

for _, list in RECIPES do
	for _, r in list do
		layout(r)
	end
end

-- Where things other creations make go on the bench, by their kind.
local MADE_KINDS: { [string]: string } = {
	material = "Building",
	food = "Garden and farm",
	tool = "Tools",
	weapon = "Weapons and armor",
	armor = "Weapons and armor",
}
-- and the ones that go somewhere else than their kind would put them: a
-- totem of undying is held to keep you safe, so it's with the shield
local MADE_NAMES: { [string]: string } = {
	["Totem of undying"] = "Weapons and armor",
}

-- What one question has looked up already, so a long list stays quick:
-- each kind's recipes, which names are blocks or items here, and what each
-- player carries (world.pockets). `fresh` forgets it all before the next.
local lists: { [string]: { Recipe } } = {}
local known: { [string]: boolean } = {}
local carrying: { [number]: { [string]: number } } = {}
local function fresh(player)
	table.clear(lists)
	table.clear(known)
	table.clear(carrying)
	carrying[player.id] = world.pockets(player)
end

-- the recipes of things other creations make, by kind: read once a tick,
-- since a bench asks for every kind's at once and there can be a lot of items
local made_at, made_list = -1, {} :: { [string]: { Recipe } }
local function made(): { [string]: { Recipe } }
	local now = world.time()
	if now ~= made_at then
		made_at, made_list = now, {}
		for _, name in world.items() do
			local it = world.item(name)
			-- boats go with the travel
			local kind = if it and it.recipe then (if string.find(name, " boat$") then "Travel" else MADE_NAMES[name] or MADE_KINDS[it.kind or "material"]) else nil
			if it and kind then
				local list = made_list[kind] or {}
				made_list[kind] = list
				-- a boat takes its own wood's planks, so the oak boat never answers to birch
				table.insert(list, { want = it.recipe, give = name, n = it.makes or 1, cut = if kind == "Travel" and string.find(name, " boat$") then true else nil })
			end
		end
	end
	return made_list
end

-- a kind's recipes: RECIPES' and those of things other creations make
local function all(kind: string): { Recipe }
	if lists[kind] then
		return lists[kind]
	end
	local list = table.clone(RECIPES[kind] or {})
	for _, r in made()[kind] or {} do
		table.insert(list, r)
	end
	lists[kind] = list
	return list
end

local function makes(r: Recipe): number
	return math.floor(r.n * knobs.generous)
end

-- Whether a block is in this world: some come from other creations (the
-- kiln and paper lanterns from Brickworks).
local function exists(name: string): boolean
	local k = known[name]
	if k == nil then
		k = (pcall(world.kind, name))
		known[name] = k
	end
	return k
end

-- Things any of several will do for: a recipe that takes Planks takes any
-- wood's planks, oak's first. Cuts take exactly what they're cut from.
local ANY: { [string]: { string } } = {
	Planks = {
		"Planks", "Birch planks", "Pine planks", "Maple planks", "Willow planks", "Palm planks", "Redwood planks",
		"Mahogany planks", "Cypress planks", "Plum planks", "Duskwood planks",
	},
}

local function each(name: string, exact: boolean?): { string }
	return if exact then { name } else ANY[name] or { name }
end

-- how many of a thing the player carries (any planks for Planks)
local function count(player, name: string, exact: boolean?): number
	local have = carrying[player.id]
	local n = 0
	for _, one in each(name, exact) do
		if have then
			n += have[one] or 0
		elseif exists(one) then
			n += world.has(player, one)
		end
	end
	return n
end

-- takes `n` of a thing (any planks for Planks), saying what it took
local function take(player, name: string, n: number, exact: boolean?, took: { [string]: number })
	for _, one in each(name, exact) do
		if n <= 0 then
			break
		end
		local have = if exists(one) then world.has(player, one) else 0
		local k = math.min(have, n)
		if k > 0 then
			world.take(player, one, k)
			took[one] = (took[one] or 0) + k
			n -= k
		end
	end
end

-- whether the player has everything a recipe takes
local function can(player, r: Recipe): boolean
	for block, n in r.want do
		if count(player, block, r.cut) < n then
			return false
		end
	end
	return true
end

-- what it takes: "1 Glass and 2 Cobblestone"
local function needs(r: Recipe): string
	local parts = {}
	for block, n in r.want do
		table.insert(parts, n .. " " .. block)
	end
	table.sort(parts)
	return table.concat(parts, " and ")
end

-- Makes one, or says why not.
-- `used` is what was laid out on the grid, by name, when it was (any planks
-- are the ones laid out); otherwise what the recipe takes is taken.
local function craft(player, r: Recipe, used: { [string]: number }?): string
	carrying[player.id] = nil
	table.clear(known)
	local took = {}
	if used then
		for name, n in used do
			if not exists(name) or world.has(player, name) < n then
				return "You'll need " .. needs(r) .. " for that."
			end
		end
		for name, n in used do
			world.take(player, name, n)
			took[name] = n
		end
	else
		if not can(player, r) then
			return "You'll need " .. needs(r) .. " for that."
		end
		for block, n in r.want do
			take(player, block, n, r.cut, took)
		end
	end
	local given = world.give(player, r.give, makes(r))
	if given == 0 then
		-- no room: give it all back
		for block, n in took do
			world.give(player, block, n)
		end
		return "Your hotbar is full. Make some room first."
	end
	return "Made " .. given .. " " .. r.give .. "."
end

-- Every recipe in order, told to the game (world.recipes): the grid makes
-- them, and the item guide shows what makes and uses each thing and lets
-- someone at a table make one with +. A remix that adds a recipe adds it to
-- both. Made things from other creations take the layouts they would here.
local BOOK: { Recipe } = {}
for _, kind in KINDS do
	for _, r in all(kind) do
		layout(r)
		table.insert(BOOK, r)
	end
end
world.recipes("Table", BOOK, { block = BENCH })

local function say(player, said: string)
	ui.show(player, "made", said, { at = "left" })
	world.after(4, function()
		ui.hide(player, "made")
	end)
	if string.sub(said, 1, 4) == "Made" then
		sound.play("click", { at = player.position, caption = "Something's made" })
	end
end

-- Taking what the grid makes, or the item guide's + (which has no `used`:
-- Storage has brought what nearby chests hold to the pockets by now).
world.on("recipe_craft", function(player, station: string, index: number, used: { [string]: number }?)
	local r = BOOK[index]
	if station ~= "Table" or r == nil then
		return
	end
	local ok, result = pcall(craft, player, r, used)
	say(player, if ok then result else "That can't be made here.")
end)

world.on("block_used", function(player, at: vector, block: string)
	if block == BENCH then
		sound.play("chop", { at = at, volume = 0.3, caption = "Workbench" })
		-- in survival the game opens the grid itself
		if world.pockets(player) == nil then
			ui.ask(player, {
				title = "Workbench",
				text = "In creative you've every block and item already: press the Blocks key to pick them. In survival, use a table to make things from what you've gathered.",
				choices = { "OK" },
			}, function() end)
		end
	end
end)

-- a word to survival players who come near a table, once each time
local near: { [number]: boolean } = {}
world.every(1, function()
	if not knobs.hint then
		return
	end
	for _, p in world.players() do
		local close = world.pockets(p) ~= nil and world.find_block(p.position, 3, BENCH) ~= nil
		if close and not near[p.id] then
			ui.show(p, "bench", "Use a table to lay out what to make", { at = "left" })
			world.after(6, function()
				ui.hide(p, "bench")
			end)
		end
		near[p.id] = close
	end
end)

world.on("player_left", function(player)
	near[player.id] = nil
end)

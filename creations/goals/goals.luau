--!strict
-- The base game's goals. Each says how it's done with one of:
--   used / broke / placed = { names }  a player used, broke or put down one
--   any = { names }                    carries at least `kinds` (1) of these,
--                                      each at least `count` (1) of them
--   relic = true                       carries any item that is a relic
--   biome = "desert"                   stands in that kind of land
--   place = "dusk"                     is in that place (home or dusk)
--   below / above = y                  stands lower or higher than that
--   level = n                          has reached that level
-- A name starting with * matches the end of one: "* bed" is any color of bed.
-- `after` is the goal this one comes after; `xp` is what it gives.

export type Goal = {
	id: string,
	title: string,
	text: string,
	group: string,
	after: string?,
	xp: number?,
	used: { string }?,
	broke: { string }?,
	placed: { string }?,
	any: { string }?,
	kinds: number?,
	count: number?,
	relic: boolean?,
	biome: string?,
	place: string?,
	below: number?,
	above: number?,
	level: number?,
}

local FIRST = "First steps"
local MINING = "Mining"
local SMITH = "Smithing and cooking"
local FARM = "Farms and villages"
local BREW = "Brewing"
local DEEP = "The deep"
local GLOAM = "The Gloam"
local DUSK = "The Long Dusk"
local WILD = "Exploring"

-- every brew the Brewing creation makes
local BREWS = {
	"Mending tea", "Hearth broth", "Digger's tonic", "Fireheart draft", "Stoneheart tonic", "Starlight tea", "Cat's-eye tonic",
	"Springheel tonic", "Tidewater tonic", "Featherfall tea", "Cinderward tonic", "Clover tea", "Quickstep tea", "Berry cordial",
	"Mender's draft", "Bruiser's brew", "Delver's draft", "Ironbark tonic", "Diver's brew", "Owl's brew", "Scholar's tea",
	"Mountain goat's brew", "Gilded clover tea", "Hearth cider", "Hero's cordial",
}

local goals: { Goal } = {
	-- first steps
	{ id = "timber", group = FIRST, title = "Timber", text = "Cut down a tree and pick up a log.", any = { "* log" }, xp = 5 },
	{ id = "table", group = FIRST, title = "Hands on", text = "Make a Table from planks, put it down and use it.", used = { "Table" }, after = "timber", xp = 5 },
	{ id = "wood_pick", group = FIRST, title = "Wooden tools", text = "Make a wooden pickaxe at a table.", any = { "Wooden pickaxe" }, after = "table", xp = 5 },
	{ id = "stone_pick", group = FIRST, title = "Stone age", text = "Mine stone and make a stone pickaxe.", any = { "Stone pickaxe" }, after = "wood_pick", xp = 10 },
	{ id = "torch", group = FIRST, title = "Let there be light", text = "Make a torch from coal and planks.", any = { "Torch" }, after = "table", xp = 5 },
	{ id = "chest", group = FIRST, title = "Somewhere to put it", text = "Put down a chest.", placed = { "Chest" }, after = "table", xp = 5 },
	{ id = "bed", group = FIRST, title = "Sleep tight", text = "Use a bed.", used = { "* bed" }, after = "table", xp = 5 },
	{ id = "level5", group = FIRST, title = "Getting the hang of it", text = "Reach level 5.", level = 5, xp = 10 },
	{ id = "level15", group = FIRST, title = "Old hand", text = "Reach level 15.", level = 15, after = "level5", xp = 30 },
	{ id = "relic", group = FIRST, title = "Something old", text = "Find a relic: out in the hills, in an old chest or deep in the stone. Hazel will want to see it.", relic = true, xp = 15 },

	-- mining
	{ id = "coal", group = MINING, title = "Black rock", text = "Break coal ore with a pickaxe.", broke = { "Coal ore" }, after = "stone_pick", xp = 5 },
	{ id = "copper", group = MINING, title = "Copper tops", text = "Mine copper ore.", broke = { "Copper ore" }, after = "coal", xp = 5 },
	{ id = "iron", group = MINING, title = "Hard to come by", text = "Mine iron ore. It takes a copper pickaxe.", broke = { "Iron ore" }, after = "copper", xp = 10 },
	{ id = "gold", group = MINING, title = "All that glitters", text = "Mine gold ore.", broke = { "Gold ore" }, after = "iron", xp = 10 },
	{ id = "crystal", group = MINING, title = "Crystal clear", text = "Mine crystal ore.", broke = { "Crystal ore" }, after = "iron", xp = 15 },
	{ id = "moonsilver_ore", group = MINING, title = "Moonlit seams", text = "Mine moonsilver ore, deep down. Mind the Stone Sentinels that guard it.", broke = { "Moonsilver ore" }, after = "crystal", xp = 25 },
	{ id = "old_chest", group = MINING, title = "Old workings", text = "Open an old chest in the old workings underground.", used = { "Old chest" }, after = "coal", xp = 10 },
	{ id = "geode", group = MINING, title = "Glimmer", text = "Find a crystal bud in a geode and break it.", broke = { "Crystal bud" }, after = "crystal", xp = 15 },

	-- smithing and cooking
	{ id = "furnace", group = SMITH, title = "Fire it up", text = "Use a furnace, or put a pot over a campfire.", used = { "Furnace", "Lit furnace", "Campfire" }, after = "coal", xp = 5 },
	{ id = "copper_ingot", group = SMITH, title = "Smelter", text = "Smelt a copper ingot.", any = { "Copper ingot" }, after = "furnace", xp = 5 },
	{ id = "iron_ingot", group = SMITH, title = "Acquire hardware", text = "Smelt an iron ingot.", any = { "Iron ingot" }, after = "copper_ingot", xp = 10 },
	{ id = "anvil", group = SMITH, title = "At the anvil", text = "Use an anvil.", used = { "Anvil" }, after = "iron_ingot", xp = 10 },
	{ id = "iron_pick", group = SMITH, title = "Iron will", text = "Make an iron pickaxe.", any = { "Iron pickaxe" }, after = "anvil", xp = 15 },
	{ id = "iron_armor", group = SMITH, title = "Suit up", text = "Carry an iron helmet, coat, leggings and boots.", any = { "Iron helmet", "Iron coat", "Iron leggings", "Iron boots" }, kinds = 4, after = "anvil", xp = 25 },
	{ id = "moonsilver_ingot", group = SMITH, title = "Silver in the dark", text = "Smelt a moonsilver ingot.", any = { "Moonsilver ingot" }, after = "iron_ingot", xp = 20 },
	{ id = "moonsilver_pick", group = SMITH, title = "Moonsilver pickaxe", text = "Make the best pickaxe there is.", any = { "Moonsilver pickaxe" }, after = "moonsilver_ingot", xp = 30 },
	{ id = "cooking_pot", group = SMITH, title = "What's cooking", text = "Use a cooking pot.", used = { "Cooking pot" }, after = "furnace", xp = 5 },
	{ id = "bread", group = SMITH, title = "Daily bread", text = "Bake bread.", any = { "Bread" }, after = "furnace", xp = 5 },
	{ id = "charms", group = SMITH, title = "A little luck", text = "Use a charm table.", used = { "Charm table" }, after = "iron_ingot", xp = 10 },

	-- farms and villages
	{ id = "seeds", group = FARM, title = "Green thumb", text = "Plant a crop: seeds, a potato or a carrot in farmland.", placed = { "Wheat shoots", "Carrot shoots", "Potato shoots", "Bean shoots", "Pumpkin vine" }, xp = 5 },
	{ id = "harvest", group = FARM, title = "Harvest time", text = "Pick a pumpkin, wheat or berries.", any = { "Pumpkin", "Wheat", "Grain", "Berries", "Potatoes", "Beans" }, after = "seeds", xp = 10 },
	{ id = "fish", group = FARM, title = "Gone fishing", text = "Catch a fish.", any = { "Raw fish", "Cooked fish" }, xp = 10 },
	{ id = "beads", group = FARM, title = "First beads", text = "Sell something to a villager for beads.", any = { "Beads" }, xp = 10 },
	{ id = "rich", group = FARM, title = "Pockets full of beads", text = "Carry 40 beads.", any = { "Beads" }, count = 40, after = "beads", xp = 20 },
	{ id = "honey", group = FARM, title = "Busy bees", text = "Take honey from a beehive.", any = { "Honey" }, xp = 10 },
	{ id = "saddle", group = FARM, title = "Giddy up", text = "Win a pony's trust and carry a saddle.", any = { "Saddle" }, xp = 10 },

	-- brewing
	{ id = "vial", group = BREW, title = "Glassware", text = "Carry a glass vial.", any = { "Glass vial" }, after = "furnace", xp = 5 },
	{ id = "first_brew", group = BREW, title = "Local brewery", text = "Brew your first drink in a clay pot over a heat.", any = BREWS, after = "vial", xp = 10 },
	{ id = "five_brews", group = BREW, title = "A brewer's shelf", text = "Carry five different brews at once.", any = BREWS, kinds = 5, after = "first_brew", xp = 25 },

	-- the deep
	{ id = "cave", group = DEEP, title = "Into the dark", text = "Go below the island's roots, 30 blocks down.", below = -30, xp = 5 },
	{ id = "vault_depth", group = DEEP, title = "Vault country", text = "Go down past 80 blocks below sea level.", below = -80, after = "cave", xp = 15 },
	{ id = "bedrock", group = DEEP, title = "Nearly bedrock", text = "Get within 15 blocks of the bottom of the world.", below = -113, after = "vault_depth", xp = 20 },
	{ id = "sentinel", group = DEEP, title = "Heart of stone", text = "Take a core from a Stone Sentinel.", any = { "Sentinel core" }, after = "cave", xp = 25 },

	-- the Gloam
	{ id = "bell", group = GLOAM, title = "Bell ringer", text = "Make a Moon bell at a workbench.", any = { "Moon bell" }, after = "moonsilver_ingot", xp = 20 },
	{ id = "altar", group = GLOAM, title = "The altar", text = "Find the Gloam's altar under the moonsilver vaults and ring the bell.", used = { "Gloam altar" }, after = "bell", xp = 20 },
	{ id = "heart", group = GLOAM, title = "Beast of the dark", text = "Beat the Gloam and take its heart.", any = { "Gloam's heart" }, after = "altar", xp = 100 },
	{ id = "dawn", group = GLOAM, title = "Dawn breaks", text = "Wear the dawn cloak.", any = { "Dawn cloak" }, after = "heart", xp = 50 },

	-- the Long Dusk
	{ id = "mirror", group = DUSK, title = "Through the glass", text = "Use a dusk mirror.", used = { "Dusk mirror" }, after = "iron_ingot", xp = 20 },
	{ id = "dusk", group = DUSK, title = "The sun stands still", text = "Stand in the Long Dusk.", place = "dusk", after = "mirror", xp = 40 },
	{ id = "sunstone", group = DUSK, title = "A piece of the sun", text = "Mine sunstone in the Glare.", any = { "Sunstone" }, after = "dusk", xp = 25 },
	{ id = "gold_country", group = DUSK, title = "Copper woods", text = "Walk into the Gold, where the sun hangs low.", biome = "gold", after = "dusk", xp = 20 },
	{ id = "long_night", group = DUSK, title = "The Long Night", text = "Walk into the frozen dark at the far end.", biome = "long_night", after = "gold_country", xp = 40 },
	{ id = "evensteel", group = DUSK, title = "Evensteel", text = "Smelt an evensteel ingot.", any = { "Evensteel ingot" }, after = "sunstone", xp = 30 },
	{ id = "evensteel_pick", group = DUSK, title = "Twilight tools", text = "Make an evensteel pickaxe.", any = { "Evensteel pickaxe" }, after = "evensteel", xp = 30 },

	-- exploring
	{ id = "mountain", group = WILD, title = "The high country", text = "Climb a mountain.", biome = "mountain", xp = 10 },
	{ id = "top", group = WILD, title = "On top of the world", text = "Stand 90 blocks above the sea.", above = 90, after = "mountain", xp = 15 },
	{ id = "desert", group = WILD, title = "Dry heat", text = "Cross a desert.", biome = "desert", xp = 10 },
	{ id = "snow", group = WILD, title = "Snow day", text = "Walk through a snowfield.", biome = "snowfield", xp = 10 },
	{ id = "marsh", group = WILD, title = "Soggy boots", text = "Wade into a swamp.", biome = "swamp", xp = 10 },
	{ id = "rainforest", group = WILD, title = "Under the canopy", text = "Walk in the rainforest.", biome = "rainforest", xp = 10 },
	{ id = "reef", group = WILD, title = "Coral gardens", text = "Dive into a coral reef.", biome = "coral_reef", xp = 15 },
	{ id = "badlands", group = WILD, title = "Banded rock", text = "Find the badlands.", biome = "badlands", xp = 10 },
}

return goals

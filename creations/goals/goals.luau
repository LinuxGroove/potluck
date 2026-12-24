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
--   times = n                          with placed or broke: n of them, over time
--   scene = { {a, b}, {c} }            has, within 12 blocks, one of each list
--   indoors = true                     (with scene) and stands under a roof
--                                      with walls round them
-- A name starting with * matches the end of one: "* bed" is any color of bed.
-- `after` is the goal this one comes after (`creation/id` for another
-- creation's goal; a goal can have one parent, so a chain is a list); `xp` is what it gives.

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
	times: number?,
	scene: { { string } }?,
	indoors: boolean?,
}

local START = "Getting started"
local TOOLS = "Tools and weapons"
local MINING = "Mining"
local SMITH = "Smithing and cooking"
local FARM = "Farming"
local BUILD = "Building"
local POWER = "Power"
local TRAVEL = "Travel"
local WILD = "Exploring"
local DEEP = "The deep"
local BOSS = "Bosses"
local BEASTS = "Creatures"
local BREW = "Brewing"
local DUSK = "The Long Dusk"
-- the island's story: the Old Greens' hearths (that creation's own goals),
-- then Hazel's relics and the two keepers of the dark
local STORY = "The island's story"
local LEVELS = "Levels"

-- every brew the Brewing creation makes
local BREWS = {
	"Mending tea", "Hearth broth", "Digger's tonic", "Fireheart draft", "Stoneheart tonic", "Starlight tea", "Cat's-eye tonic",
	"Springheel tonic", "Tidewater tonic", "Featherfall tea", "Cinderward tonic", "Clover tea", "Quickstep tea", "Berry cordial",
	"Mender's draft", "Bruiser's brew", "Delver's draft", "Ironbark tonic", "Diver's brew", "Owl's brew", "Scholar's tea",
	"Mountain goat's brew", "Gilded clover tea", "Hearth cider", "Hero's cordial",
}

-- the parts of a house a scene looks for: a door of any wood, a bed of any
-- color and a light
local DOORS = {
	"Oak door", "Birch door", "Pine door", "Maple door", "Willow door", "Palm door", "Redwood door", "Mahogany door", "Cypress door",
	"Plum door", "Duskwood door",
}
local BEDS = {
	"White bed", "Light gray bed", "Gray bed", "Black bed", "Brown bed", "Red bed", "Orange bed", "Yellow bed", "Lime bed", "Green bed",
	"Cyan bed", "Light blue bed", "Blue bed", "Purple bed", "Magenta bed", "Pink bed",
}
local LIGHTS = { "Torch", "Lantern", "Lit street lamp", "Lit wall lantern" }
local GENERATORS = { "Lit pity generator", "Lit basic generator", "Lit mid generator", "Lit superior generator" }
local CONSUMERS = {
	"Lit street lamp", "Lit wall lantern", "Lit floodlight", "Lit grow lamp", "Lit heater", "Lit sprinkler", "Lit electric furnace",
	"Lit red neon tube", "Lit green neon tube", "Lit blue neon tube", "Lit pump", "Lit lift pad", "Lit rock crusher", "Lit quarry drill",
}
-- planting is putting a shoot (or what grows one: Carrots, Potatoes...) down
local CROPS = {
	"Wheat shoots", "Carrot shoots", "Potato shoots", "Bean shoots", "Pumpkin vine", "Melon vine", "Beet shoots", "Rice shoots",
	"Carrots", "Potatoes", "Beans", "Pumpkin", "Melon", "Beets", "Rice",
}
local RIPE = { "Wheat", "Carrots", "Potatoes", "Beans", "Pumpkin", "Melon", "Beets", "Rice", "Berries" }

local goals: { Goal } = {
	-- getting started: the first ten minutes
	{ id = "timber", group = START, title = "Timber", text = "Cut down a tree and pick up a log.", any = { "* log" }, xp = 5 },
	{ id = "planks", group = START, title = "Plank by plank", text = "Make planks from a log.", any = { "Planks", "* planks" }, after = "timber", xp = 5 },
	{ id = "table", group = START, title = "Hands on", text = "Make a Table from planks, put it down and use it.", used = { "Table" }, after = "planks", xp = 5 },
	{ id = "torch", group = START, title = "Let there be light", text = "Make a torch from coal and planks.", any = { "Torch" }, after = "table", xp = 5 },
	{ id = "chest", group = START, title = "Somewhere to put it", text = "Put down a chest.", placed = { "Chest" }, after = "table", xp = 5 },
	{ id = "bed", group = START, title = "Sleep tight", text = "Use a bed.", used = { "* bed" }, after = "table", xp = 5 },
	{ id = "level5", group = LEVELS, title = "Getting the hang of it", text = "Reach level 5.", level = 5, xp = 10 },
	{ id = "level15", group = LEVELS, title = "Old hand", text = "Reach level 15.", level = 15, after = "level5", xp = 30 },
	{ id = "level30", group = LEVELS, title = "Veteran", text = "Reach level 30.", level = 30, after = "level15", xp = 60 },
	-- the story goes on from the first Old Green lit
	{ id = "relic", group = STORY, title = "Something old", text = "Find a relic: out in the hills, in an old chest or deep in the stone. Hazel will want to see it.", relic = true, after = "old-greens/hearth", xp = 15 },
	{ id = "story_gloam", group = STORY, title = "The keeper of the dark", text = "Something under the deepest vaults keeps the dark. Beat the Gloam and take its heart.", any = { "Gloam's heart" }, after = "relic", xp = 50 },
	{ id = "story_hush", group = STORY, title = "The Still beyond the mirror", text = "Past the Long Dusk the Hush keeps the night. Beat it and bring back its antler.", any = { "Hush's antler" }, after = "story_gloam", xp = 50 },

	-- tools and weapons: each tier follows the one before
	{ id = "wood_pick", group = TOOLS, title = "Wooden tools", text = "Make a wooden pickaxe at a table.", any = { "Wooden pickaxe" }, after = "table", xp = 5 },
	{ id = "wood_axe", group = TOOLS, title = "A good axe", text = "Make a wooden axe.", any = { "Wooden axe" }, after = "wood_pick", xp = 5 },
	{ id = "wood_shovel", group = TOOLS, title = "Dig it", text = "Make a wooden shovel.", any = { "Wooden shovel" }, after = "wood_pick", xp = 5 },
	{ id = "wood_sword", group = TOOLS, title = "Something to swing", text = "Make a wooden sword.", any = { "Wooden sword" }, after = "wood_pick", xp = 5 },
	{ id = "stone_pick", group = TOOLS, title = "Stone age", text = "Mine stone and make a stone pickaxe.", any = { "Stone pickaxe" }, after = "wood_pick", xp = 10 },
	{ id = "stone_sword", group = TOOLS, title = "Stone sword", text = "Make a stone sword.", any = { "Stone sword" }, after = "wood_sword", xp = 5 },
	{ id = "stone_tools", group = TOOLS, title = "A full kit", text = "Carry a stone pickaxe, axe, shovel and sword.", any = { "Stone pickaxe", "Stone axe", "Stone shovel", "Stone sword" }, kinds = 4, after = "stone_pick", xp = 10 },
	{ id = "copper_pick", group = TOOLS, title = "Copper pickaxe", text = "Make a copper pickaxe. It opens iron.", any = { "Copper pickaxe" }, after = "stone_tools", xp = 10 },
	{ id = "copper_sword", group = TOOLS, title = "Copper sword", text = "Make a copper sword.", any = { "Copper sword" }, after = "stone_sword", xp = 10 },
	{ id = "iron_pick", group = TOOLS, title = "Iron will", text = "Make an iron pickaxe.", any = { "Iron pickaxe" }, after = "anvil", xp = 15 },
	{ id = "iron_sword", group = TOOLS, title = "Iron sword", text = "Make an iron sword.", any = { "Iron sword" }, after = "iron_pick", xp = 15 },
	{ id = "iron_tools", group = TOOLS, title = "Ironworks", text = "Carry an iron pickaxe, axe, shovel, sword and hoe.", any = { "Iron pickaxe", "Iron axe", "Iron shovel", "Iron sword", "Iron hoe" }, kinds = 5, after = "iron_sword", xp = 25 },
	{ id = "iron_armor", group = TOOLS, title = "Suit up", text = "Carry an iron helmet, coat, leggings and boots.", any = { "Iron helmet", "Iron coat", "Iron leggings", "Iron boots" }, kinds = 4, after = "iron_pick", xp = 25 },
	{ id = "shield", group = TOOLS, title = "Hold the line", text = "Make a shield.", any = { "Shield" }, after = "wood_sword", xp = 10 },
	{ id = "bow", group = TOOLS, title = "From a distance", text = "Make a bow.", any = { "Bow", "Sling", "Spear" }, after = "wood_sword", xp = 10 },
	{ id = "moonsilver_pick", group = TOOLS, title = "Moonsilver pickaxe", text = "Make the best pickaxe there is.", any = { "Moonsilver pickaxe" }, after = "iron_tools", xp = 30 },
	{ id = "moonsilver_sword", group = TOOLS, title = "The moon's edge", text = "Make a moonsilver sword.", any = { "Moonsilver sword" }, after = "moonsilver_pick", xp = 30 },
	{ id = "moonsilver_armor", group = TOOLS, title = "Moon armor", text = "Carry a moonsilver helmet, coat, leggings and boots.", any = { "Moonsilver helmet", "Moonsilver coat", "Moonsilver leggings", "Moonsilver boots" }, kinds = 4, after = "moonsilver_sword", xp = 50 },
	{ id = "evensteel_pick", group = TOOLS, title = "Twilight tools", text = "Make an evensteel pickaxe.", any = { "Evensteel pickaxe" }, after = "evensteel", xp = 30 },

	-- mining: down the ore ladder
	{ id = "coal", group = MINING, title = "Black rock", text = "Break coal ore with a pickaxe.", broke = { "Coal ore" }, after = "stone_pick", xp = 5 },
	{ id = "copper", group = MINING, title = "Copper tops", text = "Mine copper ore.", broke = { "Copper ore" }, after = "coal", xp = 5 },
	{ id = "iron", group = MINING, title = "Hard to come by", text = "Mine iron ore. It takes a copper pickaxe.", broke = { "Iron ore" }, after = "copper_pick", xp = 10 },
	{ id = "gold", group = MINING, title = "All that glitters", text = "Mine gold ore.", broke = { "Gold ore" }, after = "iron", xp = 10 },
	{ id = "crystal", group = MINING, title = "Crystal clear", text = "Mine crystal ore.", broke = { "Crystal ore" }, after = "iron", xp = 15 },
	{ id = "moonsilver_ore", group = MINING, title = "Moonlit seams", text = "Mine moonsilver ore, deep down. Mind the Stone Sentinels that guard it.", broke = { "Moonsilver ore" }, after = "crystal", xp = 25 },
	{ id = "old_chest", group = MINING, title = "Old workings", text = "Open an old chest in the old workings underground.", used = { "Old chest" }, after = "coal", xp = 10 },
	{ id = "geode", group = MINING, title = "Glimmer", text = "Find a crystal bud in a geode and break it.", broke = { "Crystal bud" }, after = "crystal", xp = 15 },
	{ id = "stone_hundred", group = MINING, title = "Quarryman", text = "Break 100 blocks of stone.", broke = { "Stone", "Cobblestone" }, times = 100, after = "stone_pick", xp = 10 },
	{ id = "ore_fifty", group = MINING, title = "Vein miner", text = "Break 50 ores of any kind.", broke = { "Coal ore", "Copper ore", "Iron ore", "Gold ore", "Crystal ore", "Moonsilver ore" }, times = 50, after = "iron", xp = 25 },
	{ id = "lode", group = MINING, title = "Motherlode", text = "Carry 64 coal at once.", any = { "Coal" }, count = 64, after = "ore_fifty", xp = 30 },

	-- smithing and cooking
	{ id = "furnace", group = SMITH, title = "Fire it up", text = "Use a furnace, or put a pot over a campfire.", used = { "Furnace", "Lit furnace", "Campfire" }, after = "coal", xp = 5 },
	{ id = "copper_ingot", group = SMITH, title = "Smelter", text = "Smelt a copper ingot.", any = { "Copper ingot" }, after = "furnace", xp = 5 },
	{ id = "iron_ingot", group = SMITH, title = "Acquire hardware", text = "Smelt an iron ingot.", any = { "Iron ingot" }, after = "copper_ingot", xp = 10 },
	{ id = "anvil", group = SMITH, title = "At the anvil", text = "Use an anvil.", used = { "Anvil" }, after = "iron_ingot", xp = 10 },
	{ id = "moonsilver_ingot", group = SMITH, title = "Silver in the dark", text = "Smelt a moonsilver ingot.", any = { "Moonsilver ingot" }, after = "iron_ingot", xp = 20 },
	{ id = "charms", group = SMITH, title = "A little luck", text = "Use a charm table.", used = { "Charm table" }, after = "iron_ingot", xp = 10 },
	{ id = "cooking_pot", group = SMITH, title = "What's cooking", text = "Use a cooking pot.", used = { "Cooking pot" }, after = "furnace", xp = 5 },
	{ id = "bread", group = SMITH, title = "Daily bread", text = "Bake bread.", any = { "Bread" }, after = "cooking_pot", xp = 5 },
	{ id = "stew", group = SMITH, title = "Hearty meal", text = "Cook a stew or a pie.", any = { "Bean stew", "Fish stew", "Pumpkin pie", "Berry pie" }, after = "bread", xp = 10 },

	-- farming: sow, harvest, then a farm that works
	{ id = "hoe", group = FARM, title = "Turn the soil", text = "Make a hoe and dig a square of farmland.", any = { "Copper hoe", "Iron hoe", "Moonsilver hoe" }, after = "stone_pick", xp = 5 },
	{ id = "seeds", group = FARM, title = "Green thumb", text = "Plant a crop: seeds, a potato or a carrot in farmland.", placed = CROPS, after = "hoe", xp = 5 },
	{ id = "harvest", group = FARM, title = "Harvest time", text = "Pick a pumpkin, wheat or berries.", any = { "Pumpkin", "Wheat", "Berries", "Potatoes", "Beans" }, after = "seeds", xp = 10 },
	{ id = "farm_planted", group = FARM, title = "A proper plot", text = "Plant 12 crops.", placed = CROPS, times = 12, after = "seeds", xp = 10 },
	{ id = "farm_grown", group = FARM, title = "A working farm", text = "Harvest 12 ripe crops. They take a few minutes to grow, and water helps.", broke = RIPE, times = 12, after = "farm_planted", xp = 30 },
	{ id = "watering", group = FARM, title = "Watering can", text = "Make a watering can.", any = { "Watering can" }, after = "seeds", xp = 5 },
	{ id = "sickle", group = FARM, title = "Reaper", text = "Make a sickle.", any = { "Sickle" }, after = "farm_planted", xp = 10 },
	{ id = "fish", group = FARM, title = "Gone fishing", text = "Catch a fish.", any = { "Raw fish", "Cooked fish" }, xp = 10 },
	{ id = "honey", group = FARM, title = "Busy bees", text = "Take honey from a beehive.", any = { "Honey" }, xp = 10 },
	{ id = "beads", group = FARM, title = "First beads", text = "Sell something to a villager for beads.", any = { "Beads" }, xp = 10 },
	{ id = "rich", group = FARM, title = "Pockets full of beads", text = "Carry 40 beads.", any = { "Beads" }, count = 40, after = "beads", xp = 20 },

	-- building: from a roof to a power-lit house
	{ id = "fence", group = BUILD, title = "Good fences", text = "Put down a fence.", placed = { "Fence" }, after = "planks", xp = 5 },
	{ id = "glass", group = BUILD, title = "A window", text = "Smelt glass and put down a pane.", placed = { "Glass", "Glass pane" }, after = "furnace", xp = 10 },
	{ id = "door", group = BUILD, title = "Knock knock", text = "Make a door and put it down.", placed = DOORS, after = "planks", xp = 5 },
	{ id = "house", group = BUILD, title = "A roof over your head", text = "Stand in a house: walls all round, a roof, a door, a bed and a light within reach.", scene = { DOORS, BEDS, LIGHTS }, indoors = true, after = "door", xp = 40 },
	{ id = "storeroom", group = BUILD, title = "Storeroom", text = "Put down 4 chests.", placed = { "Chest" }, times = 4, after = "chest", xp = 10 },
	{ id = "builder", group = BUILD, title = "Master builder", text = "Put down 1,000 blocks.", placed = { "Planks", "* planks", "Stone", "Cobblestone", "* log", "Dirt", "Grass", "Sand", "Glass", "Stone bricks" }, times = 1000, after = "house", xp = 40 },

	-- power: generator, cables, storage, then a system that works
	{ id = "pity", group = POWER, title = "A little current", text = "Put down a pity generator.", placed = { "Pity generator" }, after = "iron_ingot", xp = 10 },
	{ id = "chimney", group = POWER, title = "Let it breathe", text = "Put down a chimney.", placed = { "Chimney" }, after = "pity", xp = 5 },
	{ id = "cable", group = POWER, title = "Wired", text = "Lay a power cable.", placed = { "Power cable" }, after = "pity", xp = 5 },
	{ id = "generator_running", group = POWER, title = "Power on", text = "Run a generator with a live cable beside it.", scene = { GENERATORS, { "Live cable" } }, after = "cable", xp = 25 },
	{ id = "lamp_lit", group = POWER, title = "The lights come on", text = "Light a lamp or machine from your own cable.", scene = { GENERATORS, { "Live cable" }, CONSUMERS }, after = "generator_running", xp = 30 },
	{ id = "battery", group = POWER, title = "Charged up", text = "Charge a battery from your system.", scene = { GENERATORS, { "Charged battery", "Full battery" } }, after = "generator_running", xp = 20 },
	{ id = "breaker", group = POWER, title = "Safe switching", text = "Put down a breaker.", placed = { "Breaker" }, after = "cable", xp = 5 },
	{ id = "grid", group = POWER, title = "A working grid", text = "A running generator, a live cable, a charged battery, a breaker and something using the power, all together.", scene = { GENERATORS, { "Live cable" }, { "Charged battery", "Full battery" }, { "Breaker", "Open breaker" }, CONSUMERS }, after = "battery", xp = 60 },
	{ id = "upgrade", group = POWER, title = "More watts", text = "Carry an upgrade kit.", any = { "Basic upgrade kit", "Intermediate upgrade kit", "Superior upgrade kit" }, after = "generator_running", xp = 15 },

	-- travel: boats, rails and the air
	{ id = "boat", group = TRAVEL, title = "Anchors aweigh", text = "Make a boat at a workbench.", any = { "* boat" }, after = "planks", xp = 10 },
	{ id = "rail", group = TRAVEL, title = "On the rails", text = "Lay a rail.", placed = { "Rail", "Powered rail" }, after = "iron_ingot", xp = 10 },
	{ id = "cart", group = TRAVEL, title = "All aboard", text = "Make a cart.", any = { "Cart" }, after = "rail", xp = 10 },
	{ id = "balloon_basket", group = TRAVEL, title = "A basket", text = "Make a balloon basket at a workbench.", any = { "Balloon basket" }, after = "table", xp = 10 },
	{ id = "balloon_placed", group = TRAVEL, title = "Fill it up", text = "Put the basket down. It fills up with hot air.", placed = { "Balloon basket" }, after = "balloon_basket", xp = 10 },
	{ id = "mirror", group = TRAVEL, title = "Through the glass", text = "Use a dusk mirror.", used = { "Dusk mirror" }, after = "iron_ingot", xp = 20 },

	-- exploring: the lands
	{ id = "mountain", group = WILD, title = "The high country", text = "Climb a mountain.", biome = "mountain", xp = 10 },
	{ id = "top", group = WILD, title = "On top of the world", text = "Stand 90 blocks above the sea.", above = 90, after = "mountain", xp = 15 },
	{ id = "desert", group = WILD, title = "Dry heat", text = "Cross a desert.", biome = "desert", xp = 10 },
	{ id = "snow", group = WILD, title = "Snow day", text = "Walk through a snowfield.", biome = "snowfield", xp = 10 },
	{ id = "marsh", group = WILD, title = "Soggy boots", text = "Wade into a swamp.", biome = "swamp", xp = 10 },
	{ id = "rainforest", group = WILD, title = "Under the canopy", text = "Walk in the rainforest.", biome = "rainforest", xp = 10 },
	{ id = "reef", group = WILD, title = "Coral gardens", text = "Dive into a coral reef.", biome = "coral_reef", xp = 15 },
	{ id = "badlands", group = WILD, title = "Banded rock", text = "Find the badlands.", biome = "badlands", xp = 10 },

	-- the deep
	{ id = "cave", group = DEEP, title = "Into the dark", text = "Go below the island's roots, 30 blocks down.", below = -30, xp = 5 },
	{ id = "vault_depth", group = DEEP, title = "Vault country", text = "Go down past 80 blocks below sea level.", below = -80, after = "cave", xp = 15 },
	{ id = "bedrock", group = DEEP, title = "Nearly bedrock", text = "Get within 15 blocks of the bottom of the world.", below = -113, after = "vault_depth", xp = 20 },
	{ id = "sentinel", group = DEEP, title = "Heart of stone", text = "Take a core from a Stone Sentinel.", any = { "Sentinel core" }, after = "cave", xp = 25 },

	-- bosses: the Gloam, the Hush and what they leave
	{ id = "bell", group = BOSS, title = "Bell ringer", text = "Make a Moon bell at a workbench.", any = { "Moon bell" }, after = "moonsilver_ingot", xp = 20 },
	{ id = "altar", group = BOSS, title = "The altar", text = "Find the Gloam's altar under the moonsilver vaults and ring the bell.", used = { "Gloam altar" }, after = "bell", xp = 20 },
	{ id = "warden", group = BOSS, title = "Warden's watch", text = "Beat the Hollow Warden and take its helm.", any = { "Warden's helm" }, after = "altar", xp = 50 },
	{ id = "heart", group = BOSS, title = "Beast of the dark", text = "Beat the Gloam and take its heart.", any = { "Gloam's heart" }, after = "warden", xp = 100 },
	{ id = "dawn", group = BOSS, title = "Dawn breaks", text = "Wear the dawn cloak.", any = { "Dawn cloak" }, after = "heart", xp = 50 },
	{ id = "mended_bell", group = BOSS, title = "The bell mended", text = "Beat the Bellwright and take the Mended Moon bell.", any = { "Mended Moon bell" }, after = "dawn", xp = 100 },
	{ id = "chime", group = BOSS, title = "A chime for the Still", text = "Make a Star chime.", any = { "Star chime" }, after = "evensteel", xp = 20 },
	{ id = "still_altar", group = BOSS, title = "The Still Court", text = "Ring the chime at the Still altar.", used = { "Still altar" }, after = "chime", xp = 30 },
	{ id = "antler", group = BOSS, title = "Silence the stag", text = "Beat the Hush and take its antler.", any = { "Hush's antler" }, after = "still_altar", xp = 100 },
	{ id = "hush_crown", group = BOSS, title = "Crowned in frost", text = "Carry a Hush crown.", any = { "Hush crown" }, after = "antler", xp = 50 },
	{ id = "phoenix", group = BOSS, title = "Rise from the ash", text = "Tame a phoenix and fly it.", after = "hush_crown", xp = 100 }, -- later

	-- creatures: friends and mounts
	{ id = "saddle", group = BEASTS, title = "Giddy up", text = "Win a pony's trust and carry a saddle.", any = { "Saddle" }, xp = 10 },
	{ id = "shear", group = BEASTS, title = "Shear luck", text = "Carry shears.", any = { "Shears" }, after = "iron_ingot", xp = 5 },
	{ id = "milk", group = BEASTS, title = "Got milk", text = "Fill a bucket with milk.", any = { "Milk bucket" }, after = "iron_ingot", xp = 10 },
	{ id = "egg", group = BEASTS, title = "Fresh eggs", text = "Pick up an egg.", any = { "Egg", "Fried egg" }, xp = 5 },
	{ id = "phoenix_saddle", group = BEASTS, title = "A saddle for fire", text = "Make a phoenix saddle.", any = { "Phoenix saddle" }, after = "saddle", xp = 50 }, -- later

	-- brewing
	{ id = "vial", group = BREW, title = "Glassware", text = "Carry a glass vial.", any = { "Glass vial" }, after = "furnace", xp = 5 },
	{ id = "first_brew", group = BREW, title = "Local brewery", text = "Brew your first drink in a clay pot over a heat.", any = BREWS, after = "vial", xp = 10 },
	{ id = "five_brews", group = BREW, title = "A brewer's shelf", text = "Carry five different brews at once.", any = BREWS, kinds = 5, after = "first_brew", xp = 25 },

	-- the Long Dusk
	{ id = "dusk", group = DUSK, title = "The sun stands still", text = "Stand in the Long Dusk.", place = "dusk", after = "mirror", xp = 40 },
	{ id = "sunstone", group = DUSK, title = "A piece of the sun", text = "Mine sunstone in the Glare.", any = { "Sunstone" }, after = "dusk", xp = 25 },
	{ id = "gold_country", group = DUSK, title = "Copper woods", text = "Walk into the Gold, where the sun hangs low.", biome = "gold", after = "dusk", xp = 20 },
	{ id = "long_night", group = DUSK, title = "The Long Night", text = "Walk into the frozen dark at the far end.", biome = "long_night", after = "gold_country", xp = 40 },
	{ id = "evensteel", group = DUSK, title = "Evensteel", text = "Smelt an evensteel ingot.", any = { "Evensteel ingot" }, after = "sunstone", xp = 30 },
}

return goals

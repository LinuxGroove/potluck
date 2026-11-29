--!strict
-- What every job trades, and what the peddler carries. A trade is what a
-- villager wants for what they give: `n` of `give` for everything in
-- `want`. Beads are what villages pay in: sell them what you've gathered
-- for beads, and spend beads on what they make.
--
-- `tier` is how well they must know you: 1 at once, 2 once you're a
-- regular and 3 once you're a friend (TRUST in main.luau). `stock` is how
-- many times a day they'll do it (8 if left out). Anything that names a
-- block or item from another creation (rails, brews, beehives) only shows
-- when that creation is in the world.
--
-- Nothing here may be bought back for less than it sells for, or beads
-- would grow on trees: main.luau checks, and says so in its log.

export type Trade = {
	tier: number,
	want: { [string]: number },
	give: string,
	n: number,
	stock: number?,
	-- a service rather than a thing: "way" tells you where the next village is
	does: string?,
	-- what a service is called on its button
	label: string?,
}

export type Job = {
	-- a villager's work, said in a sentence: "the baker"
	title: string,
	-- what stands by their door (the first that's in the world), and what
	-- goes on top of it
	station: { string },
	on_top: string?,
	-- what goes inside their house: two by the back wall, one by the bed
	-- (a table gets a candle on it) and one by the door
	inside: { string },
	trades: { Trade },
	-- what they say now and then
	lines: { string },
	-- what they say while they work
	work: { string },
}

local BEADS = "Beads"

local function sell(tier: number, what: string, k: number, beads: number?, stock: number?): Trade
	return { tier = tier, want = { [what] = k }, give = BEADS, n = beads or 1, stock = stock }
end

local function buy(tier: number, beads: number, what: string, n: number, stock: number?): Trade
	return { tier = tier, want = { [BEADS] = beads }, give = what, n = n, stock = stock }
end

local function swap(tier: number, want: { [string]: number }, what: string, n: number, stock: number?): Trade
	return { tier = tier, want = want, give = what, n = n, stock = stock or 16 }
end

local JOBS: { [string]: Job } = {
	Carpenter = {
		title = "the carpenter",
		station = { "Table" },
		inside = { "Crate", "Stool", "Table", "Barrel" },
		trades = {
			swap(1, { ["Oak log"] = 1 }, "Planks", 4),
			sell(1, "Oak log", 8),
			swap(1, { Planks = 3 }, "Fence", 2),
			swap(1, { Planks = 4 }, "Crate", 1),
			sell(2, "Birch log", 8),
			swap(2, { Planks = 6 }, "Table", 1),
			buy(2, 2, "Bookshelf", 1),
			buy(3, 2, "Barrel", 1),
		},
		lines = { "Mind the sawdust.", "Fresh planks today!", "Bring me a log or two." },
		work = { "Measure twice, cut once.", "Nearly square. Nearly.", "This one's for a cradle." },
	},
	Mason = {
		title = "the mason",
		station = { "Column" },
		inside = { "Barrel", "Lantern", "Table", "Stone bricks" },
		trades = {
			swap(1, { Sand = 3 }, "Glass", 2),
			swap(1, { Sandstone = 4 }, "Sandstone bricks", 4),
			sell(1, "Cobblestone", 16),
			swap(2, { Glass = 1, Stone = 2 }, "Lantern", 1),
			swap(2, { Cobblestone = 4 }, "Brazier", 1),
			buy(2, 1, "Mossy brick", 4),
			buy(3, 1, "Column", 2),
			buy(3, 1, "Slate", 8),
		},
		lines = { "Sand into glass, stone into light.", "Lovely day for a lantern.", "Got any sand?" },
		work = { "Tap, tap, there.", "Good stone sings.", "Square and true." },
	},
	Baker = {
		title = "the baker",
		station = { "Furnace", "Brazier" },
		inside = { "Barrel", "Hay", "Table", "Crate" },
		trades = {
			sell(1, "Wheat", 12),
			buy(1, 1, "Bread", 3),
			sell(1, "Berries", 10),
			buy(2, 1, "Pumpkin pie", 1),
			buy(2, 1, "Berry pie", 1),
			sell(2, "Egg", 6),
			buy(3, 2, "Honey cake", 1),
			buy(3, 1, "Porridge", 2),
		},
		lines = { "Smell that? Fresh out.", "Crusts are the best part.", "I'm always short of wheat." },
		work = { "Knead, fold, knead.", "Just a pinch more.", "Mind, that's hot!" },
	},
	Angler = {
		title = "the angler",
		station = { "Barrel" },
		inside = { "Crate", "Barrel", "Table", "Stool" },
		trades = {
			sell(1, "Raw fish", 6),
			buy(1, 1, "Cooked fish", 2),
			buy(1, 2, "Fishing rod", 1),
			buy(2, 3, "Bucket", 1),
			buy(2, 1, "Fish stew", 1),
			sell(2, "Reeds", 12),
			buy(3, 4, "Water bucket", 1),
			buy(3, 2, "Ice", 8),
		},
		lines = { "They're biting today.", "Smells like rain. Good.", "One got away. A big one." },
		work = { "Untangling. Always untangling.", "A new hook for the old rod.", "Patience. Patience." },
	},
	Weaver = {
		title = "the weaver",
		station = { "Cream wool" },
		on_top = "Red rug",
		inside = { "Light blue wool", "Crate", "Pink wool", "Lime wool" },
		trades = {
			sell(1, "Cream wool", 6),
			swap(1, { ["Cream wool"] = 2, ["Red flower"] = 1 }, "Red wool", 2),
			swap(1, { ["Cream wool"] = 2, ["Blue flower"] = 1 }, "Blue wool", 2),
			swap(1, { ["Cream wool"] = 2, Honey = 1 }, "Yellow wool", 2),
			sell(2, "Silk", 4),
			buy(2, 2, "Purple dye", 3),
			buy(2, 4, "Wool coat", 1),
			buy(3, 3, "Shears", 1),
		},
		lines = { "Over, under, over.", "Red flowers make the best red.", "Bring me wool and flowers.", "Blue and white make the sky." },
		work = { "Over, under, over, under.", "This pattern's my gran's.", "Nearly a whole bolt." },
	},
	Smith = {
		title = "the smith",
		station = { "Anvil", "Cobblestone" },
		on_top = nil,
		inside = { "Barrel", "Crate", "Table", "Stool" },
		trades = {
			sell(1, "Coal", 10),
			sell(1, "Raw copper", 4),
			buy(1, 4, "Copper pickaxe", 1, 2),
			sell(2, "Raw iron", 3),
			buy(2, 8, "Iron pickaxe", 1, 2),
			buy(2, 8, "Iron sword", 1, 2),
			buy(3, 5, "Shield", 1, 2),
			buy(3, 10, "Iron helmet", 1, 2),
		},
		lines = { "Hot iron waits for nobody.", "Coal! I need coal!", "That's a fine edge." },
		work = { "Clang. Clang. There.", "Hotter. Hotter...", "Into the trough, hiss!" },
	},
	Grower = {
		title = "the grower",
		station = { "Hay" },
		inside = { "Hay", "Barrel", "Table", "Crate" },
		trades = {
			buy(1, 1, "Seeds", 6),
			sell(1, "Potatoes", 10),
			sell(1, "Carrots", 10),
			sell(2, "Pumpkin", 2),
			buy(2, 1, "Apple", 4),
			buy(2, 4, "Watering can", 1, 2),
			buy(3, 4, "Sickle", 1, 2),
			buy(3, 3, "Berry bush", 1, 3),
		},
		lines = { "Rain tonight, I'd say.", "The carrots are coming on.", "Mind the rows!" },
		work = { "Weeds, weeds, weeds.", "Grow, little ones.", "That's a fine crop." },
	},
	Chandler = {
		title = "the chandler",
		station = { "Crate" },
		on_top = "Candle",
		inside = { "Barrel", "Candle", "Table", "Stool" },
		trades = {
			buy(1, 1, "Candle", 4),
			buy(1, 1, "Torch", 8),
			sell(1, "Honey", 6),
			sell(2, "Bristles", 4),
			buy(2, 2, "Lantern", 1),
			buy(3, 3, "Paper lantern", 2),
			buy(3, 2, "Brazier", 1),
		},
		lines = { "Light keeps the gloom off.", "Never go out without a torch.", "Wax, wick and a little patience." },
		work = { "Dip, cool, dip again.", "A good straight wick.", "That one's for the well." },
	},
	Tanner = {
		title = "the tanner",
		station = { "Barrel" },
		on_top = nil,
		inside = { "Crate", "Hay", "Table", "Barrel" },
		trades = {
			sell(1, "Leather", 4),
			sell(1, "Raw meat", 6),
			buy(1, 1, "Cooked meat", 2),
			buy(2, 3, "Leather", 2),
			buy(2, 2, "Leather cap", 1),
			buy(2, 2, "Leather boots", 1),
			buy(3, 3, "Leather leggings", 1),
			buy(3, 4, "Leather coat", 1),
		},
		lines = { "Good hide, that.", "Boars make the toughest leather.", "Stand downwind, friend." },
		work = { "Scrape, stretch, scrape.", "Supple as you like.", "Nearly a pair of boots." },
	},
	Herbalist = {
		title = "the herbalist",
		station = { "Brazier" },
		on_top = "Clay pot",
		inside = { "Clay pot", "Crate", "Table", "Bush" },
		trades = {
			sell(1, "Glowcap", 6),
			sell(1, "Red flower", 8),
			buy(1, 1, "Fern", 4),
			buy(2, 3, "Glimmer seeds", 2, 3),
			buy(2, 2, "Mending tea", 1, 3),
			sell(2, "Gloom dust", 2),
			buy(3, 4, "Digger's tonic", 1, 2),
			buy(3, 3, "Glowcap", 4),
		},
		lines = { "Everything grows for something.", "Glowcaps, from the deep. Lovely.", "Feeling peaky? I've just the thing." },
		work = { "Stir it sunwise.", "Not too much of that one.", "Smell that? Mint." },
	},
	Wayfinder = {
		title = "the wayfinder",
		station = { "Bookshelf" },
		inside = { "Bookshelf", "Bookshelf", "Table", "Stool" },
		trades = {
			{ tier = 1, want = { [BEADS] = 1 }, give = "", n = 0, does = "way", label = "The way to a village" },
			sell(1, "Feather", 6),
			buy(2, 4, "Torn map", 1, 2),
			buy(2, 3, "Rail", 8),
			buy(3, 6, "Cart", 1, 2),
			buy(3, 12, "Balloon basket", 1, 1),
		},
		lines = { "Every road goes somewhere.", "I've seen the snow and the sand.", "Need a way? Ask me." },
		work = { "North's that way. Mostly.", "Another line on the map.", "Here be... meadows." },
	},
	Beekeeper = {
		title = "the beekeeper",
		station = { "Beehive", "Hay" },
		inside = { "Barrel", "Crate", "Table", "Hay" },
		trades = {
			buy(1, 1, "Honey", 2),
			sell(1, "White flower", 10),
			sell(1, "Violet flower", 10),
			buy(2, 1, "Candle", 4),
			buy(2, 1, "Honey cake", 1),
			buy(3, 6, "Beehive", 1, 2),
		},
		lines = { "Hear them hum? Happy bees.", "Walk slow near the hives.", "Flowers make the honey." },
		work = { "Easy, my lovelies.", "A fine full comb.", "Hush now, hush." },
	},
	Bowyer = {
		title = "the bowyer",
		station = { "Stake" },
		inside = { "Crate", "Barrel", "Table", "Stool" },
		trades = {
			buy(1, 1, "Arrow", 8),
			sell(1, "Feather", 6),
			sell(1, "Flint", 8),
			buy(2, 3, "Bow", 1, 2),
			buy(2, 2, "Sling", 1, 2),
			buy(3, 3, "Spear", 1, 2),
			buy(3, 2, "Arrow", 20),
		},
		lines = { "Straight shafts fly true.", "Got feathers? I need feathers.", "Steady hands, steady aim." },
		work = { "A little more off the end.", "Bend, but don't break.", "Feather, feather, feather." },
	},
}

-- What the peddler might carry: each visit brings a handful of these, and
-- he'll buy one or two things too.
local PEDDLER: { Trade } = {
	buy(1, 1, "Cactus", 4, 3),
	buy(1, 1, "Ice", 6, 3),
	buy(1, 1, "Snow", 8, 3),
	buy(1, 1, "Reeds", 6, 3),
	buy(1, 1, "Sand", 16, 3),
	buy(1, 1, "Slate", 16, 3),
	buy(1, 1, "Birch log", 6, 3),
	buy(1, 2, "Glowcap", 4, 3),
	buy(1, 3, "Glimmer seeds", 2, 2),
	buy(1, 4, "Gloom dust", 2, 2),
	buy(1, 6, "Crystal", 1, 2),
	buy(1, 8, "Gold ingot", 1, 2),
	buy(1, 16, "Moonsilver ingot", 1, 1),
	buy(1, 5, "Torn map", 1, 1),
	buy(1, 12, "Balloon basket", 1, 1),
	buy(1, 10, "Wooden music box", 1, 1),
	buy(1, 3, "Berry bush", 1, 2),
	buy(1, 1, "Red flower", 4, 3),
	buy(1, 1, "Blue flower", 4, 3),
	buy(1, 1, "Violet flower", 4, 3),
	buy(1, 1, "Apple", 4, 3),
	buy(1, 2, "Honey", 3, 3),
	buy(1, 3, "Mending tea", 1, 2),
	buy(1, 5, "Stoneheart tonic", 1, 1),
}
local PEDDLER_BUYS: { Trade } = {
	sell(1, "Crystal", 1, 2, 4),
	sell(1, "Gold ingot", 1, 3, 4),
	sell(1, "Silk", 3, 1, 4),
	sell(1, "Ember", 2, 1, 4),
	sell(1, "Feather", 5, 1, 4),
}

return {
	BEADS = BEADS,
	JOBS = JOBS,
	PEDDLER = PEDDLER,
	PEDDLER_BUYS = PEDDLER_BUYS,
}

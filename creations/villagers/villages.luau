--!strict
-- How a village is laid out and built: a street with a well in the middle,
-- houses either side facing it (one for each villager, with their work by
-- the door), lamps along the way and, where a grower lives, a field at one
-- end. Everything's in the style of the land it stands on (STYLES), and
-- only natural ground is dug or built on, so nothing a player made is
-- touched.
--
-- Places in a village are by how far along the street (u) and across it
-- (w), and how far up (h) from the street's level.

local world = require("@potluck/world@0.32")
local trades = require("./trades")

export type House = { job: string, name: string, u: number, side: number }
export type Village = {
	id: string,
	name: string,
	at: vector,
	along_x: boolean,
	style: string,
	houses: { House },
	field: boolean,
	built: boolean,
	planned: boolean?,
}

export type Style = {
	-- the walls, their corners, the floor and the stones under the house
	wall: string,
	frame: string,
	floor: string,
	base: string,
	-- the roof: its blocks, the stairs down its slopes, the beam along its
	-- ridge and the slabs along the ridge and the eaves; a flat roof has a
	-- low wall round it (parapet)
	roof: string,
	stairs: string,
	slab: string,
	ridge: string,
	flat: boolean?,
	parapet: string?,
	-- the floor's a block up off the ground, on posts
	raised: boolean?,
	door: string,
	window: string,
	street: string,
	square: string,
	-- the well's stones, and the low wall round its top
	well: string,
	rim: string,
	post: string,
	-- what the ground is, and under it, where it's built up
	ground: string,
	fill: string,
	-- jobs that live here, likeliest first
	jobs: { string },
	-- now and then by the street
	plants: { string },
}

local STYLES: { [string]: Style } = {
	meadow = {
		wall = "Planks", frame = "Oak log", floor = "Planks", base = "Cobblestone",
		roof = "Hay", stairs = "Hay stairs", slab = "Hay slab", ridge = "Oak log", door = "Oak door",
		window = "Glass", street = "Gravel", square = "Cobblestone", well = "Cobblestone", rim = "Cobblestone wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Grower", "Baker", "Weaver", "Beekeeper", "Carpenter", "Smith", "Chandler", "Herbalist", "Wayfinder", "Tanner", "Bowyer" },
		plants = { "Red flower", "Blue flower", "White flower", "Tall grass", "Clover", "Yellow flower" },
	},
	forest = {
		wall = "Planks", frame = "Oak log", floor = "Pine planks", base = "Mossy brick",
		roof = "Pine planks", stairs = "Pine stairs", slab = "Pine slab", ridge = "Oak log", door = "Oak door",
		window = "Glass", street = "Gravel", square = "Mossy brick", well = "Mossy brick", rim = "Mossy brick wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Carpenter", "Herbalist", "Bowyer", "Grower", "Beekeeper", "Tanner", "Wayfinder", "Chandler", "Baker" },
		plants = { "Fern", "Tall grass", "Violet flower", "Bush", "Brown mushroom" },
	},
	birch = {
		wall = "Birch planks", frame = "Birch log", floor = "Birch planks", base = "Cobblestone",
		roof = "Terracotta", stairs = "Terracotta stairs", slab = "Terracotta slab", ridge = "Birch log", door = "Birch door",
		window = "Glass", street = "Gravel", square = "Cobblestone", well = "Cobblestone", rim = "Cobblestone wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Herbalist", "Beekeeper", "Carpenter", "Weaver", "Bowyer", "Wayfinder", "Chandler", "Grower" },
		plants = { "White flower", "Fern", "Tall grass", "Blue flower" },
	},
	pine = {
		wall = "Pine planks", frame = "Pine log", floor = "Pine planks", base = "Cobblestone",
		roof = "Slate", stairs = "Slate stairs", slab = "Slate slab", ridge = "Pine log", door = "Pine door",
		window = "Glass", street = "Gravel", square = "Cobblestone", well = "Cobblestone", rim = "Cobblestone wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Carpenter", "Tanner", "Bowyer", "Smith", "Angler", "Wayfinder", "Chandler", "Herbalist" },
		plants = { "Fern", "Bush", "Tall grass", "Red mushroom" },
	},
	snow = {
		wall = "Pine log", frame = "Stone bricks", floor = "Pine planks", base = "Cobblestone",
		roof = "Pine planks", stairs = "Pine stairs", slab = "Pine slab", ridge = "Pine log", door = "Pine door",
		window = "Glass", street = "Gravel", square = "Stone bricks", well = "Stone bricks", rim = "Stone brick wall", post = "Fence",
		ground = "Snow", fill = "Dirt",
		jobs = { "Tanner", "Smith", "Angler", "Weaver", "Mason", "Wayfinder", "Chandler", "Bowyer" },
		plants = {},
	},
	mountain = {
		wall = "Cobblestone", frame = "Pine log", floor = "Pine planks", base = "Stone",
		roof = "Slate", stairs = "Slate stairs", slab = "Slate slab", ridge = "Slate", door = "Pine door",
		window = "Glass", street = "Gravel", square = "Stone bricks", well = "Stone bricks", rim = "Stone brick wall", post = "Fence",
		ground = "Grass", fill = "Stone",
		jobs = { "Smith", "Mason", "Tanner", "Wayfinder", "Chandler", "Weaver", "Herbalist" },
		plants = { "Tall grass", "Heather" },
	},
	desert = {
		wall = "Sandstone", frame = "Sandstone bricks", floor = "Sandstone bricks", base = "Sandstone bricks",
		roof = "Sandstone bricks", stairs = "Sandstone brick stairs", slab = "Sandstone brick slab", ridge = "Sandstone bricks", flat = true, parapet = "Sandstone brick wall", door = "Palm door",
		window = "Air", street = "Sandstone", square = "Sandstone bricks", well = "Sandstone bricks", rim = "Sandstone brick wall", post = "Sandstone bricks",
		ground = "Sand", fill = "Sand",
		jobs = { "Mason", "Weaver", "Herbalist", "Smith", "Wayfinder", "Baker", "Chandler", "Tanner" },
		plants = { "Cactus", "Dry bush" },
	},
	badlands = {
		wall = "Red sandstone", frame = "Terracotta", floor = "Redwood planks", base = "Terracotta",
		roof = "Terracotta", stairs = "Terracotta stairs", slab = "Terracotta slab", ridge = "Terracotta", flat = true, parapet = "Red sandstone wall", door = "Redwood door",
		window = "Air", street = "Red sand", square = "Red sandstone", well = "Red sandstone", rim = "Red sandstone wall", post = "Fence",
		ground = "Red sand", fill = "Red sand",
		jobs = { "Mason", "Smith", "Tanner", "Wayfinder", "Chandler", "Herbalist", "Weaver" },
		plants = { "Dry bush", "Cactus" },
	},
	savanna = {
		wall = "Terracotta", frame = "Palm log", floor = "Palm planks", base = "Red sandstone",
		roof = "Hay", stairs = "Hay stairs", slab = "Hay slab", ridge = "Hay", door = "Palm door",
		window = "Air", street = "Gravel", square = "Red sandstone", well = "Red sandstone", rim = "Red sandstone wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Grower", "Tanner", "Bowyer", "Weaver", "Baker", "Beekeeper", "Wayfinder", "Smith" },
		plants = { "Dry bush", "Tall grass" },
	},
	marsh = {
		wall = "Willow planks", frame = "Willow log", floor = "Willow planks", base = "Willow log", raised = true,
		roof = "Hay", stairs = "Hay stairs", slab = "Hay slab", ridge = "Willow log", door = "Willow door",
		window = "Glass", street = "Willow planks", square = "Willow planks", well = "Mossy brick", rim = "Mossy brick wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Angler", "Herbalist", "Grower", "Carpenter", "Chandler", "Wayfinder", "Weaver" },
		plants = { "Reeds", "Fern", "Tall grass" },
	},
	beach = {
		wall = "Sandstone", frame = "Palm log", floor = "Palm planks", base = "Sandstone",
		roof = "Palm planks", stairs = "Palm stairs", slab = "Palm slab", ridge = "Palm log", door = "Palm door",
		window = "Glass", street = "Sandstone", square = "Sandstone bricks", well = "Sandstone bricks", rim = "Sandstone brick wall", post = "Fence",
		ground = "Sand", fill = "Sand",
		jobs = { "Angler", "Mason", "Weaver", "Baker", "Wayfinder", "Chandler", "Bowyer" },
		plants = { "Reeds", "Dry bush" },
	},
	maple = {
		wall = "Maple planks", frame = "Maple log", floor = "Planks", base = "Cobblestone",
		roof = "Slate", stairs = "Slate stairs", slab = "Slate slab", ridge = "Maple log", door = "Maple door",
		window = "Glass", street = "Gravel", square = "Cobblestone", well = "Cobblestone", rim = "Cobblestone wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Carpenter", "Beekeeper", "Baker", "Herbalist", "Grower", "Chandler", "Wayfinder", "Bowyer", "Weaver" },
		plants = { "Fern", "Orange flower", "Tall grass", "Brown mushroom" },
	},
	redwood = {
		wall = "Redwood planks", frame = "Redwood log", floor = "Redwood planks", base = "Mossy brick",
		roof = "Planks", stairs = "Oak stairs", slab = "Oak slab", ridge = "Redwood log", door = "Redwood door",
		window = "Glass", street = "Gravel", square = "Mossy brick", well = "Mossy brick", rim = "Mossy brick wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Carpenter", "Bowyer", "Tanner", "Herbalist", "Wayfinder", "Angler", "Chandler", "Smith" },
		plants = { "Fern", "Red mushroom", "Brown mushroom", "Bush" },
	},
	rainforest = {
		wall = "Mahogany planks", frame = "Mahogany log", floor = "Mahogany planks", base = "Mossy cobblestone", raised = true,
		roof = "Hay", stairs = "Hay stairs", slab = "Hay slab", ridge = "Mahogany log", door = "Mahogany door",
		window = "Air", street = "Mahogany planks", square = "Mossy cobblestone", well = "Mossy cobblestone", rim = "Mossy cobblestone wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Herbalist", "Grower", "Beekeeper", "Bowyer", "Weaver", "Wayfinder", "Chandler", "Angler" },
		plants = { "Orchid", "Fern", "Bush", "Tall grass" },
	},
	swamp = {
		wall = "Cypress planks", frame = "Cypress log", floor = "Cypress planks", base = "Cypress log", raised = true,
		roof = "Mud bricks", stairs = "Mud brick stairs", slab = "Mud brick slab", ridge = "Cypress log", door = "Cypress door",
		window = "Glass", street = "Cypress planks", square = "Cypress planks", well = "Mud bricks", rim = "Mud brick wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Angler", "Herbalist", "Chandler", "Tanner", "Grower", "Wayfinder", "Carpenter" },
		plants = { "Reeds", "Fern", "Tall grass" },
	},
	blossom = {
		wall = "Plum planks", frame = "Plum log", floor = "Plum planks", base = "Smooth stone",
		roof = "Polished slate", stairs = "Polished slate stairs", slab = "Polished slate slab", ridge = "Plum log", door = "Plum door",
		window = "Glass", street = "Gravel", square = "Smooth stone", well = "Stone bricks", rim = "Stone brick wall", post = "Fence",
		ground = "Grass", fill = "Dirt",
		jobs = { "Beekeeper", "Grower", "Weaver", "Herbalist", "Baker", "Chandler", "Wayfinder", "Carpenter" },
		plants = { "Bluebells", "Pink flower", "Fallen petals", "Tall grass" },
	},
}

-- Which style for each kind of land (world.biome).
local BY_BIOME: { [string]: string } = {
	island = "meadow", meadow = "meadow", forest = "forest", birchwood = "birch", pinewood = "pine",
	snowfield = "snow", mountain = "mountain", desert = "desert", savanna = "savanna", marsh = "marsh", beach = "beach",
	maplewood = "maple", redwoods = "redwood", badlands = "badlands", flower_fields = "meadow", heath = "meadow",
	rainforest = "rainforest", swamp = "swamp", blossom_grove = "blossom",
}

-- Where the houses stand along the street, and the field beyond its end.
local SLOTS: { { number } } = {
	{ -6, -1 }, { 6, 1 }, { 6, -1 }, { -6, 1 }, { -14, -1 }, { 14, 1 }, { 14, -1 }, { -14, 1 },
}
local STREET = 19 -- the street runs from -STREET to STREET
local FIELD = { 21, 27 } -- and the field from here to here, beyond its +u end
local DEPTH = 7 -- from the street's middle to a house's middle

-- what may be dug, built over or leveled
local NATURAL: { [string]: boolean } = {
	Grass = true, Dirt = true, Stone = true, Sand = true, Gravel = true, Snow = true, Sandstone = true, Slate = true, Ice = true, Water = true,
	["Red sand"] = true, ["Red sandstone"] = true, Terracotta = true, Granite = true, Marble = true, Basalt = true,
	["Tall grass"] = true, Fern = true, Bush = true, ["Dry bush"] = true, Cactus = true, Reeds = true, Glowcap = true,
	["Red flower"] = true, ["Blue flower"] = true, ["White flower"] = true, ["Violet flower"] = true,
	["Orange flower"] = true, ["Yellow flower"] = true, ["Pink flower"] = true, Lavender = true, Heather = true, Clover = true,
	["Brown mushroom"] = true, ["Red mushroom"] = true,
	Mud = true, Vines = true, Orchid = true, ["Hanging moss"] = true, ["Lily pad"] = true, ["Fallen petals"] = true, Bluebells = true,
	Kelp = true, ["Sea grass"] = true,
	["Coal ore"] = true, ["Copper ore"] = true, ["Iron ore"] = true, ["Gold ore"] = true,
}
-- what stands on the ground or hangs over it, rather than being it
local STANDING: { [string]: boolean } = {
	["Tall grass"] = true, Fern = true, Bush = true, ["Dry bush"] = true, Cactus = true, Reeds = true,
	["Red flower"] = true, ["Blue flower"] = true, ["White flower"] = true, ["Violet flower"] = true,
	["Orange flower"] = true, ["Yellow flower"] = true, ["Pink flower"] = true, Lavender = true, Heather = true, Clover = true,
	["Brown mushroom"] = true, ["Red mushroom"] = true,
	Vines = true, Orchid = true, ["Hanging moss"] = true, ["Lily pad"] = true, ["Fallen petals"] = true, Bluebells = true,
	Kelp = true, ["Sea grass"] = true,
}
-- every wood's trees are natural, and stand on the ground
for _, wood in { "Oak", "Birch", "Pine", "Maple", "Willow", "Palm", "Redwood", "Mahogany", "Cypress", "Plum" } do
	NATURAL[wood .. " log"] = true
	STANDING[wood .. " log"] = true
end
for _, leaves in {
	"Oak leaves", "Birch leaves", "Pine needles", "Maple leaves", "Willow leaves", "Palm fronds", "Redwood needles",
	"Mahogany leaves", "Cypress leaves", "Plum blossom",
} do
	NATURAL[leaves] = true
	STANDING[leaves] = true
end

-- Whether a block or item is in this world: roof tiles, furnaces and
-- anvils come from other creations.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

-- the first of these that's in the world
local function first(names: { string }): string?
	for _, n in names do
		if exists(n) then
			return n
		end
	end
	return nil
end

-- the same number from 0 to 1 every time, for a place and a purpose
local function hash(x: number, z: number, n: number): number
	local h = (math.floor(x) * 73856093 + math.floor(z) * 19349663 + n * 83492791) % 1000003
	return (h * 7919 % 1000003) / 1000003
end

-- A place in a village, by along (u), up from the street (h) and across (w).
local function spot(v: Village, u: number, h: number, w: number): vector
	if v.along_x then
		return vector.create(v.at.x + u, v.at.y + h, v.at.z + w)
	end
	return vector.create(v.at.x + w, v.at.y + h, v.at.z + u)
end

-- The middle of a block, a little above its floor, for walking to.
local function stand(v: Village, u: number, h: number, w: number): vector
	return spot(v, u, h, w) + vector.create(0.5, 0.05, 0.5)
end

-- A place in a house, by across it (a, the same way as u), up (h) and in
-- toward the street (b: 2 is the front wall, 3 the step outside it).
local function house_spot(v: Village, hs: House, a: number, h: number, b: number): vector
	return spot(v, hs.u + a, h, hs.side * (DEPTH - b))
end

-- the way a block that turns faces, toward the street from a house
local function facing(v: Village, hs: House): string
	if v.along_x then
		return if hs.side < 0 then "south" else "north"
	end
	return if hs.side < 0 then "east" else "west"
end

-- and the way away from the street, toward a house's back wall
local function away(v: Village, hs: House): string
	if v.along_x then
		return if hs.side < 0 then "north" else "south"
	end
	return if hs.side < 0 then "west" else "east"
end

-- the colors a house's bed may be
local BEDS = { "Red", "Blue", "Green", "Yellow", "Light blue", "Brown", "Orange", "Purple", "Cyan", "Pink", "Lime", "Gray" }

-- The height a house's floor is at: a block up on raised floors.
local function floor_h(v: Village): number
	return if STYLES[v.style].raised then 1 else 0
end

-- Where a villager goes in their day, for walking: inside their house,
-- in its doorway, on the step outside, at their work by the door, out on
-- the street in front, and by the well.
local function places(v: Village, i: number): { [string]: vector }
	local hs = v.houses[i]
	local f = floor_h(v)
	local well = (i % 4) - 1.5
	return {
		inside = house_spot(v, hs, 0, f + 1, 0) + vector.create(0.5, 0.05, 0.5),
		door = house_spot(v, hs, 0, f + 1, 2) + vector.create(0.5, 0.05, 0.5),
		porch = house_spot(v, hs, 0, 1, 3) + vector.create(0.5, 0.05, 0.5),
		work = house_spot(v, hs, -1, 1, 3) + vector.create(0.5, 0.05, 0.5),
		station = house_spot(v, hs, -2, 1, 3) + vector.create(0.5, 0.5, 0.5),
		street = stand(v, hs.u, 1, 0),
		well = stand(v, well * 1.4, 1, if i % 2 == 0 then 2 else -2),
		gate = stand(v, FIELD[1] - 1, 1, 0),
		field = stand(v, FIELD[1] + 1 + (i % 4), 1, if i % 2 == 0 then 1 else -1),
	}
end

-- ---- finding a place ----

-- The ground at a column, under any plant or tree on it; and what it is.
local function ground(x: number, z: number): (number, string)
	local y = world.top(x, z)
	for _ = 1, 24 do
		local b = world.block(vector.create(x, y, z))
		if not STANDING[b] then
			return y, b
		end
		y -= 1
	end
	return y, world.block(vector.create(x, y, z))
end

local SEA = 19

-- Whether a village fits with its middle at x, z, running along x or z, and
-- if so the street's level and the style. Only natural, dry ground that's
-- already there will do, nearly level.
local function fits(x: number, z: number, along_x: boolean, field: boolean): (number?, string?)
	local biome = world.biome(vector.create(x, 0, z))
	local style = BY_BIOME[biome]
	if style == nil then
		return nil, nil
	end
	local heights = {}
	local v: Village = { id = "", name = "", at = vector.create(x, 0, z), along_x = along_x, style = style, houses = {}, field = field, built = false }
	local reach = if field then FIELD[2] else STREET
	for _, u in { -STREET, -10, 0, 10, STREET, reach } do
		for _, w in { -10, -4, 0, 4, 10 } do
			local p = spot(v, u, 0, w)
			local y, b = ground(p.x, p.z)
			if b == "Water" or b == "Ice" or b == "Air" or not NATURAL[b] or y <= SEA then
				return nil, nil
			end
			table.insert(heights, y)
		end
	end
	table.sort(heights)
	if heights[#heights] - heights[1] > 5 then
		return nil, nil
	end
	-- on the island its land says what it is
	if biome == "island" then
		local _, b = ground(x, z)
		if b == "Sand" then
			style = "beach"
		elseif b == "Snow" then
			style = "snow"
		end
	end
	return heights[(#heights + 1) // 2], style
end

-- Names for villages: a first half and a second, the same for a place.
local FIRST = {
	"Ash", "Bram", "Clover", "Dun", "Elder", "Fern", "Gold", "Hollow", "Juniper", "Kettle", "Lark", "Marrow", "Nettle", "Oat",
	"Pebble", "Quill", "Rush", "Sorrel", "Thistle", "Willow", "Yarrow", "Briar", "Copper", "Dapple", "Ember", "Fallow", "Honey", "Moss",
}
local SECOND = {
	"brook", "by", "combe", "dale", "field", "ford", "gate", "ham", "hollow", "hurst", "ley", "mere", "stead", "ton", "wick", "well", "bury", "thorpe",
}
-- and for the folk who live in them
local FOLK = {
	"Alder", "Bramble", "Briony", "Clem", "Dell", "Edda", "Fen", "Garnet", "Hollis", "Isla", "Jory", "Kit", "Linden", "Marlo", "Nell", "Odo",
	"Perrin", "Quince", "Rue", "Sorrel", "Tamsin", "Ula", "Vesper", "Wren", "Yara", "Zeb", "Ansel", "Bea", "Cass", "Dov", "Elin", "Faye",
	"Gil", "Hob", "Ines", "Jem", "Kerra", "Lio", "Maude", "Nico", "Orla", "Pip", "Rosalind", "Sim", "Tobin", "Una", "Vale", "Wynn",
}

local function pick(list: { string }, x: number, z: number, n: number): string
	return list[math.floor(hash(x, z, n) * #list) + 1]
end

-- Lays out a new village at x, z: its houses, who lives in each and its name.
local function plan_village(id: string, x: number, y: number, z: number, along_x: boolean, style: string, field: boolean): Village
	local st = STYLES[style]
	local count = 4 + math.floor(hash(x, z, 5) * 4) -- 4 to 7 houses
	local jobs: { string } = {}
	-- the likeliest jobs first, shuffled a little
	local pool = table.clone(st.jobs)
	for i = #pool, 2, -1 do
		local j = math.floor(hash(x, z, 40 + i) * i) + 1
		if j < i - 2 then
			j = i - 2
		end
		pool[i], pool[j] = pool[j], pool[i]
	end
	for i = 1, math.min(count, #pool) do
		table.insert(jobs, pool[i])
	end
	local houses: { House } = {}
	local used: { [string]: boolean } = {}
	for i, job in jobs do
		local name = pick(FOLK, x, z, 60 + i)
		local k = 0
		while used[name] and k < 10 do
			k += 1
			name = pick(FOLK, x + k, z, 60 + i)
		end
		used[name] = true
		table.insert(houses, { job = job, name = name, u = SLOTS[i][1], side = SLOTS[i][2] })
	end
	local has_grower = table.find(jobs, "Grower") ~= nil
	return {
		id = id,
		name = pick(FIRST, x, z, 1) .. pick(SECOND, x, z, 2),
		at = vector.create(x, y, z),
		along_x = along_x,
		style = style,
		houses = houses,
		field = field and has_grower,
		built = false,
	}
end

-- ---- building ----

-- A piece of work: level a column, or put a block down.
export type Work = { kind: string, at: vector, name: string?, facing: string?, top: string?, fill: string? }

-- Lays out everything a village is, to be done a little at a time.
local function plan_build(v: Village): { Work }
	local st = STYLES[v.style]
	local work: { Work } = {}
	local function put(at: vector, name: string?, face: string?)
		if name then
			table.insert(work, { kind = "block", at = at, name = name, facing = face })
		end
	end
	local function block(u: number, h: number, w: number, name: string?, face: string?)
		put(spot(v, u, h, w), name, face)
	end
	-- the ground, level, and clear of trees
	local reach = if v.field then FIELD[2] + 1 else STREET + 1
	for u = -STREET - 1, reach do
		for w = -11, 11 do
			table.insert(work, { kind = "level", at = spot(v, u, 0, w), top = st.ground, fill = st.fill })
		end
	end
	local roof = first({ st.roof, "Planks" }) or "Planks"
	local ridge = first({ st.ridge, roof }) or roof
	-- the street, the square and the well
	-- (what's put down first stays, so the well's cells are left to it)
	local function by_well(u: number, w: number): boolean
		return math.abs(u) <= 1 and math.abs(w) <= 1
	end
	for u = -STREET, STREET do
		for w = -1, 1 do
			if not by_well(u, w) then
				block(u, 0, w, if math.abs(u) <= 3 then st.square else st.street)
			end
		end
	end
	for u = -3, 3 do
		for w = -3, 3 do
			if not by_well(u, w) and math.abs(w) > 1 then
				block(u, 0, w, st.square)
			end
		end
	end
	local rim = first({ st.rim, st.well }) or st.well
	local slab = first({ st.slab, "Oak slab" }) or roof
	for u = -1, 1 do
		for w = -1, 1 do
			if u == 0 and w == 0 then
				for h = -3, 0 do
					block(u, h, w, "Water")
				end
			else
				for h = -3, 0 do
					block(u, h, w, st.well)
				end
				-- a low wall round its top
				block(u, 1, w, rim)
			end
		end
	end
	-- posts at the corners, under a cover
	for _, c in { { -1, -1 }, { 1, -1 }, { -1, 1 }, { 1, 1 } } do
		block(c[1], 2, c[2], rim)
		block(c[1], 3, c[2], rim)
	end
	for u = -1, 1 do
		for w = -1, 1 do
			block(u, 4, w, if st.flat then roof else slab)
		end
	end
	block(0, 3, 0, "Lantern")
	-- lamps along the street, and a plant here and there
	for _, l in { { -STREET, -2 }, { -STREET, 2 }, { STREET, -2 }, { STREET, 2 }, { -10, -2 }, { 10, 2 } } do
		block(l[1], 1, l[2], st.post)
		block(l[1], 2, l[2], st.post)
		block(l[1], 3, l[2], "Lantern")
	end
	if #st.plants > 0 then
		for u = -STREET, STREET, 3 do
			for _, w in { -3, 3 } do
				local p = spot(v, u, 1, w)
				if math.abs(u) > 4 and hash(p.x, p.z, 7) < 0.3 then
					local plant = st.plants[math.floor(hash(p.x, p.z, 8) * #st.plants) + 1]
					block(u, 1, w, plant)
				end
			end
		end
	end
	-- the houses
	local f = floor_h(v)
	local stairs = first({ st.stairs, "Oak stairs" }) or roof
	local door = first({ st.door, "Oak door" }) or "Air"
	local parapet = first({ st.parapet or st.frame, st.frame }) or st.frame
	for _, hs in v.houses do
		local function at(a: number, h: number, b: number, name: string?, face: string?)
			put(house_spot(v, hs, a, h, b), name, face)
		end
		local front, back = facing(v, hs), away(v, hs)
		-- the floor, on stones (or on posts, raised)
		for a = -2, 2 do
			for b = -2, 2 do
				local edge = math.abs(a) == 2 or math.abs(b) == 2
				if f > 0 then
					-- posts at the corners, on the ground
					at(a, 0, b, if math.abs(a) == 2 and math.abs(b) == 2 then st.base else st.fill)
					at(a, 1, b, if edge then st.frame else st.floor)
				else
					at(a, 0, b, if edge then st.base else st.floor)
				end
			end
		end
		-- the walls, with corners, a door and windows
		for h = f + 1, f + 3 do
			for a = -2, 2 do
				for b = -2, 2 do
					local corner = math.abs(a) == 2 and math.abs(b) == 2
					local edge = math.abs(a) == 2 or math.abs(b) == 2
					if corner then
						at(a, h, b, st.frame)
					elseif edge then
						local doorway = a == 0 and b == 2 and h < f + 3
						local window = h == f + 2 and ((b == 0 and math.abs(a) == 2) or (a == 0 and b == -2) or (math.abs(a) == 1 and b == 2))
						if doorway then
							-- the door brings its upper half, so that's left clear for it
							if h == f + 1 then
								at(a, h + 1, b, "Air")
								at(a, h, b, door, front)
							end
						elseif window then
							at(a, h, b, st.window)
						else
							at(a, h, b, if h == f + 3 then st.frame else st.wall)
						end
					else
						at(a, h, b, "Air")
					end
				end
			end
		end
		-- a step up to a raised floor
		if f > 0 then
			at(0, 1, 3, "Air")
		end
		-- the roof
		local r = f + 4
		if st.flat then
			for a = -2, 2 do
				for b = -2, 2 do
					at(a, r, b, roof)
					if math.abs(a) == 2 or math.abs(b) == 2 then
						at(a, r + 1, b, parapet)
					end
				end
			end
		else
			-- stairs up both slopes to a beam along the ridge, capped with
			-- slabs, and slabs out along the eaves
			for step = 0, 2 do
				local b = 3 - step
				for a = -3, 3 do
					at(a, r + step, b, stairs, back)
					at(a, r + step, -b, stairs, front)
				end
				-- the gable ends, and the attic's air
				if b > 1 then
					for bb = -(b - 1), b - 1 do
						for a = -2, 2 do
							at(a, r + step, bb, if math.abs(a) == 2 then st.wall else "Air")
						end
					end
				end
			end
			for a = -3, 3 do
				at(a, r + 2, 0, ridge)
				at(a, r + 3, 0, slab)
				at(a, r, 4, slab)
				at(a, r, -4, slab)
			end
		end
		-- inside: a light, a bed by the back wall and what they keep
		at(0, f + 3, 0, "Lantern")
		local job = hs.job
		local inside = { "Crate", "Barrel" }
		local station = { "Crate" }
		local on_top: string? = nil
		local def = trades.JOBS[job]
		if def then
			inside = def.inside
			station = def.station
			on_top = def.on_top
		end
		local spot_at = house_spot(v, hs, 0, 0, 0)
		local color = BEDS[math.floor(hash(spot_at.x, spot_at.z, 11) * #BEDS) + 1]
		at(1, f + 1, 0, first({ color .. " bed", "Red bed" }), back)
		at(0, f + 1, 0, first({ color .. " rug" }))
		at(-1, f + 1, -1, first({ inside[1] or "Crate", "Crate" }))
		at(0, f + 1, -1, first({ inside[2] or "Barrel", "Barrel" }))
		at(-1, f + 1, 0, first({ inside[3] or "Table", "Crate" }))
		if (inside[3] or "Table") == "Table" then
			at(-1, f + 2, 0, "Candle")
		end
		at(1, f + 1, 1, if inside[4] then first({ inside[4], "Stool" }) else nil)
		-- their work, by the door
		at(-2, 1, 3, first(station) or "Crate", front)
		at(-2, 2, 3, on_top)
		-- the path to the street
		for b = 4, 6 do
			at(0, 0, b, st.street)
			at(0, 1, b, "Air")
		end
		at(0, 0, 3, st.street)
	end
	-- the field: crops either side of a ditch, fenced
	if v.field then
		for u = FIELD[1] - 1, FIELD[2] + 1 do
			for w = -4, 4 do
				local edge = u == FIELD[1] - 1 or u == FIELD[2] + 1 or math.abs(w) == 4
				if edge then
					local gate = u == FIELD[1] - 1 and w == 0
					block(u, 1, w, if gate then "Air" else "Fence")
				elseif w == 0 and u > FIELD[1] and u < FIELD[2] then
					block(u, 0, w, "Water")
				elseif w ~= 0 then
					block(u, 0, w, "Farmland")
					block(u, 1, w, if w < 0 then "Wheat" else "Carrots")
				end
			end
		end
		for u = STREET + 1, FIELD[1] - 1 do
			block(u, 0, 0, st.street)
		end
	end
	return work
end

-- The crops in a village's field, for growing back once they're picked.
local function crops(v: Village): { { any } }
	local list = {}
	if not v.field then
		return list
	end
	for u = FIELD[1], FIELD[2] do
		for w = -3, 3 do
			if w ~= 0 then
				table.insert(list, { spot(v, u, 1, w), if w < 0 then "Wheat" else "Carrots" })
			end
		end
	end
	return list
end

-- Does one piece of work, and says how much it took.
local function step(w: Work): number
	if w.kind == "level" then
		local at = w.at
		local top = world.top(at.x, at.z)
		local cost = 1
		-- clear what stands over the level, up through any tree
		for y = math.max(top, at.y + 1), at.y + 1, -1 do
			local p = vector.create(at.x, y, at.z)
			local b = world.block(p)
			cost += 1
			if NATURAL[b] then
				world.set_block(p, "Air")
			end
		end
		-- and build up under it, or cut it down to it
		local y, b = ground(at.x, at.z)
		if y > at.y then
			y = at.y
		end
		for h = y + 1, at.y - 1 do
			world.set_block(vector.create(at.x, h, at.z), w.fill or "Dirt")
			cost += 1
		end
		local here_b = world.block(at)
		if NATURAL[here_b] or here_b == "Air" or here_b == "Water" then
			world.set_block(at, w.top or "Grass")
		end
		return cost + 2
	end
	local name = w.name or "Air"
	local b = world.block(w.at)
	if b == name then
		return 1
	end
	if NATURAL[b] or b == "Air" then
		if exists(name) then
			world.set_block(w.at, name, w.facing)
		end
	end
	return 2
end

return {
	STYLES = STYLES,
	BY_BIOME = BY_BIOME,
	STREET = STREET,
	FIELD = FIELD,
	exists = exists,
	hash = hash,
	spot = spot,
	house_spot = house_spot,
	floor_h = floor_h,
	places = places,
	fits = fits,
	plan_village = plan_village,
	plan_build = plan_build,
	crops = crops,
	step = step,
}

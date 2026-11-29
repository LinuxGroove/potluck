--!strict
-- The Deep Kitchen: long ago the island's first potluck was held in a feast
-- hall that's now deep under the ground. When a player wanders far enough
-- down, one opens in the rock near them with a low passage to where they
-- are: sandstone walls under oak beams, a long table laid with candles and
-- stools, a hearth at the east end with a campfire and a cooking pot, a
-- larder of barrels and crates at the west end, and along the north wall a
-- shelf of old recipes.
--
-- Each of the five low bookshelves on that wall holds a recipe card once:
-- use one (or break it) to take it. A card is an item of this creation's,
-- and each of the five dishes it makes (world 0.27) names its card as
-- `card` and what it takes as `cook`, so the Furnaces' cooking pot offers
-- the dish to any cook carrying its card. Hold a card and Interact looking
-- at the sky to read it. One of the shelves also holds the menu from the
-- first potluck, a relic the Curator on the Green collects.
--
-- The hall's shelf, table and lights are the game's own blocks (bookshelves,
-- tables, stools, candles, lanterns), known by where they are, so the base
-- game's made blocks leave room for players' own.
--
-- Where each kitchen is and which shelves still hold their cards are kept
-- with @potluck/store, so each is built once. Only natural rock is dug.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	apart = { 260, min = 80, max = 1000, label = "How far apart kitchens are", order = 1 },
	menus = { 0.6, min = 0, max = 1, label = "Chance a kitchen keeps the first menu", order = 2 },
}

local WALL, FLOOR, BEAM, SHELF = "Sandstone bricks", "Planks", "Oak log", "Bookshelf"
local MOST = 48 -- kitchens a world keeps track of
local RX, RZ, TOP = 7, 4, 3 -- the hall's half width and depth, and its top, from its middle on the floor
local DEEP = 6 -- how much rock is over a player before a kitchen opens near them
local HIGHEST = 16 -- kitchens open only below here
local CARD_XP, MENU_XP = 3, 5

-- the dishes the cards teach, in the order of the shelves
local DISHES = { "Glowcap soup", "Miner's pasty", "Honey carrots", "Feast pie", "Potluck stew" }
local MENU = "First potluck menu"

-- what may be dug
local NATURAL: { [string]: boolean } = {
	Stone = true, Dirt = true, Gravel = true, Sand = true, Slate = true, Sandstone = true, Cobblestone = true,
	["Coal ore"] = true, ["Copper ore"] = true, ["Iron ore"] = true, ["Gold ore"] = true, ["Crystal ore"] = true, ["Moonsilver ore"] = true,
	Glowcap = true,
}
local UP = vector.create(0, 1, 0)

-- ---- what's kept ----

-- each kitchen: its middle on the floor, whether it's built, which shelves
-- still hold a card (by shelf), which shelf has the menu (0 for none), and
-- while it's being built, the way in
type Kitchen = { at: vector, built: boolean, cards: { boolean }, menu: number, way: { vector }? }
local kitchens: { Kitchen } = store.get("kitchens") or {}

local function save()
	store.set("kitchens", kitchens)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether a thing is in this world: the campfire and pot are the Furnaces'.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

-- the same number every time, for a place
local function hash(x: number, y: number, z: number): number
	local h = (math.floor(x) * 73856093 + math.floor(y) * 19349663 + math.floor(z) * 83492791) % 1000003
	return (h * 7919 % 1000003) / 1000003
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "kitchen", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "kitchen")
		end
	end)
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- ---- where things are in a kitchen ----

-- the recipe shelves: five low bookshelves along the north wall
local function shelf_at(k: Kitchen, i: number): vector
	return k.at + v(-6 + i * 2, 0, -RZ)
end

-- which shelf a place is, or nil
local function shelf_of(k: Kitchen, at: vector): number?
	for i = 1, #DISHES do
		if key(shelf_at(k, i)) == key(at) then
			return i
		end
	end
	return nil
end

-- the dish a kitchen's shelf teaches: each kitchen has them all, in its
-- own order
local function dish_on(k: Kitchen, i: number): string
	local shift = math.floor(hash(k.at.x, k.at.y, k.at.z) * #DISHES)
	return DISHES[(i - 1 + shift) % #DISHES + 1]
end

local function card_of(dish: string): string
	return dish .. " recipe"
end

-- inside the hall, from its middle on the floor
local function inside(x: number, y: number, z: number): boolean
	return math.abs(x) <= RX and math.abs(z) <= RZ and y >= 0 and y <= TOP
end

-- ---- finding a place ----

-- Whether a kitchen fits around `c`: deep in natural rock (a cave through it
-- is fine), with nothing built and no water.
local function fits(c: vector): boolean
	if world.top(c.x, c.z) < c.y + TOP + DEEP then
		return false
	end
	local air, n = 0, 0
	for _, dx in { -RX - 1, -4, 0, 4, RX + 1 } do
		for _, dz in { -RZ - 1, 0, RZ + 1 } do
			for _, dy in { -1, 1, TOP + 1 } do
				local b = world.block(c + v(dx, dy, dz))
				n += 1
				if b == "Air" then
					air += 1
				elseif not NATURAL[b] then
					return false
				end
			end
		end
	end
	return air * 3 <= n
end

-- The way from a kitchen's middle out to where a player is: the cells to
-- dig, up to the first open air outside it, or nil if it's built or wet in
-- between, or too far.
local function passage(c: vector, to: vector): { vector }?
	local d = to - c
	local len = vector.magnitude(d)
	if len < 1 then
		return nil
	end
	local step = d / len
	local out = {}
	for t = 0, 40 do
		local at = c + step * t
		local y = c.y + (to.y - c.y) * math.clamp((t - RZ) / math.max(len - RZ, 1), 0, 1)
		local cell = v(math.floor(at.x), math.floor(y), math.floor(at.z))
		local rel = cell - c
		if not inside(rel.x, rel.y, rel.z) then
			local b, above = world.block(cell), world.block(cell + UP)
			if b == "Air" and above == "Air" then
				return out
			end
			if (b ~= "Air" and not NATURAL[b]) or (above ~= "Air" and not NATURAL[above]) then
				return nil
			end
			table.insert(out, cell)
		end
	end
	return nil
end

-- A place for a kitchen near a player deep underground, north of them so
-- the way in comes through the south wall, and the way to it.
local function look_near(p): (vector?, { vector }?)
	for _ = 1, 8 do
		local a = world.random(math.pi + 0.5, 2 * math.pi - 0.5)
		local r = world.random(12, 18)
		local c = v(
			math.floor(p.position.x + math.cos(a) * r),
			math.floor(p.position.y + world.random(-2, 1)),
			math.floor(p.position.z + math.sin(a) * r)
		)
		if fits(c) then
			local way = passage(c, p.position)
			if way then
				return c, way
			end
		end
	end
	return nil, nil
end

local function far_from_others(pos: vector, apart: number): boolean
	for _, k in kitchens do
		if flat(k.at, pos) < apart then
			return false
		end
	end
	return true
end

-- ---- building it ----

-- what's left to put down: a place and a block ("" to dig)
type Work = { at: vector, name: string }
local work: { Work } = {}
local done = 0
local building: Kitchen? = nil
-- what it may put its own blocks over while it builds
local OURS: { [string]: boolean } = { Air = true, [WALL] = true, [FLOOR] = true, [BEAM] = true }

local function plan(k: Kitchen)
	local c = k.at
	work, done = {}, 0
	local function put(at: vector, name: string)
		table.insert(work, { at = at, name = name })
	end
	-- the hall, in its shell
	for x = -RX - 1, RX + 1 do
		for z = -RZ - 1, RZ + 1 do
			for y = -1, TOP + 1 do
				if inside(x, y, z) then
					put(c + v(x, y, z), "")
				elseif y == -1 then
					put(c + v(x, y, z), FLOOR)
				elseif y == TOP + 1 then
					put(c + v(x, y, z), if x % 3 == 0 then BEAM else WALL)
				else
					put(c + v(x, y, z), WALL)
				end
			end
		end
	end
	-- the way in
	for i, cell in k.way or {} do
		put(cell, "")
		put(cell + UP, "")
		if i <= 3 then
			put(cell - UP, FLOOR)
		end
	end
	-- the long table, laid, with stools down both sides
	for x = -4, 4 do
		put(c + v(x, 0, 0), "Table")
		if x % 2 == 0 then
			put(c + v(x, 0, -1), "Stool")
			put(c + v(x, 0, 1), "Stool")
		end
	end
	for _, x in { -3, 0, 3 } do
		put(c + v(x, 1, 0), "Candle")
	end
	-- the recipe shelf along the north wall, low shelves with old books over them
	for i = 1, #DISHES do
		put(shelf_at(k, i), SHELF)
		put(shelf_at(k, i) + UP, SHELF)
	end
	-- the hearth at the east end: a campfire and the pot beside it, if the
	-- Furnaces are in this world, or a brazier
	if exists("Campfire") and exists("Cooking pot") then
		put(c + v(RX, 0, -1), "Campfire")
		put(c + v(RX, 0, 0), "Cooking pot")
	else
		put(c + v(RX, 0, 0), "Brazier")
	end
	-- the larder at the west end
	put(c + v(-RX, 0, -2), "Barrel")
	put(c + v(-RX, 0, -1), "Barrel")
	put(c + v(-RX, 1, -2), "Crate")
	put(c + v(-RX, 0, 2), "Crate")
	put(c + v(-RX, 0, 3), "Clay pot")
	put(c + v(-RX + 1, 0, 3), "Hay")
	-- lanterns in the corners
	for _, x in { -RX, RX } do
		for _, z in { -RZ, RZ } do
			if not (x == -RX and z == RZ) then
				put(c + v(x, 0, z), "Lantern")
			end
		end
	end
	put(c + v(-RX + 1, 0, RZ), "Lantern")
end

-- puts down a few hundred blocks a tick
local function step()
	local last = math.min(done + 250, #work)
	for i = done + 1, last do
		local w = work[i]
		local b = world.block(w.at)
		if w.name == "" then
			if NATURAL[b] or OURS[b] then
				world.set_block(w.at, "Air")
			end
		elseif NATURAL[b] or OURS[b] then
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		local k = building
		if k then
			k.built = true
			k.way = nil
			building = nil
			save()
		end
	end
end

-- ---- the recipe shelf ----

-- the kitchen a place belongs to
local function kitchen_at(pos: vector, reach: number): Kitchen?
	for _, k in kitchens do
		if vector.magnitude(pos - k.at) < reach then
			return k
		end
	end
	return nil
end

-- Gives what a shelf holds: its card, and the menu on the menu's shelf.
-- False when there was nothing there; what pockets have no room for stays.
local function take_from(player, k: Kitchen, i: number): boolean
	local card_here, menu_here = k.cards[i], k.menu == i
	if not card_here and not menu_here then
		return false
	end
	local dish = dish_on(k, i)
	local card = card_here and world.give(player, card_of(dish), 1) > 0
	local menu = menu_here and world.give(player, MENU, 1) > 0
	if not card and not menu then
		tell(player, "Your pockets are full.")
		return true
	end
	if card then
		k.cards[i] = false
	end
	if menu then
		k.menu = 0
	end
	save()
	world.reward(player, (if card then CARD_XP else 0) + (if menu then MENU_XP else 0))
	sound.play("click", { at = shelf_at(k, i), pitch = 1.3, volume = 0.6, caption = "Pages turning" })
	local text = if card then "Between the old cookbooks you find a recipe card for " .. string.lower(dish) .. "." else ""
	if menu then
		text ..= (if card then " Tucked in with it is" else "You find") .. " the menu from the island's first potluck."
	end
	if card then
		text ..= "\n\nCarry the card and a cooking pot over a fire can cook it. Hold it and Interact looking at the sky to read it."
	end
	ui.ask(player, { title = "The recipe shelf", text = text }, function() end)
	return true
end

-- the shelves break into a bookshelf as any do, so only their cards matter
world.on("block_used", function(player, at: vector, block: string)
	if block ~= SHELF then
		return
	end
	local k = kitchen_at(at, RX + 2)
	local i = k and shelf_of(k, at)
	if not k or not i then
		return
	end
	if world.pockets(player) == nil then
		tell(player, "The recipe shelf holds its cards for survival.")
	elseif not take_from(player, k, i) then
		tell(player, "Only crumbs and faded pages now.")
	end
end)

world.on("block_broken", function(player, at: vector, block: string)
	if block ~= SHELF or world.pockets(player) == nil then
		return
	end
	local k = kitchen_at(at, RX + 2)
	local i = k and shelf_of(k, at)
	if k and i then
		take_from(player, k, i)
	end
end)

-- ---- reading a card ----

-- "2 Glowcap, 1 Potatoes, 1 Milk bucket", one to a line
local function wants(dish: string): string
	local it = world.item(dish)
	local parts = {}
	for name, n in (it and it.cook) or {} do
		table.insert(parts, n .. " " .. name)
	end
	table.sort(parts)
	return table.concat(parts, "\n")
end

world.on("item_used", function(player, item: string?)
	for _, dish in DISHES do
		if item == card_of(dish) then
			local it = world.item(dish)
			local makes = (it and it.makes) or 1
			local text = "Makes " .. makes .. ", in a cooking pot over a fire, for a cook who has this card with them.\n\n" .. wants(dish)
			ui.ask(player, { title = dish, text = text }, function() end)
			sound.play("click", { at = player.position, pitch = 1.5, volume = 0.4 })
			return
		end
	end
end)

-- ---- watching players ----

local told: { [string]: boolean } = {}
local turn = 0
world.every(0.1, function()
	if #work > 0 then
		step()
		return
	end
	turn += 1
	-- a word to whoever comes into a kitchen, once
	if turn % 5 == 0 then
		for i, k in kitchens do
			if k.built then
				for _, p in world.players() do
					local t = p.name .. "/" .. i
					if not told[t] and vector.magnitude(p.position - k.at) < RX + 2 and not shown[p.id] then
						told[t] = true
						tell(p, "A feast hall, buried long ago. Its shelf holds old recipes.")
					end
				end
			end
		end
	end
	if turn % 20 ~= 0 then
		return
	end
	local players = world.players()
	if #players == 0 or #kitchens >= MOST then
		return
	end
	local p = players[(turn // 20) % #players + 1]
	local pos = p.position
	-- the Long Dusk has finds of its own
	if world.place(pos) == "dusk" then
		return
	end
	-- only underground, well away from the Green
	if world.top(pos.x, pos.z) < pos.y + DEEP or pos.y > HIGHEST then
		return
	end
	for _, name in { "green", "start" } do
		local at = world.spot(name)
		if at and flat(pos, at) < 90 then
			return
		end
	end
	if not far_from_others(pos, knobs.apart) then
		return
	end
	local c, way = look_near(p)
	if c and way then
		local cards = {}
		for _ = 1, #DISHES do
			table.insert(cards, true)
		end
		local k: Kitchen = {
			at = c,
			built = false,
			cards = cards,
			menu = if hash(c.x + 7, c.y, c.z) < knobs.menus then 1 + math.floor(hash(c.x, c.y + 3, c.z) * #DISHES) else 0,
			way = way,
		}
		table.insert(kitchens, k)
		building = k
		plan(k)
		save()
	end
end)

-- a kitchen left half built (the world stopped mid-way) is built on
for _, k in kitchens do
	if not k.built then
		building = k
		plan(k)
		break
	end
end

world.on("player_left", function(p)
	shown[p.id] = nil
end)

--!strict
-- Brewing: a clay pot set over something hot (a brazier, a campfire, a lit
-- furnace or a fire, under it or right beside it) brews teas and tonics
-- into glass vials. Drinking one (Interact with it in hand) heals, or for a
-- while changes how you dig, hit, heal, take hurts, see, jump, walk, fall,
-- breathe, burn or keep warm, through the same world.healing, haste, might
-- and guard the rest of the game uses (so they stack with food, charms and
-- armor) and world.perk (0.33). A picture and a line on the left of the
-- screen say what's working and for how long. A cold clay pot is left
-- alone: the Old Greens' hearths and the workshops' pots are clay pots too.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.3")
local sound = require("@potluck/sound@0.2")
local store = require("@potluck/store")

local knobs = tweak {
	minutes = { 1, min = 0.25, max = 4, label = "How long a brew lasts (x)", order = 1 },
	xp = { 30, min = 0, max = 100, label = "XP for brewing a vial", order = 2 },
}

local POT = "Clay pot"
local VIAL = "Glass vial"
-- what's hot enough to brew over, under the pot or beside it
local HEAT: { [string]: boolean } = { Brazier = true, Campfire = true, ["Lit furnace"] = true, Fire = true }
local NEAR = { vector.create(0, -1, 0), vector.create(1, 0, 0), vector.create(-1, 0, 0), vector.create(0, 0, 1), vector.create(0, 0, -1) }

-- What a brew does while it lasts: a channel at a level. The first four
-- channels are shares the game multiplies (guard is the share of a hurt
-- that gets through, so less is stronger); the rest are world.perk's.
type Fx = { channel: string, level: number }

-- A brew: what it takes (and a vial), and what drinking it does at once
-- (`heal`, `xp`) and for `seconds` (`fx`). `chip` is its name on the
-- screen while it works.
type Brew = {
	give: string,
	want: { [string]: number },
	shelf: string,
	heal: number?,
	xp: number?,
	fx: { Fx }?,
	seconds: number?,
	chip: string?,
	says: string,
}

local function fx(channel: string, level: number): Fx
	return { channel = channel, level = level }
end

local BREWS: { Brew } = {
	-- mending
	{ give = "Mending tea", shelf = "Mending", want = { Berries = 2, Honey = 1 }, heal = 8, says = "Warm and sweet. You feel mended." },
	{ give = "Berry cordial", shelf = "Mending", want = { Berries = 3, Apple = 1 }, heal = 4, fx = { fx("healing", 2) }, seconds = 90, chip = "Mending", says = "Sweet and tart. You feel better, and you'll mend faster." },
	{ give = "Mender's draft", shelf = "Mending", want = { Berries = 2, Honey = 2, ["Gloom dust"] = 1 }, heal = 14, says = "A deep, slow warmth runs through you." },
	{ give = "Hearth broth", shelf = "Mending", want = { Carrots = 2, Glowcap = 1 }, fx = { fx("healing", 3) }, seconds = 120, chip = "Mending", says = "You'll mend three times as fast." },
	{ give = "Hearth cider", shelf = "Mending", want = { Apple = 2, Honey = 1 }, fx = { fx("warm", 1) }, seconds = 300, chip = "Warmth", says = "Spiced and warm. The winter cold can't get at you." },
	-- strength
	{ give = "Digger's tonic", shelf = "Strength", want = { Coal = 2, Glowcap = 1 }, fx = { fx("haste", 1.6) }, seconds = 180, chip = "Digging", says = "Your hands itch to dig." },
	{ give = "Delver's draft", shelf = "Strength", want = { Coal = 3, Glowcap = 2, Crystal = 1 }, fx = { fx("haste", 2.5) }, seconds = 90, chip = "Digging fast", says = "Stone feels like cheese. Dig!" },
	{ give = "Fireheart draft", shelf = "Strength", want = { Ember = 1, ["Raw meat"] = 1 }, fx = { fx("might", 1.5) }, seconds = 120, chip = "Might", says = "It burns all the way down. You hit harder." },
	{ give = "Bruiser's brew", shelf = "Strength", want = { Ember = 2, ["Raw meat"] = 2, Bristles = 1 }, fx = { fx("might", 2) }, seconds = 90, chip = "Great might", says = "Your fists feel like hammers." },
	{ give = "Stoneheart tonic", shelf = "Strength", want = { Bristles = 2, ["Raw iron"] = 1 }, fx = { fx("guard", 0.6) }, seconds = 180, chip = "Stoneheart", says = "You feel as tough as old stone." },
	{ give = "Ironbark tonic", shelf = "Strength", want = { Bristles = 2, ["Iron ingot"] = 1, Leather = 1 }, fx = { fx("guard", 0.4) }, seconds = 120, chip = "Ironbark", says = "Your skin feels like bark and iron." },
	-- eyes and breath
	{ give = "Cat's-eye tonic", shelf = "Eyes and breath", want = { Glowcap = 2, ["Gloom dust"] = 1 }, fx = { fx("night_sight", 1) }, seconds = 300, chip = "Night sight", says = "The dark thins. You can see." },
	{ give = "Owl's brew", shelf = "Eyes and breath", want = { Glowcap = 2, ["Gloom dust"] = 2, Crystal = 1 }, fx = { fx("night_sight", 2) }, seconds = 180, chip = "Owl's eyes", says = "Night is nearly day to you now." },
	{ give = "Tidewater tonic", shelf = "Eyes and breath", want = { Reeds = 2, ["Raw fish"] = 1 }, fx = { fx("gills", 1) }, seconds = 240, chip = "Water breath", says = "You could stay under all day." },
	{ give = "Diver's brew", shelf = "Eyes and breath", want = { Reeds = 1, Glowcap = 1, Crystal = 1 }, fx = { fx("gills", 1), fx("night_sight", 1) }, seconds = 180, chip = "Diving", says = "You breathe easy, and the deep looks bright." },
	{ give = "Starlight tea", shelf = "Eyes and breath", want = { ["Gloom dust"] = 1, Crystal = 1, ["White flower"] = 1 }, xp = 40, says = "You see a little further into things." },
	{ give = "Scholar's tea", shelf = "Eyes and breath", want = { ["Gloom dust"] = 2, Crystal = 2, ["White flower"] = 2 }, xp = 90, says = "Things click into place." },
	-- feet
	{ give = "Springheel tonic", shelf = "Feet", want = { Feather = 2, ["Yellow flower"] = 1 }, fx = { fx("leap", 1) }, seconds = 180, chip = "High jump", says = "Your legs are springs." },
	{ give = "Featherfall tea", shelf = "Feet", want = { Feather = 1, Silk = 1 }, fx = { fx("feather", 1) }, seconds = 180, chip = "Slow fall", says = "You feel light as a feather." },
	{ give = "Quickstep tea", shelf = "Feet", want = { Honey = 1, Lavender = 2 }, fx = { fx("stride", 1) }, seconds = 180, chip = "Quick step", says = "Your feet want to run." },
	{ give = "Mountain goat's brew", shelf = "Feet", want = { Feather = 1, Honey = 1, Lavender = 1 }, fx = { fx("leap", 1), fx("stride", 0.6) }, seconds = 150, chip = "Goat's feet", says = "Hills hold no fear for you." },
	-- luck and fire
	{ give = "Clover tea", shelf = "Luck and fire", want = { Clover = 3, Honey = 1 }, fx = { fx("luck", 1) }, seconds = 300, chip = "Luck", says = "You feel lucky." },
	{ give = "Gilded clover tea", shelf = "Luck and fire", want = { Clover = 3, ["Gold ingot"] = 1 }, fx = { fx("luck", 2) }, seconds = 180, chip = "Great luck", says = "Gold dust glitters in the cup. You feel very lucky." },
	{ give = "Cinderward tonic", shelf = "Luck and fire", want = { Cactus = 2, Ember = 1 }, fx = { fx("fireproof", 1) }, seconds = 240, chip = "Fire ward", says = "Flames lick at you and can't hurt." },
	{ give = "Hero's cordial", shelf = "Luck and fire", want = { ["Gold ingot"] = 1, Honey = 2, Ember = 1, Crystal = 1 }, fx = { fx("might", 1.3), fx("guard", 0.8), fx("haste", 1.3), fx("healing", 2) }, seconds = 180, chip = "Hero", says = "You feel ready for anything." },
}
local SHELVES = { "Mending", "Strength", "Eyes and breath", "Feet", "Luck and fire" }
local BY_NAME: { [string]: Brew } = {}
for _, b in BREWS do
	BY_NAME[b.give] = b
	world.aims(b.give)
end

-- the channels the game multiplies, with what they are when nothing works
local SHARES: { [string]: number } = { healing = 1, haste = 1, might = 1, guard = 1 }
local PERKS = { "night_sight", "leap", "gills", "feather", "fireproof", "luck", "stride", "warm" }

local function exists(name: string): boolean
	return (pcall(world.kind, name))
end

local function hot(at: vector): boolean
	for _, d in NEAR do
		if HEAT[world.block(at + d)] then
			return true
		end
	end
	return false
end

-- "2 Berries, Honey"
local function short(b: Brew): string
	local parts = {}
	for name, n in b.want do
		table.insert(parts, if n == 1 then name else n .. " " .. name)
	end
	table.sort(parts)
	return table.concat(parts, ", ")
end

local function takes(b: Brew): string
	return short(b) .. " and a glass vial"
end

-- whether this world has everything a brew is made of
local function makeable(b: Brew): boolean
	local ok = exists(b.give)
	for name in b.want do
		ok = ok and exists(name)
	end
	return ok
end

-- ---- what's drunk, and said ----

-- one line above the hotbar for a few seconds, for each player
local said: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "brewing_said", text, { at = "bottom" })
	local mine = (said[player.id] or 0) + 1
	said[player.id] = mine
	world.after(5, function()
		if said[player.id] == mine then
			said[player.id] = nil
			ui.hide(player, "brewing_said")
		end
	end)
end

-- ---- brewing ----

local function brew(player, b: Brew): (boolean, string)
	if world.has(player, VIAL) < 1 then
		return false, "You'll need a glass vial. A workbench makes three from a block of glass."
	end
	for name, n in b.want do
		if world.has(player, name) < n then
			return false, "You'll need " .. takes(b) .. "."
		end
	end
	for name, n in b.want do
		world.take(player, name, n)
	end
	world.take(player, VIAL, 1)
	if world.give(player, b.give, 1) == 0 then
		for name, n in b.want do
			world.give(player, name, n)
		end
		world.give(player, VIAL, 1)
		return false, "Your pockets are full. Make some room first."
	end
	world.reward(player, math.floor(knobs.xp))
	return true, "You brewed a " .. b.give .. "."
end

-- the brews on a shelf this world can make
local function on_shelf(shelf: string): { Brew }
	local can: { Brew } = {}
	for _, b in BREWS do
		if b.shelf == shelf and makeable(b) then
			table.insert(can, b)
		end
	end
	return can
end

-- What a shelf's card says: each brew and what it takes. A card holds 300
-- letters, so the shelves are kept to what fits (a test checks).
local function shelf_text(can: { Brew }): string
	local lines = {}
	for _, b in can do
		table.insert(lines, b.give .. ": " .. short(b))
	end
	return table.concat(lines, "\n")
end

local stir

-- one shelf of the pot: its brews to choose from
local function shelf(player, at: vector, name: string)
	local can = on_shelf(name)
	if #can == 0 then
		stir(player, at)
		return
	end
	local choices = {}
	for _, b in can do
		table.insert(choices, b.give)
	end
	table.insert(choices, "Back")
	ui.ask(player, { title = "Brewing pot: " .. name, text = shelf_text(can), choices = choices }, function(who, choice)
		local b = choice and can[choice]
		if not b then
			if choice then
				stir(who, at)
			end
			return
		end
		local brewed, how = brew(who, b)
		if brewed then
			sound.play("splash", { at = at, volume = 0.4, caption = "Something's brewing" })
		end
		tell(who, how)
		-- ask again, so brewing several is quick
		shelf(who, at, name)
	end)
end

function stir(player, at: vector)
	if world.pockets(player) == nil then
		ui.ask(player, { title = "Brewing pot", text = "In survival, a clay pot over a brazier or a campfire brews teas and tonics.", choices = { "OK" } }, function() end)
		return
	end
	local shelves, choices = {}, {}
	for _, name in SHELVES do
		if #on_shelf(name) > 0 then
			table.insert(shelves, name)
			table.insert(choices, name)
		end
	end
	if #shelves == 0 then
		ui.ask(player, { title = "Brewing pot", text = "There's nothing to brew in this world yet.", choices = { "OK" } }, function() end)
		return
	end
	table.insert(choices, "Close")
	ui.ask(player, { title = "Brewing pot", text = "What will you brew? Each takes a glass vial too.\n\nMending, strength, eyes and breath, feet, and luck and fire.", choices = choices }, function(who, choice)
		local name = choice and shelves[choice]
		if name then
			shelf(who, at, name)
		end
	end)
end

world.on("block_used", function(player, at: vector, block: string)
	if block == POT and hot(at) then
		stir(player, at)
	end
end)

-- ---- drinking ----

-- what's working on whom, by name (so it lasts through leaving and coming
-- back): brew to the seconds left
local working: { [string]: { [string]: number } } = store.get("working") or {}
-- what this creation last told the game for each player, by id: channel to
-- level
local told: { [number]: { [string]: number } } = {}
-- the words on each player's screen, by id
local shown: { [number]: { string } } = {}

world.on("item_used", function(player, item: string?)
	local b = item and BY_NAME[item]
	if not b then
		return
	end
	if not world.take(player, b.give, 1) then
		return
	end
	world.give(player, VIAL, 1)
	sound.play("pop", { at = player.position, volume = 0.5, caption = "Gulp" })
	if b.heal then
		world.heal(player, b.heal)
	end
	if b.xp then
		world.reward(player, b.xp)
	end
	if b.fx then
		local mine = working[player.name] or {}
		working[player.name] = mine
		mine[b.give] = (b.seconds or 60) * knobs.minutes
	end
	tell(player, b.says)
end)

-- "4:30"
local function clock(s: number): string
	local m = math.floor(s / 60)
	return m .. ":" .. string.format("%02d", math.floor(s % 60))
end

-- the best of each channel among what's working: more for most, less for
-- guard (the share of a hurt that gets through)
local function best(mine: { [string]: number }): { [string]: number }
	local now: { [string]: number } = {}
	for name in mine do
		local b = BY_NAME[name]
		for _, e in (b and b.fx) or {} do
			local was = now[e.channel]
			if was == nil or (if e.channel == "guard" then e.level < was else e.level > was) then
				now[e.channel] = e.level
			end
		end
	end
	return now
end

local function apply(player, channel: string, level: number)
	if SHARES[channel] then
		if channel == "healing" then
			world.healing(player, level)
		elseif channel == "haste" then
			world.haste(player, level)
		elseif channel == "might" then
			world.might(player, level)
		else
			world.guard(player, level)
		end
	else
		world.perk(player, channel, level)
	end
end

local CHANNELS: { string } = { "healing", "haste", "might", "guard" }
for _, p in PERKS do
	table.insert(CHANNELS, p)
end

local beat = 0
world.every(1, function()
	beat += 1
	for _, p in world.players() do
		local mine = working[p.name]
		-- the seconds tick down; what's done goes
		if mine then
			for name, left in mine do
				if left <= 1 or not BY_NAME[name] then
					mine[name] = nil
				else
					mine[name] = left - 1
				end
			end
			if next(mine) == nil then
				working[p.name] = nil
				mine = nil
			end
		end
		local now = if mine then best(mine) else {}
		local was = told[p.id] or {}
		for _, c in CHANNELS do
			local level = now[c] or SHARES[c] or 0
			if (was[c] or SHARES[c] or 0) ~= level then
				apply(p, c, level)
			end
		end
		told[p.id] = now
		-- and a picture and a line for each brew that's working, soonest to
		-- end last, as far as the screen has room
		local lines: { string } = {}
		local pics: { string } = {}
		if mine then
			local names: { string } = {}
			for name in mine do
				table.insert(names, name)
			end
			table.sort(names, function(a, b)
				return (mine :: { [string]: number })[a] > (mine :: { [string]: number })[b]
			end)
			for _, name in names do
				local b = BY_NAME[name]
				table.insert(pics, name)
				table.insert(lines, ((b and b.chip) or name) .. "\n" .. clock((mine :: { [string]: number })[name]))
			end
		end
		local before = shown[p.id] or {}
		for i = 1, 6 do
			local key = "fx" .. i
			if lines[i] then
				local line = pics[i] .. "|" .. lines[i]
				if before[i] ~= line then
					ui.effect(p, key, pics[i], lines[i])
				end
				before[i] = line
			elseif before[i] then
				ui.hide(p, key)
				before[i] = nil
			end
		end
		shown[p.id] = before
	end
	if beat % 10 == 0 then
		store.set("working", working)
	end
end)

world.on("player_left", function(player)
	told[player.id] = nil
	shown[player.id] = nil
	said[player.id] = nil
	store.set("working", working)
end)

-- Told to the item guide: what the pot brews.
local book = {}
for _, b in BREWS do
	local want = table.clone(b.want)
	want[VIAL] = 1
	table.insert(book, { give = b.give, n = 1, want = want, note = "over a brazier or a campfire" })
end
world.recipes("Brewing pot", book)

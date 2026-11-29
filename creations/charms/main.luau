--!strict
-- Charms, for survival. Use a charm table (Interact while aiming at it)
-- with a tool, a weapon or a piece of armor in your hand, and it puts a
-- charm on it for XP
-- (world.spend_xp) and a little of what wild creatures and the deep give:
--   Swift: a tool digs faster (world.haste, while it's in your hand).
--   Sturdy: a tool wears half as fast (the Tools creation reads it).
--   Keen: a sword, bow, sling or spear hits harder (world.might, which
--   wild creatures and shots read).
--   Lucky: a pickaxe sometimes brings up more ore than the ore gives.
--   Thrifty: a bow or sling sometimes shoots without using up its ammo
--   (the Ranged creation reads it).
--   Warm: a piece of armor keeps the winter's cold off, Stout makes it
--   keep more of every hurt off, and Hearty helps you heal faster (the
--   Armor creation reads all three).
--   Hewing: an axe sometimes brings down an extra log, Reaping: a hoe or a
--   sickle sometimes brings in an extra crop and Sifting: a shovel
--   sometimes finds flint in gravel.
--   Owl-eyed (sight in the dark), Gilled (breathing under water), Springy
--   (a higher jump), Feathery (a slow fall), Ashen (fire can't hurt), Fleet
--   (a quicker step) and Fortunate (luck) go on armor, and the Armor
--   creation gives each as a world.perk while the piece is worn.
-- Charms go on that kind of thing (world.charm), so every iron pickaxe
-- you carry is Swift once one is, and they're kept with the world. A tool
-- that breaks takes its charms with it, unless you've another.
-- CHARMS below says what each fits, costs and does, so a remix can add its
-- own. The table is in potluck.toml, and the workbench makes it.

local world = require("@potluck/world@0.34")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	swift = { 1.5, min = 1, max = 4, label = "How much faster Swift digs", order = 1 },
	keen = { 1.5, min = 1, max = 4, label = "How much harder Keen hits", order = 2 },
	cost = { 1, min = 0, max = 3, label = "How much XP charms take", order = 3 },
	lucky = { 0.35, min = 0, max = 1, label = "How often Lucky finds more", order = 4 },
	hewing = { 0.3, min = 0, max = 1, label = "How often Hewing brings down more", order = 5 },
	reaping = { 0.3, min = 0, max = 1, label = "How often Reaping brings in more", order = 6 },
	sifting = { 0.25, min = 0, max = 1, label = "How often Sifting finds flint", order = 7 },
}

local TABLE = "Charm table"

-- What digs and what hits, by name: a name that starts with a space is the
-- end of one ("Iron pickaxe"), any other the whole of it.
local DIGS = { " pickaxe", " axe", " shovel", " hoe", "Shears", "Sickle", "Hammer" }
local HITS = { " sword", "Bow", "Sling", "Spear" }
local WEARS = { " cap", " helmet", " coat", " leggings", " boots" }
local GUARDS = { " cap", " helmet", " coat", " leggings", " boots", "Shield" }
local PICKS = { " pickaxe", "Gnome's pick" }
local SHOOTS = { "Bow", "Sling" }
local AXES = { " axe" }
local REAPS = { " hoe", "Sickle" }
local SHOVELS = { " shovel" }
local HEAD = { " cap", " helmet" }
local BODY = { " coat" }
local LEGS = { " leggings" }
local FEET = { " boots" }
local function join(...: { string }): { string }
	local out = {}
	for _, list in { ... } do
		for _, e in list do
			table.insert(out, e)
		end
	end
	return out
end

-- A charm: its name, what it does, what it fits, the XP it takes and what
-- else.
type Charm = { name: string, does: string, fits: { string }, xp: number, wants: { [string]: number } }
local CHARMS: { Charm } = {
	{ name = "Swift", does = "digs faster", fits = DIGS, xp = 40, wants = { ["Gloom dust"] = 2, Crystal = 1 } },
	{ name = "Sturdy", does = "wears half as fast", fits = DIGS, xp = 30, wants = { ["Gloom dust"] = 2, ["Iron ingot"] = 2 } },
	{ name = "Keen", does = "hits harder", fits = HITS, xp = 50, wants = { ["Gloom dust"] = 3, ["Gold ingot"] = 1 } },
	{ name = "Lucky", does = "finds more ore", fits = PICKS, xp = 45, wants = { ["Gloom dust"] = 2, ["Gold ingot"] = 1 } },
	{ name = "Thrifty", does = "saves ammo", fits = SHOOTS, xp = 30, wants = { ["Gloom dust"] = 1, Feather = 3 } },
	{ name = "Warm", does = "keeps the cold off", fits = WEARS, xp = 20, wants = { ["Gloom dust"] = 1, Ember = 1 } },
	{ name = "Stout", does = "keeps more off", fits = GUARDS, xp = 30, wants = { ["Gloom dust"] = 2, ["Iron ingot"] = 1 } },
	{ name = "Hearty", does = "heals you faster", fits = GUARDS, xp = 35, wants = { ["Gloom dust"] = 1, Honey = 2 } },
	{ name = "Hewing", does = "brings down more logs", fits = AXES, xp = 30, wants = { ["Gloom dust"] = 1, ["Iron ingot"] = 1 } },
	{ name = "Reaping", does = "brings in more crops", fits = REAPS, xp = 30, wants = { ["Gloom dust"] = 1, Honey = 1 } },
	{ name = "Sifting", does = "finds flint in gravel", fits = SHOVELS, xp = 25, wants = { ["Gloom dust"] = 1, Flint = 3 } },
	{ name = "Owl-eyed", does = "sees in the dark", fits = HEAD, xp = 35, wants = { ["Gloom dust"] = 2, Glowcap = 1 } },
	{ name = "Gilled", does = "breathes under water", fits = HEAD, xp = 35, wants = { ["Gloom dust"] = 2, Reeds = 2 } },
	{ name = "Springy", does = "jumps higher", fits = FEET, xp = 35, wants = { ["Gloom dust"] = 2, Feather = 2 } },
	{ name = "Feathery", does = "falls slowly", fits = FEET, xp = 30, wants = { ["Gloom dust"] = 1, Feather = 3 } },
	{ name = "Ashen", does = "can't be burned", fits = join(BODY, LEGS), xp = 40, wants = { ["Gloom dust"] = 2, Ember = 2 } },
	{ name = "Fleet", does = "walks quicker", fits = join(LEGS, FEET), xp = 35, wants = { ["Gloom dust"] = 1, Silk = 2 } },
	{ name = "Fortunate", does = "brings luck", fits = join(HEAD, BODY), xp = 45, wants = { ["Gloom dust"] = 2, Clover = 3 } },
}

local function fits(name: string, list: { string }): boolean
	for _, e in list do
		if name == e or (string.sub(e, 1, 1) == " " and string.sub(name, -#e) == e) then
			return true
		end
	end
	return false
end

local function cost(c: Charm): number
	return math.floor(c.xp * knobs.cost)
end

-- "2 Gloom dust and 1 Crystal"
local function needs(c: Charm): string
	local parts = {}
	for name, n in c.wants do
		table.insert(parts, n .. " " .. name)
	end
	table.sort(parts)
	return table.concat(parts, " and ")
end

-- "Swift", "Swift and Keen", "Swift, Sturdy and Keen"
local function list(names: { string }): string
	if #names == 1 then
		return names[1]
	end
	return table.concat(names, ", ", 1, #names - 1) .. " and " .. names[#names]
end

-- What a player's charms make them, kept so it's only said when it changes:
-- what's in their hand and its charms.
local was: { [number]: string } = {}

-- Digging and hitting by the charms on what's in a player's hand now.
local function apply(p)
	local held = world.held(p)
	local on: { string } = if held and world.pockets(p) ~= nil then world.charms(p, held) else {}
	local now = (held or "") .. ":" .. table.concat(on, ",")
	if was[p.id] == now then
		return
	end
	was[p.id] = now
	local swift = held ~= nil and table.find(on, "Swift") ~= nil and fits(held, DIGS)
	local keen = held ~= nil and table.find(on, "Keen") ~= nil and fits(held, HITS)
	world.haste(p, if swift then knobs.swift else 1)
	world.might(p, if keen then knobs.keen else 1)
	-- and a word of what it carries, as it comes into their hand
	if held and #on > 0 then
		ui.show(p, "charmed", held .. ": " .. list(on), { at = "bottom" })
		world.after(2.5, function()
			if was[p.id] == now then
				ui.hide(p, "charmed")
			end
		end)
	else
		ui.hide(p, "charmed")
	end
end

world.every(0.25, function()
	for _, p in world.players() do
		apply(p)
	end
end)

world.on("player_left", function(p)
	was[p.id] = nil
end)

local function close() end

-- The card holds 300 letters, so a long list of charms is split into pages
-- of whatever fits, with More to turn the page.
local CARD = 300

-- The table's question: the charms that fit what's in their hand.
local function offer(player, at: vector, said: string?, page: number?)
	if world.pockets(player) == nil then
		ui.ask(player, {
			title = TABLE,
			text = "In survival, a charm table puts charms on tools, weapons and armor, for XP.",
			choices = { "OK" },
		}, close)
		return
	end
	local held = world.held(player)
	local xp, level = world.xp(player)
	local text = (if said then said .. "\n\n" else "") .. "You have " .. xp .. " XP, level " .. level .. "."
	local on: { string } = if held then world.charms(player, held) else {}
	local can: { Charm } = {}
	local any = false
	for _, c in CHARMS do
		if held and fits(held, c.fits) then
			any = true
			if not table.find(on, c.name) then
				table.insert(can, c)
			end
		end
	end
	if not held or not any then
		ui.ask(player, { title = TABLE, text = text .. " Hold a tool, a weapon or a piece of armor to charm it.", choices = { "Close" } }, close)
		return
	end
	local name = string.lower(held)
	if #on > 0 then
		text ..= " Your " .. name .. " is " .. list(on) .. "."
	end
	if #can == 0 then
		ui.ask(player, { title = TABLE, text = text .. " It has every charm it can take.", choices = { "Close" } }, close)
		return
	end
	-- each charm's line, and which go on which page
	local lines: { string } = {}
	for _, c in can do
		table.insert(lines, c.name .. " " .. c.does .. ": " .. cost(c) .. " XP, " .. needs(c) .. ".")
	end
	local pages: { { number } } = { {} }
	local used = #text
	for i, line in lines do
		local last = pages[#pages]
		if #last >= 6 or (#last > 0 and used + 1 + #line > CARD) then
			table.insert(pages, {})
			last = pages[#pages]
			used = #text
		end
		table.insert(last, i)
		used += 1 + #line
	end
	local at_page = math.clamp(page or 1, 1, #pages)
	local shown = pages[at_page]
	local choices: { string } = {}
	for _, i in shown do
		text ..= "\n" .. lines[i]
		table.insert(choices, can[i].name)
	end
	local more = #pages > 1
	if more then
		table.insert(choices, "More")
	end
	table.insert(choices, "Close")
	ui.ask(player, { title = TABLE .. ": " .. held, text = text, choices = choices }, function(who, choice)
		if not choice then
			return
		end
		if more and choice == #shown + 1 then
			offer(who, at, said, at_page % #pages + 1)
			return
		end
		local c = shown[choice] and can[shown[choice]]
		if not c then
			return
		end
		-- they may have changed what's in hand since
		if world.held(who) ~= held then
			offer(who, at, "Hold your " .. name .. " to charm it.")
			return
		end
		for thing, n in c.wants do
			if world.has(who, thing) < n then
				offer(who, at, "You'll need " .. needs(c) .. " for that.", at_page)
				return
			end
		end
		if not world.spend_xp(who, cost(c)) then
			offer(who, at, "You'll need " .. cost(c) .. " XP for that.", at_page)
			return
		end
		for thing, n in c.wants do
			world.take(who, thing, n)
		end
		local now = world.charms(who, held)
		table.insert(now, c.name)
		world.charm(who, held, now)
		sound.play("sparkle", { at = at, caption = "A charm takes" })
		apply(who)
		offer(who, at, "Your " .. name .. " is " .. c.name .. " now.")
	end)
end

world.on("block_used", function(player, at: vector, block: string)
	if block == TABLE then
		offer(player, at)
	end
end)

-- What a Lucky pickaxe sometimes brings up more of, as Mining's ores give.
local ORE_GIVES: { [string]: string } = {
	["Coal ore"] = "Coal",
	["Copper ore"] = "Raw copper",
	["Iron ore"] = "Raw iron",
	["Gold ore"] = "Raw gold",
	["Crystal ore"] = "Crystal",
	["Moonsilver ore"] = "Raw moonsilver",
}
-- the crops a Reaping hoe or sickle brings in more of
local CROPS: { [string]: boolean } = { Wheat = true, Carrots = true, Potatoes = true, Beans = true, Pumpkin = true }

-- an extra one, with a sparkle
local function extra(player, at: vector, thing: string, caption: string)
	if world.give(player, thing, 1) > 0 then
		sound.play("sparkle", { at = at, volume = 0.5, caption = caption })
	end
end

world.on("block_broken", function(player, at: vector, block: string)
	local held = world.held(player)
	if not held or world.pockets(player) == nil then
		return
	end
	local on = world.charms(player, held)
	local gives = ORE_GIVES[block]
	if gives and fits(held, PICKS) then
		-- Lucky, and the luck perk (a Clover tea or a Fortunate piece) on any pickaxe
		local chance = if table.find(on, "Lucky") then knobs.lucky else 0
		local perk = math.min(0.15 * world.perk(player, "luck"), 0.6)
		chance = 1 - (1 - chance) * (1 - perk)
		if chance > 0 and world.random() < chance then
			extra(player, at, gives, "Lucky!")
		end
	elseif string.sub(block, -4) == " log" and fits(held, AXES) and table.find(on, "Hewing") then
		if world.random() < knobs.hewing then
			extra(player, at, block, "A good cut")
		end
	elseif CROPS[block] and fits(held, REAPS) and table.find(on, "Reaping") then
		if world.random() < knobs.reaping then
			extra(player, at, block, "A good harvest")
		end
	elseif block == "Gravel" and fits(held, SHOVELS) and table.find(on, "Sifting") then
		if world.random() < knobs.sifting then
			extra(player, at, "Flint", "Something in the gravel")
		end
	end
end)

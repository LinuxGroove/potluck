--!strict
-- The Curator: Hazel keeps the island's collection of relics, old things
-- found out in the world (the Gnome Diggings' brass compass, a fossil from
-- deep stone, a gloom pearl, a singing crystal, an old coin from an old
-- chest, and any other creation's: an item is a relic when its [items.*]
-- in potluck.toml has a `relic` line, world 0.26: its story, which she
-- tells you).
--
-- Interact with her in survival and give her a relic you carry. The first
-- of each kind goes in the world's collection (kept with @potluck/store,
-- with who found it), she tells you its story, and she gives XP and
-- something good for it (GIFTS below, better as the collection grows); one
-- she has already she takes as a spare, for a little gold. When the collection holds every relic
-- there is in this world, whoever brought the last one gets her best
-- thanks. Ask to see the collection any time, in creative too.
--
-- She makes one relic herself, the old coin, which turns up now and then
-- when a player digs earth (EARTH below) in survival, and in old chests.

local world = require("@potluck/world@0.26")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	coat = { "#3f6b4f", label = "Hazel's coat", order = 1 },
	generous = { 1, min = 0.5, max = 3, label = "How generous she is", order = 2 },
	coins = { 0.004, min = 0, max = 0.1, label = "Old coins in the earth", order = 3 },
}

-- what old coins turn up in, now and then, when a player digs it
local EARTH = { Dirt = true, Gravel = true, Sand = true, Grass = true, Farmland = true }

-- What she gives for the first of each relic, by how many the collection
-- held before it: the first relic gets GIFTS[1], the second GIFTS[2], and
-- from the last one on, the last again.
type Gift = { thing: string, n: number, xp: number }
local GIFTS: { Gift } = {
	{ thing = "Gold ingot", n = 2, xp = 20 },
	{ thing = "Crystal", n = 2, xp = 25 },
	{ thing = "Iron ingot", n = 6, xp = 30 },
	{ thing = "Moonsilver ingot", n = 1, xp = 35 },
	{ thing = "Crystal", n = 4, xp = 40 },
	{ thing = "Moonsilver ingot", n = 2, xp = 45 },
}
-- for a relic she already has
local SPARE: Gift = { thing = "Gold ingot", n = 1, xp = 5 }
-- for the one that makes the collection whole
local WHOLE: Gift = { thing = "Moonsilver ingot", n = 3, xp = 100 }

local LINES = {
	"Found anything old?",
	"Every relic has a story.",
	"The gnomes left such lovely things.",
	"Mind how you go underground.",
}

local Curator = world.creature {
	name = "Curator",
	speed = 1.2,
	count = 1,
	home = "green",
	body = {
		{ "leg_left", size = { 0.2, 0.62, 0.22 }, at = { -0.12, 0.31, 0 }, color = "#3b3340", leg = true },
		{ "leg_right", size = { 0.2, 0.62, 0.22 }, at = { 0.12, 0.31, 0 }, color = "#3b3340", leg = true },
		{ "body", size = { 0.5, 0.66, 0.3 }, at = { 0, 0.95, 0 }, color = knobs.coat },
		{ "collar", size = { 0.3, 0.1, 0.06 }, at = { 0, 1.24, -0.15 }, color = "#efe8d6" },
		{ "arm_left", size = { 0.14, 0.58, 0.16 }, at = { -0.33, 0.98, 0 }, color = knobs.coat, leg = true },
		{ "arm_right", size = { 0.14, 0.58, 0.16 }, at = { 0.33, 0.98, 0 }, color = knobs.coat, leg = true },
		{ "head", size = { 0.42, 0.42, 0.4 }, at = { 0, 1.5, 0 }, color = "#d9a77f", head = true },
		{ "hair", size = { 0.46, 0.14, 0.44 }, at = { 0, 1.75, 0.02 }, color = "#b8b4ad", head = true },
		{ "bun", size = { 0.2, 0.18, 0.18 }, at = { 0, 1.82, 0.2 }, color = "#b8b4ad", head = true },
		{ "eye_left", size = { 0.06, 0.06, 0.02 }, at = { -0.09, 1.53, -0.21 }, color = "#2b2b33", head = true },
		{ "eye_right", size = { 0.06, 0.06, 0.02 }, at = { 0.09, 1.53, -0.21 }, color = "#2b2b33", head = true },
		{ "lens_left", size = { 0.12, 0.1, 0.02 }, at = { -0.09, 1.53, -0.225 }, color = "#c89a3a", head = true },
		{ "lens_right", size = { 0.12, 0.1, 0.02 }, at = { 0.09, 1.53, -0.225 }, color = "#c89a3a", head = true },
	},
}

-- ---- what's kept ----

-- the collection: each relic's name, and who found it
local collection: { [string]: string } = store.get("collection") or {}
-- how many relics there were when the collection was last made whole, so
-- it's thanked for once (and again if another creation adds more)
local whole: number = store.get("whole") or 0

local function save()
	store.set("collection", collection)
	store.set("whole", whole)
end

-- ---- relics ----

-- The relics there are in this world, by name, with their lines: every
-- item a creation made with a `relic` line.
local function relics(): { [string]: string }
	local out = {}
	for _, name in world.items() do
		local it = world.item(name)
		if it and type(it.relic) == "string" then
			out[name] = it.relic
		end
	end
	return out
end

local function count(t: { [string]: any }): number
	local n = 0
	for _ in t do
		n += 1
	end
	return n
end

-- The relics a player carries, in name order.
local function carried(player): { string }
	local out = {}
	for name in relics() do
		if world.has(player, name) > 0 then
			table.insert(out, name)
		end
	end
	table.sort(out)
	return out
end

-- Gives a gift, its things and XP; says what it was, or nil when there
-- wasn't room for it.
local function give(player, g: Gift): string?
	local n = math.max(1, math.floor(g.n * knobs.generous))
	local thing = g.thing
	if not pcall(world.kind, thing) then
		thing, n = "Gold ingot", math.max(1, n)
	end
	if world.give(player, thing, n) < n then
		return nil
	end
	world.reward(player, math.floor(g.xp * knobs.generous))
	return n .. " " .. string.lower(thing)
end

-- ---- talking ----

local offer: (any, any) -> ()

-- What's in the collection, as a question: who found each, and how many
-- are still to find.
local function show_collection(hazel, player)
	local all = relics()
	local names = {}
	for name in collection do
		if all[name] then
			table.insert(names, name)
		end
	end
	table.sort(names)
	local total = count(all)
	local text
	if total == 0 then
		text = "There are no relics in this world yet. Creations make them: when one does, bring it to me."
	elseif #names == 0 then
		text = "The cases are all empty. There are " .. total .. " relics out there to find: in the hills, in old chests, deep in the stone."
	else
		local lines = {}
		local room = 300 - 80
		for i, name in names do
			local line = name .. " (found by " .. collection[name] .. ")"
			if #line + 1 > room then
				table.insert(lines, "and " .. (#names - i + 1) .. " more")
				break
			end
			room -= #line + 1
			table.insert(lines, line)
		end
		local still = total - #names
		text = "The collection: " .. #names .. " of " .. total .. ".\n\n" .. table.concat(lines, "\n")
		text ..= if still == 0 then "\n\nEvery one! Thank you all." else "\n\n" .. still .. " still to find."
	end
	ui.ask(player, { title = "Hazel the curator", text = string.sub(text, 1, 300), choices = { "Back" } }, function(who, choice)
		if choice == 1 then
			offer(hazel, who)
		end
	end)
end

-- Takes a relic from a player into the collection, or as a spare.
local function take(hazel, player, name: string)
	local all = relics()
	local line = all[name]
	if not line or not world.take(player, name, 1) then
		hazel:say("Hm, I don't see it on you.")
		return
	end
	local first = collection[name] == nil
	local gift: Gift = SPARE
	if first then
		gift = GIFTS[math.min(count(collection) + 1, #GIFTS)]
	end
	local got = give(player, gift)
	if not got then
		world.give(player, name, 1)
		hazel:say("Your pockets are full! Make a little room first.")
		return
	end
	if not first then
		save()
		hazel:say("Another " .. string.lower(name) .. "! I'll keep it as a spare. Here's " .. got .. ".")
		sound.play("pop", { at = hazel })
		return
	end
	collection[name] = player.name
	-- is it whole now?
	local had = 0
	for n in all do
		if collection[n] then
			had += 1
		end
	end
	local total = count(all)
	local now_whole = had == total and total > whole
	if now_whole then
		whole = total
		local more = give(player, WHOLE)
		if more then
			got ..= " and " .. more
		end
	end
	save()
	sound.play("sparkle", { at = hazel, caption = "Hazel is delighted" })
	hazel:say(if now_whole then "That's every relic there is! The collection's whole!" else "Oh, how wonderful!")
	local text = line .. "\n\nIt joins the collection, and Hazel gives you " .. got .. "."
	if now_whole then
		text ..= "\n\nThat makes the collection whole: every relic in this world. Thank you!"
	end
	ui.ask(player, { title = string.sub(name, 1, 40), text = string.sub(text, 1, 300), choices = { "Lovely", "See the collection" } }, function(who, choice)
		if choice == 2 then
			show_collection(hazel, who)
		end
	end)
end

offer = function(hazel, player)
	local text, choices = "", {}
	local mine: { string } = {}
	if world.pockets(player) == nil then
		text = "In survival, bring me relics you find out in the world, and I'll give you something good for each. You can see the collection now, though."
	else
		mine = carried(player)
		if #mine == 0 then
			text = "Relics turn up in the hills, in old chests, in geodes and deep in the stone. Bring me what you find!"
		else
			text = "Ooh, what have you got there? Which will you give me?"
			for i, name in mine do
				if i > 6 then
					break
				end
				table.insert(choices, string.sub(name, 1, 30))
			end
		end
	end
	table.insert(choices, "See the collection")
	ui.ask(player, { title = "Hazel the curator", text = text, choices = choices }, function(who, choice)
		if not choice then
			return
		end
		local name = mine[choice]
		if name and choice <= 6 then
			take(hazel, who, name)
		else
			show_collection(hazel, who)
		end
	end)
end

-- ---- Hazel ----

-- who she's already asked about the relic in their hand, by player and relic
local noticed: { [string]: boolean } = {}

function Curator:spawned()
	self.chat = world.random(4, 12)
end

function Curator:tick(dt: number)
	local p = world.nearest_player(self.position, 4)
	if not p then
		self:wander(1)
		return
	end
	self:stop()
	self:face(p.position)
	local held = world.held(p)
	if held and world.pockets(p) ~= nil and collection[held] == nil and relics()[held] then
		local k = p.name .. "/" .. held
		if not noticed[k] then
			noticed[k] = true
			self:say("Oh! Is that a " .. string.lower(held) .. "? Do let me see!")
			self.chat = world.random(20, 40)
			return
		end
	end
	self.chat -= dt
	if self.chat <= 0 then
		self.chat = world.random(20, 40)
		self:say(LINES[math.floor(world.random(1, #LINES + 1))])
	end
end

function Curator:used(player)
	self:face(player.position)
	sound.play("grumble", { at = self, pitch = 1.8, volume = 0.5, caption = "Hazel hums" })
	offer(self, player)
end

function Curator:hit()
	self:hop(0.4)
	self:say("Careful! I'm not one of the exhibits.")
end

-- an old coin, now and then, in the earth
world.on("block_broken", function(player, _at: vector, block: string)
	if EARTH[block] and world.pockets(player) ~= nil and world.random() < knobs.coins then
		if world.give(player, "Old coin", 1) > 0 then
			sound.play("sparkle", { at = player.position, volume = 0.5, caption = "Something glints in the earth" })
		end
	end
end)

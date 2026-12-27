--!strict
-- Luck of the Pot: story mode. The Potluck story campaign's first act.
--
-- You arrive in Luck of the Pot Town with nothing but an invitation. Master
-- Ellin, Guildmistress of the Open Hand, walks you through the trade: dig,
-- carry, craft, cook, trade, and earn your Adventurer's Mark. Golden
-- chevrons on the ground lead from wherever you stand to the next step of
-- the story (they follow you when you wander off; Settings, Map turns them
-- off). Goals are the story's spine: the Goals screen is the journal.
--
-- The guild quest board (the Posted board by the Guild Hall) hands out
-- errands on top of the story: hatchets for Herb the carpenter, inkcaps for
-- Tansy at the apothecary, meals for the hungry. Every quest pays XP and
-- coins, and its own story beat advances the day's chapter.

local world = require("@potluck/world@0.55")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.5")
local store = require("@potluck/store")
local arena = require("@potluck/arena@0.3")
print("loaded modules")

local knobs = tweak {
	speed = { 1.0, min = 0.25, max = 4.0, label = "How fast the story's timers run", order = 1 },
}

local store = require("@potluck/store")

-- The goals of Act 1, in the order the story walks them. `group = "Story"`
-- so the arrows know them, `after` the id each waits for. Ellin's hall is
-- the first place the arrows lead to.
local STORY: { { id: string, title: string, text: string, at: vector?, has: string? } } = {
	{ id = "arrive", title = "A Letter for You", text = "A letter came with you: someone called Ellin expects you. Look for the golden arrows.", at = nil },
	{ id = "ellin", title = "The Guild Hall", text = "Follow the arrows to Master Ellin of the Open Hand and speak with her (use her, or press Interact).", at = vector.create(180, 64, 188) },
	{ id = "dig", title = "First Borrowings", text = "Break 12 blocks of soil, wood or stone.", at = nil },
	{ id = "bench", title = "Make Something", text = "Punch a tree for logs, walk over the logs to pick them up, then craft Planks in your backpack.", at = nil, has = "Planks" },
	{ id = "tool", title = "Tool Up", text = "Craft a Wooden pickaxe: planks and sticks, in your backpack.", at = nil, has = "Wooden pickaxe" },
	{ id = "market", title = "Take an Errand", text = "Use the Posted board beside Ellin and take an errand from it.", at = vector.create(180, 64, 188) },
	{ id = "mark", title = "The Adventurer's Mark", text = "Return to Master Ellin. She has something for you.", at = vector.create(180, 64, 188) },
	-- Act 2, Hearth and Field: each beat is done by holding the thing.
	{ id = "seeds", title = "Something to Sow", text = "Ellin's cousin farms past the east gate. Find Seeds (break tall grass) and keep them.", at = nil, has = "Seeds" },
	{ id = "berries", title = "Wild Berries", text = "Berry bushes grow at the wood's edge. Pick some Berries.", at = nil, has = "Berries" },
	{ id = "wool", title = "Shear a Woolly", text = "Woollies give Wool when you use Shears on them. Bring some home.", at = nil, has = "Cream wool" },
	{ id = "dye", title = "A Little Color", text = "Dye is made from flowers. Bring one Red dye.", at = nil, has = "Red dye" },
	{ id = "milk", title = "Milk for the Feast", text = "Feed a goat and fill a bucket: the feast needs milk.", at = nil, has = "Milk bucket" },
	{ id = "honey", title = "A Bee's Gift", text = "The bees keep honey in their hives. Bring some home.", at = nil, has = "Honey" },
	{ id = "bread", title = "Bake Bread", text = "Wheat, a furnace and patience: make a loaf of Bread.", at = nil, has = "Bread" },
	{ id = "coal", title = "Into the Dark", text = "Light is life below. Mine Coal.", at = nil, has = "Coal" },
	{ id = "copper", title = "First Metal", text = "Find copper and smelt a Copper ingot in a furnace.", at = nil, has = "Copper ingot" },
	{ id = "iron", title = "Iron Will", text = "Iron needs a hotter fire and a better pick. Smelt an Iron ingot.", at = nil, has = "Iron ingot" },
	{ id = "crystal", title = "Something Shining", text = "Crystals grow where geodes hide. Bring home a Crystal.", at = nil, has = "Crystal" },
	{ id = "core", title = "What the Sentinels Guard", text = "Stone Sentinels guard moonsilver. Take a Sentinel core.", at = nil, has = "Sentinel core" },
	{ id = "rod", title = "The Sea Provides", text = "Make a Fishing rod and catch a Raw fish.", at = nil, has = "Raw fish" },
	{ id = "bow", title = "A Steady Hand", text = "Craft a Bow for the road.", at = nil, has = "Bow" },
	{ id = "guard", title = "Armored", text = "Put something between you and the night: an Iron coat.", at = nil, has = "Iron coat" },
	{ id = "leather", title = "Boar Season", text = "Bramble Boars leave Leather. Bring some home.", at = nil, has = "Leather" },
	{ id = "feather", title = "Light as a Feather", text = "A Feather from a hen or a songbird.", at = nil, has = "Feather" },
	{ id = "moon", title = "Moonsilver", text = "The Long Dusk needs moonsilver. Smelt a Moonsilver ingot.", at = nil, has = "Moonsilver ingot" },
	{ id = "dust", title = "Gloom Dust", text = "Gloomlings leave Gloom dust, the Dusk's coin.", at = nil, has = "Gloom dust" },
	{ id = "ember", title = "Ember in Hand", text = "Ember Imps leave an Ember. Carry it across the Dusk.", at = nil, has = "Ember" },
	{ id = "tag", title = "Leave Your Mark", text = "Craft a Tag: the sign that you were here and will share.", at = nil, has = "Tag" },
}

world.goals((function()
	local list = {}
	for _, beat in STORY do
		table.insert(list, {
			id = beat.id,
			title = beat.title,
			text = beat.text,
			group = "Story",
			xp = 40,
			at = beat.at,
			spread = beat.at and 1.5 or 0,
			after = nil, -- filled in below: each waits for the one before it
		})
	end
	for i = 2, #list do
		list[i].after = list[i - 1].id
	end
	return list
end)())
print("goals listed")

-- Coins: story money, paid by quests and trades, shown as a gold meter.
local purse: { [number]: number } = {}
local function pay(p: world.Player, n: number)
	purse[p.id] = (purse[p.id] or 0) + n
	world.reward(p, 0) -- poke the meter so it redraws
	ui.meter(p, "coins", purse[p.id], { color = "#e0a040" })
end

-- Blocks broken, by player: for First Borrowings and the miners' rank.
local dug: { [number]: number } = {}

-- The story's one progress mark, `done[id]`, kept in the store so a hot
-- reload keeps it.
local progress: { [number]: { [string]: boolean } } = store.get("progress") or {}
local function did(p: world.Player, id: string): boolean
	return (progress[p.id] or {})[id] or world.achieved(p, id) or false
end
local function advance(p: world.Player, id: string)
	progress[p.id] = progress[p.id] or {}
	progress[p.id][id] = true
	store.set("progress", progress)
	world.achieve(p, id) -- the goal itself completes too
end

-- A line on the screen holds 60 letters, so longer words are told a line
-- at a time, each long enough to read, and the next tell cuts the last short.
local told = {}
local function tell(p: world.Player, text: string)
	local lines, line = {}, ""
	for word in string.gmatch(text, "%S+") do
		if line ~= "" and #line + 1 + #word > 58 then
			table.insert(lines, line)
			line = word
		else
			line = if line == "" then word else line .. " " .. word
		end
	end
	if line ~= "" then
		table.insert(lines, line)
	end
	local key = p.id
	told[key] = (told[key] or 0) + 1
	local mine = told[key]
	local function show(i: number)
		if told[key] ~= mine then
			return
		end
		if i > #lines then
			ui.hide(p, "story")
			return
		end
		ui.show(p, "story", lines[i], { at = "bottom" })
		world.after(if i == #lines then 6 else 3.5, function()
			show(i + 1)
		end)
	end
	show(1)
end

-- Master Ellin, Guildmistress of the Open Hand: her hall is at HALL.
local HALL = vector.create(180, 64, 188)

-- The guild hall and its yard are part of the story, so nothing in them
-- changes: no breaking, no building (areas aren't saved, so say it every start).
world.after(1, function()
	arena.area("hall", {
		min = vector.create(HALL.x - 3, 0, HALL.z - 3),
		max = vector.create(HALL.x + 3, 120, HALL.z + 3),
		rule = "all",
	})
end)

-- The camp where a story player respawns (the game starts them at CAMP_X,
-- CAMP_Z): braziers round it, because creatures that fear light keep off,
-- and standing there heals, so a night death isn't a loop.
local CAMP_X, CAMP_Z = 181, 190
local function surface(x: number, z: number): number
	for y = 120, -60, -1 do
		local b = world.block(vector.create(x, y, z))
		if b ~= "Air" and b ~= "Water" and not string.find(string.lower(b), "leaves") and not string.find(string.lower(b), "log") then
			return y
		end
	end
	return world.top(x, z)
end
world.after(3, function()
	for _, d in { { -3, -3 }, { 3, -3 }, { -3, 3 }, { 3, 3 } } do
		local x, z = CAMP_X + d[1], CAMP_Z + d[2]
		world.set_block(vector.create(x, surface(x, z) + 1, z), "Brazier")
	end
end)
world.every(2, function()
	for _, p in world.players() do
		local at = p.position
		local dx, dz = at.x - CAMP_X, at.z - CAMP_Z
		if dx * dx + dz * dz < 36 and (world.health(p) or 20) < 20 then
			world.heal(p, 1)
		end
	end
end)

-- The next undone story beat of a player's, or nil when the act is done.
local function next_beat(p: world.Player): (string?, string)
	for _, beat in STORY do
		if not did(p, beat.id) then
			return beat.id, beat.title
		end
	end
	return nil, ""
end

-- What a story player still owes: the head of their undone list.
local function owes(p: world.Player): string?
	local id = next_beat(p)
	return id
end

local Ellin = world.creature {
	name = "Ellin",
	speed = 0,
	size = { 2.0, 3.0, 2.0 }, -- a wide box so a press at her lands on her, not on the herd round her
	doors = true,
	body = {
		{ "body", size = { 0.7, 1.1, 0.45 }, at = { 0, 1.05, 0 }, color = "#5a4a68" },
		{ "head", size = { 0.55, 0.55, 0.55 }, at = { 0, 1.85, 0 }, color = "#e8c8a8", head = true },
		{ "hat", size = { 0.65, 0.2, 0.65 }, at = { 0, 2.15, 0 }, color = "#3d3350", head = true },
		{ "robe_left", size = { 0.3, 1.0, 0.4 }, at = { -0.35, 0.55, 0 }, color = "#4a3d58", leg = true },
		{ "robe_right", size = { 0.3, 1.0, 0.4 }, at = { 0.35, 0.55, 0 }, color = "#4a3d58", leg = true },
		{ "arm_left", size = { 0.2, 0.85, 0.3 }, at = { -0.5, 1.05, 0 }, color = "#5a4a68" },
		{ "arm_right", size = { 0.2, 0.85, 0.3 }, at = { 0.5, 1.05, 0 }, color = "#5a4a68" },
	},
	behaviors = { follow_when_used = false },
}
print("kinds made")

local asked: { [number]: string } = {}
-- stat points wait for Ellin: `spend.ask` is set where the stat menu is made
local spend: { points: { [number]: number }, ask: ((world.Player, number) -> ())? } = { points = {}, ask = nil }

-- The Pantry Ledger: what the player has met so far, beat by beat.
local function ledger(p: world.Player)
	local lines: { string } = {}
	local met = 0
	for _, beat in STORY do
		if did(p, beat.id) then
			met += 1
		elseif #lines < 6 then
			table.insert(lines, "[ ] " .. beat.title .. ": " .. beat.text)
		end
	end
	table.insert(lines, 1, met .. " beats done. Next up:")
	ui.ask(p, {
		title = "The Pantry Ledger (" .. met .. " of " .. #STORY .. ")",
		text = table.concat(lines, "\n"),
		choices = {},
	}, function() end)
end

function Ellin:used(p: world.Player)
	advance(p, "ellin")
	local owed = spend.points[p.id] or 0
	if owed > 0 and spend.ask and asked[p.id] ~= nil then
		spend.points[p.id] = 0
		spend.ask(p, owed)
		return
	end
	-- asking twice about the same step opens the ledger
	local now = next_beat(p) or "done"
	if asked[p.id] == now then
		ledger(p)
		return
	end
	asked[p.id] = now
	local id, title = next_beat(p)
	if not id then
		tell(p, "Ellin: You have met the whole pot, borrower. The Open Pot is yours: share a creation, host a friend, keep the table full. The board outside still has work.")
		return
	end
	if id == "dig" then
		tell(p, "Ellin: Another letter, another pair of hands. Welcome to Luck of the Pot. Go and break a dozen blocks of soil or stone around town — the town rebuilds with what we borrow.")
	elseif id == "bench" then
		tell(p, "Ellin: Good work. Now craft something at the table downstairs — planks from logs, or whatever you have.")
	elseif id == "tool" then
		tell(p, "Ellin: Good. Now a proper tool: a Wooden pickaxe from planks and sticks. Stone will be next.")
	elseif id == "market" then
		tell(p, "Ellin: Feed yourself and you can trade. Moss the pedlar will buy anything honest.")
	elseif id == "mark" then
		tell(p, "Ellin: So you can dig, make, cook and deal. Take this: the Adventurer's Mark. The Fellowship of guilds will know you now.")
		advance(p, "mark")
		pay(p, 50)
		world.give(p, "Wool coat", 1)
	else
		for _, beat in STORY do
			if beat.id == id then
				tell(p, "Ellin: " .. beat.title .. ". " .. beat.text)
			end
		end
	end
end

-- The Posted board: the guild quest board (ui.ask), 5 errands, first come.
type Errand = { title: string, says: string, wants: { string }, n: number, coins: number }
local ERRANDS: { Errand } = {
	{ title = "Herb needs a hatchet", says = "Herb the carpenter wants a wooden hatchet. Craft one and keep it: it's yours.", wants = {}, n = 0, coins = 10 },
	{ title = "Tansy's inkcaps", says = "Bring Tansy 3 mushrooms from the wood's edge and she'll teach you her tea.", wants = { "Mushrooms" }, n = 3, coins = 8 },
	{ title = "Soup night", says = "The tavern needs 5 potatoes or beets for soup night. They go in the pot, not your belly.", wants = { "Potatoes", "Beets" }, n = 5, coins = 12 },
	{ title = "Stone for the oven", says = "Bring 8 cobblestone to Brack at the kiln. He's rebuilding it, again.", wants = { "Cobblestone" }, n = 8, coins = 15 },
	{ title = "Wool for winter", says = "3 wool for Nan's loom. She'll trade a dyed cloak pattern for it.", wants = { "Cream wool" }, n = 3, coins = 9 },
}

-- The one board the whole town shares (Scripts::shared): a gate of trust
-- the host checks for us.
local taken: { [string]: boolean } = {}

local Poster = world.creature {
	name = "Poster",
	speed = 0,
	doors = true,
	body = {
		{ "post", size = { 0.3, 2.2, 0.3 }, at = { 0, 1.1, 0 }, color = "#6b5637" },
		{ "board", size = { 1.4, 1.0, 0.1 }, at = { 0, 1.5, -0.2 }, color = "#a37b4a" },
		{ "chalk", size = { 1.1, 0.6, 0.02 }, at = { 0, 1.5, -0.26 }, color = "#e8e0d0" },
	},
}

function Poster:used(p: world.Player)
	local choices: { string } = {}
	for _, errand in ERRANDS do
		table.insert(choices, errand.title .. (taken[errand.title] and " (taken)" or ""))
	end
	table.insert(choices, "Never mind")
	ui.ask(p, {
		title = "The Posted Board",
		readable = true,
		text = "The guild's errands, in chalk. Pay on delivery; coins in the meter.",
		choices = choices,
	}, function(_q, choice)
		if not choice or choice > #ERRANDS then
			return
		end
		local errand = ERRANDS[choice]
		if taken[errand.title] then
			tell(p, "The board: someone's on that one. Try another.")
			return
		end
		taken[errand.title] = true
		world.achieve(p, "market")
		store.set("taken", taken)
		tell(p, "The board: " .. errand.says)
		-- the payoff comes when they bring the goods: hear it from their pockets
		local want_n = errand.n
		local want_names = errand.wants
		local coins_due = errand.coins
		local paid: { [number]: boolean } = {}
		local watcher: number? = nil
		local settle = function(pid: number)
			if paid[pid] then
				return
			end
			paid[pid] = true
			if watcher then
				world.cancel(watcher)
			end
			taken[errand.title] = nil
			store.set("taken", taken)
			pay(p, coins_due)
			world.reward(p, 25)
			tell(p, "Errand done: " .. errand.title .. ". " .. coins_due .. " coins, with the guild's thanks.")
		end
		local pockets_now = world.every(2, function()
			local pockets = world.pockets(p)
			local count = 0
			for _, name in want_names do
				count += pockets and (pockets[name] or 0) or 0
			end
			if want_n > 0 and count >= want_n then
				world.take(p, want_names[1], want_n)
				settle(p.id)
			elseif want_n == 0 then
				-- a made thing (Herb's hatchet): having it is enough
				if world.has(p, "Hatchet") >= 1 then
					settle(p.id)
				end
			end
			-- the board forgives after an hour of play
		end)
		watcher = pockets_now
		world.after(3600, function()
			if watcher then
				world.cancel(watcher)
			end
			if taken[errand.title] then
				taken[errand.title] = nil
				store.set("taken", taken)
			end
		end)
	end)
end

-- Spawning: the NPCs take their places once the world has laid its columns.
world.after(2, function()
	-- the first solid block down from the sky at the hall's spot
	local ground = world.top(HALL.x, HALL.z)
	for y = 120, -60, -1 do
		local b = world.block(vector.create(HALL.x, y, HALL.z))
		if b ~= "Air" and b ~= "Water" and not string.find(string.lower(b), "leaves") and not string.find(string.lower(b), "log") then
			ground = y
			break
		end
	end
	world.spawn(Ellin, vector.create(HALL.x + 2, ground + 1, HALL.z))
	world.spawn(Poster, vector.create(HALL.x - 2, ground + 1, HALL.z))
end)

-- The story's opening beat lands when a player joins: the letter, the
-- first goal handed out, their purse.
world.on("player_joined", function(p)
	pay(p, 0)
	if not did(p, "arrive") then
		tell(p, "You arrived with a letter in your pocket: 'To the bearer — the Guild Hall of the Open Hand, Luck of the Pot Town. Ask for Ellin.' Follow the golden arrows.")
		-- a moment later, once they can see it
		world.after(2, function()
			advance(p, "arrive")
		end)
	end
end)

-- Small first-time hints, said once per player each.
local hinted: { [number]: { [string]: boolean } } = {}
local function hint(p: world.Player, key: string, text: string)
	hinted[p.id] = hinted[p.id] or {}
	if not hinted[p.id][key] then
		hinted[p.id][key] = true
		tell(p, text)
	end
end

-- Dusk comes fast: say so once, with what to do about it.
world.every(10, function()
	if world.daylight() < 0.3 then
		for _, p in world.players() do
			hint(p, "night", "Night is falling. Stay near light, keep a sword in your hand, and Ellin's arrows lead somewhere safe.")
		end
	end
end)

-- Digging: First Borrowings counts blocks the story player breaks.
world.on("block_broken", function(player, _at, _block)
	if string.find(string.lower(_block or ""), "log") then
		hint(player, "logs", "Logs drop on the ground: walk onto them to pick them up.")
	end
	dug[player.id] = (dug[player.id] or 0) + 1
	if dug[player.id] == 6 and owes(player) == "dig" then
		tell(player, "Halfway to a dozen blocks.")
	end
	local owing = owes(player)
	if owing == "dig" and dug[player.id] >= 12 then
		world.achieve(player, "dig")
		tell(player, "That's a dozen borrowed blocks. Back to Ellin, or follow the arrows.")
	end
end)

-- Crafting: hear the workbench's table.
world.on("recipe_craft", function(player, _station, _index, _used)
	local owing = owes(player)
	if owing == "bench" then
		world.achieve(player, "bench")
	end
end)

-- Trading: Moss pays for anything honest (one thing a story player hands
-- him opens A Fair Trade).
world.on("item_used", function(player, item, _aim)
	local owing = owes(player)
	if owing == "market" and item then
		world.achieve(player, "market")
	end
end)

-- Act 2's beats are done by holding the thing; look every few seconds.
world.every(3, function()
	for _, p in world.players() do
		if not did(p, "arrive") then
			advance(p, "arrive")
		end
		local id = next_beat(p)
		for _, beat in STORY do
			if beat.id == id and beat.has and world.has(p, beat.has) >= 1 then
				world.achieve(p, beat.id)
				advance(p, beat.id)
				world.reward(p, 30)
				tell(p, beat.title .. ": done. The story goes on.")
			end
		end
	end
end)

-- Housekeeping: what joins and leaves keeps its own purse and progress.
world.on("player_left", function(p)
	purse[p.id] = nil
	dug[p.id] = nil
end)

-- The stats ledger, shown with the coins meter: seven attributes, one
-- point each level, spent when Ellin asks (the guild's Mirror of Intent).
local STATS: { string } = { "Might", "Agility", "Vitality", "Intellect", "Spirit", "Presence", "Luck" }
local sheet: { [number]: { [string]: number } } = store.get("sheet") or {}
local function stat_of(p: world.Player, name: string): number
	return (sheet[p.id] or {})[name] or 8
end
local function ask_stats(p: world.Player, points: number)
	-- "Decide later" comes first, so a stray Enter never spends a point
	local choices: { string } = { "Decide later" }
	for _, s in STATS do
		table.insert(choices, s .. " (now " .. stat_of(p, s) .. ")")
	end
	ui.ask(p, {
		title = "You feel stronger" .. (points > 1 and " (" .. points .. " points)" or ""),
		text = "Where shall the point go?",
		choices = choices,
	}, function(_q, choice)
		local which = choice and choice - 1 or 0
		if which >= 1 and which <= #STATS then
			sheet[p.id] = sheet[p.id] or {}
			sheet[p.id][STATS[which]] = stat_of(p, STATS[which]) + 1
			store.set("sheet", sheet)
			tell(p, STATS[which] .. " rises to " .. stat_of(p, STATS[which]) .. ".")
			if points > 1 then
				spend.points[p.id] = (spend.points[p.id] or 0) + points - 1
			end
		else
			spend.points[p.id] = (spend.points[p.id] or 0) + points
		end
	end)
end

spend.ask = ask_stats

-- Levels: XP the game grants is the story's too. Each level hands a point.
local level_of: { [number]: number } = {}
world.every(4, function()
	for _, p in world.players() do
		local xp = world.xp(p)
		local level = 1
		while xp >= world.xp_for(level + 1) do
			level += 1
		end
		local was = level_of[p.id] or 1
		if level > was then
			level_of[p.id] = level
			spend.points[p.id] = (spend.points[p.id] or 0) + level - was
			tell(p, "You feel stronger. Speak with Ellin to spend your points.")
		end
	end
end)

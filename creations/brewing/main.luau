--!strict
-- Brewing: a clay pot set over something hot (a brazier, a campfire, a lit
-- furnace or a fire, under it or right beside it) brews teas and tonics into
-- glass vials. Drinking one (Interact with it in hand) heals, or for a while
-- heals faster, digs faster, hits harder or keeps hurts off, through the
-- same world.healing, haste, might and guard the rest of the game uses, so
-- they stack with food, charms and armor. A cold clay pot is left alone: the
-- Old Greens' hearths and the workshops' pots are clay pots too.

local world = require("@potluck/world@0.30")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.2")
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

-- A brew: what it takes (and a vial), and what drinking it does. `effect`
-- is one of healing, haste, might or guard, at `share` for `seconds`.
type Brew = {
	give: string,
	want: { [string]: number },
	heal: number?,
	xp: number?,
	effect: string?,
	share: number?,
	seconds: number?,
	says: string,
}

local BREWS: { Brew } = {
	{ give = "Mending tea", want = { Berries = 2, Honey = 1 }, heal = 8, says = "Warm and sweet. You feel mended." },
	{ give = "Hearth broth", want = { Carrots = 2, Glowcap = 1 }, effect = "healing", share = 3, seconds = 120, says = "You'll mend three times as fast." },
	{ give = "Digger's tonic", want = { Coal = 2, Glowcap = 1 }, effect = "haste", share = 1.6, seconds = 180, says = "Your hands itch to dig." },
	{ give = "Fireheart draft", want = { Ember = 1, ["Raw meat"] = 1 }, effect = "might", share = 1.5, seconds = 120, says = "It burns all the way down. You hit harder." },
	{ give = "Stoneheart tonic", want = { Bristles = 2, ["Raw iron"] = 1 }, effect = "guard", share = 0.6, seconds = 180, says = "You feel as tough as old stone." },
	{ give = "Starlight tea", want = { ["Gloom dust"] = 1, Crystal = 1, ["White flower"] = 1 }, xp = 40, says = "You see a little further into things." },
}
local BY_NAME: { [string]: Brew } = {}
for _, b in BREWS do
	BY_NAME[b.give] = b
	world.aims(b.give)
end

-- short names for the line that says what's working
local SHORT: { [string]: string } = { healing = "Mending", haste = "Digging", might = "Might", guard = "Stoneheart" }
local EFFECTS = { "healing", "haste", "might", "guard" }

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

local function stir(player, at: vector, said: string?)
	if world.pockets(player) == nil then
		ui.ask(player, { title = "Brewing pot", text = "In survival, a clay pot over a brazier or a campfire brews teas and tonics.", choices = { "OK" } }, function() end)
		return
	end
	local can: { Brew } = {}
	for _, b in BREWS do
		local ok = exists(b.give)
		for name in b.want do
			ok = ok and exists(name)
		end
		if ok then
			table.insert(can, b)
		end
	end
	if #can == 0 then
		ui.ask(player, { title = "Brewing pot", text = "There's nothing to brew in this world yet.", choices = { "OK" } }, function() end)
		return
	end
	local choices, lines = {}, {}
	for _, b in can do
		table.insert(choices, b.give)
		table.insert(lines, b.give .. ": " .. short(b))
	end
	-- what they were just told, or the question (the card holds 300 letters)
	local text = (said or "What will you brew? Each takes a glass vial too.") .. "\n\n" .. table.concat(lines, "\n")
	ui.ask(player, { title = "Brewing pot", text = text, choices = choices }, function(who, choice)
		local b = choice and can[choice]
		if not b then
			return
		end
		local brewed, how = brew(who, b)
		if brewed then
			sound.play("splash", { at = at, volume = 0.4, caption = "Something's brewing" })
		end
		-- ask again, so brewing several is quick
		stir(who, at, how)
	end)
end

world.on("block_used", function(player, at: vector, block: string)
	if block == POT and hot(at) then
		stir(player, at)
	end
end)

-- ---- drinking ----

-- what's working on whom, by name (so it lasts through leaving and coming
-- back): effect to the seconds left
local working: { [string]: { [string]: number } } = store.get("working") or {}
-- what this creation last told the game for each player, by id
local told: { [number]: { [string]: number } } = {}
local shown: { [number]: string } = {}

local function tell(player, text: string)
	ui.show(player, "brewing_said", text, { at = "left" })
	world.after(5, function()
		ui.hide(player, "brewing_said")
	end)
end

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
	if b.effect then
		local mine = working[player.name] or {}
		working[player.name] = mine
		mine[b.effect] = (b.seconds or 60) * knobs.minutes
	end
	tell(player, b.says)
end)

-- the share each effect has while it works
local SHARE: { [string]: number } = {}
for _, b in BREWS do
	if b.effect then
		SHARE[b.effect] = b.share or 1
	end
end

local function mins(s: number): string
	if s >= 60 then
		return math.floor(s / 60 + 0.5) .. " min"
	end
	return "<1 min"
end

local function apply(player, effect: string, share: number)
	if effect == "healing" then
		world.healing(player, share)
	elseif effect == "haste" then
		world.haste(player, share)
	elseif effect == "might" then
		world.might(player, share)
	elseif effect == "guard" then
		world.guard(player, share)
	end
end

local beat = 0
world.every(1, function()
	beat += 1
	for _, p in world.players() do
		local mine = working[p.name]
		local was = told[p.id] or {}
		local now: { [string]: number } = {}
		local parts = {}
		for _, e in EFFECTS do
			local left = mine and mine[e]
			if left then
				left -= 1
				if left <= 0 then
					(mine :: { [string]: number })[e] = nil
				else
					(mine :: { [string]: number })[e] = left
					now[e] = SHARE[e]
					table.insert(parts, SHORT[e] .. " " .. mins(left))
				end
			end
			local want = now[e] or 1
			if (was[e] or 1) ~= want then
				apply(p, e, want)
			end
		end
		if mine and next(mine) == nil then
			working[p.name] = nil
		end
		told[p.id] = now
		local line = table.concat(parts, ", ")
		if line ~= (shown[p.id] or "") then
			shown[p.id] = line
			if line == "" then
				ui.hide(p, "brewing")
			else
				ui.show(p, "brewing", line, { at = "left" })
			end
		end
	end
	if beat % 10 == 0 then
		store.set("working", working)
	end
end)

world.on("player_left", function(player)
	told[player.id] = nil
	shown[player.id] = nil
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

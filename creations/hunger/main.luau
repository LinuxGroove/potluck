--!strict
-- Hunger, for survival. Ten drumsticks sit beside your hotbar (ui.food),
-- two food points each. Sprinting, jumping and fighting wear you out
-- (world.effort); every 4 points of that uses up a point of saturation, or a
-- point of food once the saturation is gone. Eating is your choice: hold
-- some food and use it (Interact), and you eat one: each kind gives food
-- points and saturation (FOODS below, and foods other creations make count
-- too). Nothing is ever eaten for you. Saturation is the yellow ring on a
-- drumstick: it goes first, and it's what heals you quickly.
--
-- While you're nearly full (18 or more) you heal by yourself
-- (world.healing): four times as fast while you have saturation, slowly
-- once it's gone. Healing costs: every point you heal uses up some of it. On
-- an empty belly you starve, a point every 4 seconds, but never below half
-- your health on Gentle or the last half heart on Normal; on Hard it goes on
-- (world.hurt's down_to, and armor doesn't help: guarded = false). On
-- Peaceful you never get hungry.
-- A golden apple heals a little and gives gold hearts (world.absorb).

local world = require("@potluck/world@0.38")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.4")
local sound = require("@potluck/sound@0.1")

local knobs = tweak {
	color = { "#e0a040", label = "Food bar (when shown as a bar)", order = 1 },
	idle = { 0, min = 0, max = 120, label = "Minutes from full to empty when still (0: only effort tires you)", order = 2 },
	regen_at = { 18, min = 1, max = 20, label = "Heal by yourself at this much food or more", order = 3 },
	hurts = { true, label = "An empty belly hurts", order = 4 },
}

local FULL = 20
local START_SATURATION = 5
local EXHAUSTION_PER_POINT = 4 -- of effort for a point of saturation or food
local HEAL_COST = 6 -- of effort for every point of health healed
local FAST = 4 -- world.healing while there's saturation
local SLOW = 1 -- and once it's gone
local STARVE_EVERY = 4 -- seconds between hurts on an empty belly
local GOLD_HEARTS = 8 -- points of absorption, four hearts
local GOLD_SECONDS = 120

-- What's food, how much food and saturation each gives, most filling first
-- (but honey and milk last, kept for the cooking pot): a remix can add its
-- own. `back` is what's left when it's eaten (the bucket milk was in);
-- `absorb` and `heal` are for a golden apple, which you can eat even when
-- you're full.
type Food = { name: string, fills: number, sat: number, says: string, back: string?, absorb: number?, heal: number? }
local FOODS: { Food } = {
	{ name = "Honey cake", fills = 12, sat = 9, says = "You ate some honey cake." },
	{ name = "Pumpkin pie", fills = 11, sat = 8, says = "You ate some pumpkin pie." },
	{ name = "Fish stew", fills = 10, sat = 10, says = "You ate some fish stew." },
	{ name = "Berry pie", fills = 10, sat = 7, says = "You ate some berry pie." },
	{ name = "Bean stew", fills = 9, sat = 9, says = "You ate some bean stew." },
	{ name = "Cooked meat", fills = 9, sat = 13, says = "You ate some cooked meat." },
	{ name = "Cooked fish", fills = 8, sat = 10, says = "You ate some cooked fish." },
	{ name = "Bread", fills = 8, sat = 6, says = "You ate some bread." },
	{ name = "Porridge", fills = 8, sat = 8, says = "You ate some porridge." },
	{ name = "Baked potato", fills = 7, sat = 6, says = "You ate a baked potato." },
	{ name = "Roasted carrots", fills = 7, sat = 4, says = "You ate some roasted carrots." },
	{ name = "Fried egg", fills = 6, sat = 4, says = "You ate a fried egg." },
	{ name = "Carrots", fills = 6, sat = 3, says = "You ate some carrots." },
	{ name = "Apple", fills = 4, sat = 2, says = "You ate an apple." },
	{ name = "Berries", fills = 3, sat = 0.5, says = "You ate some berries." },
	{ name = "Beets", fills = 3, sat = 1, says = "You ate a raw beet." },
	{ name = "Beans", fills = 3, sat = 1, says = "You ate some beans." },
	{ name = "Raw fish", fills = 3, sat = 0.5, says = "You ate some raw fish." },
	{ name = "Raw meat", fills = 2, sat = 0.5, says = "You ate some raw meat. Cooked would be better." },
	{ name = "Potatoes", fills = 2, sat = 0.5, says = "You ate a raw potato." },
	{ name = "Grain", fills = 2, sat = 0, says = "You chewed some raw grain." },
	{ name = "Wheat", fills = 2, sat = 0, says = "You chewed some wheat." },
	-- last of all, since they're for cooking
	{ name = "Honey", fills = 4, sat = 1, says = "You ate some honey." },
	{ name = "Milk bucket", fills = 4, sat = 1, says = "You drank some milk.", back = "Bucket" },
	{ name = "Golden apple", fills = 4, sat = 9.6, says = "You ate a golden apple. Gold hearts shield you.", absorb = GOLD_HEARTS, heal = 4 },
}

local food: { [number]: number } = {}
local saturation: { [number]: number } = {}
local exhaustion: { [number]: number } = {}
local told: { [number]: number } = {} -- when they were last told they're hungry
local empty: { [number]: number } = {} -- seconds on an empty belly
local last_health: { [number]: number } = {}
local healing: { [number]: number } = {} -- the rate they were left healing at

-- Whether a food is in this world: potatoes, beans and eggs come from
-- other creations (Farming, Hens), so a world without them has none.
local function exists(name: string): boolean
	return (pcall(world.kind, name))
end

-- FOODS and the foods other creations made ([items.*] with kind = "food",
-- world.item), each made one by how filling it is, before honey and milk;
-- only those in this world. Worked out again every MENU_EVERY seconds, as
-- creations come and go, rather than for every bite.
local MENU_EVERY = 10
local menu_list: { Food }? = nil
local menu_at = -math.huge
local function menu(): { Food }
	local now = world.time()
	if menu_list and now - menu_at < MENU_EVERY then
		return menu_list
	end
	local list = table.clone(FOODS)
	local known: { [string]: boolean } = {}
	for _, kind in FOODS do
		known[kind.name] = true
	end
	for _, name in world.items() do
		local it = world.item(name)
		if it and it.kind == "food" and not known[name] then
			local fills = it.food or 4
			local at = #list + 1
			for i, kind in list do
				if kind.fills < fills or kind.name == "Honey" then
					at = i
					break
				end
			end
			table.insert(list, at, { name = name, fills = fills, sat = fills * 0.5, says = it.says or ("You ate some " .. string.lower(name) .. ".") })
		end
	end
	local here: { Food } = {}
	for _, kind in list do
		if exists(kind.name) then
			table.insert(here, kind)
			-- using it in hand eats it, whatever it points at (blocks, like
			-- carrots, are eaten when used on something instead)
			pcall(world.aims, kind.name, true)
		end
	end
	menu_list, menu_at = here, now
	return here
end

-- Eats one of `name` when they choose to: food and saturation after it,
-- or the same if there's nothing to eat or they're full.
local function eat(p, name: string)
	local pockets = world.pockets(p)
	if pockets == nil then
		return -- creative: no hunger
	end
	local f = food[p.id] or FULL
	local s = saturation[p.id] or START_SATURATION
	for _, kind in menu() do
		if kind.name ~= name then
			continue
		end
		if f >= FULL and not kind.absorb then
			ui.show(p, "ate", "You're full.", { at = "bottom" })
		elseif (pockets[name] or 0) >= 1 and world.take(p, name, 1) then
			if kind.back then
				world.give(p, kind.back, 1)
			end
			if kind.absorb then
				world.absorb(p, kind.absorb, GOLD_SECONDS)
			end
			if kind.heal then
				world.heal(p, kind.heal)
			end
			ui.show(p, "ate", kind.says, { at = "bottom" })
			sound.play_for(p, "crack", { volume = 0.4, caption = "Crunch" })
			local nf = math.min(f + kind.fills, FULL)
			food[p.id], saturation[p.id] = nf, math.min(s + kind.sat, nf)
			ui.food(p, nf, math.floor(saturation[p.id] * 2) / 2)
		else
			return
		end
		world.after(3, function()
			ui.hide(p, "ate")
		end)
		return
	end
end

-- How low health may be starved to, by the world's danger: nil means no
-- hurt at all (Peaceful), 0 that it goes on to the end (Hard).
local function starve_floor(): number?
	local d = world.danger()
	if d == "peaceful" then
		return nil
	elseif d == "gentle" then
		return 10
	elseif d == "normal" then
		return 1
	end
	return 0
end

local function forget(p)
	food[p.id] = nil
	saturation[p.id] = nil
	exhaustion[p.id] = nil
	told[p.id] = nil
	empty[p.id] = nil
	last_health[p.id] = nil
	healing[p.id] = nil
end

world.every(1, function()
	local now = world.time()
	local danger = world.danger()
	for _, p in world.players() do
		if world.pockets(p) == nil then
			-- creative: no hunger
			if food[p.id] then
				forget(p)
				ui.food(p, nil)
				world.healing(p, 1)
			end
			continue
		end
		local f = food[p.id] or FULL
		local s = saturation[p.id] or START_SATURATION
		local hp = world.health(p) or 20
		local exh = exhaustion[p.id] or 0
		if danger == "peaceful" then
			-- never hungry
			f, s, exh = FULL, START_SATURATION, 0
		else
			-- effort wears you out, and so does healing
			exh += world.effort(p)
			if knobs.idle > 0 then
				exh += EXHAUSTION_PER_POINT * FULL / (knobs.idle * 60)
			end
			local was = last_health[p.id]
			if was and (healing[p.id] or 0) > 0 and hp > was then
				-- only what this creation let them heal counts
				local most = (healing[p.id] or 0) * 0.25 + 0.5
				exh += math.min(hp - was, most) * HEAL_COST
			end
			while exh >= EXHAUSTION_PER_POINT do
				exh -= EXHAUSTION_PER_POINT
				if s > 0 then
					s = math.max(s - 1, 0)
				else
					f = math.max(f - 1, 0)
				end
			end
			s = math.min(s, f)
		end
		food[p.id], saturation[p.id], exhaustion[p.id] = f, s, exh
		-- the bar moves in steps, so it isn't sent every second
		ui.food(p, f, math.floor(s * 2) / 2)
		if f <= 0 and danger ~= "peaceful" then
			healing[p.id] = 0
			world.healing(p, 0)
			empty[p.id] = (empty[p.id] or 0) + 1
			local least = starve_floor()
			if knobs.hurts and least and empty[p.id] % STARVE_EVERY == 0 then
				world.hurt(p, 1, { down_to = least, guarded = false })
			end
			if now - (told[p.id] or -1000) > 120 then
				told[p.id] = now
				local says = if knobs.hurts
					then "You're starving. Hold food and use it to eat."
					else "You're hungry, so you won't heal. Hold some food and use it to eat."
				ui.show(p, "hungry", says, { at = "left" })
				world.after(8, function()
					ui.hide(p, "hungry")
				end)
			end
		else
			empty[p.id] = nil
			-- healing: fast on saturation, slow on food, none when too hungry
			local rate = 0
			if f >= knobs.regen_at then
				rate = if s > 0 then FAST else SLOW
			end
			healing[p.id] = rate
			world.healing(p, rate)
		end
		last_health[p.id] = hp
	end
end)

world.on("player_left", forget)

-- An op's /heal and /feed: full health, and a full belly.
world.on("command", function(player, name: string)
	if name == "heal" then
		world.heal(player, 40)
	elseif name == "feed" and food[player.id] then
		food[player.id], saturation[player.id], exhaustion[player.id] = FULL, FULL, 0
		ui.food(player, FULL, FULL)
	end
end)

-- eating is your choice: use the food in hand. Foods that are items are
-- always aimed (world.aims), so it's item_used wherever they point; foods
-- that are blocks (carrots, beans) are eaten when used on something, or on
-- nothing.
world.on("item_used", function(player, item: string?)
	if item then
		eat(player, item)
	end
end)

world.on("block_used", function(player, _at: vector, _block: string)
	local held = world.held(player)
	if held then
		eat(player, held)
	end
end)

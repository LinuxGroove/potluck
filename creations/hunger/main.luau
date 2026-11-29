--!strict
-- Hunger, for survival. A food bar sits beside your health bar and goes
-- down slowly. When you get hungry you eat food you carry, a bite at a
-- time: the most filling that fits (FOODS below says what's food and how
-- filling each is, from a pie or stew down to raw wheat, and foods other
-- creations make count too). On an empty belly you stop healing by
-- yourself (world.healing) and it slowly hurts, but never below half your
-- health (world.hurt's down_to), and armor doesn't help (guarded = false).
-- When you're well fed you heal faster.

local world = require("@potluck/world@0.25")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.1")

local knobs = tweak {
	minutes = { 20, min = 5, max = 60, label = "Minutes from full to empty", order = 1 },
	color = { "#e0a040", label = "Food bar", order = 2 },
	well_fed = { true, label = "Heal faster when well fed", order = 3 },
	hurts = { true, label = "An empty belly hurts", order = 4 },
	down_to = { 10, min = 1, max = 19, label = "It hurts you down to (of 20)", order = 5 },
}

local FULL = 20
local HUNGRY = 12 -- eat when the bar is this low or lower
local WELL_FED = 16 -- heal faster at this or more
local HURT_EVERY = 5 -- seconds between hurts on an empty belly

-- What's food and how filling each is, most filling first (but honey and
-- milk last, kept for the cooking pot): a remix can add its own. `back` is
-- what's left when it's eaten (the bucket milk was in).
type Food = { name: string, fills: number, says: string, back: string? }
local FOODS: { Food } = {
	{ name = "Honey cake", fills = 12, says = "You ate some honey cake." },
	{ name = "Pumpkin pie", fills = 11, says = "You ate some pumpkin pie." },
	{ name = "Fish stew", fills = 10, says = "You ate some fish stew." },
	{ name = "Berry pie", fills = 10, says = "You ate some berry pie." },
	{ name = "Bean stew", fills = 9, says = "You ate some bean stew." },
	{ name = "Cooked meat", fills = 9, says = "You ate some cooked meat." },
	{ name = "Cooked fish", fills = 8, says = "You ate some cooked fish." },
	{ name = "Bread", fills = 8, says = "You ate some bread." },
	{ name = "Porridge", fills = 8, says = "You ate some porridge." },
	{ name = "Baked potato", fills = 7, says = "You ate a baked potato." },
	{ name = "Roasted carrots", fills = 7, says = "You ate some roasted carrots." },
	{ name = "Fried egg", fills = 6, says = "You ate a fried egg." },
	{ name = "Carrots", fills = 6, says = "You ate some carrots." },
	{ name = "Apple", fills = 4, says = "You ate an apple." },
	{ name = "Berries", fills = 3, says = "You ate some berries." },
	{ name = "Beets", fills = 3, says = "You ate a raw beet." },
	{ name = "Beans", fills = 3, says = "You ate some beans." },
	{ name = "Raw fish", fills = 3, says = "You ate some raw fish." },
	{ name = "Raw meat", fills = 2, says = "You ate some raw meat. Cooked would be better." },
	{ name = "Potatoes", fills = 2, says = "You ate a raw potato." },
	{ name = "Wheat", fills = 2, says = "You chewed some wheat." },
	-- last of all, since they're for cooking
	{ name = "Honey", fills = 4, says = "You ate some honey." },
	{ name = "Milk bucket", fills = 4, says = "You drank some milk.", back = "Bucket" },
}

local food: { [number]: number } = {}
local told: { [number]: number } = {} -- when they were last told they're hungry
local empty: { [number]: number } = {} -- seconds on an empty belly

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
	for _, name in world.items() do
		local it = world.item(name)
		if it and it.kind == "food" then
			local fills = it.food or 4
			local at = #list + 1
			for i, kind in list do
				if kind.fills < fills or kind.name == "Honey" then
					at = i
					break
				end
			end
			table.insert(list, at, { name = name, fills = fills, says = it.says or ("You ate some " .. string.lower(name) .. ".") })
		end
	end
	local here: { Food } = {}
	for _, kind in list do
		if exists(kind.name) then
			table.insert(here, kind)
		end
	end
	menu_list, menu_at = here, now
	return here
end

-- has a bite of something that fits, if they carry any. What they carry
-- is read once (`pockets`): asking world.has about every food for each of
-- fifty hungry players was most of a tick on a busy server.
local function eat(p, f: number, pockets: { [string]: number }): number
	for _, kind in menu() do
		if f + kind.fills <= FULL and (pockets[kind.name] or 0) >= 1 and world.take(p, kind.name, 1) then
			if kind.back then
				world.give(p, kind.back, 1)
			end
			ui.show(p, "ate", kind.says, { at = "bottom" })
			world.after(3, function()
				ui.hide(p, "ate")
			end)
			sound.play_for(p, "crack", { volume = 0.4, caption = "Crunch" })
			return f + kind.fills
		end
	end
	return f
end

world.every(1, function()
	local now = world.time()
	for _, p in world.players() do
		local pockets = world.pockets(p)
		if pockets == nil then
			-- creative: no hunger
			if food[p.id] then
				food[p.id] = nil
				ui.meter(p, "food", nil)
				world.healing(p, 1)
			end
			continue
		end
		local f = (food[p.id] or FULL) - FULL / (knobs.minutes * 60)
		f = math.max(f, 0)
		if f <= HUNGRY then
			f = eat(p, f, pockets)
		end
		food[p.id] = f
		-- the bar moves in whole steps, so it isn't sent every second
		ui.meter(p, "food", math.ceil(f) / FULL, { color = knobs.color })
		if f <= 0 then
			world.healing(p, 0)
			empty[p.id] = (empty[p.id] or 0) + 1
			if knobs.hurts and empty[p.id] % HURT_EVERY == 0 then
				world.hurt(p, 1, { down_to = knobs.down_to, guarded = false })
			end
			if now - (told[p.id] or -1000) > 120 then
				told[p.id] = now
				local says = if knobs.hurts
					then "You're starving. Carry food and you'll eat: bread, carrots, berries, apples."
					else "You're hungry, so you won't heal. Carry food: bread, carrots, berries, apples."
				ui.show(p, "hungry", says, { at = "left" })
				world.after(8, function()
					ui.hide(p, "hungry")
				end)
			end
		else
			empty[p.id] = nil
			if f >= WELL_FED and knobs.well_fed then
				world.healing(p, 2)
			else
				world.healing(p, 1)
			end
		end
	end
end)

world.on("player_left", function(p)
	food[p.id] = nil
	told[p.id] = nil
	empty[p.id] = nil
end)

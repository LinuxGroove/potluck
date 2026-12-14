--!strict
-- Tools, for survival. Holding a pickaxe, stone and brick break faster; an
-- axe, wood; a shovel, earth, sand and gravel; a hoe, plants (world.digging,
-- by the kind of block). A tool's level is how hard a block it reaches:
-- ores need a pickaxe of their level or better (the mining creation says
-- which). Wood is level 1, stone 2, copper 3, iron 4 and moonsilver 5.
-- Every block a tool breaks wears it a little (a hoe, every patch it
-- tills), a bar on the tool in your hotbar shows how much it has left, and
-- a worn out tool breaks: it stays in your pockets as a broken one that digs
-- like a fist, and an anvil mends it for what it was made of.
-- Hold the vein miner's button (Vein miner in Controls) while you break a
-- block with the right tool, and up to 99 touching blocks of the same kind
-- break with it, each wearing the tool as one block does, and tiring you.
-- Shears cut leaves and plants fast (and get more wool from a Woolly), a
-- sickle cuts plants (and harvests a square of ripe crops for the farming
-- creation), and a hammer breaks stone three by three, leaving ores for a
-- pickaxe (HAMMERED below says what it breaks).
-- The anvil (made at a workbench from iron) makes iron and moonsilver
-- tools and armor (for the Armor creation), and mends a worn tool with one
-- more of what it's made of, or with XP (world.spend_xp).
-- A tool with the Sturdy charm (the Charms creation's, world.charms) wears
-- half as fast.
-- TOOLS below says what each does, so a remix can change them. Swords are
-- for Gloomlings, who say what a sword does to them, and hoes till for the
-- farming creation.

local world = require("@potluck/world@0.44")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")
local input = require("@potluck/input")

local knobs = tweak {
	faster = { 1, min = 0.5, max = 3, label = "How much faster tools dig", order = 1 },
	wear = { true, label = "Tools wear out", order = 2 },
	last = { 1, min = 0.5, max = 4, label = "How long tools last", order = 3 },
	color = { "#a8b0b8", label = "Wear bar", order = 4 },
	mend = { 1, min = 1, max = 3, label = "What mending takes", order = 5 },
	mend_xp = { 20, min = 0, max = 100, label = "XP to mend a worn out tool (0 for none)", order = 7 },
	hammer = { true, label = "A hammer breaks three by three", order = 6 },
	vein = { true, label = "Vein miner (hold its button while you dig)", order = 8 },
	vein_most = { 99, min = 1, max = 99, label = "Most blocks a vein miner breaks at once", order = 9 },
	vein_tire = { 0.15, min = 0, max = 1, label = "How much of a point of effort each vein block costs", order = 10 },
}

type Tool = { digs: string, speed: number, level: number, uses: number, made: string }

local ANVIL = "Anvil"

-- What each tool digs faster (soft, hard, wood, plant or glass), how much
-- faster, its level, how many blocks it breaks before it wears out, and
-- what it's made of (which mends it).
local TOOLS: { [string]: Tool } = {}

-- what each tool needs to dig faster
local KINDS: { [string]: string } = { pickaxe = "hard", axe = "wood", shovel = "soft", hoe = "plant" }

-- each material: its name in a tool's, what mends it, speed, level and uses
local MATERIALS = {
	{ name = "Wooden", made = "Planks", speed = 2, level = 1, uses = 60 },
	{ name = "Stone", made = "Stone", speed = 3.5, level = 2, uses = 130 },
	{ name = "Copper", made = "Copper ingot", speed = 5, level = 3, uses = 200 },
	{ name = "Iron", made = "Iron ingot", speed = 7, level = 4, uses = 320 },
	{ name = "Moonsilver", made = "Moonsilver ingot", speed = 10, level = 5, uses = 640 },
}

for _, m in MATERIALS do
	for kind, digs in KINDS do
		TOOLS[m.name .. " " .. kind] = { digs = digs, speed = m.speed, level = m.level, uses = m.uses, made = m.made }
	end
end

-- and the tools that aren't in every material
TOOLS.Shears = { digs = "plant", speed = 5, level = 1, uses = 240, made = "Iron ingot" }
TOOLS.Sickle = { digs = "plant", speed = 4, level = 1, uses = 200, made = "Copper ingot" }
TOOLS.Hammer = { digs = "hard", speed = 2.5, level = 2, uses = 250, made = "Iron ingot" }

-- What a hammer breaks around the block it hits (ores and what creations
-- make are left alone).
local HAMMERED: { [string]: boolean } = {
	Stone = true, Cobblestone = true, Slate = true, Sandstone = true, ["Mossy brick"] = true,
}

for name, t in TOOLS do
	world.digging(name, { [t.digs] = math.min(t.speed * knobs.faster, 10), level = t.level })
end

-- What the anvil makes, for each of its metals: tools, and armor for the
-- Armor creation, and what each takes.
type Recipe = { tool: string, metal: number, planks: number }
local ANVIL_MAKES: { [string]: { Recipe } } = {
	tools = {
		{ tool = "pickaxe", metal = 3, planks = 2 },
		{ tool = "axe", metal = 3, planks = 2 },
		{ tool = "shovel", metal = 1, planks = 2 },
		{ tool = "hoe", metal = 2, planks = 2 },
		{ tool = "sword", metal = 2, planks = 1 },
	},
	armor = {
		{ tool = "helmet", metal = 5, planks = 0 },
		{ tool = "coat", metal = 8, planks = 0 },
		{ tool = "leggings", metal = 7, planks = 0 },
		{ tool = "boots", metal = 4, planks = 0 },
	},
}
local ANVIL_METALS = { "Iron", "Moonsilver" }
local ANVIL_KINDS = { "tools", "armor" }

local function uses(t: Tool): number
	return math.max(1, math.floor(t.uses * knobs.last))
end

-- A tool that wore out stays as "Broken ...", which digs like a fist.
local function broken_name(tool: string): string
	return "Broken " .. (string.gsub(string.lower(tool), "moonsilver", "moon"))
end

-- how many blocks each player's tools have broken, by tool
local worn: { [number]: { [string]: number } } = {}

-- One more use of what's in a survival player's hand, if it's a tool:
-- it breaks when it's worn out.
local function wear(player): boolean
	if not knobs.wear or world.pockets(player) == nil then
		return false
	end
	local held = world.held(player)
	local t = held and TOOLS[held]
	if not held or not t then
		return false
	end
	-- a Sturdy one wears half as fast
	if table.find(world.charms(player, held), "Sturdy") and world.random() < 0.5 then
		return false
	end
	local mine = worn[player.id] or {}
	worn[player.id] = mine
	mine[held] = (mine[held] or 0) + 1
	if mine[held] >= uses(t) then
		mine[held] = 0
		if world.take(player, held, 1) then
			-- its charms go with it, unless they've another
			if world.has(player, held) == 0 then
				world.charm(player, held, {})
			end
			-- what's left is a broken one, to mend at an anvil
			world.give(player, broken_name(held), 1, { pockets = true })
			ui.show(player, "broke", "Your " .. string.lower(held) .. " broke. An anvil mends it.", { at = "bottom" })
			world.after(3, function()
				ui.hide(player, "broke")
			end)
			sound.play_for(player, "crack", { pitch = 1.3, caption = "A tool breaks" })
			return true
		end
	end
	return false
end

-- A hammer's blow: the eight blocks around the one it broke, across the
-- way the player looks at it, that HAMMERED says it breaks.
local function blow(player, at: vector)
	local d = at - (player.position + vector.create(0, 1.6, 0))
	local ax, ay, az = math.abs(d.x), math.abs(d.y), math.abs(d.z)
	for i = -1, 1 do
		for j = -1, 1 do
			if i ~= 0 or j ~= 0 then
				local off = if ax >= ay and ax >= az
					then vector.create(0, i, j)
					elseif ay >= az then vector.create(i, 0, j)
					else vector.create(i, j, 0)
				local q = at + off
				local b = world.block(q)
				if HAMMERED[b] then
					world.set_block(q, "Air")
					world.give(player, b, 1)
				end
			end
		end
	end
end

-- The vein miner: the blocks that touch a broken one and are the same kind,
-- up to the most the knob says, nearest first.
local function vein(at: vector, block: string, most: number): { vector }
	local found: { vector } = {}
	local seen: { [string]: boolean } = { [tostring(at)] = true }
	local queue: { vector } = { at }
	local head = 1
	while head <= #queue and #found < most do
		local here = queue[head]
		head += 1
		for dx = -1, 1 do
			for dy = -1, 1 do
				for dz = -1, 1 do
					if #found >= most then
						return found
					end
					local q = here + vector.create(dx, dy, dz)
					local key = tostring(q)
					if not seen[key] then
						seen[key] = true
						if world.block(q) == block then
							table.insert(found, q)
							table.insert(queue, q)
						end
					end
				end
			end
		end
	end
	return found
end

world.on("block_broken", function(player, at: vector, block: string)
	-- a hoe wears as it tills, not as it breaks things
	local held = world.held(player)
	if held and string.sub(held, -4) == " hoe" then
		return
	end
	if held == "Hammer" and knobs.hammer and HAMMERED[block] and world.pockets(player) ~= nil then
		blow(player, at)
	end
	local t = held and TOOLS[held]
	-- the right tool, and the button held: the whole vein goes with it
	if knobs.vein and t and world.pockets(player) ~= nil and input.held("vein", player) and t.digs == world.kind(block) and t.digs ~= "plant" then
		local count = 0
		for _, q in vein(at, block, math.floor(knobs.vein_most) - 1) do
			-- each one wears the tool as one block does; a tool that breaks stops it
			if world.break_block(player, q) then
				count += 1
				world.exert(player, knobs.vein_tire)
				if wear(player) then
					ui.show(player, "vein_says", "Your tool broke: the vein miner stopped.", { at = "bottom" })
					world.after(3, function()
						ui.hide(player, "vein_says")
					end)
					return
				end
			end
		end
	end
	wear(player)
end)

-- a hoe wears a little each time it tills (the farming creation tills
-- grass or dirt with air over it)
world.on("block_used", function(player, at: vector, block: string)
	local held = world.held(player)
	if held and string.sub(held, -4) == " hoe" and (block == "Grass" or block == "Dirt") and world.block(at + vector.create(0, 1, 0)) == "Air" then
		wear(player)
	end
end)

-- which tools' wear bars each player has shown, so one that's gone is taken away
local shown: { [number]: { [string]: boolean } } = {}

-- the wear bar of every tool they carry, which the game draws on the tool's
-- hotbar slot ("wear:" and the tool's name)
world.every(0.5, function()
	for _, p in world.players() do
		local mine = shown[p.id] or {}
		shown[p.id] = mine
		local carried = if knobs.wear then world.pockets(p) else nil
		local now: { [string]: boolean } = {}
		if carried then
			for name in carried do
				local t = TOOLS[name]
				if t then
					local used = (worn[p.id] or {})[name] or 0
					-- in twentieths, so it isn't sent for every block
					local left = math.ceil((1 - used / uses(t)) * 20) / 20
					ui.meter(p, "wear:" .. name, left, { color = knobs.color })
					now[name] = true
				end
			end
		end
		for name in mine do
			if not now[name] then
				ui.meter(p, "wear:" .. name, nil)
			end
		end
		shown[p.id] = now
	end
end)

-- The anvil.

-- "3 Iron ingot and 2 Sticks"
local function needs(metal: string, r: Recipe): string
	return r.metal .. " " .. metal .. " ingot" .. (if r.planks > 0 then " and " .. r.planks .. " Sticks" else "")
end

local function title(s: string): string
	return string.upper(string.sub(s, 1, 1)) .. string.sub(s, 2)
end

local anvil

-- What mending a broken tool takes: what it's made of, and sticks for the handle.
local REPAIR_METAL = { pickaxe = 3, axe = 3, shovel = 1, hoe = 2 }
local function repair_cost(tool: string): (number, number)
	local kind = string.match(tool, "(%a+)$") or ""
	local metal = REPAIR_METAL[kind]
	if metal then
		return metal, 2
	end
	return 2, 0
end

-- a broken tool's name to the tool it was
local BROKEN: { [string]: string } = {}
for name in TOOLS do
	BROKEN[broken_name(name)] = name
end

-- The tools or armor of one metal: pick one to make.
local function make(player, at: vector, metal: string, kind: string, said: string?)
	local list = ANVIL_MAKES[kind]
	local choices = {}
	local lines = {}
	for _, r in list do
		table.insert(choices, title(r.tool))
		table.insert(lines, title(r.tool) .. ": " .. needs(metal, r))
	end
	table.insert(choices, "Back")
	local text = (if said then said .. "\n\n" else "") .. table.concat(lines, "\n")
	ui.ask(player, { title = "Anvil: " .. metal .. " " .. kind, text = text, choices = choices }, function(who, choice)
		local r = choice and list[choice]
		if choice == #list + 1 then
			anvil(who, at)
			return
		end
		if not r then
			return
		end
		local ingot = metal .. " ingot"
		if world.has(who, ingot) < r.metal or world.has(who, "Stick") < r.planks then
			make(who, at, metal, kind, "You'll need " .. needs(metal, r) .. " for that.")
			return
		end
		local tool = metal .. " " .. r.tool
		world.take(who, ingot, r.metal)
		if r.planks > 0 then
			world.take(who, "Stick", r.planks)
		end
		if world.give(who, tool, 1) == 0 then
			world.give(who, ingot, r.metal)
			if r.planks > 0 then
				world.give(who, "Stick", r.planks)
			end
			make(who, at, metal, kind, "Your pockets are full. Make some room first.")
			return
		end
		sound.play("clink", { at = at })
		-- "Made an iron pickaxe."
		local a = if string.find(string.lower(tool), "^[aeiou]") then "an " else "a "
		local made = if r.tool == "leggings" or r.tool == "boots" then "Made " .. string.lower(tool) .. "." else "Made " .. a .. string.lower(tool) .. "."
		make(who, at, metal, kind, made)
	end)
end

-- XP to mend a tool this worn: the knob's for a worn out one, less for
-- one that's only a little worn, and never less than 1.
local function mend_cost(t: Tool, used: number): number
	return math.max(1, math.ceil(knobs.mend_xp * used / uses(t)))
end

-- Mends what's in their hand with XP, or says why not.
local function mend_with_xp(player): string
	local held = world.held(player)
	local t = held and TOOLS[held]
	if not held or not t then
		return "Hold the tool you'd like mended."
	end
	local used = (worn[player.id] or {})[held] or 0
	if used == 0 then
		return "Your " .. string.lower(held) .. " is as good as new."
	end
	local cost = mend_cost(t, used)
	if not world.spend_xp(player, cost) then
		return "Mending your " .. string.lower(held) .. " takes " .. cost .. " XP."
	end
	worn[player.id][held] = 0
	return "Mended your " .. string.lower(held) .. "."
end

-- Mends what's in their hand, or says why not.
local function mend(player): string
	local held = world.held(player)
	local t = held and TOOLS[held]
	if not held or not t then
		return "Hold the tool you'd like mended."
	end
	local used = (worn[player.id] or {})[held] or 0
	if used == 0 then
		return "Your " .. string.lower(held) .. " is as good as new."
	end
	local n = math.floor(knobs.mend)
	if world.has(player, t.made) < n then
		return "Mending your " .. string.lower(held) .. " takes " .. n .. " " .. t.made .. "."
	end
	world.take(player, t.made, n)
	worn[player.id][held] = 0
	return "Mended your " .. string.lower(held) .. "."
end

function anvil(player, at: vector, said: string?)
	if world.pockets(player) == nil then
		ui.ask(player, {
			title = "Anvil",
			text = "In survival, an anvil makes iron and moonsilver tools and armor, and mends worn tools.",
			choices = { "OK" },
		}, function() end)
		return
	end
	local held = world.held(player)
	local t = held and TOOLS[held]
	local choices = {}
	local text = if said then said .. "\n\n" else ""
	-- a broken tool in hand is mended with what it was made of
	local was = held and BROKEN[held]
	if was then
		local metal, planks = repair_cost(was)
		local made = TOOLS[was].made
		local lines = metal .. " " .. made .. (if planks > 0 then " and " .. planks .. " Planks" else "")
		ui.ask(player, { title = "Anvil", text = text .. "Your " .. string.lower(held) .. " needs " .. lines .. " to mend.", choices = { "Mend it", "Back" } }, function(who, choice)
			if choice ~= 1 or world.held(who) ~= held then
				return
			end
			if world.has(who, made) < metal or world.has(who, "Planks") < planks then
				anvil(who, at, "You'll need " .. lines .. " for that.")
				return
			end
			world.take(who, made, metal)
			if planks > 0 then
				world.take(who, "Planks", planks)
			end
			if world.take(who, held, 1) then
				world.give(who, was, 1)
				;(worn[who.id] or {})[was] = 0
				sound.play("clink", { at = at })
				anvil(who, at, "Mended your " .. string.lower(was) .. ".")
			end
		end)
		return
	end
	-- with XP to mend with, a second way to mend
	local by_xp = false
	if held and t then
		local used = (worn[player.id] or {})[held] or 0
		local left = uses(t) - used
		text ..= "Your " .. string.lower(held) .. " has " .. left .. " of " .. uses(t) .. " uses left. Mending it takes " .. math.floor(knobs.mend) .. " " .. t.made
		table.insert(choices, "Mend your " .. string.lower(held))
		if knobs.mend_xp > 0 and used > 0 then
			by_xp = true
			text ..= ", or " .. mend_cost(t, used) .. " XP"
			table.insert(choices, "Mend it with XP")
		end
		text ..= "."
	else
		text ..= "Hold a worn tool to mend it, or make a new one."
	end
	local makes = {}
	for _, metal in ANVIL_METALS do
		for _, kind in ANVIL_KINDS do
			table.insert(choices, "Make " .. string.lower(metal) .. " " .. kind)
			table.insert(makes, { metal, kind })
		end
	end
	ui.ask(player, { title = "Anvil", text = text, choices = choices }, function(who, choice)
		if not choice then
			return
		end
		if held and t and (choice == 1 or (by_xp and choice == 2)) then
			local result = if choice == 1 then mend(who) else mend_with_xp(who)
			if string.sub(result, 1, 6) == "Mended" then
				sound.play("clink", { at = at })
			end
			anvil(who, at, result)
			return
		end
		local m = makes[choice - (if held and t then 1 else 0) - (if by_xp then 1 else 0)]
		if m then
			make(who, at, m[1], m[2])
		end
	end)
end

world.on("block_used", function(player, at: vector, block: string)
	if block == ANVIL then
		anvil(player, at)
	end
end)

world.on("player_left", function(p)
	worn[p.id] = nil
	shown[p.id] = nil
end)

-- Told to the item guide: what the anvil makes (world.recipes).
do
	local book = {}
	for _, metal in ANVIL_METALS do
		for _, kind in ANVIL_KINDS do
			for _, m in ANVIL_MAKES[kind] do
				local want = { [metal .. " ingot"] = m.metal }
				if m.planks > 0 then
					want.Stick = m.planks
				end
				table.insert(book, { give = metal .. " " .. m.tool, n = 1, want = want })
			end
		end
	end
	world.recipes("Anvil", book)
end

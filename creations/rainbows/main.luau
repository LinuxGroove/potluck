--!strict
-- Rainbows and the lucky pot (@potluck/sky 0.2). When the rain stops in
-- the daytime a rainbow may come out near a player, for a few minutes, and
-- at its foot stands a lucky pot. Every survival player can open the pot
-- once, for a handful of finds rolled for them alone (PRIZES below). The
-- rainbow fades over its last half minute and the pot sinks away a couple
-- of minutes after, whether or not everyone got to it. The game draws the
-- bow on every game in the world (sky.set_rainbow) and nothing about it
-- moves anyone's camera.
--
-- The rainbow and the pot are kept with the world (store), so a restart
-- carries on with what was left of them.

local world = require("@potluck/world@0.35")
local sky = require("@potluck/sky@0.2")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	chance = { 0.6, min = 0, max = 1, label = "Chance of a rainbow when rain ends", order = 1 },
	minutes = { 4, min = 1, max = 20, label = "Minutes a rainbow lasts, about", order = 2 },
	linger = { 2, min = 0.5, max = 10, label = "Minutes the pot stays after it", order = 3 },
	prizes = { 1, min = 0.5, max = 3, label = "How much is in a pot", order = 4 },
}

local POT = "Lucky pot"
local XP = 20
-- how far from a player the pot goes: close enough to be loaded and to
-- walk to before the bow fades
local NEAR, FAR = 36, 56
-- the bow fades out over this many seconds at the end of its life
local FADE = 30
-- the time of day a rainbow comes out in: low sun, but up
local FROM, TO = 0.28, 0.72

type Prize = { thing: string, chance: number, least: number, most: number }
local PRIZES: { Prize } = {
	{ thing = "Beads", chance = 1, least = 20, most = 40 },
	{ thing = "Gold ingot", chance = 0.7, least = 1, most = 3 },
	{ thing = "Moonsilver ingot", chance = 0.4, least = 1, most = 2 },
	{ thing = "Grotto crystal", chance = 0.5, least = 2, most = 4 },
	{ thing = "Crystal", chance = 0.5, least = 1, most = 3 },
	{ thing = "Raw gold", chance = 0.5, least = 1, most = 3 },
	{ thing = "Glimmer cocoon", chance = 0.25, least = 1, most = 1 },
	{ thing = "Old coin", chance = 0.45, least = 1, most = 2 },
	{ thing = "Rainbow glass", chance = 0.15, least = 1, most = 1 },
}

-- ---- what's kept ----

-- the rainbow now: where its pot is, the heading of its arch, and the
-- seconds left of it and of the pot after; who has opened the pot
type Bow = { at: vector, facing: number, left: number, linger: number, opened: { [string]: boolean } }
local bow: Bow? = store.get("bow")
local last_kind = sky.weather().kind
local cool = 0

local function save()
	store.set("bow", bow)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether a thing is in this world.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "rainbow", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "rainbow")
		end
	end)
end

-- ---- a rainbow comes out ----

-- Open grass or sand a way off, with sky over it and no water: where the
-- foot of a bow could stand. Nil if the dozen tries found none.
local function foot(from: vector): vector?
	for _ = 1, 12 do
		local turn = world.random() * 2 * math.pi
		local far = world.random(NEAR, FAR)
		local x, z = math.floor(from.x + math.cos(turn) * far), math.floor(from.z + math.sin(turn) * far)
		local y = world.top(x, z)
		local ground = world.block(vector.create(x, y, z))
		local over = world.block(vector.create(x, y + 1, z))
		local roof = world.block(vector.create(x, y + 2, z))
		if (ground == "Grass" or ground == "Sand" or ground == "Dirt" or ground == "Snow") and over == "Air" and roof == "Air" then
			return vector.create(x + 0.5, y + 1, z + 0.5)
		end
	end
	return nil
end

local function strength(b: Bow): number
	return math.clamp(math.floor(b.left / FADE * 10) / 10, 0, 1)
end

local function show()
	if bow and bow.left > 0 then
		sky.set_rainbow(bow.at, { facing = bow.facing, strength = math.max(0.1, strength(bow)) })
	else
		sky.set_rainbow(nil)
	end
end

-- A bow near a player, if there's room for one. True when it came out.
local function rise(): boolean
	local players = {}
	for _, p in world.players() do
		if world.place(p.position) ~= "dusk" then
			table.insert(players, p)
		end
	end
	if #players == 0 then
		return false
	end
	local p = players[math.floor(world.random(1, #players + 0.999))]
	local at = foot(p.position)
	if not at then
		return false
	end
	-- the bow arches across the player's view of the pot
	local toward = math.atan2(p.position.z - at.z, p.position.x - at.x)
	local facing = toward + (if world.random() < 0.5 then 1 else -1) * math.pi / 2
	world.set_block(at, POT)
	bow = { at = at, facing = facing, left = knobs.minutes * 60 * world.random(0.8, 1.25), linger = knobs.linger * 60, opened = {} }
	save()
	show()
	for _, q in world.players() do
		tell(q, "A rainbow! There's a lucky pot at its foot.")
	end
	return true
end

-- Takes the pot away, and the bow with it.
local function end_bow()
	if bow then
		if world.block(bow.at) == POT then
			world.set_block(bow.at, "Air")
		end
		bow = nil
		save()
	end
	sky.set_rainbow(nil)
end

-- ---- opening the pot ----

type Find = { thing: string, n: number }
-- what a player's pockets were too full for, by name
local leftover: { [string]: { Find } } = {}

local function roll(): { Find }
	local out: { Find } = {}
	for _, p in PRIZES do
		if exists(p.thing) and world.random() < p.chance then
			local n = math.floor(world.random(p.least, p.most + 0.999) * knobs.prizes)
			table.insert(out, { thing = p.thing, n = math.clamp(n, 1, 64) })
		end
	end
	-- a pot is never poor: three finds at least
	if #out < 3 then
		table.insert(out, { thing = "Gold ingot", n = 2 })
	end
	return out
end

-- "You found 30 beads, 2 gold ingots and more.": as many as fit on a line
-- (60 letters), then "and more"
local function found(finds: { Find }): string
	local parts = {}
	for _, f in finds do
		table.insert(parts, f.n .. " " .. string.lower(f.thing))
	end
	for n = #parts, 1, -1 do
		local line = if n < #parts
			then table.concat(parts, ", ", 1, n) .. " and more"
			elseif n == 1 then parts[1]
			else table.concat(parts, ", ", 1, n - 1) .. " and " .. parts[n]
		line = "You found " .. line .. "."
		if #line <= 60 or n == 1 then
			return line
		end
	end
	return "You found something."
end

-- Gives a player their finds; true when it's all given.
local function rummage(player, b: Bow): boolean
	local finds = leftover[player.name] or roll()
	local got, still = {}, {}
	for _, f in finds do
		local n = world.give(player, f.thing, f.n)
		if n > 0 then
			table.insert(got, { thing = f.thing, n = n })
		end
		if n < f.n then
			table.insert(still, { thing = f.thing, n = f.n - n })
		end
	end
	if #still > 0 then
		leftover[player.name] = still
		tell(player, "Your pockets are full.")
		return false
	end
	leftover[player.name] = nil
	b.opened[player.name] = true
	save()
	world.reward(player, XP)
	sound.play("sparkle", { at = b.at, caption = "Shiny things in a pot" })
	tell(player, found(got))
	return true
end

-- the pot's own finds are the players': breaking it gives nothing of itself
world.drops(POT, { gives = false })

world.on("block_used", function(player, at: vector, block: string)
	if block ~= POT then
		return
	end
	local b = bow
	if not b or key(b.at) ~= key(at) then
		tell(player, "It's an old pot, and empty.")
		return
	end
	if world.pockets(player) == nil then
		tell(player, "A lucky pot holds finds for survival.")
		return
	end
	if b.opened[player.name] then
		tell(player, "You've had your share of this pot.")
		return
	end
	rummage(player, b)
end)

world.on("block_broken", function(_, at: vector, block: string)
	if block == POT and bow and key(bow.at) == key(at) then
		bow.linger = 0
		bow.left = 0
		end_bow()
	end
end)

-- ---- the clock ----

local ticks = 0
world.every(1, function()
	local kind = sky.weather().kind
	local rained = last_kind == "rain" or last_kind == "storm"
	local stopped = kind ~= "rain" and kind ~= "storm" and kind ~= "snow" and kind ~= "fog"
	last_kind = kind
	cool = math.max(0, cool - 1)
	local day = world.daytime()
	if rained and stopped and bow == nil and cool == 0 and day >= FROM and day <= TO and world.random() < knobs.chance then
		if rise() then
			cool = 600
		end
	end
	local b = bow
	if b then
		if b.left > 0 then
			b.left -= 1
			if b.left <= 0 then
				sky.set_rainbow(nil)
			elseif b.left <= FADE or ticks % 5 == 0 then
				show()
			end
		else
			b.linger -= 1
			if b.linger <= 0 then
				end_bow()
			end
		end
		ticks += 1
		if ticks % 10 == 0 then
			save()
		end
	end
end)

-- a restart carries on with what was left of the bow
if bow and bow.left > 0 then
	show()
end

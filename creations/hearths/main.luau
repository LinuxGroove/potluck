--!strict
-- Hearths: a home for each player. Put a Hearthstone down (made at a table)
-- and that spot is your home; type /home, or ring a Hearth bell, and after a
-- few quiet seconds you're back beside it. One home each: put a second stone
-- down and the first is picked up, so a home can always be moved. In
-- survival the wait ends if you move or are hurt, there's a rest between
-- trips and homes don't cross between places (the Long Dusk's mirrors do
-- that); in creative you go at once. A server that turned teleporting off
-- keeps this off too, except for ops (world.may_travel).

local world = require("@potluck/world@0.39")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.1")
local store = require("@potluck/store@0.1")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	wait = { 5, min = 0, max = 30, label = "Seconds standing still before going home", order = 1 },
	rest = { 120, min = 0, max = 1800, label = "Seconds between trips home", order = 2 },
}

local STONE = "Hearthstone"
local BELL = "Hearth bell"
local STEP = 0.5 -- how often the wait looks for a move or a hurt
local MOVED = 1.5 -- blocks a player may drift while they wait

type Spot = { x: number, y: number, z: number }

-- each player's home by name, and who a stone belongs to by where it is
local homes: { [string]: Spot } = store.get("homes") or {}
local owners: { [string]: string } = {}
for name, s in homes do
	owners[`{s.x},{s.y},{s.z}`] = name
end

local function save()
	store.set("homes", homes)
end

local function key(at: vector): string
	return `{math.floor(at.x)},{math.floor(at.y)},{math.floor(at.z)}`
end

local function spot_of(at: vector): Spot
	return { x = math.floor(at.x), y = math.floor(at.y), z = math.floor(at.z) }
end

local function vec(s: Spot): vector
	return vector.create(s.x, s.y, s.z)
end

local function tell(player, text: string)
	ui.show(player, "hearth", text, { at = "bottom" })
	world.after(5, function()
		ui.hide(player, "hearth")
	end)
end

local function find(name: string)
	for _, p in world.players() do
		if p.name == name then
			return p
		end
	end
	return nil
end

local function forget(name: string)
	local s = homes[name]
	if s then
		owners[`{s.x},{s.y},{s.z}`] = nil
		homes[name] = nil
		save()
	end
end

-- Making a stone someone's home, taking back the one they had.
world.on("block_placed", function(player, at: vector, block: string)
	if block ~= STONE then
		return
	end
	local had = homes[player.name]
	local moved = had ~= nil
	if had then
		local old = vec(had)
		if key(old) ~= key(at) and world.block(old) == STONE then
			world.set_block(old, "Air")
			if world.health(player) ~= nil then
				world.give(player, STONE, 1)
			end
		end
		forget(player.name)
	end
	homes[player.name] = spot_of(at)
	owners[key(at)] = player.name
	save()
	tell(player, if moved then "Your home moved here. /home brings you back." else "This is your home now. /home brings you back.")
end)

-- A broken stone is no one's home any more.
world.on("block_broken", function(player, at: vector, block: string)
	if block ~= STONE then
		return
	end
	local name = owners[key(at)]
	if not name then
		return
	end
	forget(name)
	local owner = find(name)
	if owner then
		tell(owner, if owner.id == player.id then "You picked up your home. Put the stone down to make a new one." else player.name .. " broke your Hearthstone. You have no home now.")
	end
end)

-- Whose it is.
world.on("block_used", function(player, at: vector, block: string)
	if block ~= STONE then
		return
	end
	local name = owners[key(at)]
	if name == player.name then
		tell(player, "Your home. /home brings you here.")
	elseif name then
		tell(player, name .. "'s home.")
	else
		tell(player, "A Hearthstone nobody has claimed. Put down a new one to make a home.")
	end
end)

-- who is waiting to go, so one trip is under way at a time
local waiting: { [number]: number } = {}
-- when each player may go again, by name
local rested: { [string]: number } = {}

local function arrive(player, home: Spot)
	waiting[player.id] = nil
	local at = vec(home)
	sound.play("chime", { at = player.position, volume = 0.6 })
	-- onto the stone's top, which is always ground and clear
	if not world.send(player, at + vector.create(0.5, 1, 0.5), "home") then
		return
	end
	rested[player.name] = world.time() + knobs.rest
	-- the stone might have gone while no one was near to see it
	world.after(2, function()
		if homes[player.name] and world.block(at) ~= STONE then
			forget(player.name)
			local p = find(player.name)
			if p then
				tell(p, "Your Hearthstone is gone, so this isn't home any more. Make another.")
			end
		end
	end)
end

local function go(player)
	if not world.may_travel(player) then
		tell(player, "Going home is turned off here.")
		return
	end
	local home = homes[player.name]
	if not home then
		tell(player, "You have no home yet. Make a Hearthstone at a table and put it down.")
		return
	end
	if waiting[player.id] then
		tell(player, "You're on your way already.")
		return
	end
	-- only players in survival have health: creative goes at once
	local health = world.health(player)
	if health == nil then
		arrive(player, home)
		return
	end
	local rest = rested[player.name]
	if rest and world.time() < rest then
		tell(player, `Your bell needs {math.ceil(rest - world.time())} more seconds to rest.`)
		return
	end
	if world.place(player.position) ~= world.place(vec(home)) then
		tell(player, "Your home is in another place. The mirrors lead back to it.")
		return
	end
	if knobs.wait <= 0 then
		arrive(player, home)
		return
	end
	local ticket = world.time()
	waiting[player.id] = ticket
	local from = player.position
	local left = knobs.wait
	tell(player, `Stand still for {math.ceil(left)} seconds...`)
	sound.play("chime", { at = from, volume = 0.4 })
	local function look()
		if waiting[player.id] ~= ticket then
			return
		end
		local now = find(player.name)
		if not now then
			waiting[player.id] = nil
			return
		end
		local hp = world.health(now)
		if vector.magnitude(now.position - from) > MOVED then
			waiting[player.id] = nil
			tell(now, "You moved, so you're staying here.")
		elseif hp ~= nil and hp < health then
			waiting[player.id] = nil
			tell(now, "You were hurt, so you're staying here.")
		else
			left -= STEP
			if left <= 0 then
				arrive(now, home)
			else
				world.after(STEP, look)
			end
		end
	end
	world.after(STEP, look)
end

world.on("command", function(player, name: string)
	if name == "home" then
		go(player)
	end
end)

-- The bell does what /home does, for a pad.
world.on("item_used", function(player, item: string?)
	if item == BELL then
		go(player)
	end
end)

world.on("player_left", function(player)
	waiting[player.id] = nil
end)

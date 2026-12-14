--!strict
-- Sparring: players hitting players. The game tells creations when one
-- player hits another (world.on("player_hit"), world 0.28), whatever the
-- world's rules; this creation says what a hit does. Where the rules let
-- players hurt each other (world.rule("pvp"): a server's pvp, or the
-- world's own Change page), it hurts as hard as what's in hand: a fist 1,
-- a sword by SWORDS below, a weapon another creation made by its power,
-- more for a Keen one (world.might), less what the other's armor keeps off
-- (world.hurt takes that off by itself). After a hit a player can't be hit
-- again for a moment, so nobody is struck down in a flurry. Shots are the
-- Ranged creation's: they hit other players only where the rules say so.

local world = require("@potluck/world@0.28")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	power = { 1, min = 0.25, max = 3, label = "How hard hits are", order = 1 },
	grace = { 0.6, min = 0, max = 3, label = "Seconds before the same player can be hit again", order = 2 },
}

-- How hard each sword hits (a hand hits 1), as it does a creature: a
-- remix can add its own.
local SWORDS: { [string]: number } = {
	["Wooden sword"] = 2,
	["Stone sword"] = 3,
	["Copper sword"] = 3,
	["Iron sword"] = 4,
	["Moonsilver sword"] = 5,
}

local function hits(held: string?): number
	if not held then
		return 1
	end
	if SWORDS[held] then
		return SWORDS[held]
	end
	local it = world.item(held)
	return if it and it.kind == "weapon" then it.power or 1 else 1
end

-- when each player can next be hurt, and when each was last told the
-- rules don't let it
local safe_until: { [number]: number } = {}
local told: { [number]: number } = {}

world.on("player_hit", function(attacker, victim)
	local now = world.time()
	if not world.rule("pvp") then
		if (told[attacker.id] or -math.huge) + 10 < now then
			told[attacker.id] = now
			ui.show(attacker, "sparring", "Players can't hurt each other in this world.", { at = "bottom" })
			world.after(4, function()
				ui.hide(attacker, "sparring")
			end)
		end
		return
	end
	if (safe_until[victim.id] or 0) > now then
		return
	end
	local power = hits(world.held(attacker)) * world.might(attacker) * knobs.power
	if world.hurt(victim, power, { from = attacker.position }) then
		safe_until[victim.id] = now + knobs.grace
		sound.play("thud", { at = victim.position + vector.create(0, 1, 0), volume = 0.8 })
	end
end)

world.on("player_left", function(p)
	safe_until[p.id] = nil
	told[p.id] = nil
end)

--!strict
-- Music boxes: old music boxes turn up in the island's lost places (a
-- gnome's in the Gnome Diggings' crates, a brass one in the Lost Workshops'
-- vaults, one of moonsilver in the Moonsilver Vaults' coffers and a little
-- wooden one in Mining's old chests, each listed among their prizes). Each
-- is an item of this creation's. Hold one and Interact looking at the sky
-- to wind it, and it plays its tune where you stand for everyone near: two
-- halves, a sound each in potluck.toml, so a remix can write its own.

local world = require("@potluck/world@0.27")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

-- each box: its tune's name, and the sounds that play its two halves and how
-- long each is
type Box = { tune: string, halves: { string }, each: number }
local BOXES: { [string]: Box } = {
	["Brass music box"] = { tune = "Island waltz", halves = { "brass_a", "brass_b" }, each = 3.0 },
	["Gnome music box"] = { tune = "Digger's jig", halves = { "gnome_a", "gnome_b" }, each = 3.0 },
	["Moonsilver music box"] = { tune = "Lullaby of the deep", halves = { "moonsilver_a", "moonsilver_b" }, each = 3.0 },
	["Wooden music box"] = { tune = "Potluck polka", halves = { "wooden_a", "wooden_b" }, each = 3.0 },
}

-- who's playing one now, so winding it again waits for the tune to end
local playing: { [number]: boolean } = {}

local function tell(player, text: string)
	ui.show(player, "music", text, { at = "bottom" })
	world.after(4, function()
		ui.hide(player, "music")
	end)
end

world.on("item_used", function(player, item: string?)
	local box = item and BOXES[item]
	if not box then
		return
	end
	if playing[player.id] then
		return
	end
	playing[player.id] = true
	tell(player, "The " .. string.lower(item :: string) .. " plays " .. box.tune .. ".")
	for i, half in box.halves do
		world.after((i - 1) * box.each, function()
			-- where the player is now, if they're still here
			for _, p in world.players() do
				if p.id == player.id then
					sound.play(half, { at = p.position, volume = 0.7 })
				end
			end
		end)
	end
	world.after(#box.halves * box.each, function()
		playing[player.id] = nil
	end)
end)

world.on("player_left", function(p)
	playing[p.id] = nil
end)

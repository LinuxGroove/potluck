--!strict
-- Potluck's screen, a piece at a time. Each hud.add below is named after the
-- part it takes the place of, so take one out and Potluck draws that part
-- itself again. Sizes are for a screen 720 lines tall, and grow with it.

local hud = require("@potluck/hud")

-- The hotbar is 9 slots of 56 with 6 between them: 552 across. The bars over
-- it are half of that each, less the gap between them.
local WIDE = 552
local HALF = 272
local SIDE = 140 -- from the middle of the screen to the middle of a half

-- A bar with its number beside it, over the hotbar: which side, how high.
local function vital(name: string, side: number, up: number, color: string, show: string)
	return hud.row {
		at = "bottom", offset = { side * SIDE, up }, width = HALF, gap = 8, show = hud.bind(show),
		hud.bar { value = hud.bind(name), max = 20, width = 232, height = 12, round = 6, color = color, back = "#0000005a" },
		hud.text { text = hud.bind(name), size = 15 },
	}
end

hud.add("hotbar", hud.slots { at = "bottom", gap = 6 })
hud.add("xp", hud.row {
	at = "bottom", offset = { 0, 62 }, gap = 8, show = hud.bind("survival"),
	hud.text { text = hud.bind("level"), size = 16, color = "#75db5c" },
	hud.bar { value = hud.bind("xp"), max = 1, width = WIDE - 40, height = 6, round = 3, color = "#75db5c", back = "#0000005a" },
})
hud.add("health", vital("health", -1, 86, "#e63232", "survival"))
hud.add("hunger", vital("food", 1, 86, "#e0a040", "has_food"))
hud.add("armor", vital("armor", -1, 108, "#96bee1", "armor"))
hud.add("air", vital("air", 1, 108, "#73beff", "short_of_air"))
hud.add("held", hud.text { at = "bottom", offset = { 0, 132 }, text = hud.bind("held"), size = 17 })
hud.add("minimap", hud.map { at = "top right", size = 168, style = "round", players = true, show = hud.bind("has_map") })
hud.add("coordinates", hud.text { at = "top right", offset = { 0, 176 }, text = hud.bind("coordinates"), size = 15, show = hud.bind("has_map") })

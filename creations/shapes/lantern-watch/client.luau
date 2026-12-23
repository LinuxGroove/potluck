--!strict
-- The lantern, the wave and how many you've bopped. main.luau sets the
-- numbers; "wave" is 0 between rounds, so none of it shows then.

local hud = require("@potluck/hud")

hud.add("lantern", hud.column {
	at = "top", offset = { 0, 14 }, pad = 12, gap = 6, back = "#1a1638d0", round = 10, border = 2, border_color = "#ffb45480", align = "center", show = hud.bind("wave"),
	hud.text { text = hud.bind("wave", "Wave {} of {max}"), size = 22, color = "#ffe27a" },
	hud.row {
		gap = 10, align = "center",
		hud.item { name = "Lantern", size = 30 },
		hud.bar { value = hud.bind("lantern"), width = 300, height = 18, color = "#ffb454", back = "#ffffff25", round = 4 },
	},
	hud.text { text = hud.bind("left", "{} left"), size = 16, color = "#cfc8f0" },
})

hud.add("bopped", hud.text { at = "top right", offset = { 16, 16 }, text = hud.bind("bopped", "Bopped: {}"), size = 20, show = hud.bind("wave") })

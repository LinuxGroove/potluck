--!strict
-- Who you are, how long is left and how many are still hidden. "role" is
-- empty between rounds, so none of it shows then.

local hud = require("@potluck/hud")

hud.add("hush", hud.column {
	at = "top", offset = { 0, 14 }, pad = 14, gap = 4, back = "#2b2338d0", round = 16, align = "center", show = hud.bind("role"),
	hud.text { text = hud.bind("role"), size = 26, color = "#f2a65a" },
	hud.timer { value = hud.bind("clock"), size = 34, font = "Round" },
	hud.row {
		gap = 18, align = "center",
		hud.text { text = hud.bind("hidden", "{} hidden"), size = 18, color = "#f2d08a" },
		hud.text { text = hud.bind("seekers", "{} seeking"), size = 18, color = "#e8a07a" },
	},
})

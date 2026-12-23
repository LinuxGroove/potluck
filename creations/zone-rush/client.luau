--!strict
-- The score across the top: each team's bar fills toward the middle, with the
-- clock between them. main.luau sets the numbers; "on" is 0 between rounds,
-- so none of it shows then.

local hud = require("@potluck/hud")

hud.add("score", hud.column {
	at = "top", offset = { 0, 14 }, pad = 12, gap = 6, back = "#14182ad0", round = 14, align = "center", show = hud.bind("on"),
	hud.row {
		gap = 14, align = "center",
		hud.text { text = hud.bind("red"), size = 26, font = "Block", color = "#ff5a4a" },
		hud.bar { value = hud.bind("red"), width = 170, height = 18, color = "#ff5a4a", back = "#ffffff25", round = 9 },
		hud.timer { value = hud.bind("time"), size = 26, font = "Block" },
		hud.bar { value = hud.bind("blue"), width = 170, height = 18, color = "#4a8cff", back = "#ffffff25", round = 9 },
		hud.text { text = hud.bind("blue"), size = 26, font = "Block", color = "#4a8cff" },
	},
	hud.text { text = hud.bind("zone"), size = 16, color = "#ffd84a" },
})

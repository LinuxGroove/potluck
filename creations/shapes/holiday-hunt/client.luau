--!strict
-- How many are found and how long is left. main.luau sets the numbers;
-- "hunting" is 0 between rounds, so none of it shows then.

local hud = require("@potluck/hud")

hud.add("hunt", hud.column {
	at = "top", offset = { 0, 14 }, pad = 12, gap = 6, back = "#2a2148d8", round = 16, align = "center", show = hud.bind("hunting"),
	hud.text { text = hud.bind("found", "{} of {max} found"), size = 24, color = "#ffd36a" },
	hud.bar { value = hud.bind("found"), width = 260, height = 14, color = "#ffd36a", back = "#ffffff30", round = 7 },
	hud.text { text = hud.bind("time", "{} seconds left"), size = 16 },
})

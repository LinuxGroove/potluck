--!strict
-- What each player sees: the clock, the flags they've reached and their best.
-- The numbers come from main.luau, with hud.set.

local hud = require("@potluck/hud")

hud.add("clock", hud.column {
	at = "top", offset = { 0, 16 }, pad = 12, gap = 6, back = "#24375ccc", round = 18, align = "center",
	hud.timer { value = hud.bind("time"), size = 40, font = "Round", color = "#ffffff" },
	hud.bar { value = hud.bind("flag"), width = 260, height = 14, color = "#ffd166", back = "#ffffff30", round = 7 },
	hud.text { text = hud.bind("flag", "Flag {} of {max}"), size = 16, color = "#dce8ff" },
})

hud.add("best", hud.column {
	at = "top right", offset = { 16, 16 }, pad = 10, gap = 4, back = "#24375ccc", round = 14, show = hud.bind("best"),
	hud.text { text = "Your best", size = 14, color = "#dce8ff" },
	hud.timer { value = hud.bind("best"), size = 24, font = "Round", color = "#9be564" },
})

hud.add("falls", hud.text { at = "top left", offset = { 16, 16 }, text = hud.bind("falls", "Falls: {}"), size = 18, show = hud.bind("falls") })

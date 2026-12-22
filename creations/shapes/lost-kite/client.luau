--!strict
-- What to do next, and the words people say.

local hud = require("@potluck/hud")
local net = require("@potluck/net@0.2")

hud.add("todo", hud.column {
	at = "top left", offset = { 18, 18 }, pad = 12, gap = 6, back = "#3d405bd0", round = 12,
	hud.text { text = hud.bind("todo"), size = 22, color = "#f4f1de" },
	hud.bar { value = hud.bind("page"), width = 260, height = 8, color = "#f2cc8f", back = "#ffffff30", round = 4 },
})

local line = { who = "", words = "", last = false }
net.on("line", function(new)
	line = new
	hud.refresh()
end)

hud.screen("talk", function()
	return hud.column {
		at = "bottom", offset = { 0, 60 }, width = 760, pad = 22, gap = 12, back = "#f4f1def2", round = 18, border = 3, border_color = "#e07a5f",
		hud.text { text = line.who, size = 24, color = "#c2543a" },
		hud.text { text = line.words, size = 22, width = 710, color = "#3d405b" },
		hud.button {
			text = if line.last then "Done" else "Next", back = "#e07a5f", color = "#ffffff", pad = 10, round = 10,
			press = function()
				net.send("next")
			end,
		},
	}
end)

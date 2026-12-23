--!strict
-- What each player sees: their coins and bag, and the shop.

local hud = require("@potluck/hud")
local net = require("@potluck/net@0.2")

hud.add("purse", hud.row {
	at = "top left", offset = { 16, 16 }, pad = 10, gap = 10, back = "#17352ecc", round = 14, align = "center",
	hud.picture { name = "coin", size = 30 },
	hud.text { text = hud.bind("coins"), size = 26, color = "#ffcf4a" },
})

hud.add("bag", hud.row {
	at = "bottom", offset = { 0, 24 }, pad = 10, gap = 10, back = "#17352ecc", round = 14, align = "center",
	hud.picture { name = "gem", size = 30 },
	hud.bar { value = hud.bind("bag"), width = 220, height = 16, color = "#7ae0c3", back = "#ffffff30", round = 8 },
	hud.text { text = hud.bind("bag", "{}/{max}"), size = 20 },
})

type Offer = { id: string, name: string, says: string, level: number, price: number, can: boolean }
local shelf: { Offer } = {}

net.on("shelf", function(new)
	shelf = new
	hud.refresh()
end)

hud.screen("shop", function()
	local rows: { any } = {
		hud.text { text = "The garden shop", size = 30 },
		hud.text { text = hud.bind("coins", "You have {} coins"), size = 18, color = "#ffcf4a" },
	}
	for _, o in shelf do
		local cost = if o.price == 0 then "All yours" else o.price .. " coins"
		table.insert(rows, hud.button {
			width = 420, pad = 12, round = 12, back = if o.can then "#2f7d69" else "#26443d",
			press = function()
				net.send("buy", o.id)
			end,
			hud.column {
				gap = 4,
				hud.text { text = string.format("%s, level %d", o.name, o.level + 1), size = 20 },
				hud.text { text = o.says .. ". " .. cost, size = 16, color = if o.can then "#ffe9b8" else "#a9c4bb" },
			},
		})
	end
	return hud.column { pad = 24, gap = 12, back = "#17352ef2", round = 18, table.unpack(rows) }
end)

net.send("hello")

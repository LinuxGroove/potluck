--!strict
-- How each job looks: one body for each kind of villager, the peddler and
-- his pack yak. Parts' names pick their skins (a "face" is bare skin, a
-- "coat" or "hat" is cloth, a "fleece" is shaggy), and `leg = true` parts
-- swing as they walk.

-- A villager's look: their colors, and what's on their head and back.
export type Look = {
	skin: string,
	hair: string,
	shirt: string,
	trousers: string,
	boots: string,
	apron: string?,
	hat: string?, -- "cap", "tall", "wide", "hood", "scarf", "feather" or nil
	hat_color: string?,
	beard: string?,
	bag: string?, -- a pack on the back, in this color
	quiver: boolean?,
	candle: boolean?,
	satchel: string?,
}

local function part(name: string, size: { number }, at: { number }, color: string, flags: { [string]: boolean }?): { [any]: any }
	local p: { [any]: any } = { name, size = size, at = at, color = color }
	for k, v in flags or {} do
		p[k] = v
	end
	return p
end

local LEG = { leg = true }
local HEAD = { head = true }

local function person(o: Look): { any }
	local b: { any } = {
		part("leg_left_cloth", { 0.2, 0.56, 0.22 }, { -0.12, 0.38, 0 }, o.trousers, LEG),
		part("leg_right_cloth", { 0.2, 0.56, 0.22 }, { 0.12, 0.38, 0 }, o.trousers, LEG),
		part("boot_left", { 0.22, 0.12, 0.27 }, { -0.12, 0.06, -0.02 }, o.boots, LEG),
		part("boot_right", { 0.22, 0.12, 0.27 }, { 0.12, 0.06, -0.02 }, o.boots, LEG),
		part("coat", { 0.5, 0.66, 0.3 }, { 0, 0.95, 0 }, o.shirt),
		part("arm_left_coat", { 0.14, 0.5, 0.16 }, { -0.33, 1.02, 0 }, o.shirt, LEG),
		part("arm_right_coat", { 0.14, 0.5, 0.16 }, { 0.33, 1.02, 0 }, o.shirt, LEG),
		part("hand_left", { 0.13, 0.1, 0.14 }, { -0.33, 0.72, 0 }, o.skin, LEG),
		part("hand_right", { 0.13, 0.1, 0.14 }, { 0.33, 0.72, 0 }, o.skin, LEG),
		part("face", { 0.42, 0.42, 0.4 }, { 0, 1.5, 0 }, o.skin, HEAD),
		part("eye_left", { 0.06, 0.06, 0.02 }, { -0.09, 1.53, -0.21 }, "#2b2b33", HEAD),
		part("eye_right", { 0.06, 0.06, 0.02 }, { 0.09, 1.53, -0.21 }, "#2b2b33", HEAD),
	}
	local function add(p: { [any]: any })
		table.insert(b, p)
	end
	if o.apron then
		add(part("apron_cloth", { 0.42, 0.56, 0.04 }, { 0, 0.9, -0.17 }, o.apron))
	end
	local hat, hc = o.hat, o.hat_color or o.hair
	if hat ~= "hood" and hat ~= "scarf" then
		add(part("hair", { 0.46, 0.14, 0.44 }, { 0, 1.75, 0.02 }, o.hair, HEAD))
		add(part("hair_back", { 0.46, 0.3, 0.06 }, { 0, 1.6, 0.21 }, o.hair, HEAD))
		if hat == nil then
			add(part("hair_fringe", { 0.46, 0.08, 0.06 }, { 0, 1.66, -0.2 }, o.hair, HEAD))
		end
	end
	if hat == "cap" or hat == "feather" then
		add(part("hat", { 0.48, 0.1, 0.46 }, { 0, 1.78, 0 }, hc, HEAD))
		add(part("hat_brim", { 0.46, 0.04, 0.14 }, { 0, 1.74, -0.27 }, hc, HEAD))
		if hat == "feather" then
			add(part("feather_hat", { 0.03, 0.24, 0.1 }, { 0.2, 1.92, 0.06 }, "#c0392b", HEAD))
		end
	elseif hat == "tall" then
		add(part("hat_band", { 0.46, 0.08, 0.44 }, { 0, 1.76, 0 }, hc, HEAD))
		add(part("hat", { 0.4, 0.3, 0.38 }, { 0, 1.94, 0 }, hc, HEAD))
	elseif hat == "wide" then
		add(part("hat_brim", { 0.8, 0.04, 0.8 }, { 0, 1.75, 0 }, hc, HEAD))
		add(part("hat", { 0.44, 0.16, 0.42 }, { 0, 1.85, 0 }, hc, HEAD))
	elseif hat == "hood" then
		add(part("hood_cloth", { 0.5, 0.5, 0.42 }, { 0, 1.56, 0.05 }, hc, HEAD))
		add(part("hood_top_cloth", { 0.46, 0.08, 0.36 }, { 0, 1.83, 0.04 }, hc, HEAD))
	elseif hat == "scarf" then
		add(part("scarf_head", { 0.46, 0.16, 0.44 }, { 0, 1.76, 0.02 }, hc, HEAD))
		add(part("scarf_back", { 0.46, 0.3, 0.06 }, { 0, 1.6, 0.21 }, hc, HEAD))
		add(part("scarf_neck", { 0.46, 0.08, 0.34 }, { 0, 1.27, 0 }, hc))
	end
	if o.beard then
		add(part("beard", { 0.36, 0.2, 0.08 }, { 0, 1.36, -0.21 }, o.beard, HEAD))
	end
	if o.bag then
		add(part("bag_pack", { 0.36, 0.44, 0.18 }, { 0, 1.0, 0.24 }, o.bag))
		add(part("strap_left", { 0.05, 0.5, 0.32 }, { -0.16, 1.02, 0.02 }, "#3b2a1c"))
		add(part("strap_right", { 0.05, 0.5, 0.32 }, { 0.16, 1.02, 0.02 }, "#3b2a1c"))
	end
	if o.quiver then
		add(part("bag_quiver", { 0.12, 0.5, 0.12 }, { 0.14, 1.12, 0.22 }, "#6b4226"))
		add(part("feather_tips", { 0.1, 0.1, 0.1 }, { 0.14, 1.42, 0.22 }, "#e9e2cf"))
	end
	if o.candle then
		add(part("candle_glow", { 0.06, 0.12, 0.06 }, { 0.14, 1.92, 0 }, "#ffd27a", { head = true, glow = true }))
	end
	if o.satchel then
		add(part("bag_satchel", { 0.16, 0.2, 0.08 }, { 0.3, 0.76, -0.12 }, o.satchel))
	end
	return b
end

-- Each job's look, by the name of its kind.
local LOOKS: { [string]: Look } = {
	Carpenter = { skin = "#e3b48f", hair = "#6b4226", shirt = "#e9e2cf", trousers = "#4a4a5a", boots = "#4a3424", apron = "#8a5a2b" },
	Mason = { skin = "#c99673", hair = "#2f2f3a", shirt = "#d9d4c4", trousers = "#4a4a5a", boots = "#3b3340", apron = "#5b6f8a", hat = "cap", hat_color = "#7d8794" },
	Baker = { skin = "#f0c9a6", hair = "#a0522d", shirt = "#f4efe2", trousers = "#5a4a3a", boots = "#4a3424", apron = "#fbf8f0", hat = "tall", hat_color = "#fbf8f0" },
	Angler = { skin = "#b07a55", hair = "#3a2a20", shirt = "#e8c23a", trousers = "#2f4858", boots = "#2b2b33", hat = "wide", hat_color = "#e8c23a", beard = "#3a2a20" },
	Weaver = { skin = "#8d5a3b", hair = "#1f1a1a", shirt = "#8e6aa8", trousers = "#4a3a5a", boots = "#3b2a2a", hat = "scarf", hat_color = "#c0517a" },
	Smith = { skin = "#d9a77f", hair = "#2b2420", shirt = "#6b6560", trousers = "#3b3530", boots = "#2b2420", apron = "#3b2a1c", beard = "#4a3424" },
	Grower = { skin = "#e0ac82", hair = "#c8a165", shirt = "#c8d9a0", trousers = "#4f6b3a", boots = "#4a3424", hat = "wide", hat_color = "#d9b65a" },
	Chandler = { skin = "#f2d0b5", hair = "#e8e0d0", shirt = "#8a2f2f", trousers = "#3b2a2a", boots = "#2b2020", hat = "cap", hat_color = "#5a1f1f", candle = true },
	Tanner = { skin = "#9c6a48", hair = "#4a3424", shirt = "#a0703c", trousers = "#5a4030", boots = "#3b2a1c", hat = "cap", hat_color = "#7a5a3a", apron = "#6b4a2c" },
	Herbalist = { skin = "#c58c62", hair = "#5a3a20", shirt = "#5d7a4a", trousers = "#3b4a30", boots = "#3b3020", hat = "hood", hat_color = "#4a6b3a", satchel = "#8a6a3a" },
	Wayfinder = { skin = "#e6b796", hair = "#8a6a4a", shirt = "#3d5a8a", trousers = "#5a5040", boots = "#4a3424", hat = "feather", hat_color = "#2f3f5a", bag = "#7a5a3a" },
	Beekeeper = { skin = "#d9a07a", hair = "#d9c27a", shirt = "#f2ecd8", trousers = "#e0d8c0", boots = "#5a5040", hat = "wide", hat_color = "#f2ecd8" },
	Bowyer = { skin = "#7a4e32", hair = "#1a1414", shirt = "#3f6b3f", trousers = "#4a3a2a", boots = "#3b2a1c", hat = "cap", hat_color = "#2f4f2f", quiver = true },
}

-- The peddler: a long patched coat, a tall hat and a great pack.
local function peddler(): { any }
	local b = person({ skin = "#d4a07a", hair = "#9a9088", shirt = "#7a4a6a", trousers = "#4a3a4a", boots = "#3b2a2a", hat = "tall", hat_color = "#3b2f4a", beard = "#b8b0a8" })
	table.insert(b, part("coat_tail", { 0.52, 0.34, 0.32 }, { 0, 0.5, 0 }, "#7a4a6a"))
	table.insert(b, part("coat_patch", { 0.14, 0.14, 0.02 }, { -0.12, 0.98, -0.16 }, "#c8a040"))
	table.insert(b, part("scarf_neck", { 0.46, 0.08, 0.34 }, { 0, 1.27, 0 }, "#2f8a7a"))
	table.insert(b, part("bag_pack", { 0.5, 0.6, 0.3 }, { 0, 1.1, 0.3 }, "#8a6a3a"))
	table.insert(b, part("bag_roll", { 0.56, 0.14, 0.14 }, { 0, 1.46, 0.3 }, "#5a7a3a"))
	table.insert(b, part("bag_pot", { 0.16, 0.14, 0.16 }, { 0.3, 0.92, 0.3 }, "#8a8a90"))
	return b
end

-- The pack yak: shaggy, horned and laden with bags.
local function yak(): { any }
	local fur, dark = "#6b4a32", "#3b2a1c"
	local b: { any } = {
		part("leg_fl", { 0.2, 0.5, 0.2 }, { -0.3, 0.25, -0.5 }, dark, LEG),
		part("leg_fr", { 0.2, 0.5, 0.2 }, { 0.3, 0.25, -0.5 }, dark, LEG),
		part("leg_bl", { 0.2, 0.5, 0.2 }, { -0.3, 0.25, 0.5 }, dark, LEG),
		part("leg_br", { 0.2, 0.5, 0.2 }, { 0.3, 0.25, 0.5 }, dark, LEG),
		part("body_fleece", { 0.86, 0.72, 1.5 }, { 0, 0.92, 0 }, fur),
		part("fringe_fleece", { 0.9, 0.24, 1.4 }, { 0, 0.5, 0 }, fur),
		part("head_fleece", { 0.46, 0.46, 0.46 }, { 0, 1.12, -0.92 }, fur, HEAD),
		part("snout", { 0.3, 0.2, 0.12 }, { 0, 1.02, -1.18 }, "#4a3a30", HEAD),
		part("horn_left", { 0.28, 0.1, 0.1 }, { -0.34, 1.36, -0.9 }, "#e8dcc0", HEAD),
		part("horn_right", { 0.28, 0.1, 0.1 }, { 0.34, 1.36, -0.9 }, "#e8dcc0", HEAD),
		part("eye_left", { 0.06, 0.06, 0.02 }, { -0.13, 1.18, -1.16 }, "#1a1410", HEAD),
		part("eye_right", { 0.06, 0.06, 0.02 }, { 0.13, 1.18, -1.16 }, "#1a1410", HEAD),
		part("bag_left", { 0.16, 0.44, 0.6 }, { -0.52, 0.98, 0.05 }, "#a0703c"),
		part("bag_right", { 0.16, 0.44, 0.6 }, { 0.52, 0.98, 0.05 }, "#5a7a3a"),
		part("saddle", { 0.9, 0.08, 0.5 }, { 0, 1.3, 0.05 }, "#8a2f2f"),
		part("tail_fleece", { 0.14, 0.4, 0.14 }, { 0, 0.85, 0.8 }, fur),
	}
	return b
end

return {
	LOOKS = LOOKS,
	person = person,
	peddler = peddler,
	yak = yak,
}

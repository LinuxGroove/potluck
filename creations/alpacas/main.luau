--!strict
-- Alpacas: woolly, long-necked and curious, humming to each other on the
-- hill where everyone starts, in cream, fawn and brown. Hold wheat and
-- they come to you; Interact with one and it follows you a while (all
-- behaviors, no code). In survival, Interact shears it too: you get
-- alpaca fleece (more with shears in hand), and it's shorn (self:become)
-- until its fleece grows back. A workbench makes fleece into a warm hat
-- and poncho, which keep the cold off at night like wool. Bop one and it
-- spits at you, and stalks off. They give only fleece.

local world = require("@potluck/world@0.25")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	herd = { 4, min = 1, max = 8, label = "How many", order = 1 },
	fleece = { 1, min = 1, max = 4, label = "Fleece from shearing one", order = 2 },
	shears = { 2, min = 0, max = 4, label = "More fleece with shears", order = 3 },
	regrow = { 4, min = 0.5, max = 20, label = "Minutes for its fleece to grow back", order = 4 },
}

local FOOD = "Wheat"
local FLEECE = "Alpaca fleece"
local EYE, PUPIL = "#f4f2e8", "#141414"

-- one alpaca's body in a coat, fluffy or shorn
local function alpaca(coat: string, dark: string, fluffy: boolean): { any }
	local f = if fluffy then 1 else 0.78
	local b: { any } = {
		{ "body", size = { 0.62 * f, 0.6 * f, 1.0 * f }, at = { 0, 0.92, 0.08 }, color = coat },
		{ "neck", size = { 0.3 * f, 0.8, 0.3 * f }, at = { 0, 1.5, -0.34 }, color = coat, head = true },
		{ "head", size = { 0.3, 0.3, 0.38 }, at = { 0, 1.98, -0.42 }, color = coat, head = true },
		{ "muzzle", size = { 0.2, 0.16, 0.14 }, at = { 0, 1.9, -0.66 }, color = dark, head = true },
		{ "ear_left", size = { 0.07, 0.2, 0.06 }, at = { -0.1, 2.22, -0.36 }, color = coat, head = true },
		{ "ear_right", size = { 0.07, 0.2, 0.06 }, at = { 0.1, 2.22, -0.36 }, color = coat, head = true },
		{ "tail", size = { 0.14, 0.18, 0.12 }, at = { 0, 1.04, 0.6 }, color = coat },
	}
	if fluffy then
		table.insert(b, { "topknot", size = { 0.26, 0.14, 0.24 }, at = { 0, 2.18, -0.4 }, color = coat, head = true })
	end
	for _, s in { -1, 1 } do
		local n = if s < 0 then "left" else "right"
		table.insert(b, { "eye_" .. n, size = { 0.04, 0.09, 0.09 }, at = { s * 0.16, 2.02, -0.52 }, color = EYE, head = true })
		table.insert(b, { "pupil_" .. n, size = { 0.04, 0.065, 0.065 }, at = { s * 0.175, 2.015, -0.535 }, color = PUPIL, head = true })
		table.insert(b, { "leg_front_" .. n, size = { 0.14, 0.64, 0.14 }, at = { s * 0.18, 0.32, -0.3 }, color = if fluffy then coat else dark, leg = true })
		table.insert(b, { "leg_back_" .. n, size = { 0.14, 0.64, 0.14 }, at = { s * 0.18, 0.32, 0.42 }, color = if fluffy then coat else dark, leg = true })
		table.insert(b, { "foot_front_" .. n, size = { 0.16, 0.08, 0.18 }, at = { s * 0.18, 0.04, -0.32 }, color = dark, leg = true })
		table.insert(b, { "foot_back_" .. n, size = { 0.16, 0.08, 0.18 }, at = { s * 0.18, 0.04, 0.4 }, color = dark, leg = true })
	end
	return b
end

local ALPACA = {
	follow_food = FOOD,
	follow_when_used = 20,
	flee_when_hit = 7,
	chatter = { "Hmmmm.", "Mm-hmm?", "Hmmm-mm." },
	sound = "hum",
}

type Coat = { name: string, coat: string, dark: string, share: number }
local COATS: { Coat } = {
	{ name = "Alpaca", coat = "#ece4d0", dark = "#6a5a48", share = 0.5 },
	{ name = "Fawn alpaca", coat = "#c8a070", dark = "#5a4028", share = 0.25 },
	{ name = "Brown alpaca", coat = "#6a4a30", dark = "#2e2018", share = 0.25 },
}

-- how many of each coat: shares of the herd, the cream ones first
local function counts(): { number }
	local h = math.floor(knobs.herd)
	local out, left = {}, h
	for i, c in COATS do
		local n = if i == #COATS then left else math.min(left, math.max(if i == 1 then 1 else 0, math.floor(h * c.share + 0.5)))
		out[i] = n
		left -= n
	end
	return out
end

local fluffy_kinds, shorn_kinds = {}, {}
local shorn_of: { [string]: any } = {}
local fluffy_of: { [string]: any } = {}
do
	local n = counts()
	for i, c in COATS do
		local fluffy = world.creature {
			name = c.name,
			speed = 1.8,
			count = n[i],
			home = "start",
			behaviors = ALPACA,
			body = alpaca(c.coat, c.dark, true),
		}
		local shorn = world.creature {
			name = "Shorn " .. string.lower(c.name),
			speed = 1.9,
			count = 0,
			home = "start",
			behaviors = ALPACA,
			body = alpaca(c.coat, c.dark, false),
		}
		fluffy_kinds[i], shorn_kinds[i] = fluffy, shorn
		shorn_of[c.name] = shorn
		fluffy_of[shorn.name] = fluffy
	end
end

local function used(self, player)
	if world.held(player) == FOOD then
		return -- it follows the wheat, and that's all
	end
	local shorn = shorn_of[self.kind]
	if not shorn or world.pockets(player) == nil then
		return
	end
	local n = math.floor(knobs.fleece) + (if world.held(player) == "Shears" then math.floor(knobs.shears) else 0)
	if world.give(player, FLEECE, n) > 0 then
		self:become(shorn)
		self.regrow = knobs.regrow * 60
		sound.play("snip", { at = self })
		self:say("Hmm! Breezy.")
	end
end

local function tick(self, dt: number)
	if self.regrow then
		self.regrow -= dt
		if self.regrow <= 0 then
			self.regrow = nil
			local fluffy = fluffy_of[self.kind]
			if fluffy then
				self:become(fluffy)
			end
		end
	end
end

local function hit(self, player)
	-- it spits, and stalks off (flee_when_hit)
	self:say("Ptoo!")
	sound.play("spit", { at = self })
end

for i in COATS do
	for _, k in { fluffy_kinds[i], shorn_kinds[i] } do
		k.used = used
		k.tick = tick
		k.hit = hit
	end
end

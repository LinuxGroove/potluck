--!strict
-- Ponies: sturdy little horses that graze the paddock. Hold an apple or
-- carrots and they come to you; Interact with one holding either and it
-- eats from your hand. Feed one three times and it trusts you; then
-- Interact with a saddle in hand (made at a workbench from leather and an
-- iron ingot) and it's yours to ride: climb on, steer it with your
-- movement, and it steps up anything a block high on its way. Saddled
-- ponies are kept with the world (store), since the game brings back
-- ponies by `count` after a restart. Bop one and it shies away. They give
-- nothing: they're for riding.

local world = require("@potluck/world@0.25")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	herd = { 3, min = 1, max = 8, label = "How many", order = 1 },
	trust = { 3, min = 1, max = 8, label = "Feeds before one trusts you", order = 2 },
	speed = { 4.5, min = 2, max = 7, label = "How fast one goes with a rider", order = 3 },
	coat = { "#8a5a34", label = "Coat color", order = 4 },
	mane = { "#3a2418", label = "Mane color", order = 5 },
}

local FOOD = { "Apple", "Carrots" }
local SADDLE = "Saddle"

local function likes(name: string?): boolean
	return name ~= nil and table.find(FOOD, name) ~= nil
end

local HOOF = "#2a2420"
local EYE, PUPIL = "#f4f2e8", "#141414"

local function pony(saddled: boolean): { any }
	local c, m = knobs.coat, knobs.mane
	local b: { any } = {
		{ "body", size = { 0.62, 0.6, 1.2 }, at = { 0, 1.0, 0.05 }, color = c },
		{ "neck", size = { 0.36, 0.56, 0.36 }, at = { 0, 1.42, -0.52 }, color = c, head = true },
		{ "head", size = { 0.36, 0.36, 0.6 }, at = { 0, 1.7, -0.78 }, color = c, head = true },
		{ "muzzle", size = { 0.3, 0.24, 0.2 }, at = { 0, 1.6, -1.12 }, color = "#c8a888", head = true },
		{ "mane", size = { 0.12, 0.7, 0.44 }, at = { 0, 1.6, -0.46 }, color = m, head = true },
		{ "forelock", size = { 0.24, 0.12, 0.1 }, at = { 0, 1.9, -0.88 }, color = m, head = true },
		{ "ear_left", size = { 0.08, 0.16, 0.06 }, at = { -0.12, 1.96, -0.62 }, color = c, head = true },
		{ "ear_right", size = { 0.08, 0.16, 0.06 }, at = { 0.12, 1.96, -0.62 }, color = c, head = true },
		{ "tail", size = { 0.14, 0.6, 0.14 }, at = { 0, 0.92, 0.7 }, color = m },
	}
	for _, s in { -1, 1 } do
		local n = if s < 0 then "left" else "right"
		table.insert(b, { "eye_" .. n, size = { 0.04, 0.1, 0.1 }, at = { s * 0.19, 1.76, -0.86 }, color = EYE, head = true })
		table.insert(b, { "pupil_" .. n, size = { 0.04, 0.07, 0.065 }, at = { s * 0.205, 1.755, -0.875 }, color = PUPIL, head = true })
		table.insert(b, { "leg_front_" .. n, size = { 0.18, 0.7, 0.18 }, at = { s * 0.2, 0.35, -0.42 }, color = c, leg = true })
		table.insert(b, { "leg_back_" .. n, size = { 0.18, 0.7, 0.18 }, at = { s * 0.2, 0.35, 0.48 }, color = c, leg = true })
		table.insert(b, { "hoof_front_" .. n, size = { 0.2, 0.1, 0.2 }, at = { s * 0.2, 0.05, -0.42 }, color = HOOF, leg = true })
		table.insert(b, { "hoof_back_" .. n, size = { 0.2, 0.1, 0.2 }, at = { s * 0.2, 0.05, 0.48 }, color = HOOF, leg = true })
	end
	if saddled then
		table.insert(b, { "blanket", size = { 0.68, 0.36, 0.5 }, at = { 0, 1.18, -0.02 }, color = "#3a6aa8" })
		table.insert(b, { "saddle", size = { 0.5, 0.12, 0.42 }, at = { 0, 1.36, -0.02 }, color = "#6a3a1c" })
		table.insert(b, { "horn", size = { 0.1, 0.12, 0.08 }, at = { 0, 1.46, -0.2 }, color = "#4a2810" })
		table.insert(b, { "stirrup_left", size = { 0.04, 0.3, 0.08 }, at = { -0.35, 1.0, -0.02 }, color = "#4a2810" })
		table.insert(b, { "stirrup_right", size = { 0.04, 0.3, 0.08 }, at = { 0.35, 1.0, -0.02 }, color = "#4a2810" })
		table.insert(b, { "bridle", size = { 0.38, 0.06, 0.06 }, at = { 0, 1.62, -1.0 }, color = "#4a2810", head = true })
	end
	return b
end

local Pony = world.creature {
	name = "Pony",
	speed = 2,
	count = math.floor(knobs.herd),
	home = "paddock",
	size = { 0.7, 1.9, 0.7 },
	behaviors = {
		follow_food = FOOD,
		flee_when_hit = 7,
		chatter = { "Hrrrm.", "Pfff.", "Nnh-hh-hh." },
		sound = "whinny",
	},
	body = pony(false),
}

local Saddled = world.creature {
	name = "Saddled pony",
	speed = knobs.speed,
	count = 0,
	home = "paddock",
	rideable = true,
	seat = 1.4,
	size = { 0.7, 1.9, 0.7 },
	behaviors = {
		follow_food = FOOD,
		flee_when_hit = 5,
		chatter = { "Hrrrm.", "Pfff." },
		sound = "whinny",
	},
	body = pony(true),
}

-- how many of the herd are saddled, kept with the world
local saddled = (store.get("saddled") :: number?) or 0

local function keep()
	local n = #world.creatures(Saddled)
	if n ~= saddled then
		saddled = n
		store.set("saddled", n)
	end
end

function Pony:spawned()
	-- one that was saddled before the world last stopped is again
	if #world.creatures(Saddled) < saddled then
		self:become(Saddled)
	end
end

function Pony:used(player)
	local held = world.held(player)
	if likes(held) then
		if world.take(player, held :: string, 1) then
			sound.play("munch", { at = self, volume = 0.7 })
			local trust = self.trust or {}
			trust[player.name] = (trust[player.name] or 0) + 1
			self.trust = trust
			if trust[player.name] >= knobs.trust then
				self:say("It nuzzles you. It'd take a saddle now.")
			else
				self:say("Munch, munch.")
			end
		end
		return
	end
	if held == SADDLE then
		local trust = self.trust or {}
		if (trust[player.name] or 0) < knobs.trust then
			self:say("It steps away. Feed it first.")
		elseif world.take(player, SADDLE, 1) then
			self:become(Saddled)
			sound.play("whinny", { at = self })
			self:say("Ready to ride.")
			keep()
		end
		return
	end
	self:say("Pfff. Got an apple?")
end

function Saddled:ridden(player)
	sound.play("whinny", { at = self, volume = 0.6, pitch = 1.1 })
end

function Saddled:tick(dt: number)
	if not self.rider then
		self.idle = (self.idle or 0) + dt
		if self.idle > 1 then
			self.idle = 0
			keep()
		end
	end
end

function Pony:hit(player)
	self:say("Nnh-hh!")
end
Saddled.hit = Pony.hit

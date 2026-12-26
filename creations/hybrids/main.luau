--!strict
-- Hybrids: batmares (horses with bat wings) and owlpigs (pigs with an owl's
-- face and wings). Both come out in the dusk and the dark near players, in
-- the woods and meadows, and slip away at sunrise or when nobody is near.
-- A batmare flits about over the trees and keeps its distance from anyone
-- who walks toward it; an owlpig waddles about, hops now and then, hoots,
-- and gives a feather for a pat. Bop either and it bolts. Neither is
-- dangerous, and neither gives meat.

local world = require("@potluck/world@0.25")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 2, min = 0, max = 6, label = "How many near each player at night (0 for none)", order = 1 },
	feather = { 3, min = 0.2, max = 10, label = "Minutes between an owlpig's feathers", order = 2 },
}

local EYE, PUPIL = "#f6f3e6", "#101010"

-- ---- the batmare ----

local BC, BD, BM, BH = "#8a76b0", "#6a5890", "#c070d8", "#a08cc4"

local Batmare = world.creature {
	name = "Batmare",
	speed = 3.6,
	count = 0,
	home = "here",
	flies = true,
	size = { 0.8, 2.1, 0.8 },
	behaviors = { wander = false },
	body = {
		{ "body", size = { 0.7, 0.65, 1.3 }, at = { 0, 1.0, 0.05 }, color = BC },
		{ "chest", size = { 0.62, 0.55, 0.4 }, at = { 0, 0.95, -0.5 }, color = BD },
		{ "haunch", size = { 0.66, 0.6, 0.5 }, at = { 0, 1.0, 0.6 }, color = BC },
		{ "neck", size = { 0.34, 0.6, 0.36 }, at = { 0, 1.5, -0.62 }, color = BC, head = true },
		{ "head", size = { 0.4, 0.4, 0.62 }, at = { 0, 1.78, -0.9 }, color = BC, head = true },
		{ "muzzle", size = { 0.32, 0.26, 0.22 }, at = { 0, 1.68, -1.26 }, color = BD, head = true },
		{ "nose_left", size = { 0.06, 0.1, 0.04 }, at = { -0.07, 1.72, -1.38 }, color = "#f08aa0", head = true },
		{ "nose_right", size = { 0.06, 0.1, 0.04 }, at = { 0.07, 1.72, -1.38 }, color = "#f08aa0", head = true },
		{ "fang_left", size = { 0.04, 0.1, 0.04 }, at = { -0.08, 1.52, -1.3 }, color = "#f2f2f2", head = true },
		{ "fang_right", size = { 0.04, 0.1, 0.04 }, at = { 0.08, 1.52, -1.3 }, color = "#f2f2f2", head = true },
		{ "ear_left", size = { 0.16, 0.55, 0.1 }, at = { -0.15, 2.22, -0.78 }, color = BC, head = true },
		{ "ear_right", size = { 0.16, 0.55, 0.1 }, at = { 0.15, 2.22, -0.78 }, color = BC, head = true },
		{ "ear_inner_left", size = { 0.08, 0.4, 0.04 }, at = { -0.15, 2.2, -0.84 }, color = BM, head = true },
		{ "ear_inner_right", size = { 0.08, 0.4, 0.04 }, at = { 0.15, 2.2, -0.84 }, color = BM, head = true },
		{ "mane", size = { 0.12, 0.6, 0.5 }, at = { 0, 1.72, -0.55 }, color = BD, head = true },
		{ "tail", size = { 0.14, 0.9, 0.14 }, at = { 0, 0.7, 0.82 }, color = BD },
		{ "tail_tuft", size = { 0.2, 0.3, 0.2 }, at = { 0, 0.2, 0.82 }, color = BM },
		{ "leg_front_left", size = { 0.2, 0.8, 0.2 }, at = { -0.2, 0.4, -0.45 }, color = BC, leg = true },
		{ "leg_front_right", size = { 0.2, 0.8, 0.2 }, at = { 0.2, 0.4, -0.45 }, color = BC, leg = true },
		{ "leg_back_left", size = { 0.2, 0.8, 0.2 }, at = { -0.2, 0.4, 0.55 }, color = BC, leg = true },
		{ "leg_back_right", size = { 0.2, 0.8, 0.2 }, at = { 0.2, 0.4, 0.55 }, color = BC, leg = true },
		-- wings: an arm bone along the front edge, then four panels of membrane
		-- that narrow and rise toward the tip, so each is a bat's wing and not a plank
		{ "wing_bone_left", size = { 2.0, 0.1, 0.12 }, at = { -1.35, 1.4, -0.05 }, color = BH },
		{ "wing_bone_right", size = { 2.0, 0.1, 0.12 }, at = { 1.35, 1.4, -0.05 }, color = BH },
		{ "wing_left", size = { 0.55, 0.04, 0.95 }, at = { -0.625, 1.38, 0.43 }, color = "#b888d8" },
		{ "wing_right", size = { 0.55, 0.04, 0.95 }, at = { 0.625, 1.38, 0.43 }, color = "#b888d8" },
		{ "wing_mid_left", size = { 0.55, 0.04, 0.75 }, at = { -1.175, 1.41, 0.33 }, color = "#ac80cc" },
		{ "wing_mid_right", size = { 0.55, 0.04, 0.75 }, at = { 1.175, 1.41, 0.33 }, color = "#ac80cc" },
		{ "wing_out_left", size = { 0.5, 0.04, 0.55 }, at = { -1.7, 1.44, 0.23 }, color = "#a078c0" },
		{ "wing_out_right", size = { 0.5, 0.04, 0.55 }, at = { 1.7, 1.44, 0.23 }, color = "#a078c0" },
		{ "wing_tip_left", size = { 0.4, 0.04, 0.3 }, at = { -2.15, 1.47, 0.1 }, color = "#9a70c0" },
		{ "wing_tip_right", size = { 0.4, 0.04, 0.3 }, at = { 2.15, 1.47, 0.1 }, color = "#9a70c0" },
		-- three finger bones across the membrane, where the panels meet, so the
		-- wing is ribbed like a bat's; they beat with the rest from the shoulder
		{ "wing_finger_left", size = { 0.06, 0.05, 0.95 }, at = { -0.9, 1.4, 0.425 }, color = BH },
		{ "wing_finger_right", size = { 0.06, 0.05, 0.95 }, at = { 0.9, 1.4, 0.425 }, color = BH },
		{ "wing_finger_mid_left", size = { 0.06, 0.05, 0.75 }, at = { -1.45, 1.43, 0.325 }, color = BH },
		{ "wing_finger_mid_right", size = { 0.06, 0.05, 0.75 }, at = { 1.45, 1.43, 0.325 }, color = BH },
		{ "wing_finger_out_left", size = { 0.06, 0.05, 0.55 }, at = { -1.95, 1.46, 0.225 }, color = BH },
		{ "wing_finger_out_right", size = { 0.06, 0.05, 0.55 }, at = { 1.95, 1.46, 0.225 }, color = BH },
		{ "eye_left", size = { 0.04, 0.11, 0.11 }, at = { -0.2, 1.88, -1.2 }, color = "#ffcf30", head = true, glow = true },
		{ "eye_right", size = { 0.04, 0.11, 0.11 }, at = { 0.2, 1.88, -1.2 }, color = "#ffcf30", head = true, glow = true },
		{ "pupil_left", size = { 0.045, 0.07, 0.07 }, at = { -0.2, 1.88, -1.21 }, color = PUPIL, head = true },
		{ "pupil_right", size = { 0.045, 0.07, 0.07 }, at = { 0.2, 1.88, -1.21 }, color = PUPIL, head = true },
	},
}

-- ---- the owlpig ----

local PC, PB, PF, PS = "#d9a99a", "#a8704c", "#f2e6d4", "#c88a68"

local Owlpig = world.creature {
	name = "Owlpig",
	speed = 1.5,
	count = 0,
	home = "here",
	size = { 0.9, 1.5, 0.9 },
	behaviors = { wander = true, chatter = { "Hoo.", "Hrnk.", "Hoo-hoo." }, sound = "hoot", flee_when_hit = 6 },
	body = {
		{ "body", size = { 0.8, 0.75, 1.0 }, at = { 0, 0.78, 0.05 }, color = PC },
		{ "belly", size = { 0.62, 0.42, 0.7 }, at = { 0, 0.55, -0.02 }, color = PF },
		{ "head", size = { 0.66, 0.6, 0.5 }, at = { 0, 1.12, -0.68 }, color = PC, head = true },
		{ "disc_left", size = { 0.34, 0.36, 0.03 }, at = { -0.17, 1.2, -0.935 }, color = PS, head = true },
		{ "disc_right", size = { 0.34, 0.36, 0.03 }, at = { 0.17, 1.2, -0.935 }, color = PS, head = true },
		{ "face_left", size = { 0.3, 0.32, 0.03 }, at = { -0.17, 1.2, -0.945 }, color = PF, head = true },
		{ "face_right", size = { 0.3, 0.32, 0.03 }, at = { 0.17, 1.2, -0.945 }, color = PF, head = true },
		{ "eye_left", size = { 0.18, 0.18, 0.04 }, at = { -0.17, 1.2, -0.975 }, color = "#ffcf30", head = true, glow = true },
		{ "eye_right", size = { 0.18, 0.18, 0.04 }, at = { 0.17, 1.2, -0.975 }, color = "#ffcf30", head = true, glow = true },
		{ "pupil_left", size = { 0.09, 0.09, 0.04 }, at = { -0.17, 1.2, -0.99 }, color = PUPIL, head = true },
		{ "pupil_right", size = { 0.09, 0.09, 0.04 }, at = { 0.17, 1.2, -0.99 }, color = PUPIL, head = true },
		{ "snout", size = { 0.28, 0.2, 0.18 }, at = { 0, 1.0, -0.99 }, color = "#ec9aa0", head = true },
		{ "nostril_left", size = { 0.05, 0.06, 0.03 }, at = { -0.06, 1.0, -1.09 }, color = "#a05060", head = true },
		{ "nostril_right", size = { 0.05, 0.06, 0.03 }, at = { 0.06, 1.0, -1.09 }, color = "#a05060", head = true },
		{ "ear_left", size = { 0.12, 0.34, 0.1 }, at = { -0.27, 1.56, -0.58 }, color = PB, head = true },
		{ "ear_right", size = { 0.12, 0.34, 0.1 }, at = { 0.27, 1.56, -0.58 }, color = PB, head = true },
		{ "tail", size = { 0.1, 0.1, 0.12 }, at = { 0, 0.98, 0.62 }, color = PC },
		{ "tail_curl", size = { 0.08, 0.08, 0.1 }, at = { 0.06, 1.06, 0.7 }, color = PC },
		{ "wing_left", size = { 0.9, 0.04, 0.55 }, at = { -0.85, 1.05, 0.15 }, color = PB },
		{ "wing_right", size = { 0.9, 0.04, 0.55 }, at = { 0.85, 1.05, 0.15 }, color = PB },
		{ "leg_front_left", size = { 0.22, 0.42, 0.22 }, at = { -0.25, 0.21, -0.3 }, color = PC, leg = true },
		{ "leg_front_right", size = { 0.22, 0.42, 0.22 }, at = { 0.25, 0.21, -0.3 }, color = PC, leg = true },
		{ "leg_back_left", size = { 0.22, 0.42, 0.22 }, at = { -0.25, 0.21, 0.4 }, color = PC, leg = true },
		{ "leg_back_right", size = { 0.22, 0.42, 0.22 }, at = { 0.25, 0.21, 0.4 }, color = PC, leg = true },
	},
}

-- ---- coming and going ----

local MOST = 12 -- at once in the whole world
local NEAR, FAR = 12, 24
local LONELY = 60
local WOODS: { [string]: boolean } = { forest = true, birchwood = true, pinewood = true, redwoods = true, maplewood = true, marsh = true, swamp = true, rainforest = true, meadow = true, island = true, flower_fields = true, heath = true }
local UP = vector.create(0, 1, 0)

local where: { [number]: vector } = {}

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function dark(): boolean
	return world.daylight() < 0.2
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

-- whether it's time to go: daylight, or nobody near
local function leaving(self, dt: number): boolean
	self.look_in = (self.look_in or 0) - dt
	if self.look_in > 0 then
		return false
	end
	self.look_in = world.random(1, 2)
	if world.daylight() > 0.35 or knobs.how_many < 1 or not world.nearest_player(self.position, LONELY) then
		gone(self)
		return true
	end
	return false
end

function Batmare:tick(dt: number)
	where[self.id] = self.position
	if leaving(self, dt) then
		return
	end
	local p = world.nearest_player(self.position, 40)
	if not p then
		self:wander(2)
		return
	end
	local ground = world.top(self.position.x, self.position.z)
	self.circle = (self.circle or world.random(0, 6.28)) + dt * 0.35
	-- it circles at a distance and keeps off anyone who comes close
	local d = flat(self.position, p.position)
	local want = world.top(p.position.x, p.position.z) + 7
	self:climb(math.clamp((math.max(ground + 4, want) - self.position.y) * 0.8, -2.5, 2.5))
	if d < 8 then
		local away = self.position - p.position
		local len = math.max(vector.magnitude(away), 0.1)
		self:walk_to(self.position + vector.create(away.x / len * 6, 0, away.z / len * 6), 4.5)
	else
		local ring = p.position + vector.create(math.cos(self.circle), 0, math.sin(self.circle)) * 14
		self:walk_to(vector.create(ring.x, self.position.y, ring.z), 3.4)
	end
	self.shriek = (self.shriek or world.random(6, 20)) - dt
	if self.shriek <= 0 then
		self.shriek = world.random(8, 24)
		sound.play("screech", { at = self, volume = 0.5 })
	end
end

function Batmare:hit(player)
	sound.play("screech", { at = self, volume = 0.7, pitch = 1.2 })
	local away = self.position - player.position
	local len = math.max(vector.magnitude(away), 0.1)
	self:climb(3)
	self:walk_to(self.position + vector.create(away.x / len * 25, 0, away.z / len * 25), 6)
end

function Owlpig:tick(dt: number)
	where[self.id] = self.position
	if leaving(self, dt) then
		return
	end
	self.plucked = math.max((self.plucked or 0) - dt, 0)
	self.hop_in = (self.hop_in or world.random(5, 14)) - dt
	if self.hop_in <= 0 then
		self.hop_in = world.random(6, 16)
		self:hop(0.6)
	end
end

function Owlpig:used(player)
	if self.plucked and self.plucked > 0 then
		self:say("Hoo. Not now.")
		return
	end
	if world.pockets(player) ~= nil and world.give(player, "Feather", 1) > 0 then
		self.plucked = knobs.feather * 60
		sound.play("hoot", { at = self, volume = 0.6 })
		self:say("Hoo! That was mine.")
	else
		sound.play("hoot", { at = self, volume = 0.5 })
	end
end

-- Every few seconds in the dark: a few near each player, in the woods and
-- meadows, as the land suits them.
world.every(6, function()
	if not dark() or knobs.how_many < 1 then
		return
	end
	local live: { [number]: boolean } = {}
	for _, kind in { Batmare, Owlpig } do
		for _, id in world.creatures(kind) do
			live[id] = true
		end
	end
	local total = 0
	for id in where do
		if live[id] then
			total += 1
		else
			where[id] = nil
		end
	end
	for _, p in world.players() do
		if total >= MOST then
			return
		end
		if world.place(p.position) == "dusk" or p.position.y < world.top(p.position.x, p.position.z) - 3 then
			continue
		end
		local near = 0
		for _, at in where do
			if vector.magnitude(at - p.position) < FAR + 10 then
				near += 1
			end
		end
		if near < math.floor(knobs.how_many) then
			for _ = 1, 4 do
				local a = world.random(0, 2 * math.pi)
				local r = world.random(NEAR, FAR)
				local x, z = p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r
				if WOODS[world.biome(vector.create(x, 0, z))] then
					local top = world.top(x, z)
					local bat = world.random() < 0.5
					local at = vector.create(math.floor(x) + 0.5, top + (if bat then world.random(3, 6) else 0.05), math.floor(z) + 0.5)
					if world.block(at) == "Air" and world.block(at + UP) == "Air" then
						where[world.spawn(if bat then Batmare else Owlpig, at)] = at
						total += 1
						break
					end
				end
			end
		end
	end
end)

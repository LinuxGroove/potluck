--!strict
-- The Phoenix: one in the whole world. About ten minutes into a world (of
-- someone playing in it) it rises, far from the players, with a word to
-- everyone, and flies high and calm over the land. It is neutral: leave it
-- be and it leaves you be. Hit it and it holds that against whoever did for
-- a minute and a half: it climbs, dive bombs (a hard blow with the beak and
-- claws), and between dives breathes fire at them. Danger scales it (and on
-- Peaceful it only flees).
--
-- Taming: bring it fish (99) or chicken (150), raw or cooked, held out to
-- it (Interact; it comes down to anyone near holding either, if it isn't
-- angry). Each player's feeding is counted. A tame phoenix is its owner's:
-- it lands near them and stays about. A Phoenix saddle (workbench: evensteel,
-- planks, leather, silk) used on it makes it rideable, by its owner only.
-- Ridden: Rise and Lower (hold) climb and sink, Claw strikes with beak and
-- claws, Fire breathes a fan of embers, Dive dives and slams the ground,
-- each with its own cooldown.
--
-- Beaten, it falls as ash (a creature of its own that dissolves) and leaves
-- Phoenix ash; the first time, a Phoenix feather. It rises again between
-- 10 and 100 days later, wild, and a tamed one forgets its owner and its
-- saddle is lost. Everything about the one phoenix is kept in the store.

local world = require("@potluck/world@0.48")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")
local store = require("@potluck/store")
local input = require("@potluck/input@0.1")
local ui = require("@potluck/ui@0.2")

local knobs = tweak {
	delay = { 5, min = 0, max = 120, label = "Minutes into a world before it rises", order = 1 },
	health = { 160, min = 20, max = 1000, label = "How much it takes to beat it", order = 2 },
	fish = { 99, min = 1, max = 500, label = "Fish to tame it", order = 3 },
	chicken = { 150, min = 1, max = 800, label = "Chicken to tame it", order = 4 },
	fire_cool = { 4, min = 1, max = 30, label = "Seconds between a ridden phoenix's fire", order = 5 },
	claw_cool = { 1.2, min = 0.3, max = 10, label = "Seconds between claw strikes", order = 6 },
	dive_cool = { 9, min = 2, max = 60, label = "Seconds between dive bombs", order = 7 },
	least = { 10, min = 1, max = 200, label = "Fewest days before it rises again", order = 8 },
	most = { 100, min = 1, max = 400, label = "Most days before it rises again", order = 9 },
}

-- ---- the body ----

local R, R2, O, Y, K, GOLD = "#c82a18", "#a01c10", "#ee7a1c", "#ffc830", "#1a1212", "#d8b040"
local ASH = { [R] = "#6e6a66", [R2] = "#5e5a56", [O] = "#7a7672", [Y] = "#8a8680", [K] = "#3a3836", [GOLD] = "#8a8680" }
local FLAME_COLORS = { Y, O, "#ff5a14" }

-- flames: x, y (where they stand), z, how wide, how tall
local FLAMES: { { number } } = {
	{ 0, 4.95, -2.5, 0.5, 1.5 }, { -0.4, 4.7, -2.2, 0.4, 1.2 }, { 0.4, 4.7, -2.2, 0.4, 1.2 },
	{ 0, 2.85, -1.2, 0.8, 1.6 }, { 0, 2.85, -0.4, 0.8, 1.9 }, { 0, 2.85, 0.4, 0.8, 1.9 }, { 0, 2.85, 1.2, 0.8, 1.7 }, { 0, 2.85, 2.0, 0.7, 1.4 },
	{ 0, 2.0, 4.6, 0.5, 1.3 }, { 0, 2.0, 6.0, 0.5, 1.5 }, { 0, 2.0, 7.6, 0.5, 1.6 }, { 0, 2.0, 9.2, 0.5, 1.8 },
	{ -0.5, 1.95, 5.2, 0.4, 1.1 }, { 0.5, 1.95, 5.2, 0.4, 1.1 }, { -0.5, 1.95, 7.0, 0.4, 1.2 }, { 0.5, 1.95, 7.0, 0.4, 1.2 },
	{ -2.6, 3.0, -0.8, 0.5, 1.0 }, { -4.6, 3.0, -0.8, 0.5, 1.2 }, { -6.2, 3.0, -0.6, 0.5, 1.0 },
	{ 2.6, 3.0, -0.8, 0.5, 1.0 }, { 4.6, 3.0, -0.8, 0.5, 1.2 }, { 6.2, 3.0, -0.6, 0.5, 1.0 },
}

local function body(ash: boolean, saddled: boolean): { any }
	local function c(x: string): string
		return if ash then ASH[x] or x else x
	end
	local b: { any } = {
		{ "body", size = { 1.8, 1.7, 3.4 }, at = { 0, 2.0, 0.4 }, color = c(R) },
		{ "belly", size = { 1.4, 0.8, 2.6 }, at = { 0, 1.35, 0.2 }, color = c(O) },
		{ "chest", size = { 1.5, 1.4, 1.0 }, at = { 0, 2.0, -1.5 }, color = c(O) },
		{ "breast", size = { 1.2, 0.8, 0.5 }, at = { 0, 2.2, -2.1 }, color = c(Y) },
		{ "rump", size = { 1.5, 1.3, 1.0 }, at = { 0, 2.0, 2.3 }, color = c(R2) },
		{ "neck", size = { 0.9, 1.4, 0.9 }, at = { 0, 3.0, -2.1 }, color = c(R), head = true },
		{ "head", size = { 1.0, 0.9, 1.1 }, at = { 0, 3.8, -2.6 }, color = c(O), head = true },
		{ "cheek_left", size = { 0.1, 0.4, 0.5 }, at = { -0.55, 3.7, -2.7 }, color = c(Y), head = true },
		{ "cheek_right", size = { 0.1, 0.4, 0.5 }, at = { 0.55, 3.7, -2.7 }, color = c(Y), head = true },
		{ "beak", size = { 0.42, 0.34, 1.1 }, at = { 0, 3.62, -3.6 }, color = c(K), head = true },
		{ "beak_hook", size = { 0.3, 0.3, 0.4 }, at = { 0, 3.38, -4.0 }, color = c(K), head = true },
		{ "crest", size = { 0.3, 0.7, 0.5 }, at = { 0, 4.5, -2.4 }, color = c(Y), head = true },
		{ "eye_left", size = { 0.08, 0.24, 0.24 }, at = { -0.52, 3.98, -3.16 }, color = if ash then K else "#ffe060", head = true, glow = not ash },
		{ "eye_right", size = { 0.08, 0.24, 0.24 }, at = { 0.52, 3.98, -3.16 }, color = if ash then K else "#ffe060", head = true, glow = not ash },
		{ "pupil_left", size = { 0.1, 0.15, 0.15 }, at = { -0.55, 3.98, -3.17 }, color = K, head = true },
		{ "pupil_right", size = { 0.1, 0.15, 0.15 }, at = { 0.55, 3.98, -3.17 }, color = K, head = true },
		{ "leg_left", size = { 0.42, 1.3, 0.42 }, at = { -0.55, 0.7, -0.2 }, color = c(K), leg = true },
		{ "leg_right", size = { 0.42, 1.3, 0.42 }, at = { 0.55, 0.7, -0.2 }, color = c(K), leg = true },
		{ "claw_left", size = { 0.8, 0.2, 1.0 }, at = { -0.55, 0.1, -0.45 }, color = c(GOLD), leg = true },
		{ "claw_right", size = { 0.8, 0.2, 1.0 }, at = { 0.55, 0.1, -0.45 }, color = c(GOLD), leg = true },
		-- the tail: a long middle feather and two pairs beside it
		{ "tail_middle", size = { 0.5, 0.12, 6.0 }, at = { 0, 1.9, 7.0 }, color = c(R) },
		{ "tail_left", size = { 0.4, 0.12, 5.2 }, at = { -0.5, 1.85, 6.0 }, color = c(O) },
		{ "tail_right", size = { 0.4, 0.12, 5.2 }, at = { 0.5, 1.85, 6.0 }, color = c(O) },
		{ "tail_outer_left", size = { 0.35, 0.12, 4.2 }, at = { -1.0, 1.8, 5.2 }, color = c(K) },
		{ "tail_outer_right", size = { 0.35, 0.12, 4.2 }, at = { 1.0, 1.8, 5.2 }, color = c(K) },
		-- the wings: an arm, then five feathers laid back, flat
		{ "wing_arm_left", size = { 4.0, 0.45, 0.9 }, at = { -2.9, 2.7, -0.9 }, color = c(R) },
		{ "wing_arm_right", size = { 4.0, 0.45, 0.9 }, at = { 2.9, 2.7, -0.9 }, color = c(R) },
	}
	local cols = { R, R2, O, O, K }
	for i = 0, 4 do
		local len = 3.0 + i * 0.7
		local z = 0.0 + i * 0.6
		table.insert(b, { "wing_feather_" .. i .. "_left", size = { len, 0.22, 0.8 }, at = { -(0.9 + len / 2), 2.6, z }, color = c(cols[i + 1]) })
		table.insert(b, { "wing_feather_" .. i .. "_right", size = { len, 0.22, 0.8 }, at = { 0.9 + len / 2, 2.6, z }, color = c(cols[i + 1]) })
		-- a shorter layer of feathers over the top, so a wing has some body
		local clen = 2.2 + i * 0.4
		table.insert(b, { "wing_covert_" .. i .. "_left", size = { clen, 0.2, 0.7 }, at = { -(0.9 + clen / 2), 2.78, z + 0.1 }, color = c(if i % 2 == 0 then R2 else O) })
		table.insert(b, { "wing_covert_" .. i .. "_right", size = { clen, 0.2, 0.7 }, at = { 0.9 + clen / 2, 2.78, z + 0.1 }, color = c(if i % 2 == 0 then R2 else O) })
	end
	if not ash then
		for i, f in FLAMES do
			table.insert(b, { (if i >= 17 then "wing_flame_" else "flame_") .. i, size = { f[4], f[5], f[4] }, at = { f[1], f[2] + f[5] / 2, f[3] }, color = FLAME_COLORS[(i - 1) % 3 + 1], flame = true })
		end
	end
	if saddled then
		table.insert(b, { "blanket", size = { 1.7, 0.18, 1.8 }, at = { 0, 2.97, -0.2 }, color = "#2a5aa0" })
		table.insert(b, { "saddle", size = { 1.2, 0.2, 1.3 }, at = { 0, 3.14, -0.2 }, color = "#6a3a1c" })
		table.insert(b, { "saddle_horn", size = { 0.2, 0.3, 0.2 }, at = { 0, 3.38, -0.75 }, color = "#4a2810" })
	end
	return b
end

local SIZE = { 5, 5.2, 8 }

local Wild = world.creature {
	name = "Phoenix",
	speed = 6,
	count = 0,
	home = "here",
	flies = true,
	size = SIZE,
	behaviors = { wander = false },
	body = body(false, false),
}

local Tame = world.creature {
	name = "Tame phoenix",
	speed = 6,
	count = 0,
	home = "here",
	flies = true,
	size = SIZE,
	behaviors = { wander = false },
	body = body(false, false),
}

local Saddled = world.creature {
	name = "Saddled phoenix",
	speed = 8,
	count = 0,
	home = "here",
	flies = true,
	rideable = true,
	seat = 3.9,
	size = SIZE,
	behaviors = { wander = false },
	body = body(false, true),
}

local Ash = world.creature {
	name = "Phoenix ash",
	speed = 0,
	count = 0,
	home = "here",
	size = SIZE,
	body = body(true, false),
}

local KINDS = { Wild, Tame, Saddled }

-- ---- what's kept ----

type State = {
	state: string, -- "never" before it first rises, "alive", "ash"
	age: number, -- seconds of someone playing, before it first rises
	days: number, -- days gone by (counted at midnight)
	back: number, -- the day it rises again, once it's ash
	hp: number,
	at: { number }?,
	owner: string?,
	saddled: boolean,
	feather: boolean, -- the first one's feather has been given
}

local st: State = store.get("phoenix") or { state = "never", age = 0, days = 0, back = 0, hp = 0, saddled = false, feather = false }
-- what each player has fed it, by name
local fed: { [string]: { fish: number, chicken: number } } = store.get("fed") or {}

local function save()
	store.set("phoenix", st)
	store.set("fed", fed)
end

-- ---- helpers ----

local FISH: { [string]: boolean } = { ["Raw fish"] = true, ["Cooked fish"] = true, Perch = true, Trout = true, Mackerel = true, Flounder = true, Eel = true }
local CHICKEN: { [string]: boolean } = { ["Raw chicken"] = true, ["Cooked chicken"] = true }
local SADDLE = "Phoenix saddle"

local DANGER: { [string]: number } = { peaceful = 0, gentle = 0.6, normal = 1, hard = 1.5 }
local function danger(): number
	return DANGER[world.danger()] or 0.6
end

local UP = vector.create(0, 1, 0)

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function toward(from: vector, to: vector): vector
	local d = to - from
	local len = math.max(vector.magnitude(d), 0.001)
	return d / len
end

-- the way it faces, as a flat unit vector
local function forward(self): vector
	local f = self.facing
	if f then
		return f :: vector
	end
	return vector.create(0, 0, -1)
end

local function live(): any?
	for _, k in KINDS do
		local ids = world.creatures(k)
		if #ids > 0 then
			return ids[1]
		end
	end
	return nil
end

local function tell(player, key: string, text: string, seconds: number?)
	ui.show(player, key, text, { at = "bottom" })
	world.after(seconds or 5, function()
		ui.hide(player, key)
	end)
end

local the: any = nil -- the one creature, as it last ticked

-- ---- goals ----

world.goals {
	{ id = "phoenix_see", group = "The Phoenix", title = "Look up", text = "Get within sight of the Phoenix when it flies over.", xp = 15 },
	{ id = "phoenix_saddle", group = "The Phoenix", title = "A saddle for the sky", text = "Make a Phoenix saddle: evensteel, planks, leather and silk.", after = "phoenix_see", xp = 25 },
	{ id = "phoenix_tame", group = "The Phoenix", title = "Friend of fire", text = "Feed the Phoenix fish or chicken until it trusts you.", after = "phoenix_see", xp = 100 },
	{ id = "phoenix_ride", group = "The Phoenix", title = "On the wing", text = "Saddle the Phoenix and ride it.", after = "phoenix_tame", xp = 100 },
	{ id = "phoenix_ash", group = "The Phoenix", title = "From the ashes", text = "Beat the Phoenix and take its ash. It will rise again.", after = "phoenix_see", xp = 100 },
}

world.every(3, function()
	for _, p in world.players() do
		local pockets = world.pockets(p)
		if pockets and (pockets[SADDLE] or 0) > 0 then
			world.achieve(p, "phoenix_saddle")
		end
		if the and the.position and vector.magnitude(the.position - p.position) < 90 then
			world.achieve(p, "phoenix_see")
		end
	end
end)

-- ---- rising and falling ----

local function rise(at: vector, hp: number?, owner: string?, saddled: boolean?)
	local kind = if owner and saddled then Saddled elseif owner then Tame else Wild
	local id = world.spawn(kind, at)
	st.state = "alive"
	st.hp = hp or knobs.health
	st.owner = owner
	st.saddled = saddled == true
	st.at = { at.x, at.y, at.z }
	save()
	return id
end

-- somewhere far from everyone, up in the air, over land
local function far_spot(): vector?
	local ps = world.players()
	if #ps == 0 then
		return nil
	end
	local p = ps[math.floor(world.random(1, #ps + 0.999))]
	for _ = 1, 12 do
		local a = world.random(0, 2 * math.pi)
		local r = world.random(70, 130)
		local x, z = p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r
		if world.biome(vector.create(x, 0, z)) ~= "sea" then
			return vector.create(x, world.top(x, z) + 24, z)
		end
	end
	return nil
end

local function ashes(self, killer)
	sound.play("ash", { at = self, volume = 1, caption = "The Phoenix dissolves into ash" })
	local at = self.position
	st.state = "ash"
	st.back = st.days + math.floor(world.random(knobs.least, math.max(knobs.most, knobs.least) + 0.999))
	st.owner = nil
	st.saddled = false
	st.at = nil
	save()
	the = nil
	world.spawn(Ash, at)
	self:remove()
	if killer and world.pockets(killer) ~= nil then
		world.give(killer, "Phoenix ash", math.floor(world.random(3, 6.999)))
		if not st.feather then
			st.feather = true
			save()
			world.give(killer, "Phoenix feather", 1)
		end
		world.reward(killer, 60)
	end
	if killer then
		world.achieve(killer, "phoenix_ash")
	end
	world.say("The Phoenix has fallen, and dissolves into ash. It will rise again.")
end

function Ash:tick(dt: number)
	self.t = (self.t or 0) + dt
	if self.t > 14 then
		sound.play("ash", { at = self, volume = 0.6 })
		self:remove()
	end
end

-- ---- the wild one ----

local function wake(self, player)
	if danger() <= 0 then
		-- it only flees
		self.flee_until = world.time() + 40
		return
	end
	self.angry = player.id
	self.angry_until = world.time() + 90
	self.phase = "climb"
	self.phase_t = 0
	self.fire_in = 0
end

local function breathe(self, target)
	sound.play("breath", { at = self, volume = 1 })
	-- a thick stream of flame at them, with embers in it that burn
	self:face(target.position)
	self:animate("breathe", 1.3, target.position + UP)
	for i = -1, 1 do
		self:throw({ at = target.position + UP + vector.create(i * 1.2, 0, i * 1.2), look = "ember", speed = 26, drop = 0.15, power = 3 }, function(at, block, _creature, hit)
			if hit and world.perk(hit, "fireproof") < 1 then
				world.hurt(hit, 3 * danger())
			end
		end)
	end
end

local function hurt_near(self, target, amount: number)
	if target and vector.magnitude(target.position - self.position) < 6.5 then
		world.hurt(target, amount * danger())
		return true
	end
	return false
end

local function wild_tick(self, dt: number)
	local now = world.time()
	local target = nil
	for _, p in world.players() do
		if p.id == self.angry then
			target = p
		end
	end
	if self.angry and (not target or now > (self.angry_until or 0)) then
		self.angry = nil
		self.phase = nil
	end
	local ground = world.top(self.position.x, self.position.z)
	-- afraid on Peaceful: up and away
	if self.flee_until and now < self.flee_until then
		self:climb(2)
		self:walk_to(self.position + vector.create(30, 0, 12), 7)
		return
	end
	if self.angry and target then
		local d = vector.magnitude(target.position - self.position)
		self.phase_t = (self.phase_t or 0) + dt
		self.fire_in = (self.fire_in or 0) - dt
		if self.phase == "climb" then
			-- up and round to above them
			self:climb(math.clamp((target.position.y + 14 - self.position.y) * 0.8, -3, 3.5))
			local above = vector.create(target.position.x + 6, self.position.y, target.position.z)
			self:walk_to(above, 8)
			if self.fire_in <= 0 and d < 26 then
				self.fire_in = world.random(5, 8)
				breathe(self, target)
			end
			if self.phase_t > 3.5 and self.position.y > target.position.y + 7 then
				self.phase, self.phase_t = "dive", 0
				sound.play("dive", { at = self, volume = 1 })
				self:animate("dive", 3.2)
			end
		elseif self.phase == "dive" then
			self:climb(-4)
			self:walk_to(target.position + vector.create(0, 1, 0), 15)
			if d < 6 or self:on_ground() or self.phase_t > 3 then
				if hurt_near(self, target, 7) then
					sound.play("claw", { at = self, volume = 1 })
					self:animate("claw", 0.8)
				else
					self:animate("slam", 0.6)
				end
				self.phase, self.phase_t = "climb", 0
			end
		end
		return
	end
	-- calm: wild ones come down to anyone near holding fish or chicken
	for _, p in world.players() do
		local held = world.held(p)
		if held and (FISH[held] or CHICKEN[held]) and flat(p.position, self.position) < 50 then
			self:climb(math.clamp((world.top(p.position.x, p.position.z) + 2 - self.position.y) * 0.6, -2.5, 2.5))
			if flat(p.position, self.position) > 7 then
				self:walk_to(p.position + vector.create(5, 0, 0), 4)
			else
				self:stop()
			end
			return
		end
	end
	-- otherwise: a slow wide ring, high over the land, now and then a cry
	self.circle = (self.circle or world.random(0, 6.28)) + dt * 0.05
	local home = self.home_at or self.position
	self.re_home = (self.re_home or 0) - dt
	if self.re_home <= 0 then
		self.re_home = world.random(60, 120)
		local p = world.nearest_player(self.position, 400)
		if p then
			self.home_at = vector.create(p.position.x + world.random(-80, 80), 0, p.position.z + world.random(-80, 80))
		end
	end
	local ring = (self.home_at or self.position) + vector.create(math.cos(self.circle), 0, math.sin(self.circle)) * 40
	self:climb(math.clamp((ground + 24 - self.position.y) * 0.5, -2, 2))
	self:walk_to(vector.create(ring.x, self.position.y, ring.z), 5)
	self.cry_in = (self.cry_in or world.random(20, 50)) - dt
	if self.cry_in <= 0 then
		self.cry_in = world.random(40, 90)
		sound.play("cry", { at = self, volume = 1 })
	end
end

-- ---- the tame one ----

local function tame_tick(self, dt: number)
	local owner = nil
	for _, p in world.players() do
		if p.name == st.owner then
			owner = p
		end
	end
	if not owner then
		-- stays where it is, on the ground
		self:climb(if self:on_ground() then 0 else -3)
		return
	end
	local d = flat(owner.position, self.position)
	if d > 40 then
		-- follows them, up in the air
		self:climb(math.clamp((owner.position.y + 14 - self.position.y) * 0.8, -3, 3))
		self:walk_to(owner.position, 9)
	elseif d > 7 then
		self:climb(math.clamp((world.top(owner.position.x, owner.position.z) + 1 - self.position.y) * 0.8, -3, 3))
		self:walk_to(owner.position + vector.create(5, 0, 5), 5)
	else
		-- lands beside them, so they can climb up
		self:stop()
		self:climb(if self:on_ground() then 0 else -3)
	end
end

-- ---- every kind ----

local function remember(self)
	the = self
	self.save_in = (self.save_in or 0) - 0
end

local function common_tick(self, dt: number)
	the = self
	self.save_in = (self.save_in or 5) - dt
	if self.save_in <= 0 then
		self.save_in = 5
		st.at = { self.position.x, self.position.y, self.position.z }
		save()
	end
end

function Wild:spawned()
	the = self
	self.home_at = self.position
end
function Wild:tick(dt: number)
	common_tick(self, dt)
	wild_tick(self, dt)
end
function Tame:tick(dt: number)
	common_tick(self, dt)
	tame_tick(self, dt)
end

local function struck(self, player, shot)
	local bop = if shot then shot.power else 1 -- hands are worth little
	if not shot then
		local held = world.held(player)
		local it = if held then world.item(held) else nil
		local SWORDS: { [string]: number } = { ["Wooden sword"] = 2, ["Stone sword"] = 3, ["Copper sword"] = 3, ["Iron sword"] = 4, ["Moonsilver sword"] = 5 }
		bop = (if held and SWORDS[held] then SWORDS[held] elseif it and it.kind == "weapon" then (it.power or 1) else 1) * world.might(player)
	end
	-- its owner's blows do nothing to it
	if st.owner and player.name == st.owner then
		self:say("It ruffles its feathers.")
		return
	end
	st.hp -= bop
	if st.hp <= 0 then
		ashes(self, player)
		return
	end
	sound.play("cry", { at = self, volume = 0.8, pitch = 1.3 })
	if self.kind == Wild.name then
		wake(self, player)
	else
		-- a tame one flies off from a stranger
		self:climb(3)
		self:walk_to(self.position + vector.create(25, 0, 10), 8)
	end
end
Wild.hit = struck
Tame.hit = struck
Saddled.hit = struck

-- ---- taming and saddling ----

local function progress(player, p, need: number, what: string)
	tell(player, "phoenix_fed", ("The Phoenix: %d of %d %s."):format(math.min(p, need), need, what))
end

function Wild:used(player)
	if self.angry then
		self:say("It screams at you.")
		return
	end
	local held = world.held(player)
	if not held or not (FISH[held] or CHICKEN[held]) then
		self:say("It watches you, and the fish and chicken you aren't holding.")
		return
	end
	local rec = fed[player.name] or { fish = 0, chicken = 0 }
	fed[player.name] = rec
	local is_fish = FISH[held] == true
	local need = if is_fish then knobs.fish else knobs.chicken
	local have = if is_fish then rec.fish else rec.chicken
	if world.pockets(player) == nil then
		-- creative: nothing is counted; it trusts at once
		have = need
	else
		local n = math.min(world.has(player, held), math.floor(need - have))
		local took = 0
		while n > took do
			local k = math.min(64, n - took)
			if not world.take(player, held, k) then
				break
			end
			took += k
		end
		if took > 0 then
			have += took
			sound.play("cry", { at = self, volume = 0.5, pitch = 1.4 })
		end
	end
	if is_fish then
		rec.fish = have
	else
		rec.chicken = have
	end
	if have >= need then
		fed[player.name] = nil
		st.owner = player.name
		self:become(Tame)
		self.facing = nil
		save()
		world.achieve(player, "phoenix_tame")
		tell(player, "phoenix_fed", "The Phoenix is yours. Give it a saddle to ride it.", 8)
		world.say("The Phoenix has taken to " .. player.name .. ".")
	else
		progress(player, have, need, if is_fish then "fish" else "chicken")
		save()
	end
end

function Tame:used(player)
	if player.name ~= st.owner then
		self:say("It isn't yours.")
		return
	end
	if world.held(player) == SADDLE and world.take(player, SADDLE, 1) then
		st.saddled = true
		self:become(Saddled)
		save()
		sound.play("cry", { at = self, volume = 0.6 })
		tell(player, "phoenix_saddle", "Saddled. Interact to climb on.", 5)
	else
		self:say("It needs a saddle to be ridden.")
	end
end

-- ---- riding ----

local function controls(player)
	tell(player, "phoenix_aboard", "Rise / Lower climb and sink. Claw strikes, Fire breathes fire, Dive dives. Land to get off.", 8)
end

function Saddled:ridden(player)
	if player.name ~= st.owner then
		self:throw_rider(0)
		self:say("It only carries its owner.")
		return
	end
	the = self
	world.achieve(player, "phoenix_ride")
	controls(player)
end

local function pressed(self, r, name: string): boolean
	local was = self.was or {}
	self.was = was
	local now = input.held(name, r)
	local edge = now and not was[name]
	was[name] = now
	return edge
end

function Saddled:tick(dt: number)
	common_tick(self, dt)
	local r = self.rider
	if not r then
		self.dive = nil
		tame_tick(self, dt)
		return
	end
	local now = world.time()
	self.cool = self.cool or { claw = 0, fire = 0, dive = 0 }
	local cool = self.cool
	local aim = forward(self)
	-- the dive: down and forward fast, then a slam
	if self.dive then
		self.dive -= dt
		self:climb(-4)
		self:walk_to(self.position + aim * 20, 15)
		if self:on_ground() or self.dive <= 0 then
			self.dive = nil
			sound.play("claw", { at = self, volume = 1 })
			self:animate("slam", 0.7)
			world.strike(r, self.position, 7, 12)
			self:stop()
		end
		pressed(self, r, "rise")
		return
	end
	if input.held("rise", r) then
		self:climb(3.6)
	elseif input.held("lower", r) then
		self:climb(-3.6)
	else
		self:climb(0)
	end
	if pressed(self, r, "claw") and now >= cool.claw then
		cool.claw = now + knobs.claw_cool
		sound.play("claw", { at = self, volume = 1 })
		self:animate("claw", 0.6)
		world.strike(r, self.position + aim * 4 + vector.create(0, 2, 0), 4.5, 6)
	end
	if pressed(self, r, "fire") and now >= cool.fire then
		cool.fire = now + knobs.fire_cool
		sound.play("breath", { at = self, volume = 1 })
		self:animate("breathe", 1.1)
		for i = -2, 2 do
			local dir = vector.normalize(aim + vector.create(0, -0.12, 0) + vector.create(-aim.z, 0, aim.x) * (i * 0.07))
			world.shoot(r, { aim = dir, look = "ember", speed = 28, drop = 0.1, power = 4 }, function(at, block, _creature, _player)
				if block and world.rule("fire_spreads") then
					local above = at + UP * 0.6
					if world.block(above) == "Air" then
						world.set_block(above, "Fire")
					end
				end
			end)
		end
	end
	if pressed(self, r, "dive") and now >= cool.dive then
		cool.dive = now + knobs.dive_cool
		self.dive = 2.2
		self:animate("dive", 2.2)
		sound.play("dive", { at = self, volume = 1 })
	end
	-- a rider who isn't pressing anything keeps what it was doing
end

-- ---- the world's one phoenix ----

local last_day = world.daytime()
world.every(1, function()
	local now = world.daytime()
	if now < last_day - 0.5 then
		st.days += 1
		save()
	end
	last_day = now
end)

world.every(5, function()
	local ps = world.players()
	if #ps > 0 and st.state == "never" then
		st.age += 5
	end
	if st.state == "never" and st.age >= knobs.delay * 60 then
		local at = far_spot()
		if at then
			rise(at)
			world.say("A Phoenix has risen over the island.")
		end
	elseif st.state == "ash" and st.days >= st.back then
		local at = far_spot()
		if at then
			rise(at)
			world.say("The Phoenix has risen again.")
		end
	elseif st.state == "alive" and not live() and #ps > 0 and #world.creatures(Ash) == 0 then
		-- after a restart: where it was, with what it was
		local a = st.at
		local at = if a then vector.create(a[1], a[2], a[3]) else far_spot()
		if at then
			rise(at, st.hp, st.owner, st.saddled)
		end
	end
	if st.state == "never" then
		save()
	end
end)

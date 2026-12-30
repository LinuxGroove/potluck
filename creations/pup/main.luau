--!strict
-- Pup: friendly pups on the hill where everyone starts. Wild ones mind
-- their own business. Offer one cooked meat and it's yours: Interact and
-- it follows you, Interact again and it stays put. Interact holding a
-- treat and it runs off to fetch, then comes back. Tamed pups are kept
-- with the world (store), since the game brings pups back by `count`.

local world = require("@potluck/world")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.1")
local store = require("@potluck/store")

local TREATS = { "Cooked meat", "Raw meat", "Cooked fish" }

-- who the tamed pups belong to, kept with the world
local owners = (store.get("owners") :: { string }?) or {}
local claimed = 0

local knobs = tweak {
	coat = { "#c58b4e", label = "Coat color", order = 1 },
	patch = { "#f4ede2", label = "Patch color", order = 2 },
	fetch = { 10, min = 3, max = 24, label = "How far it fetches", order = 3 },
}

local Pup = world.creature {
	name = "Pup",
	speed = 3.4,
	count = 2,
	home = "start",
	body = {
		{ "body", size = { 0.46, 0.44, 0.86 }, at = { 0, 0.56, 0.04 }, color = knobs.coat },
		{ "patch", size = { 0.48, 0.2, 0.3 }, at = { 0, 0.5, -0.22 }, color = knobs.patch },
		{ "head", size = { 0.4, 0.38, 0.4 }, at = { 0, 0.88, -0.5 }, color = knobs.coat, head = true },
		{ "snout", size = { 0.2, 0.16, 0.18 }, at = { 0, 0.8, -0.76 }, color = knobs.patch, head = true },
		{ "nose", size = { 0.08, 0.06, 0.04 }, at = { 0, 0.86, -0.86 }, color = "#1b1b1b", head = true },
		{ "ear_left", size = { 0.1, 0.2, 0.12 }, at = { -0.17, 1.1, -0.44 }, color = "#8a5a32", head = true },
		{ "ear_right", size = { 0.1, 0.2, 0.12 }, at = { 0.17, 1.1, -0.44 }, color = "#8a5a32", head = true },
		{ "eye_left", size = { 0.09, 0.095, 0.04 }, at = { -0.1, 0.94, -0.71 }, color = "#f6f2e6", head = true },
		{ "pupil_left", size = { 0.05, 0.063, 0.04 }, at = { -0.1, 0.937, -0.739 }, color = "#1b1b1b", head = true },
		{ "eye_right", size = { 0.09, 0.095, 0.04 }, at = { 0.1, 0.94, -0.71 }, color = "#f6f2e6", head = true },
		{ "pupil_right", size = { 0.05, 0.063, 0.04 }, at = { 0.1, 0.937, -0.739 }, color = "#1b1b1b", head = true },
		{ "leg_front_left", size = { 0.12, 0.36, 0.12 }, at = { -0.14, 0.18, -0.28 }, color = knobs.coat, leg = true },
		{ "leg_front_right", size = { 0.12, 0.36, 0.12 }, at = { 0.14, 0.18, -0.28 }, color = knobs.coat, leg = true },
		{ "leg_back_left", size = { 0.12, 0.36, 0.12 }, at = { -0.14, 0.18, 0.34 }, color = knobs.coat, leg = true },
		{ "leg_back_right", size = { 0.12, 0.36, 0.12 }, at = { 0.14, 0.18, 0.34 }, color = knobs.coat, leg = true },
		{ "tail", size = { 0.08, 0.08, 0.26 }, at = { 0, 0.78, 0.56 }, color = knobs.coat },
	},
}

function Pup:spawned()
	self.fetching = nil
	self.back_to = nil
	self.sit = 0
	self.owner = nil
	self.follow = false
	-- one that was tamed before the world last stopped is again
	if claimed < #owners then
		claimed += 1
		self.owner = owners[claimed]
	end
end

function Pup:tick(dt: number)
	if self.sit > 0 then
		self.sit -= dt
		self:stop()
		return
	end
	if self.fetching then
		if self:distance_to(self.fetching) < 1.2 then
			self.fetching = nil
			self:say("Woof!")
			sound.play("yip", { at = self, pitch = 0.8 })
		else
			return
		end
	end
	if self.back_to then
		local p = self.back_to
		if self:distance_to(p) < 2 then
			self.back_to = nil
			self:hop(0.5)
		else
			self:walk_to(p, 4)
		end
		return
	end
	-- only a tamed pup that's been asked to follows, and only its owner
	if self.owner and self.follow then
		local me = nil
		for _, p in world.players() do
			if p.name == self.owner then
				me = p
			end
		end
		if me and self:distance_to(me.position) < 40 then
			if self:distance_to(me.position) > 3 then
				self:walk_to(me.position, 3.4)
			else
				self:stop()
				self:face(me.position)
			end
			return
		end
	end
	if self.owner then
		self:stop()
	else
		self:wander()
	end
end

local function keep(owner: string)
	table.insert(owners, owner)
	claimed = #owners
	store.set("owners", owners)
end

function Pup:used(player)
	local held = world.held(player)
	if not self.owner then
		if held and table.find(TREATS, held) and world.take(player, held, 1) then
			self.owner = player.name
			self.follow = true
			keep(player.name)
			self:say("Woof! Woof!")
			sound.play("yip", { at = self })
			self:hop(0.5)
		else
			self:face(player.position)
			self:say("It sniffs your hand. Got a treat?")
		end
		return
	end
	if self.owner ~= player.name then
		self:say("Grrr. It's someone else's pup.")
		return
	end
	if held and table.find(TREATS, held) then
		-- off it goes, the way you're facing it, then back to you
		local away = self.position - player.position
		local len = math.max(0.1, math.sqrt(away.x * away.x + away.z * away.z))
		local dir = vector.create(away.x / len, 0, away.z / len)
		self.fetching = self.position + dir * knobs.fetch
		self.back_to = player.position
		self:walk_to(self.fetching, 5)
		self:say("Arf!")
		sound.play("yip", { at = self })
		return
	end
	self.follow = not self.follow
	if self.follow then
		self:say("Arf! Coming!")
	else
		self:say("Arf. Staying here.")
		self:stop()
	end
	sound.play("yip", { at = self })
end

function Pup:hit(player)
	self.sit = 3
	self.fetching = nil
	self:say("Whimper.")
	sound.play("yip", { at = self, volume = 0.5, pitch = 1.4 })
end

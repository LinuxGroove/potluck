--!strict
-- Pilferlings: sneaky little night thieves with big round eyes and a sack
-- on their backs. Out on the grass at night, away from any light, one
-- creeps up on someone in survival, snatches a few of something they carry
-- (a block, a material or food: never tools, weapons, armor, relics or a
-- Moon bell) and runs off giggling, stopping now and then to look back.
-- Catch it and bop it twice and whoever bopped it gets back everything in
-- its sack, sometimes with beads it stole from someone else (when the
-- Villagers are about) and now and then a silver thimble, a relic for the
-- Curator. If it gets far enough away, or the sun comes up, it's gone with
-- what it took. How much it takes goes by the world's danger
-- (world.danger): none come on Peaceful.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")
local ui = require("@potluck/ui@0.2")

local knobs = tweak {
	how_many = { 1, min = 0, max = 3, label = "How many come after you at night (0 for none)", order = 1 },
	bops = { 4, min = 1, max = 18, label = "Bops to catch one", order = 2 },
	shy = { 5, min = 2, max = 12, label = "How far they keep from a light", order = 3 },
	fur = { "#7a9a6a", label = "Fur color", order = 4 },
}

-- how many come, and how much one snatches at once
local DANGER: { [string]: { many: number, takes: number } } = {
	peaceful = { many = 0, takes = 0 },
	gentle = { many = 1, takes = 1 },
	normal = { many = 1, takes = 3 },
	hard = { many = 2, takes = 6 },
}
local function danger()
	return DANGER[world.danger()] or DANGER.gentle
end

local GROUND: { [string]: boolean } = { Grass = true, Dirt = true, Clover = true, Heather = true }
local LIGHTS: { [string]: boolean } = { Torch = true, Lantern = true, Candle = true, Brazier = true }
local THIMBLE = "Silver thimble"

local DARK = "#3a4a32"
local EYE = "#fffdf0"
local PUPIL = "#120e08"
local SACK = "#8a6a40"

local Pilferling = world.creature {
	name = "Pilferling",
	speed = 2.6,
	count = 0,
	home = "here",
	size = { 0.6, 0.9, 0.6 },
	behaviors = { wander = false },
	body = {
		{ "body", size = { 0.36, 0.34, 0.3 }, at = { 0, 0.34, 0.02 }, color = knobs.fur },
		{ "head", size = { 0.52, 0.44, 0.44 }, at = { 0, 0.72, -0.04 }, color = knobs.fur, head = true },
		{ "ear_left", size = { 0.18, 0.1, 0.06 }, at = { -0.33, 0.84, 0 }, color = knobs.fur, head = true },
		{ "ear_right", size = { 0.18, 0.1, 0.06 }, at = { 0.33, 0.84, 0 }, color = knobs.fur, head = true },
		{ "eye_left", size = { 0.18, 0.2, 0.03 }, at = { -0.12, 0.76, -0.27 }, color = EYE, glow = true, head = true },
		{ "pupil_left", size = { 0.1, 0.12, 0.03 }, at = { -0.11, 0.75, -0.29 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.18, 0.2, 0.03 }, at = { 0.12, 0.76, -0.27 }, color = EYE, glow = true, head = true },
		{ "pupil_right", size = { 0.1, 0.12, 0.03 }, at = { 0.11, 0.75, -0.29 }, color = PUPIL, head = true },
		{ "grin", size = { 0.2, 0.04, 0.03 }, at = { 0, 0.6, -0.27 }, color = DARK, head = true },
		{ "nose", size = { 0.06, 0.05, 0.04 }, at = { 0, 0.67, -0.28 }, color = "#c87a6a", head = true },
		{ "sack", size = { 0.34, 0.36, 0.22 }, at = { 0, 0.46, 0.26 }, color = SACK },
		{ "sack_tie", size = { 0.12, 0.08, 0.1 }, at = { 0, 0.66, 0.3 }, color = "#5a4428" },
		{ "arm_left", size = { 0.08, 0.3, 0.08 }, at = { -0.23, 0.32, -0.04 }, color = DARK, leg = true },
		{ "arm_right", size = { 0.08, 0.3, 0.08 }, at = { 0.23, 0.32, -0.04 }, color = DARK, leg = true },
		{ "leg_left", size = { 0.1, 0.18, 0.12 }, at = { -0.1, 0.09, 0 }, color = DARK, leg = true },
		{ "leg_right", size = { 0.1, 0.18, 0.12 }, at = { 0.1, 0.09, 0 }, color = DARK, leg = true },
		{ "tail", size = { 0.06, 0.06, 0.3 }, at = { 0, 0.22, 0.28 }, color = knobs.fur },
	},
}

local MOST = 10 -- at once in the whole world
local NEAR, FAR = 12, 18 -- how far from a player they turn up
local CHASE = 24 -- they creep after players this close
local AWAY = 40 -- one this far from everyone has got away
local RUN, LOOK = 3, 1.2 -- seconds it runs, then looks back
local UP = vector.create(0, 1, 0)

local where: { [number]: vector } = {}

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function dark(): boolean
	return world.daylight() < 0.15
end

local function outside(at: vector): boolean
	return at.y >= world.top(at.x, at.z) - 0.5
end

local function light_near(at: vector, within: number): vector?
	local lit = world.find_light(at, within)
	if lit then
		return lit
	end
	for _, p in world.players() do
		local held = world.held(p)
		if held and LIGHTS[held] and vector.magnitude(p.position - at) < within then
			return p.position
		end
	end
	return nil
end

local function by_id(id: number?)
	if not id then
		return nil
	end
	for _, q in world.players() do
		if q.id == id then
			return q
		end
	end
	return nil
end

local function tell(player, text: string)
	ui.show(player, "pilfer", text, { at = "bottom" })
	world.after(4, function()
		ui.hide(player, "pilfer")
	end)
end

-- what it may take: blocks, and materials and food that stack
local function stealable(name: string): boolean
	if name == "Moon bell" then
		return false
	end
	local it = world.item(name)
	if it == nil then
		return true
	end
	if it.relic ~= nil then
		return false
	end
	if it.kind ~= nil and it.kind ~= "material" and it.kind ~= "food" then
		return false
	end
	return (it.stack or 1) > 1
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

function Pilferling:spawned()
	self.state = "creep"
	self.look_in = 0
	self.timer = 0
end

local function snatch(self, p): boolean
	local carried = world.pockets(p)
	if not carried then
		return false
	end
	local can = {}
	for name, n in carried do
		if n > 0 and stealable(name) then
			table.insert(can, name)
		end
	end
	if #can == 0 then
		return false
	end
	table.sort(can)
	local name = can[math.floor(world.random(1, #can + 0.999))]
	local n = math.min(carried[name], danger().takes)
	if n < 1 or not world.take(p, name, n) then
		return false
	end
	self.loot = { thing = name, n = n }
	self.victim = p.name
	sound.play("snatch", { at = self, volume = 0.9 })
	tell(p, string.format("A pilferling took %d %s! Catch it.", n, string.lower(name)))
	return true
end

function Pilferling:tick(dt: number)
	where[self.id] = self.position
	local d = danger()
	if d.many == 0 or knobs.how_many < 1 then
		gone(self)
		return
	end
	-- got away, or the sun's up: gone, with whatever it took
	local nearest = world.nearest_player(self.position, AWAY)
	if not nearest or world.daylight() > 0.3 then
		local v = self.victim
		if self.loot and v then
			for _, p in world.players() do
				if p.name == v then
					tell(p, "A pilferling got away with your " .. string.lower(self.loot.thing) .. ".")
				end
			end
		end
		gone(self)
		return
	end
	self.look_in -= dt
	if self.look_in <= 0 then
		self.look_in = world.random(0.4, 0.7)
		self.light = light_near(self.position, knobs.shy)
		if world.random() < 0.08 then
			sound.play("giggle", { at = self, volume = 0.4 })
		end
	end
	if self.state == "creep" then
		local best, best_d = nil, CHASE
		for _, p in world.players() do
			if world.pockets(p) ~= nil and outside(p.position) then
				local dist = vector.magnitude(p.position - self.position)
				if dist < best_d then
					best, best_d = p, dist
				end
			end
		end
		if self.light or not best then
			if self.light then
				local away = self.position - self.light
				self:walk_to(self.position + vector.normalize(vector.create(away.x, 0, away.z) + vector.create(0.01, 0, 0)) * 4, 3)
			else
				self:wander(1)
			end
			return
		end
		if flat(self.position, best.position) < 1.4 and math.abs(self.position.y - best.position.y) < 1.5 then
			self:face(best.position)
			if snatch(self, best) then
				self.state = "run"
				self.from = best.id
				self.timer = RUN
				self:say("Mine!")
			else
				-- nothing to take: off to try someone else later
				self:say("Hmph.")
				self.state = "run"
				self.from = best.id
				self.timer = RUN
			end
			return
		end
		self:walk_to(best.position, 2.6)
		return
	end
	-- running off, looking back now and then
	self.timer -= dt
	local p = by_id(self.from)
	if self.state == "run" then
		if p then
			local away = vector.create(self.position.x - p.position.x, 0, self.position.z - p.position.z)
			local len = math.max(vector.magnitude(away), 0.1)
			self:walk_to(self.position + away / len * 6, 4.4)
		else
			self:wander(3)
		end
		if self.timer <= 0 then
			self.state = "look"
			self.timer = LOOK
			self:stop()
			if p then
				self:face(p.position)
			end
			sound.play("giggle", { at = self, volume = 0.7 })
		end
	elseif self.state == "look" then
		self:stop()
		if self.timer <= 0 then
			self.state = "run"
			self.timer = RUN
		end
	end
end

function Pilferling:hit(player, shot)
	-- quick, but small: any bop counts the same
	self.bopped = (self.bopped or 0) + 1
	if self.bopped < knobs.bops then
		sound.play("giggle", { at = self, volume = 0.8, pitch = 1.4 })
		self:hop(0.5)
		if self.state == "creep" then
			self.state = "run"
			self.from = player.id
			self.timer = RUN
		end
		return
	end
	sound.play("pop", { at = self, pitch = 1.4, caption = "A pilferling is caught" })
	local got = {}
	local loot = self.loot
	if loot then
		local n = world.give(player, loot.thing, loot.n)
		if n > 0 then
			table.insert(got, n .. " " .. string.lower(loot.thing))
		end
	end
	if world.random() < 0.4 and pcall(world.kind, "Beads") then
		local n = world.give(player, "Beads", math.floor(world.random(1, 3.999)))
		if n > 0 then
			table.insert(got, n .. " beads")
		end
	end
	if world.random() < 0.15 and world.give(player, THIMBLE, 1) > 0 then
		table.insert(got, "a silver thimble")
	end
	world.reward(player, 4)
	gone(self)
	if world.pockets(player) ~= nil then
		tell(player, if #got > 0 then "Caught! Its sack had " .. table.concat(got, ", ") .. "." else "Caught! Its sack was empty.")
	end
end

-- somewhere one can turn up: grass in the open, out of the light
local function ground(x: number, z: number): vector?
	local top = world.top(x, z)
	local at = vector.create(math.floor(x) + 0.5, top, math.floor(z) + 0.5)
	if not GROUND[world.block(at)] then
		return nil
	end
	if world.block(at + UP) ~= "Air" and world.block(at + UP) ~= "Tall grass" then
		return nil
	end
	local over = vector.create(at.x, top + 1.02, at.z)
	if light_near(over, knobs.shy + 2) then
		return nil
	end
	return over
end

-- Every few seconds at night, now and then: one comes after a player out on
-- the grass in survival with something to take, away from any light.
world.every(6, function()
	if not dark() then
		return
	end
	local d = danger()
	local want = math.floor(knobs.how_many * d.many + 0.5)
	if want < 1 then
		return
	end
	local live = {}
	for _, id in world.creatures(Pilferling) do
		live[id] = true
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
		-- the Long Dusk has creatures of its own
		if world.place(p.position) == "dusk" then
			continue
		end
		if total >= MOST then
			return
		end
		local carried = world.pockets(p)
		if carried and outside(p.position) and world.random() < 0.5 and not light_near(p.position, knobs.shy) then
			local near = 0
			for _, at in where do
				if vector.magnitude(at - p.position) < CHASE + 4 then
					near += 1
				end
			end
			if near < want then
				for _ = 1, 4 do
					local a = world.random(0, 2 * math.pi)
					local r = world.random(NEAR, FAR)
					local at = ground(p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r)
					if at then
						where[world.spawn(Pilferling, at)] = at
						total += 1
						break
					end
				end
			end
		end
	end
end)

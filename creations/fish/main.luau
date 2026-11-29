--!strict
-- Fish: perch and trout in shallow water (rivers, ponds, the creek and the
-- edge of the sea) and mackerel and flounder out in deep water, swimming
-- about near players (swims, world 0.31). Perch and trout potter about on
-- their own; mackerel swim in shoals that follow their leader; flounder lie
-- on the bottom and only dart off when someone comes close. They shy away
-- from swimmers. A spear (thrown, or jabbed by hand) or an arrow catches
-- one; by hand it just darts off. Each kind is an item too ([items.*]),
-- which the Buckets and fishing creation's rods catch, a furnace or
-- campfire cooks into cooked fish, and Hunger eats raw at a pinch.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	how_many = { 6, min = 0, max = 12, label = "How many swim near you (0 for none)", order = 1 },
	shy = { 3.5, min = 0, max = 8, label = "How close a swimmer comes before they dart off", order = 2 },
}

local UP = vector.create(0, 1, 0)
local EYE, PUPIL = "#f4f2e8", "#141414"

-- a fish's body, facing -z: `long` and `tall` across, its colors, and a
-- stripe of `mark` along it at `mark_y` (nil for none)
local function fish(long: number, tall: number, wide: number, back: string, side: string, belly: string, fin: string, mark: string?): { any }
	local y = tall / 2 + 0.02
	local b: { any } = {
		{ "body", size = { wide, tall * 0.6, long * 0.8 }, at = { 0, y, 0 }, color = side },
		{ "back", size = { wide * 0.8, tall * 0.25, long * 0.7 }, at = { 0, y + tall * 0.38, 0.02 }, color = back },
		{ "belly", size = { wide * 0.8, tall * 0.2, long * 0.62 }, at = { 0, y - tall * 0.36, -0.02 }, color = belly },
		{ "head", size = { wide * 0.9, tall * 0.7, long * 0.22 }, at = { 0, y, -long * 0.48 }, color = side, head = true },
		{ "dorsal", size = { 0.02, tall * 0.3, long * 0.3 }, at = { 0, y + tall * 0.6, 0.02 }, color = fin },
		{ "tail", size = { 0.02, tall * 0.9, long * 0.24 }, at = { 0, y, long * 0.5 }, color = fin, leg = true },
		{ "fin_left", size = { 0.1, 0.02, 0.1 }, at = { -wide * 0.6, y - tall * 0.15, -long * 0.18 }, color = fin, leg = true },
		{ "fin_right", size = { 0.1, 0.02, 0.1 }, at = { wide * 0.6, y - tall * 0.15, -long * 0.18 }, color = fin, leg = true },
	}
	if mark then
		table.insert(b, { "stripe", size = { wide * 1.02, tall * 0.12, long * 0.74 }, at = { 0, y + tall * 0.05, 0 }, color = mark })
	end
	for _, s in { -1, 1 } do
		local n = if s < 0 then "left" else "right"
		table.insert(b, { "eye_" .. n, size = { 0.02, 0.06, 0.06 }, at = { s * wide * 0.47, y + tall * 0.1, -long * 0.52 }, color = EYE, head = true })
		table.insert(b, { "pupil_" .. n, size = { 0.02, 0.035, 0.035 }, at = { s * (wide * 0.47 + 0.01), y + tall * 0.1, -long * 0.53 }, color = PUPIL, head = true })
	end
	return b
end

-- the perch's dark bars
local function barred(b: { any }, long: number, tall: number, wide: number, bar: string): { any }
	for i, z in { -0.2, 0, 0.2 } do
		table.insert(b, { "bar_" .. i, size = { wide * 1.03, tall * 0.55, 0.04 }, at = { 0, tall / 2 + 0.06, z * long }, color = bar })
	end
	return b
end

local Perch = world.creature {
	name = "Perch",
	speed = 1.6,
	count = 0,
	home = "here",
	swims = true,
	size = { 0.3, 0.24, 0.3 },
	behaviors = { wander = false },
	body = barred(fish(0.5, 0.24, 0.12, "#5a6a28", "#b8a848", "#e8dca8", "#e0682a", nil), 0.5, 0.24, 0.12, "#3a4a20"),
}

local Trout = world.creature {
	name = "Trout",
	speed = 1.9,
	count = 0,
	home = "here",
	swims = true,
	size = { 0.3, 0.22, 0.3 },
	behaviors = { wander = false },
	body = fish(0.62, 0.22, 0.12, "#5a7a58", "#c0c4a8", "#ece8dc", "#8a9a70", "#e07a8a"),
}

local Mackerel = world.creature {
	name = "Mackerel",
	speed = 2.4,
	count = 0,
	home = "here",
	swims = true,
	size = { 0.3, 0.2, 0.3 },
	behaviors = { wander = false },
	body = barred(fish(0.52, 0.2, 0.11, "#2a6a7a", "#c8d4d8", "#f0f4f4", "#3a5a6a", nil), 0.52, 0.12, 0.08, "#10283a"),
}

local SAND = "#b09060"
local Flounder = world.creature {
	name = "Flounder",
	speed = 1.4,
	count = 0,
	home = "here",
	swims = true,
	size = { 0.4, 0.2, 0.4 },
	behaviors = { wander = false },
	body = {
		{ "body", size = { 0.44, 0.08, 0.6 }, at = { 0, 0.06, 0 }, color = SAND },
		{ "edge", size = { 0.54, 0.04, 0.44 }, at = { 0, 0.04, 0 }, color = "#c8a878" },
		{ "spot_1", size = { 0.08, 0.02, 0.08 }, at = { 0.1, 0.11, 0.1 }, color = "#6a5030" },
		{ "spot_2", size = { 0.07, 0.02, 0.07 }, at = { -0.12, 0.11, -0.04 }, color = "#6a5030" },
		{ "spot_3", size = { 0.06, 0.02, 0.06 }, at = { 0.05, 0.11, -0.18 }, color = "#6a5030" },
		{ "tail", size = { 0.24, 0.03, 0.14 }, at = { 0, 0.05, 0.36 }, color = "#c8a878", leg = true },
		{ "eye_left", size = { 0.06, 0.06, 0.06 }, at = { -0.06, 0.13, -0.22 }, color = EYE, head = true },
		{ "pupil_left", size = { 0.035, 0.02, 0.035 }, at = { -0.06, 0.165, -0.23 }, color = PUPIL, head = true },
		{ "eye_right", size = { 0.06, 0.06, 0.06 }, at = { 0.04, 0.13, -0.16 }, color = EYE, head = true },
		{ "pupil_right", size = { 0.035, 0.02, 0.035 }, at = { 0.04, 0.165, -0.17 }, color = PUPIL, head = true },
	},
}

type Sort = { kind: any, item: string, deep: boolean, shoal: number }
-- where each lives (deep water or the shallows) and how many swim together
local SORTS: { Sort } = {
	{ kind = Perch, item = "Perch", deep = false, shoal = 1 },
	{ kind = Trout, item = "Trout", deep = false, shoal = 1 },
	{ kind = Mackerel, item = "Mackerel", deep = true, shoal = 4 },
	{ kind = Flounder, item = "Flounder", deep = true, shoal = 1 },
}
local ITEM: { [string]: string } = {}
for _, s in SORTS do
	ITEM[s.kind.name] = s.item
end

local MOST = 48 -- at once, under the 64 a creation may have
local NEAR, FAR = 5, 18 -- how far from a player they turn up
local LONELY = 40 -- and go with nobody this close
local DEEP = 5 -- blocks of water that count as deep
local CATCHES = { spear = true, arrow = true }

local where: { [number]: vector } = {}
-- a shoal's fish and the leader each is to follow, for its `spawned`
local joining: { [number]: number } = {}

local function water(at: vector): boolean
	return world.block(at) == "Water"
end

local function gone(self)
	where[self.id] = nil
	self:remove()
end

-- the water's floor and how deep it is at (x, z), looking down from `y`,
-- or nil where there's no water there
local function column(x: number, z: number): (number?, number)
	local top = world.top(x, z)
	if not water(vector.create(x, top + 1, z)) then
		return nil, 0
	end
	local depth = 0
	while depth < 12 and water(vector.create(x, top + 1 + depth, z)) do
		depth += 1
	end
	return top + 1, depth
end

-- somewhere in the water for one to swim to, near `at` (nil if there's none)
local function swim_spot(at: vector, far: number): vector?
	for _ = 1, 3 do
		local a = world.random(0, 2 * math.pi)
		local p = at + vector.create(math.cos(a) * far, world.random(-1, 1), math.sin(a) * far)
		if water(p) then
			return vector.create(p.x, math.floor(p.y) + 0.3, p.z)
		end
	end
	return nil
end

local function swimmers_near(pos: vector, within: number)
	local best, best_d = nil, within
	for _, p in world.players() do
		local d = vector.magnitude(p.position + UP * 0.8 - pos)
		if d < best_d and (water(p.position) or water(p.position + UP)) then
			best, best_d = p, d
		end
	end
	return best
end

local function dart(self, from: vector)
	local away = self.position - from
	away = vector.create(away.x, away.y * 0.3, away.z)
	local len = vector.magnitude(away)
	if len < 0.1 then
		away = vector.create(1, 0, 0)
	else
		away = away / len
	end
	local spot = self.position + away * 5
	if water(spot) then
		self:walk_to(spot, self.fast or 4)
	else
		local other = swim_spot(self.position, 3)
		if other then
			self:walk_to(other, self.fast or 4)
		end
	end
	self.busy = 1.5
end

local function spawned(self)
	self.think = world.random(0, 1)
	self.dry = 0
	self.fast = 4.5
	local lead = joining[self.id]
	if lead then
		joining[self.id] = nil
		self.leader = lead
		self.off_x, self.off_y, self.off_z = world.random(-1, 1), world.random(-0.4, 0.4), world.random(-1, 1)
	end
end
Perch.spawned = spawned
Trout.spawned = spawned
Mackerel.spawned = spawned
Flounder.spawned = spawned

-- out of the water: it flops about, and slips away soon after
local function stranded(self, dt: number): boolean
	if water(self.position + UP * 0.1) then
		self.dry = 0
		return false
	end
	self.dry += dt
	if self:on_ground() and world.random() < dt * 1.5 then
		self:hop(0.35)
	end
	if self.dry > 6 then
		gone(self)
	end
	return true
end

local function tick(self, dt: number)
	where[self.id] = self.position
	if knobs.how_many < 1 then
		gone(self)
		return
	end
	if stranded(self, dt) then
		return
	end
	self.busy = math.max(0, (self.busy or 0) - dt)
	self.think -= dt
	if self.think > 0 then
		return
	end
	self.think = world.random(0.4, 0.8)
	if not world.nearest_player(self.position, LONELY) then
		gone(self)
		return
	end
	local p = if knobs.shy > 0 then swimmers_near(self.position, knobs.shy) else nil
	if p then
		dart(self, p.position + UP * 0.8)
		return
	end
	if self.busy > 0 then
		return
	end
	if self.kind == "Flounder" then
		-- lies on the bottom, shuffling now and then
		self:stop()
		self:climb(-0.6)
		if world.random() < 0.08 then
			local spot = swim_spot(self.position, 2)
			if spot then
				self:walk_to(vector.create(spot.x, self.position.y, spot.z), 0.8)
				self.busy = 2
			end
		end
	elseif self.leader then
		-- a shoal follows its leader, each a little to one side
		local at = where[self.leader]
		if at then
			local spot = at + vector.create(self.off_x or 0.6, self.off_y or 0, self.off_z or 0.6)
			if water(spot) and vector.magnitude(spot - self.position) > 0.6 then
				self:walk_to(spot, 2.6)
			end
		else
			self.leader = nil
		end
	else
		self:wander(if self.kind == "Mackerel" then 2.2 else 1.4)
	end
end
Perch.tick = tick
Trout.tick = tick
Mackerel.tick = tick
Flounder.tick = tick

-- a spear or an arrow catches it; anything else and it darts off
local function hit(self, player, shot)
	local held = world.held(player)
	local caught = if shot then CATCHES[shot.look] == true else held == "Spear"
	if not caught then
		dart(self, player.position + UP)
		sound.play("splash", { at = self, volume = 0.4, pitch = 1.4 })
		return
	end
	local item = ITEM[self.kind]
	if item and world.give(player, item, 1) > 0 then
		world.reward(player, 1)
		sound.play("splash", { at = self, volume = 0.6 })
	end
	gone(self)
end
Perch.hit = hit
Trout.hit = hit
Mackerel.hit = hit
Flounder.hit = hit

-- Every few seconds: more near each player who's by water, with fewer near
-- them than the knob says: the shallows' fish or the deep's, by how deep
-- the water is where they'd come.
world.every(2.5, function()
	local want = math.floor(knobs.how_many)
	if want < 1 then
		return
	end
	local live = {}
	for _, id in world.creatures() do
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
		local near = 0
		for _, at in where do
			if vector.magnitude(at - p.position) < FAR + 6 then
				near += 1
			end
		end
		if total >= MOST or near >= want then
			continue
		end
		for _ = 1, 3 do
			local a = world.random(0, 2 * math.pi)
			local r = world.random(NEAR, FAR)
			local x, z = math.floor(p.position.x + math.cos(a) * r) + 0.5, math.floor(p.position.z + math.sin(a) * r) + 0.5
			local floor, depth = column(x, z)
			if floor and depth >= 2 then
				local deep = depth >= DEEP
				local choices = {}
				for _, s in SORTS do
					if s.deep == deep then
						table.insert(choices, s)
					end
				end
				local s = choices[math.floor(world.random(1, #choices + 0.999))]
				local n = math.min(s.shoal, MOST - total)
				local leader: number? = nil
				for i = 1, n do
					local y = if s.kind == Flounder then floor + 0.05 else floor + world.random(0.3, depth - 0.8)
					local at = vector.create(x + world.random(-0.8, 0.8), y, z + world.random(-0.8, 0.8))
					if water(at) then
						local id = world.spawn(s.kind, at)
						where[id] = at
						total += 1
						if leader then
							joining[id] = leader
						else
							leader = id
						end
					end
				end
				break
			end
		end
	end
end)

--!strict
-- Boats: one for every wood, made at a workbench from five planks. Use a
-- boat on water to set it afloat (floats, world 0.35: it rides the top of
-- the water, calm and level, never bobbing), Interact to climb in and steer
-- with your movement. Bop an empty boat to pick it back up (a boat with
-- someone in it stays put). Every boat is kept with the world, so the
-- boats you leave moored are still there after a restart.

local world = require("@potluck/world@0.35")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	speed = { 3.4, min = 1.5, max = 7, label = "How fast a boat goes with a rider", order = 1 },
	most = { 24, min = 1, max = 64, label = "Most boats in the world", order = 2 },
}

-- each wood: its boat's planks and trim
local WOODS = {
	{ "Oak", "#b8905a", "#7a5a30" },
	{ "Birch", "#d8caa0", "#9a8a62" },
	{ "Pine", "#a07848", "#6a4c28" },
	{ "Maple", "#c8844a", "#8a5430" },
	{ "Willow", "#b8b078", "#7a7448" },
	{ "Palm", "#d4b27a", "#9a7c4a" },
	{ "Redwood", "#a8503a", "#6e2e20" },
	{ "Mahogany", "#8a3e2a", "#541e14" },
	{ "Cypress", "#9a8a6a", "#5e5238" },
	{ "Plum", "#9a5a6e", "#5e3040" },
	{ "Duskwood", "#6a5a8a", "#3a2e54" },
}

-- a boat faces -z: floor, two sides, a pointed bow, a stern and a bench
local function hull(plank: string, trim: string): { any }
	return {
		{ "floor", size = { 0.8, 0.08, 1.5 }, at = { 0, 0.14, 0 }, color = trim },
		{ "side_left", size = { 0.1, 0.45, 1.7 }, at = { -0.45, 0.4, 0 }, color = plank },
		{ "side_right", size = { 0.1, 0.45, 1.7 }, at = { 0.45, 0.4, 0 }, color = plank },
		{ "bow", size = { 0.6, 0.42, 0.1 }, at = { 0, 0.4, -0.88 }, color = plank },
		{ "bow_tip", size = { 0.3, 0.34, 0.14 }, at = { 0, 0.45, -1.0 }, color = trim },
		{ "stern", size = { 0.8, 0.4, 0.1 }, at = { 0, 0.38, 0.85 }, color = plank },
		{ "bench", size = { 0.8, 0.06, 0.2 }, at = { 0, 0.46, 0.35 }, color = trim },
		{ "rim_left", size = { 0.14, 0.05, 1.7 }, at = { -0.45, 0.65, 0 }, color = trim },
		{ "rim_right", size = { 0.14, 0.05, 1.7 }, at = { 0.45, 0.65, 0 }, color = trim },
	}
end

local kinds: { [string]: any } = {} -- by the wood's name
local wood_of: { [string]: string } = {} -- a kind's name to its wood
for _, w in WOODS do
	local name = w[1] .. " boat"
	kinds[w[1]] = world.creature {
		name = name,
		speed = knobs.speed,
		count = 0,
		home = "here",
		floats = true,
		rideable = true,
		seat = 0.3,
		size = { 1.0, 0.6, 1.0 },
		behaviors = { wander = false },
		body = hull(w[2], w[3]),
	}
	wood_of[name] = w[1]
end

-- ---- boats are kept with the world ----

type Kept = { wood: string, x: number, y: number, z: number }
local saved: { Kept } = store.get("boats") or {}
local where: { [number]: Kept } = {}
local dirty = false

local function save()
	local list = {}
	for _, k in where do
		table.insert(list, k)
	end
	store.set("boats", list)
	dirty = false
end

local function note(self, wood: string)
	local at = self.position
	local k = where[self.id]
	if not k then
		where[self.id] = { wood = wood, x = at.x, y = at.y, z = at.z }
		dirty = true
	elseif math.abs(k.x - at.x) + math.abs(k.z - at.z) > 0.4 then
		k.x, k.y, k.z = at.x, at.y, at.z
		dirty = true
	end
end

local function total(): number
	local n = 0
	for _, k in kinds do
		n += #world.creatures(k)
	end
	return n
end

for wood, kind in kinds do
	function kind:tick(dt: number)
		note(self, wood)
	end

	-- bop an empty boat to take it home with you
	function kind:hit(player)
		if self.rider then
			return
		end
		if world.give(player, wood .. " boat", 1) == 0 then
			self:say("Your pockets are full.")
			return
		end
		where[self.id] = nil
		dirty = true
		sound.play("thud", { at = self, volume = 0.5, caption = "A boat's lifted out" })
		self:remove()
	end

	function kind:ridden(player)
		sound.play("splash", { at = self, volume = 0.4, pitch = 0.8 })
	end
end

-- the top water block above a spot, or nil
local function surface(at: vector): vector?
	local x, z = math.floor(at.x), math.floor(at.z)
	local y = math.floor(at.y)
	if world.block(vector.create(x, y, z)) ~= "Water" then
		return nil
	end
	for _ = 1, 40 do
		if world.block(vector.create(x, y + 1, z)) ~= "Water" then
			break
		end
		y += 1
	end
	-- room above for the boat
	if world.block(vector.create(x, y + 1, z)) ~= "Air" then
		return nil
	end
	return vector.create(x + 0.5, y + 1 - 0.36, z + 0.5)
end

world.on("block_used", function(player, at: vector, block: string)
	if block ~= "Water" then
		return
	end
	local held = world.held(player)
	local wood = if held then string.match(held, "^(%a+) boat$") else nil
	if not held or not wood or not kinds[wood] then
		return
	end
	local spot = surface(at)
	if not spot or total() >= math.floor(knobs.most) then
		return
	end
	if not world.take(player, held, 1) then
		return
	end
	local ok = pcall(world.spawn, kinds[wood], spot)
	if not ok then
		world.give(player, held, 1)
		return
	end
	sound.play("splash", { at = spot, volume = 0.6, caption = "A boat's set afloat" })
end)

-- a reload or a restart: the world's boats are put back where they were
world.after(0.1, function()
	if total() == 0 then
		for _, k in saved do
			if kinds[k.wood] then
				pcall(world.spawn, kinds[k.wood], vector.create(k.x, k.y, k.z))
			end
		end
	end
end)

world.every(3, function()
	if dirty then
		save()
	end
end)

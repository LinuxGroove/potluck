--!strict
-- The Hush's own tests: `potluck-server --test=hush`.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.33")

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function pos(p): vector
	for _, q in world.players() do
		if q.id == p.id then
			return q.position
		end
	end
	error("no such player")
end

-- a flat, dry stretch in the Long Night for the court to open on
local function night(): vector
	for x = 26200, 29000, 211 do
		for z = 140, 4000, 173 do
			local at = v(x + 0.5, 0, z + 0.5)
			if world.biome(at) == "long_night" then
				local top = world.top(at.x, at.z)
				if world.block(v(at.x, top, at.z)) ~= "Ice" and top > 20 then
					return v(at.x, top + 1.02, at.z)
				end
			end
		end
	end
	error("no Long Night found")
end

local function kind(name: string): { number }
	return world.creatures(test.kind(name))
end

-- find_block sees 16 round a point: look over a grid round the player
local function seek(at: vector, name: string): vector?
	for dx = -48, 48, 24 do
		for dz = -48, 48, 24 do
			test.wait(0)
			for dy = -16, 16, 16 do
				local found = world.find_block(at + v(dx, dy, dz), 16, name)
				if found then
					return found
				end
			end
		end
	end
	return nil
end

-- waits for a court to open near a player, and finds its altar
local function court(p): vector
	for _ = 1, 60 do
		test.wait(1)
		local altar = seek(pos(p), "Still altar")
		if altar then
			test.wait(2)
			return altar
		end
	end
	error("no court opened")
end

test.case("a court opens in the Long Night, and a chime at its altar wakes the Hush", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Star chime"] = 1 } })
	test.move(p, night())
	local altar = court(p)
	test.same(world.block(altar - v(0, 1, 0)), "Duskstone bricks", "a duskstone floor")
	test.check(world.find_block(altar, 12, "Starglass") ~= nil, "star crystals in it")
	test.check(world.find_block(altar, 12, "Nightglass") ~= nil, "spires round it")
	test.move(p, altar + v(0, 0, 6))
	test.wait(3)
	test.same(#kind("The Hush (still)"), 1, "it sleeps")
	test.hold(p, "Star chime")
	test.use_block(p, altar)
	test.wait(2)
	test.same(#kind("The Hush"), 1, "the chime wakes it")
	test.check(world.has(p, "Star chime") == 0, "the chime is used up")
end)

test.case("starlight shields it until the crystals are broken, and Peaceful leaves it asleep", function()
	test.danger("normal")
	local p = test.player("Ada", { survival = true, carrying = { ["Star chime"] = 1, ["Iron pickaxe"] = 1, ["Iron sword"] = 1 } })
	test.move(p, night())
	local altar = court(p)
	test.move(p, altar + v(0, 0, 6))
	test.wait(2)
	test.hold(p, "Star chime")
	test.use_block(p, altar)
	test.wait(2)
	local id = kind("The Hush")[1]
	test.check(id ~= nil, "awake")
	local h = test.creature(id)
	if not h then
		return
	end
	test.hold(p, "Iron sword")
	test.move(p, h.position + v(0, 0, 2))
	local before = h.health
	test.hit(p, h)
	h = test.creature(id)
	test.check(h ~= nil, "still there")
	if not h then
		return
	end
	local shielded = before - h.health
	test.check(shielded > 0 and shielded <= 1.5, "a shielded blow counts a quarter")
	-- break the four crystals
	test.hold(p, "Iron pickaxe")
	for _, d in { v(4, 0, 4), v(-4, 0, 4), v(4, 0, -4), v(-4, 0, -4) } do
		test.move(p, altar + d + v(1, 0, 1))
		test.dig(p, altar + d)
	end
	test.hold(p, "Iron sword")
	h = test.creature(id)
	if not h then
		return
	end
	test.move(p, h.position + v(0, 0, 2))
	test.wait(1)
	h = test.creature(id)
	if not h then
		return
	end
	local mid = h.health
	test.hit(p, h)
	h = test.creature(id)
	if h then
		test.check(mid - h.health >= 3, "an open blow counts in full")
	end
	test.danger("peaceful")
	test.wait(3)
	test.same(#kind("The Hush"), 0, "none on Peaceful")
end)

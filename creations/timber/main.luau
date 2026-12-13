--!strict
-- Timber: break a log and the logs of the tree above it fall. They all
-- topple the same way (a random one of four), landing in a line from the
-- stump, and each one lands as a log block on the ground, so there are
-- logs to pick up. A player standing where a log lands is hurt, once.

local world = require("@potluck/world@0.28")
local tweak = require("@potluck/tweak")

local knobs = tweak {
	most = { 48, min = 1, max = 120, label = "Most logs that fall at once", order = 1 },
	hurt = { 3, min = 0, max = 10, label = "Health a falling log takes", order = 2 },
}

local SIDES = { vector.create(1, 0, 0), vector.create(-1, 0, 0), vector.create(0, 0, 1), vector.create(0, 0, -1) }

local function is_log(name: string): boolean
	return string.find(string.lower(name), " log", 1, true) ~= nil
end

local function key(v: vector): string
	return v.x .. "," .. v.y .. "," .. v.z
end

-- every log joined to the one above `at`, going up and out (branches
-- count), nearest first
local function logs_above(at: vector): { vector }
	local found: { vector } = {}
	local seen: { [string]: boolean } = {}
	local queue = { at + vector.create(0, 1, 0) }
	seen[key(queue[1])] = true
	local i = 1
	while i <= #queue and #found < knobs.most do
		local v = queue[i]
		i += 1
		if is_log(world.block(v)) then
			table.insert(found, v)
			for dx = -1, 1 do
				for dz = -1, 1 do
					for dy = 0, 1 do
						local n = v + vector.create(dx, dy, dz)
						if not seen[key(n)] then
							seen[key(n)] = true
							table.insert(queue, n)
						end
					end
				end
			end
		end
	end
	return found
end

-- where a log that fell h blocks from the stump comes to rest
local function landing(stump: vector, side: vector, h: number): vector?
	local x, z = stump.x + side.x * h, stump.z + side.z * h
	local y = stump.y
	for _ = 0, 3 do
		if world.block(vector.create(x, y, z)) == "Air" then
			break
		end
		y += 1
	end
	if world.block(vector.create(x, y, z)) ~= "Air" then
		return nil
	end
	for _ = 1, 40 do
		if world.block(vector.create(x, y - 1, z)) ~= "Air" then
			break
		end
		y -= 1
	end
	return vector.create(x, y, z)
end

world.on("block_broken", function(player, at: vector, block: string)
	if not is_log(block) then
		return
	end
	local logs = logs_above(at)
	if #logs == 0 then
		return
	end
	local side = SIDES[math.floor(world.random(1, 4.999))]
	local hit: { [number]: boolean } = {}
	for _, v in logs do
		local name = world.block(v)
		world.set_block(v, "Air")
		local h = math.max(1, math.floor(v.y - at.y))
		world.after(0.12 * h, function()
			local to = landing(at, side, h)
			if not to then
				world.give(player, name, 1)
				return
			end
			world.set_block(to, name)
			for _, p in world.players() do
				local d = p.position - (to + vector.create(0.5, 0, 0.5))
				if not hit[p.id] and math.abs(d.x) < 1.3 and math.abs(d.z) < 1.3 and math.abs(d.y) < 2.5 then
					hit[p.id] = true
					world.hurt(p, knobs.hurt)
				end
			end
		end)
	end
end)

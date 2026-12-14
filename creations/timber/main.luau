--!strict
-- Timber: break a log and the logs of the tree above it fall, together as
-- one trunk that you can watch topple (a random one of four ways). Where it
-- lands the logs lie as log blocks on the ground, so there are logs to
-- break and pick up. A player it lands on is hurt, once.

local world = require("@potluck/world@0.43")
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

world.on("block_broken", function(player, at: vector, block: string)
	if not is_log(block) then
		return
	end
	local logs = logs_above(at)
	if #logs == 0 then
		return
	end
	local side = SIDES[math.floor(world.random(1, 4.999))]
	-- the logs come out of the world and fall together as one thing; where
	-- it lands they lie as logs, and whoever it lands on is hurt, once
	world.fell(at, side, logs, knobs.hurt)
end)

local test = require("@potluck/test@0.15")
local world = require("@potluck/world@0.44")

local C = vector.create(192, 70, -560)
local LOBBY = C + vector.create(0, 40, 0)

local function lane_x(i: number): number
	return C.x + math.floor((i - 4.5) * 11)
end

local function goal(i: number): vector
	return vector.create(lane_x(i), C.y + 1, C.z - 16)
end

-- the lane a player may build in (the test harness doesn't follow
-- world.send, so this asks by building), leaving a block there
local function lane_of(p): number?
	for i = 1, 8 do
		if test.place(p, vector.create(lane_x(i), C.y + 1, C.z + 10), "Stone") ~= false then
			return i
		end
	end
	return nil
end

-- the map is built a lane a tick from the first tick
local function ready()
	for _ = 1, 60 do
		if world.block(LOBBY) == "Smooth stone" and world.block(goal(8) - vector.create(0, 1, 0)) == "Goal plate" then
			return
		end
		test.wait(0.5)
	end
end

local function two()
	local a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0), survival = true })
	local b = test.player("Bo", { at = LOBBY + vector.create(2, 1, 0), survival = true })
	return a, b
end

test.case("the lanes and the waiting room are built", function()
	ready()
	local _a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0) })
	test.wait(1)
	test.same(world.block(goal(1) - vector.create(0, 1, 0)), "Goal plate", "lane 1's goal")
	test.same(world.block(vector.create(lane_x(1), C.y, C.z)), "Grass", "the floor to build on")
	test.same(world.block(vector.create(lane_x(1), C.y, C.z + 17)), "Smooth stone", "the start pad")
	test.same(world.block(vector.create(lane_x(1) - 5, C.y + 3, C.z)), "Glass", "the lane's wall")
	test.same(world.block(LOBBY), "Smooth stone", "the waiting room's floor")
end)

test.case("everyone builds only in their own lane", function()
	ready()
	local a, b = two()
	test.wait(33)
	local la, lb = lane_of(a), lane_of(b)
	test.check(la ~= nil and lb ~= nil and la ~= lb, "a lane each")
	local ok = 0
	for i = 1, 8 do
		if test.place(a, vector.create(lane_x(i), C.y + 1, C.z), "Stone") ~= false then
			ok += 1
		end
	end
	test.same(ok, 1, "Ada builds only in her own lane")
	test.check(test.place(a, vector.create(lane_x(1), C.y, C.z - 16), "Stone") == false, "nor on a goal")
end)

test.case("when only one course is proven, its builder wins outright", function()
	ready()
	local a, _b = two()
	test.wait(33)
	local la = lane_of(a) or 1
	test.wait(152)
	test.wait(2)
	-- Ada finishes her own lane; Bo doesn't
	test.move(a, goal(la))
	test.wait(1)
	test.check(string.find(test.shown(a, "note") or "", "Proven", 1, true) ~= nil, "Ada's lane is proven")
	test.wait(60)
	test.wait(2)
	local line = test.shown(a, "line2") or ""
	test.check(string.find(line, "Ada wins", 1, true) ~= nil, "Ada wins with no race: " .. line)
end)

test.case("prove your own course, then race the others: spikes, crumble blocks and a winner", function()
	ready()
	local a, b = two()
	test.wait(33)
	local la, lb = lane_of(a) or 1, lane_of(b) or 2
	test.wait(152)
	test.check(string.find(test.shown(a, "line3") or "", "Prove", 1, true) ~= nil, "proving: " .. tostring(test.shown(a, "line3")))
	test.wait(2)
	-- both finish their own lanes, so the race starts at once
	test.move(a, goal(la))
	test.move(b, goal(lb))
	test.wait(1)
	test.check(string.find(test.shown(a, "note") or "", "Proven", 1, true) ~= nil, "Ada's lane is proven")
	test.check(string.find(test.shown(b, "note") or "", "Proven", 1, true) ~= nil, "Bo's lane is proven")
	-- one leg: Bo runs Ada's lane, Ada runs Bo's and doesn't finish it
	test.wait(2)
	local boings = test.heard("boing")
	local spike = vector.create(lane_x(la), C.y + 1, C.z + 4)
	world.set_block(spike, "Spike trap")
	test.move(b, spike + vector.create(0.5, 1, 0.5))
	test.wait(0.5)
	test.check(test.heard("boing") > boings, "the spikes sent Bo back to the start")
	-- they spring up when stepped on, then sink back
	local sprang = false
	for _ = 1, 25 do
		if world.block(spike) == "Sprung spike trap" then
			sprang = true
			break
		end
		test.wait(0.1)
	end
	test.check(sprang, "the spikes sprang up")
	test.move(b, spike + vector.create(0.5, 1, 3.5))
	test.wait(1)
	test.same(world.block(spike), "Spike trap", "and sank back")
	test.wait(2)
	local crumble = vector.create(lane_x(la), C.y + 1, C.z)
	world.set_block(crumble, "Crumble block")
	test.move(b, crumble + vector.create(0.5, 1, 0.5))
	test.wait(1.2)
	test.same(world.block(crumble), "Air", "the crumble block fell away")
	test.move(b, crumble + vector.create(0.5, 0, 3.5))
	test.wait(4.5)
	test.same(world.block(crumble), "Crumble block", "and came back")
	test.move(b, goal(la))
	test.wait(1)
	test.check(string.find(test.shown(b, "note") or "", "Finished", 1, true) ~= nil, "Bo finished: " .. tostring(test.shown(b, "note")))
	-- the leg runs out with Ada still on Bo's lane
	local line = ""
	for _ = 1, 140 do
		test.wait(0.5)
		line = test.shown(a, "line2") or ""
		if string.find(line, "wins", 1, true) ~= nil then
			break
		end
	end
	test.check(string.find(line, "Bo wins", 1, true) ~= nil, "Bo wins: " .. line)
end)

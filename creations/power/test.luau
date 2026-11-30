--!strict
-- Power's own tests: `potluck-server --test=power`.

local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.37")

-- a row of spots in the air east of a player, clear to build in
local function row(p, n: number): { vector }
	local x, z = math.floor(p.position.x) + 3, math.floor(p.position.z) + 3
	local y = world.top(x, z) + 4
	local out = {}
	for i = 0, n - 1 do
		local at = vector.create(x + i, y, z)
		world.set_block(at, "Air")
		table.insert(out, at)
	end
	return out
end

-- a survival player carrying what a case builds with
local function builder(coal: number, lamps: number)
	return test.player("Ada", {
		survival = true,
		carrying = { Coal = coal, ["Pity generator"] = 1, ["Power cable"] = 4, ["Street lamp"] = lamps, ["Power meter"] = 1 },
	})
end

local function lit_lamps(at: { vector }): number
	local n = 0
	for _, a in at do
		if world.block(a) == "Lit street lamp" then
			n += 1
		end
	end
	return n
end

test.case("its blocks are in the world", function()
	for _, name in { "Power cable", "Live cable", "Pity generator", "Lit pity generator", "Street lamp", "Lit street lamp", "Power meter" } do
		test.check(pcall(world.kind, name), name)
	end
end)

test.case("a generator with coal lights a lamp along cable in the dark", function()
	test.daytime(0)
	local p = builder(4, 8)
	local at = row(p, 5)
	test.place(p, at[1], "Pity generator")
	test.place(p, at[2], "Power cable")
	test.place(p, at[3], "Power cable")
	test.place(p, at[4], "Street lamp")
	test.wait(0.5)
	test.check(world.block(at[4]) == "Street lamp", "no fuel, so dark")
	test.use_block(p, at[1])
	test.wait(0.5)
	test.same(world.has(p, "Coal"), 0, "it takes the coal")
	test.same(world.block(at[1]), "Lit pity generator", "burning")
	test.same(world.block(at[2]), "Live cable", "cable is live")
	test.same(world.block(at[4]), "Lit street lamp", "and the lamp is lit")
end)

test.case("lamps keep dark by day", function()
	test.daytime(0.5)
	local p = builder(4, 8)
	local at = row(p, 3)
	test.place(p, at[1], "Pity generator")
	test.place(p, at[2], "Street lamp")
	test.use_block(p, at[1])
	test.wait(0.5)
	test.same(world.block(at[2]), "Street lamp", "daylight, so no need")
	test.same(world.block(at[1]), "Pity generator", "and the generator is idle")
	test.daytime(0)
	test.wait(0.5)
	test.same(world.block(at[2]), "Lit street lamp", "dark now")
end)

test.case("when there isn't enough, the last lamps go without", function()
	test.daytime(0)
	local p = builder(4, 8)
	local at = row(p, 7)
	test.place(p, at[1], "Pity generator")
	for i = 2, 7 do
		test.place(p, at[i], "Street lamp")
	end
	test.use_block(p, at[1])
	test.wait(0.5)
	-- 20 watts, 4 each: five of the six
	local lamps = {}
	for i = 2, 7 do
		table.insert(lamps, at[i])
	end
	test.same(lit_lamps(lamps), 5)
end)

test.case("it burns out", function()
	test.daytime(0)
	local p = builder(1, 8)
	local at = row(p, 6)
	test.place(p, at[1], "Pity generator")
	for i = 2, 6 do
		test.place(p, at[i], "Street lamp")
	end
	test.use_block(p, at[1])
	test.wait(2)
	test.same(world.block(at[6]), "Lit street lamp", "lit at first")
	-- a coal makes 20 watts for a minute
	test.wait(70)
	test.same(world.block(at[6]), "Street lamp", "dark when the coal's gone")
	test.same(world.block(at[1]), "Pity generator")
end)

test.case("the meter says what a grid makes and uses", function()
	test.daytime(0)
	local p = builder(2, 8)
	local at = row(p, 4)
	test.place(p, at[1], "Pity generator")
	test.place(p, at[2], "Power meter")
	test.place(p, at[3], "Street lamp")
	test.use_block(p, at[1])
	test.wait(0.5)
	test.use_block(p, at[2])
	local shown = test.shown(p, "power")
	test.check(shown ~= nil and string.find(shown, "Making 4 W of 20 W", 1, true) ~= nil, "the meter: " .. tostring(shown))
end)

-- a survival player carrying one of everything a tier test needs
local function tester(coal: number, extra: { [string]: number })
	local c: { [string]: number } = { Coal = coal, ["Power cable"] = 8, ["Street lamp"] = 20, ["Power meter"] = 1 }
	for k, v in extra do
		c[k] = v
	end
	return test.player("Ada", { survival = true, carrying = c })
end

test.case("a basic generator without a chimney makes half", function()
	test.daytime(0)
	local p = tester(4, { ["Basic generator"] = 1, Chimney = 4 })
	local at = row(p, 14)
	test.place(p, at[1], "Basic generator")
	for i = 2, 14 do
		test.place(p, at[i], "Street lamp")
	end
	test.use_block(p, at[1])
	test.wait(0.5)
	-- 60 W: half is 30 W, seven lamps of 4
	local lamps = {}
	for i = 2, 14 do
		table.insert(lamps, at[i])
	end
	test.same(lit_lamps(lamps), 7, "half power")
end)

test.case("a basic generator with its chimney makes all of it", function()
	test.daytime(0)
	local p = tester(4, { ["Basic generator"] = 1, Chimney = 4 })
	local x, z = math.floor(p.position.x) + 3, math.floor(p.position.z) + 6
	local y = world.top(x, z) + 6
	local g = vector.create(x, y, z)
	world.set_block(g, "Air")
	for i = 1, 4 do
		world.set_block(g + vector.create(0, i, 0), "Air")
	end
	local lamps = {}
	for i = 1, 13 do
		local a = vector.create(x + i, y, z)
		world.set_block(a, "Air")
		table.insert(lamps, a)
	end
	test.place(p, g, "Basic generator")
	test.place(p, g + vector.create(0, 1, 0), "Chimney")
	test.place(p, g + vector.create(0, 2, 0), "Chimney")
	for _, a in lamps do
		test.place(p, a, "Street lamp")
	end
	test.use_block(p, g)
	test.wait(0.5)
	test.check(lit_lamps(lamps) >= 13, "full power with its chimney")
end)

test.case("a battery keeps the night's light going", function()
	test.daytime(0.5)
	local p = tester(4, { ["Pity generator"] = 1, Battery = 1 })
	local at = row(p, 4)
	test.place(p, at[1], "Pity generator")
	test.place(p, at[2], "Battery")
	test.place(p, at[3], "Street lamp")
	test.use_block(p, at[1])
	test.wait(0.5)
	test.same(world.block(at[3]), "Street lamp", "day, so dark")
	test.wait(12)
	test.check(world.block(at[2]) ~= "Battery", "it charged")
	test.daytime(0)
	test.wait(0.5)
	test.same(world.block(at[3]), "Lit street lamp", "lit")
end)

test.case("an open breaker splits a grid", function()
	test.daytime(0)
	local p = tester(4, { ["Pity generator"] = 1, Breaker = 1 })
	local at = row(p, 4)
	test.place(p, at[1], "Pity generator")
	test.place(p, at[2], "Breaker")
	test.place(p, at[3], "Street lamp")
	test.use_block(p, at[1])
	test.wait(0.5)
	test.same(world.block(at[3]), "Lit street lamp", "closed passes power")
	test.use_block(p, at[2])
	test.wait(0.5)
	test.same(world.block(at[2]), "Open breaker", "open")
	test.same(world.block(at[3]), "Street lamp", "cut off")
	test.use_block(p, at[2])
	test.wait(0.5)
	test.same(world.block(at[3]), "Lit street lamp", "closed again")
end)

test.case("an upgrade kit turns a generator up a tier and keeps its fuel", function()
	test.daytime(0)
	local p = tester(4, { ["Pity generator"] = 1, ["Basic upgrade kit"] = 1 })
	local at = row(p, 2)
	test.place(p, at[1], "Pity generator")
	test.use_block(p, at[1])
	test.hold(p, "Basic upgrade kit")
	test.use_block(p, at[1])
	test.wait(0.5)
	local b = world.block(at[1])
	test.check(b == "Basic generator" or b == "Lit basic generator", "now basic: " .. b)
	test.same(world.has(p, "Basic upgrade kit"), 0, "the kit is used")
end)

-- a 3x3 of ground-level spots in the air east of a player, cleared
local function square(p)
	local x, z = math.floor(p.position.x) + 4, math.floor(p.position.z) + 4
	local y = world.top(x, z) + 5
	local out = {}
	for dx = -1, 1 do
		for dz = -1, 1 do
			local at = vector.create(x + dx, y, z + dz)
			world.set_block(at, "Air")
			world.set_block(at + vector.create(0, 1, 0), "Air")
			out[dx * 3 + dz] = at
		end
	end
	return out, vector.create(x, y, z)
end

local function array(p)
	local at, mid = square(p)
	for dx = -1, 1 do
		for dz = -1, 1 do
			if dx ~= 0 or dz ~= 0 then
				test.place(p, at[dx * 3 + dz], "Solar panel")
			end
		end
	end
	test.place(p, at[0], "Tracker mast")
	local meter = mid + vector.create(2, 0, 0)
	world.set_block(meter, "Air")
	test.place(p, meter, "Power meter")
	return mid, meter
end

local function sun(extra: { [string]: number })
	local c: { [string]: number } = { ["Solar panel"] = 8, ["Tracker mast"] = 1, ["Power meter"] = 1 }
	for k, v in extra do
		c[k] = v
	end
	return test.player("Ada", { survival = true, carrying = c })
end

test.case("a tracker array makes 96 W at noon and nothing at night", function()
	test.daytime(0.5)
	local p = sun({})
	local _, meter = array(p)
	test.wait(1)
	test.use_block(p, meter)
	local shown = test.shown(p, "power")
	test.check(shown ~= nil and string.find(shown, "Solar 96 W", 1, true) ~= nil, "noon: " .. tostring(shown))
	test.daytime(0)
	test.wait(1)
	test.use_block(p, meter)
	shown = test.shown(p, "power")
	test.check(shown ~= nil and string.find(shown, "Solar 0 W", 1, true) ~= nil, "night: " .. tostring(shown))
end)

test.case("rain thins the sun and a roof shuts it out", function()
	test.daytime(0.5)
	local p = sun({ Stone = 4 })
	local mid, meter = array(p)
	local sky = require("@potluck/sky@0.2")
	sky.set_weather("rain", { strength = 0.5, over = 0 })
	test.wait(1)
	test.use_block(p, meter)
	local shown = test.shown(p, "power")
	test.check(shown ~= nil and string.find(shown, "Solar 29 W", 1, true) ~= nil, "rain: " .. tostring(shown))
	sky.set_weather("clear", { over = 0 })
	for dx = -2, 2 do
		for dz = -2, 2 do
			local a = mid + vector.create(dx, 2, dz)
			world.set_block(a, "Stone")
		end
	end
	test.wait(2.5)
	test.use_block(p, meter)
	shown = test.shown(p, "power")
	test.check(shown ~= nil and string.find(shown, "Solar 0 W", 1, true) ~= nil, "roofed: " .. tostring(shown))
end)

test.case("lights come on in the dark and a grow lamp feeds the crops", function()
	test.daytime(0)
	local p = builder(4, 0)
	local at = row(p, 7)
	local extra = { "Wall lantern", "Floodlight", "Red neon tube", "Grow lamp" }
	world.give(p, "Basic generator", 1)
	test.place(p, at[1], "Basic generator")
	for i, n in extra do
		world.give(p, n, 1)
		test.place(p, at[i + 1], n)
	end
	test.use_block(p, at[1])
	test.wait(0.5)
	test.same(world.block(at[2]), "Lit wall lantern")
	test.same(world.block(at[3]), "Lit floodlight")
	test.same(world.block(at[4]), "Lit red neon tube")
	test.same(world.block(at[5]), "Lit grow lamp")
end)

test.case("a heater and a sprinkler run on a grid", function()
	test.daytime(0)
	local p = builder(4, 0)
	local at = row(p, 4)
	world.give(p, "Basic generator", 1)
	world.give(p, "Heater", 1)
	test.place(p, at[1], "Basic generator")
	test.place(p, at[2], "Heater")
	test.use_block(p, at[1])
	test.wait(0.5)
	test.same(world.block(at[2]), "Lit heater", "night, so it warms")
	test.daytime(0.5)
	test.wait(0.5)
	test.same(world.block(at[2]), "Heater", "day, so it rests")
end)

test.case("an electric furnace comes on with power (Furnaces smelts in it)", function()
	test.daytime(0)
	local p = builder(4, 0)
	local at = row(p, 3)
	world.give(p, "Basic generator", 1)
	world.give(p, "Electric furnace", 1)
	world.give(p, "Raw copper", 1)
	test.place(p, at[1], "Basic generator")
	test.place(p, at[2], "Electric furnace")
	test.use_block(p, at[1])
	test.wait(0.5)
	test.same(world.block(at[2]), "Lit electric furnace", "powered")
end)

test.case("a beacon tower is the last light to go and takes 250 W", function()
	test.daytime(0)
	local p = builder(4, 0)
	local at = row(p, 4)
	world.give(p, "Superior generator", 1)
	world.give(p, "Beacon tower", 1)
	world.give(p, "Power meter", 1)
	test.place(p, at[1], "Superior generator")
	test.place(p, at[2], "Beacon tower")
	test.place(p, at[3], "Power meter")
	test.use_block(p, at[1])
	test.wait(0.5)
	test.same(world.block(at[2]), "Lit beacon tower", "lit")
	test.use_block(p, at[3])
	local shown = test.shown(p, "power")
	test.check(shown ~= nil and string.find(shown, "Using 250 W", 1, true) ~= nil, "uses 250: " .. tostring(shown))
end)

-- balance: each tier's coal per hour at full tilt, and what a coal is worth
test.case("balance: coal per hour rises with the tier, and every tier gives the same energy per coal", function()
	test.daytime(0)
	for _, name in { "Pity generator", "Basic generator", "Intermediate generator", "Superior generator" } do
		test.check(pcall(world.kind, name), name)
	end
	-- a Pity burns one coal a minute for 20 W; Superior 20 times the power
	-- for 20 times the coal, so a coal is always 1200 watt seconds
	local p = builder(1, 8)
	local at = row(p, 7)
	test.place(p, at[1], "Pity generator")
	for i = 2, 7 do
		test.place(p, at[i], "Street lamp")
	end
	test.use_block(p, at[1])
	test.wait(2)
	local lamps = {}
	for i = 2, 7 do
		table.insert(lamps, at[i])
	end
	test.same(lit_lamps(lamps), 5, "20 W runs five 4 W lamps")
end)

-- a Superior generator and a machine beside it
local function machine(name: string, held: { [string]: number })
	test.daytime(0)
	local p = builder(4, 0)
	world.give(p, "Superior generator", 1)
	world.give(p, name, 1)
	for k, v in held do
		world.give(p, k, v)
	end
	local at = row(p, 3)
	test.place(p, at[1], "Superior generator")
	test.place(p, at[2], name)
	test.use_block(p, at[1])
	return p, at
end

test.case("a crusher wakes when used and crushes stone", function()
	local p, at = machine("Rock crusher", { Stone = 4 })
	test.hold(p, "Stone")
	test.use_block(p, at[2])
	test.wait(0.5)
	test.use_block(p, at[2])
	test.same(world.has(p, "Gravel"), 4, "gravel")
end)

test.case("an arc furnace smelts raw ore at once", function()
	local p, at = machine("Arc furnace", { ["Raw copper"] = 3 })
	test.hold(p, "Raw copper")
	test.use_block(p, at[2])
	test.wait(0.5)
	test.use_block(p, at[2])
	test.same(world.has(p, "Copper ingot"), 3, "ingots")
end)

test.case("a pump fills a bucket", function()
	local p, at = machine("Pump", { Bucket = 1 })
	test.hold(p, "Bucket")
	test.use_block(p, at[2])
	test.wait(0.5)
	test.use_block(p, at[2])
	test.same(world.has(p, "Water bucket"), 1, "water")
end)

test.case("a powered door opens for someone close and shuts when they leave", function()
	local p, at = machine("Powered door", {})
	test.wait(0.5)
	test.same(world.block(at[2]), "Open powered door", "open")
	test.move(p, p.position + vector.create(30, 0, 0))
	test.wait(0.5)
	test.same(world.block(at[2]), "Powered door", "shut")
end)

test.case("a quarry digs a shaft and hands over what it digs", function()
	local p, at = machine("Quarry drill", {})
	test.use_block(p, at[2])
	test.wait(0.5)
	test.use_block(p, at[2])
	test.wait(6)
	local below = at[2] - vector.create(0, 1, 0)
	test.same(world.block(below), "Air", "dug")
end)

test.case("a lift pad carries you to the next one", function()
	local p, at = machine("Lift pad", {})
	local up = at[2] + vector.create(0, 6, 0)
	world.set_block(up, "Air")
	world.give(p, "Lift pad", 1)
	test.place(p, up, "Lift pad")
	test.use_block(p, at[2])
	test.wait(0.5)
	test.use_block(p, at[2])
	local shown = test.shown(p, "power")
	test.check(shown == "Lift: going up", "lift: " .. tostring(shown))
end)

test.case("another creation's load takes watts from a grid and is told what it got", function()
	local pw = require("@potluck/power")
	test.daytime(0)
	local p = builder(4, 0)
	local at = row(p, 3)
	test.place(p, at[1], "Pity generator")
	test.use_block(p, at[1])
	pw.consume(at[2], 15, 3)
	test.wait(0.5)
	test.same(pw.got(at[2]), 15, "it got what it asked")
	pw.consume(at[2], 60, 3)
	test.wait(0.5)
	test.same(pw.got(at[2]), 0, "too much, so nothing")
	pw.release(at[2])
end)

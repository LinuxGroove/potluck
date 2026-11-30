--!strict
-- Power's own tests: `potluck-server --test=power`.

local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.23")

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

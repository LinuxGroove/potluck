--!strict
-- The Villagers' own tests: `potluck-server --test=villagers`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.32")
local store = require("@potluck/store")
local villages = require("./villages")

-- the first creature of a kind that's out, as its table
local function first(kind: string): any
	local ids = world.creatures(test.kind(kind))
	if #ids == 0 then
		return nil
	end
	return test.creature(ids[1])
end

local function choice(p, starts: string): number?
	local q = test.asked(p)
	for i, c in (q and q.choices) or {} do
		if string.sub(c, 1, #starts) == starts then
			return i
		end
	end
	return nil
end

test.case("Rowan and Ivy live on the Green and trade for beads", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Oak log"] = 20 } })
	test.wait(3)
	local rowan = first("Carpenter")
	test.check(rowan ~= nil, "Rowan's on the Green")
	test.same(rowan.person, "Rowan")
	test.check(first("Mason") ~= nil, "and Ivy")
	test.move(p, rowan.position + vector.create(1.5, 0, 0))
	test.use(p, rowan)
	local q = test.asked(p)
	test.check(q ~= nil and q.title == "Rowan the carpenter", "Rowan asks what she can make")
	local planks = choice(p, "4 Planks for 1 Oak log")
	test.check(planks ~= nil, "planks for a log")
	test.answer(p, planks :: number)
	test.wait(0.3)
	test.same(world.has(p, "Planks"), 4, "planks")
	test.same(world.has(p, "Oak log"), 19, "a log fewer")
	local sell = choice(p, "1 bead for 8 Oak log")
	test.check(sell ~= nil, "beads for logs: " .. table.concat((test.asked(p) or { choices = {} }).choices, " / "))
	test.answer(p, sell :: number)
	test.wait(0.3)
	test.same(world.has(p, "Beads"), 1, "a bead")
	test.same(world.has(p, "Oak log"), 11, "eight logs fewer")
end)

test.case("the more you trade, the more a villager shows you", function()
	local p = test.player("Bo", { survival = true, carrying = { ["Oak log"] = 40 } })
	test.wait(3)
	local rowan = first("Carpenter")
	test.move(p, rowan.position + vector.create(1.5, 0, 0))
	test.use(p, rowan)
	local before = #((test.asked(p) or { choices = {} }).choices)
	for _ = 1, 6 do
		local i = choice(p, "4 Planks for 1 Oak log")
		test.answer(p, i :: number)
		test.wait(0.3)
	end
	local q = test.asked(p)
	test.check(q ~= nil and string.find(q.text or "", "regular", 1, true) ~= nil, "a regular now: " .. tostring(q and q.text))
	test.check(#q.choices > before, "more trades: " .. #q.choices .. " after " .. before)
	test.check(choice(p, "1 bead for 8 Birch log") ~= nil, "birch logs too")
end)

-- Takes a player out past the island to level land and waits for a village
-- to grow up near them.
local function find_village(p): any
	for x = -700, -900, -40 do
		for z = 400, 600, 40 do
			test.wait(0.05)
			local lo, hi = math.huge, -math.huge
			for dx = -60, 60, 30 do
				for dz = -60, 60, 30 do
					local y = world.top(x + dx, z + dz)
					lo, hi = math.min(lo, y), math.max(hi, y)
				end
			end
			if lo > 20 and hi - lo <= 5 then
				test.move(p, vector.create(x, world.top(x, z) + 1, z))
				for _ = 1, 20 do
					test.wait(1)
					local list = store.get("villages") :: { any }?
					if list and #list > 0 then
						for _ = 1, 30 do
							if (store.get("villages") :: { any })[1].built then
								break
							end
							test.wait(1)
						end
						return (store.get("villages") :: { any })[1]
					end
				end
			end
		end
	end
	return nil
end

test.case("villages grow up far from the Green, and their folk live and work there", function()
	local p = test.player("Cy", { survival = true })
	test.daytime(0.45)
	test.wait(3)
	test.same(#(store.get("villages") or {}), 0, "none by the Green")
	local v = find_village(p)
	test.check(v ~= nil, "a village grew up out past the island")
	test.check(v.built, "and it's built")
	test.check(#v.houses >= 4 and #v.houses <= 7, #v.houses .. " houses")
	test.check(string.len(v.name) > 3, "it has a name: " .. v.name)
	-- the well in the middle, with water in it
	test.same(world.block(villages.spot(v, 0, 0, 0)), "Water", "the well")
	test.same(world.block(villages.spot(v, 1, 0, 1)), villages.STYLES[v.style].well, "its stones")
	test.same(world.block(villages.spot(v, 1, 1, 1)), villages.STYLES[v.style].rim, "the wall round its top")
	-- each house has a door, a bed and a light inside
	local st = villages.STYLES[v.style]
	for i, hs in v.houses do
		local at = villages.places(v, i)
		test.same(world.block(at.door), st.door, hs.job .. "'s door")
		test.same(world.block(at.door + vector.create(0, 1, 0)), st.door, hs.job .. "'s door is two high")
		test.check(world.is_open(at.door) == false, hs.job .. "'s door is shut")
		local bed = world.block(villages.house_spot(v, hs, 1, villages.floor_h(v) + 1, 0))
		test.check(string.find(bed, " bed$") ~= nil, hs.job .. "'s bed: " .. bed)
		test.same(world.block(at.inside + vector.create(0, 2, 0)), "Lantern", hs.job .. "'s lantern")
	end
	-- the folk come out while someone's here, and are at work by day
	test.move(p, villages.spot(v, 0, 1, 2) + vector.create(0.5, 0, 0.5))
	test.wait(14)
	local out = 0
	for _, hs in v.houses do
		out += #world.creatures(test.kind(hs.job))
	end
	test.check(out >= #v.houses, out .. " of " .. #v.houses .. " villagers out")
	local i = 1
	local hs = v.houses[i]
	local who: any, who_id = nil, 0
	for _, id in world.creatures(test.kind(hs.job)) do
		local c = test.creature(id)
		if c and c.village == v.id and c.house == i then
			who, who_id = c, id
		end
	end
	test.check(who ~= nil, "the first house's villager")
	test.same(who.person, hs.name)
	local spot = villages.places(v, i)
	local where = if hs.job == "Grower" and v.field then spot.gate else spot.work
	test.check(vector.magnitude(who.position - where) < 12, "at work by day: " .. math.floor(vector.magnitude(who.position - spot.work)) .. " from work")
	-- and indoors at night
	test.daytime(0.9)
	test.wait(25)
	who = test.creature(who_id)
	local off = who.position - spot.inside
	local d = math.sqrt(off.x * off.x + off.z * off.z)
	test.check(d < 1.5, "home at night: " .. string.format("%.1f", d) .. " from their bed")
	-- trading there
	test.move(p, who.position + vector.create(0.8, 0, 0))
	test.use(p, who)
	local q = test.asked(p)
	test.check(q ~= nil and string.find(q.title or "", hs.name, 1, true) ~= nil, "they trade: " .. tostring(q and q.title))
	-- the folk go in when nobody's about
	test.move(p, villages.spot(v, 0, 1, 0) + vector.create(200, 0, 0))
	test.wait(6)
	test.same(#world.creatures(test.kind(hs.job)), 0, "gone in when nobody's near")
end)

test.case("a villager sent out by hand, with no village, goes again", function()
	local p = test.player("Di", { survival = true, carrying = { Beads = 4 } })
	test.wait(3)
	-- one of Wayfinder's own, sent to the Green for the test
	local id = world.spawn(test.kind("Wayfinder"), (world.spot("green") :: vector) + vector.create(4, 0, 4))
	test.check(id ~= nil, "a wayfinder")
	-- one sent out by hand has no village, so it goes again
	test.wait(1)
	test.same(test.creature(id), nil, "a villager with no village goes home")
end)

test.case("a peddler and his yak come by now and then, and trade", function()
	local p = test.player("Ed", { survival = true, carrying = { Beads = 40 } })
	local came = false
	for _ = 1, 55 do
		test.wait(10)
		if #world.creatures(test.kind("Peddler")) > 0 then
			came = true
			break
		end
	end
	test.check(came, "the peddler came")
	test.same(#world.creatures(test.kind("Pack yak")), 1, "with his yak")
	test.check(string.find(test.shown(p, "villagers") or "", "peddler", 1, true) ~= nil, "and said so: " .. tostring(test.shown(p, "villagers")))
	local ped = test.creature(world.creatures(test.kind("Peddler"))[1])
	test.move(p, ped.position + vector.create(1, 0, 0))
	test.use(p, ped)
	local q = test.asked(p)
	test.check(q ~= nil and #q.choices >= 5, "his wares")
	test.answer(p, 1)
	test.wait(0.3)
	test.check(world.has(p, "Beads") < 40, "he took some beads")
end)

test.case("nothing sells for as much as it costs", function()
	test.wait(0.5)
	test.same(store.get("loops"), nil, "trades that make beads from nothing")
end)

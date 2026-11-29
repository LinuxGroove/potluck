--!strict
-- Brewing's own tests: `potluck-server --test=brewing`.

local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.33")

-- a clay pot on a brazier a little way from where the player stands
local function pot_on(p, heat: string?): vector
	local at = p.position + vector.create(2, 0, 0)
	local x, z = math.floor(at.x), math.floor(at.z)
	local y = world.top(x, z) + 1
	if heat then
		world.set_block(vector.create(x, y, z), heat)
		y += 1
	end
	world.set_block(vector.create(x, y, z), "Clay pot")
	test.wait(0.1)
	return vector.create(x + 0.5, y + 0.5, z + 0.5)
end

local function choice(p, name: string): number?
	local q = test.asked(p)
	for i, c in (q and q.choices) or {} do
		if c == name then
			return i
		end
	end
	return nil
end

-- the pot's cards: the shelves, then one shelf's brews
local function open_shelf(p, at: vector, shelf: string)
	test.use_block(p, at)
	local q = test.asked(p)
	test.check(q ~= nil and q.title == "Brewing pot", "the pot asks what to brew")
	local i = choice(p, shelf)
	test.check(i ~= nil, shelf .. " is a shelf")
	test.answer(p, i :: number)
	test.wait(0.1)
end

local function drink(p, name: string)
	test.hold(p, name)
	test.use_item(p)
end

test.case("a clay pot over a brazier brews mending tea into a vial", function()
	local p = test.player("Ada", { survival = true, carrying = { Berries = 2, Honey = 1, ["Glass vial"] = 1 } })
	test.wait(0.5)
	local at = pot_on(p, "Brazier")
	open_shelf(p, at, "Mending")
	local q = test.asked(p)
	test.check(q ~= nil and q.title == "Brewing pot: Mending", "the shelf asks")
	local tea = choice(p, "Mending tea")
	test.check(tea ~= nil, "mending tea is on the shelf")
	test.answer(p, tea :: number)
	test.wait(0.2)
	test.same(world.has(p, "Mending tea"), 1, "a mending tea")
	test.same(world.has(p, "Glass vial"), 0, "in the vial")
	test.same(world.has(p, "Berries"), 0, "the berries went in")
	test.same(world.has(p, "Honey"), 0, "and the honey")
	-- with nothing left to brew from, it says what it needs
	test.answer(p, (choice(p, "Mending tea")) :: number)
	test.wait(0.2)
	local again = test.shown(p, "brewing_said")
	test.check(again ~= nil and string.find(again, "glass vial", 1, true) ~= nil, "it wants a vial: " .. tostring(again))
	-- and Back goes to the shelves
	test.answer(p, (choice(p, "Back")) :: number)
	test.wait(0.1)
	test.check(choice(p, "Feet") ~= nil, "the shelves again")
end)

test.case("every shelf's card fits its words, and has every brew on it", function()
	local p = test.player("Ed", { survival = true })
	test.wait(0.5)
	local at = pot_on(p, "Brazier")
	test.use_block(p, at)
	local shelves = {}
	for _, c in (test.asked(p) :: any).choices do
		if c ~= "Close" then
			table.insert(shelves, c)
		end
	end
	test.check(#shelves == 5, "five shelves: " .. #shelves)
	local brews = 0
	for _, shelf in shelves do
		test.answer(p, (choice(p, shelf)) :: number)
		test.wait(0.1)
		local q = test.asked(p) :: any
		test.check(#q.text <= 300, shelf .. "'s card is " .. #q.text .. " letters")
		for _, name in q.choices do
			if name ~= "Back" then
				brews += 1
				test.check(string.find(q.text, name .. ":", 1, true) ~= nil, name .. " is on the card")
				test.check(#name <= 30, name .. " fits a button")
			end
		end
		test.check(#q.choices <= 8, shelf .. " has " .. #q.choices .. " choices")
		-- Back, to the shelves
		test.answer(p, #q.choices)
		test.wait(0.1)
	end
	test.check(brews == 25, "25 brews in all: " .. brews)
end)

test.case("a cold clay pot is just a pot", function()
	local p = test.player("Bo", { survival = true, carrying = { Berries = 2, Honey = 1, ["Glass vial"] = 1 } })
	test.wait(0.5)
	local at = pot_on(p, nil)
	test.use_block(p, at)
	test.same(test.asked(p), nil, "no brewing without heat")
end)

test.case("mending tea heals, and the vial comes back", function()
	local p = test.player("Cy", { survival = true, carrying = { ["Mending tea"] = 1 } })
	test.wait(0.5)
	world.hurt(p, 12)
	test.wait(0.2)
	local before = test.health(p)
	drink(p, "Mending tea")
	test.wait(0.3)
	test.check(test.health(p) >= before + 7, "healed: " .. before .. " to " .. test.health(p))
	test.same(world.has(p, "Mending tea"), 0, "drunk")
	test.same(world.has(p, "Glass vial"), 1, "the vial back")
end)

test.case("a digger's tonic digs faster for a while, then wears off", function()
	local p = test.player("Di", { survival = true, carrying = { ["Digger's tonic"] = 1, ["Fireheart draft"] = 1 } })
	test.wait(0.5)
	drink(p, "Digger's tonic")
	drink(p, "Fireheart draft")
	test.wait(1.5)
	test.check(math.abs(world.haste(p) - 1.6) < 0.01, "digging faster: " .. world.haste(p))
	test.check(math.abs(world.might(p) - 1.5) < 0.01, "and hitting harder: " .. world.might(p))
	-- each brew has its picture and its words, the longest-lasting first
	local first, second = test.shown(p, "fx1"), test.shown(p, "fx2")
	test.check(first ~= nil and string.find(first, "Digging\n2:5", 1, true) ~= nil, "it says so: " .. tostring(first))
	test.check(second ~= nil and string.find(second, "Might\n1:", 1, true) ~= nil, "and the other: " .. tostring(second))
	test.wait(125)
	test.same(world.might(p), 1, "the draft's worn off")
	test.check(math.abs(world.haste(p) - 1.6) < 0.01, "but not the tonic")
	test.same(test.shown(p, "fx2"), nil, "and its picture's gone")
	test.wait(60)
	test.same(world.haste(p), 1, "and now the tonic")
	test.same(test.shown(p, "fx1"), nil, "nothing left working")
end)

test.case("night sight, a high jump, gills, a slow fall, fire and luck are perks", function()
	local p = test.player("Eve", {
		survival = true,
		carrying = { ["Cat's-eye tonic"] = 1, ["Owl's brew"] = 1, ["Springheel tonic"] = 1, ["Tidewater tonic"] = 1, ["Featherfall tea"] = 1, ["Cinderward tonic"] = 1, ["Clover tea"] = 1, ["Quickstep tea"] = 1, ["Hearth cider"] = 1 },
	})
	test.wait(0.5)
	drink(p, "Cat's-eye tonic")
	test.wait(1.2)
	test.same(world.perk(p, "night_sight"), 1, "cat's eyes")
	drink(p, "Owl's brew")
	test.wait(1.2)
	test.same(world.perk(p, "night_sight"), 2, "the owl's the stronger")
	for name, perk in { ["Springheel tonic"] = "leap", ["Tidewater tonic"] = "gills", ["Featherfall tea"] = "feather", ["Cinderward tonic"] = "fireproof", ["Clover tea"] = "luck", ["Quickstep tea"] = "stride", ["Hearth cider"] = "warm" } do
		drink(p, name)
		test.wait(1.2)
		test.same(world.perk(p, perk), 1, name .. " gives " .. perk)
		test.same(world.has(p, name), 0, name .. " is drunk")
	end
	-- six chips at most, and the soonest to end drop off first: after the
	-- owl's brew (3 minutes) and the springheel (3 minutes) end
	test.wait(185)
	test.same(world.perk(p, "night_sight"), 1, "the owl's brew has gone, the cat's eyes stay")
	test.same(world.perk(p, "leap"), 0, "the springheel has gone")
	test.same(world.perk(p, "luck"), 1, "luck lasts five minutes")
	test.wait(130)
	test.same(world.perk(p, "night_sight"), 0, "night sight's gone")
	test.same(world.perk(p, "luck"), 0, "and luck")
	test.same(world.perk(p, "warm"), 0, "and warmth")
end)

test.case("a hero's cordial gives four things at once, and a diver's brew two perks", function()
	local p = test.player("Fay", { survival = true, carrying = { ["Hero's cordial"] = 1, ["Diver's brew"] = 1 } })
	test.wait(0.5)
	drink(p, "Hero's cordial")
	drink(p, "Diver's brew")
	test.wait(1.2)
	test.check(math.abs(world.might(p) - 1.3) < 0.01, "might: " .. world.might(p))
	test.check(math.abs(world.haste(p) - 1.3) < 0.01, "haste: " .. world.haste(p))
	test.same(world.perk(p, "gills"), 1, "gills")
	test.same(world.perk(p, "night_sight"), 1, "and sight")
	test.wait(185)
	test.same(world.might(p), 1, "all gone")
	test.same(world.perk(p, "gills"), 0, "and the gills")
end)

test.case("scholar's tea and the bigger mending drafts work at once", function()
	local p = test.player("Gus", { survival = true, carrying = { ["Scholar's tea"] = 1, ["Mender's draft"] = 1, ["Berry cordial"] = 1 } })
	test.wait(0.5)
	world.hurt(p, 15)
	test.wait(0.2)
	local before = test.health(p)
	drink(p, "Mender's draft")
	test.wait(0.3)
	test.check(test.health(p) >= before + 13, "a big mend: " .. before .. " to " .. test.health(p))
	local xp = world.xp(p)
	drink(p, "Scholar's tea")
	test.wait(0.3)
	test.check(world.xp(p) >= xp + 80, "XP: " .. xp .. " to " .. world.xp(p))
	drink(p, "Berry cordial")
	test.wait(1.2)
	test.check(test.shown(p, "fx1") ~= nil, "and its chip is up while it works")
end)

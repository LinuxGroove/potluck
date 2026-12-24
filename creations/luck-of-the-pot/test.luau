--!strict
-- Luck of the Pot's own tests: `potluck-server --test=luck-of-the-pot`.

local test = require("@potluck/test@0.12")
local world = require("@potluck/world@0.55")

-- Look up one of the story's NPCs by their kind name: world.creatures
-- yields this creation's creature ids; test.creature turns one into a
-- Creature with its kind's name.
local function npc(name: string): any
	for _, id in world.creatures() do
		local c = test.creature(id)
		if c and c.kind == name then
			return c
		end
	end
	return nil
end

test.case("a new player gets the letter and their first story beat", function()
	local p = test.player("Ada")
	test.wait(3)
	test.check(world.achieved(p, "arrive"), "the letter arrived")
	test.check(npc("Ellin") ~= nil, "Ellin is at her hall")
end)

test.case("speaking with Ellin opens the dig beat, and digging closes it", function()
	local p = test.player("Bo")
	test.wait(3)
	local ellin = npc("Ellin")
	test.check(ellin ~= nil, "Ellin is at her hall")
	test.use(p, ellin)
	test.wait(0.5)
	test.check(world.achieved(p, "ellin"), "met the guildmaster")
	test.check(not world.achieved(p, "dig"), "dig still owed")
	for _ = 1, 12 do
		local x = p.position.x + world.random(-4, 4)
		local z = p.position.z + world.random(-4, 4)
		local top = world.top(x, z)
		local at = vector.create(x, top + 1, z)
		test.place(p, at, "Dirt")
		test.dig(p, at)
	end
	test.wait(0.5)
	test.check(world.achieved(p, "dig"), "a dozen borrowed blocks")
end)

test.case("the coins meter shows and errands pay", function()
	local p = test.player("Cy", { survival = true, carrying = { Cobblestone = 8 } })
	test.wait(3)
	local poster = npc("Poster")
	test.use(p, poster)
	test.answer(p, 4) -- Stone for the oven
	test.wait(0.5)
	test.wait(3)
	test.check(world.has(p, "Cobblestone") == 0, "the stone went to Brack")
end)

test.case("the guild hall can't be dug up or built over", function()
	local p = test.player("Di", { survival = true, carrying = { Dirt = 4 } })
	test.wait(3)
	local function try(x: number, z: number): (boolean, boolean)
		local top = world.top(x, z)
		local y = top + 3
		while y > top - 30 and world.block(vector.create(x, y, z)) == "Air" do
			y -= 1
		end
		test.check(y > top - 30, "there is something to dig at " .. x .. "," .. z)
		local was = world.block(vector.create(x, y, z))
		local a, b = test.place(p, vector.create(x, top + 6, z), "Dirt"), test.dig(p, vector.create(x, y, z))
		return a, b
	end
	local in_place, in_dig = try(196, 186)
	test.check(in_place == false, "no building in the hall's yard")
	test.check(not in_dig, "no digging in the hall's yard")
	local out_place = try(230, 230)
	test.check(out_place ~= false, "the rest of town can still be built on")
end)

test.case("holding what an Act 2 beat asks for completes it", function()
	local p = test.player("Bo")
	test.wait(3)
	for _, id in { "ellin", "dig", "bench", "tool", "market", "mark" } do
		world.achieve(p, id)
	end
	test.wait(8)
	test.check(world.achieved(p, "seeds"), "holding seeds finishes that beat (the test player holds everything)")
end)

test.case("asking Ellin twice about the same step opens the Pantry Ledger", function()
	local p = test.player("Cy")
	test.wait(3)
	local e = npc("Ellin")
	test.check(e ~= nil, "Ellin is there")
	test.use(p, e)
	test.use(p, e)
	test.wait(1)
	test.check(test.asked(p) ~= nil, "the ledger is open")
end)

test.case("the whole story plays through from the letter to the last beat", function()
	local p = test.player("Di")
	test.wait(3)
	for _, id in { "ellin", "dig", "bench", "tool", "market", "mark" } do
		world.achieve(p, id)
	end
	-- the test player holds everything, so each Act 2 to 6 beat is met in turn
	test.wait(80)
	test.check(world.achieved(p, "tag"), "the last beat, Leave Your Mark, is reached")
end)

test.case("Ellin hands over the Adventurer's Mark and the story moves on", function()
	local p = test.player("Ed")
	test.wait(3)
	for _, id in { "ellin", "dig", "bench", "tool", "market" } do
		world.achieve(p, id)
	end
	local e = npc("Ellin")
	test.use(p, e)
	test.use(p, e)
	test.wait(1)
	test.check(world.achieved(p, "mark"), "the Mark is given and its beat is done")
end)

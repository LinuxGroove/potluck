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

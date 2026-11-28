--!strict
-- The Curator's own tests: `potluck-server --test=curator`. In a test only
-- this creation runs, so her own old coin is the relic to give (though
-- items other creations made earlier in the same game are still about).

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.26")
local store = require("@potluck/store")

-- how many relics there are in this world
local function relics(): number
	local n = 0
	for _, name in world.items() do
		local it = world.item(name)
		if it and it.relic then
			n += 1
		end
	end
	return n
end

local function hazel(p): number
	test.wait(1)
	local id = world.creatures(test.kind("Curator"))[1]
	test.check(id ~= nil, "Hazel is on the Green")
	local c = test.creature(id) :: any
	test.move(p, c.position + vector.create(1.5, 0, 0))
	return id
end

test.case("the old coin is a relic, with its story", function()
	local coin = world.item("Old coin") :: any
	test.check(coin ~= nil, "an item")
	test.same(coin.by, "curator")
	test.check(type(coin.relic) == "string" and #coin.relic > 20, "its story")
end)

test.case("Hazel takes the first relic into the collection, tells its story and thanks you", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Old coin"] = 2 } })
	local id = hazel(p)
	test.use(p, id)
	local q = test.asked(p) :: any
	test.check(q ~= nil, "she asks")
	test.same(q.choices[1], "Old coin", "which relic")
	test.same(q.choices[#q.choices], "See the collection")
	test.answer(p, 1)
	test.wait(0.2)
	test.same(world.has(p, "Old coin"), 1, "she took one")
	test.same((store.get("collection") :: any)["Old coin"], "Ada", "it's in the collection, by who found it")
	test.same(world.has(p, "Gold ingot"), 2, "the first relic's gift")
	test.check(world.xp(p) >= 20, "and XP")
	-- when it's the only relic, that's the collection whole as well
	local whole = if relics() == 1 then 3 else 0
	test.same(world.has(p, "Moonsilver ingot"), whole, "the whole collection's gift")
	local story = test.asked(p) :: any
	test.check(story ~= nil and string.find(story.text, "joins the collection", 1, true) ~= nil, "the relic's story")
	test.answer(p, 1)
	test.wait(0.2)
	-- another is a spare
	test.use(p, id)
	test.answer(p, 1)
	test.wait(0.2)
	test.same(world.has(p, "Old coin"), 0, "the spare's taken")
	test.same(world.has(p, "Gold ingot"), 3, "for a little gold")
	test.same(world.has(p, "Moonsilver ingot"), whole, "and the collection's thanked for once")
end)

test.case("the collection says who found what", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Old coin"] = 1 } })
	local id = hazel(p)
	test.use(p, id)
	test.answer(p, 1)
	test.wait(0.2)
	test.answer(p, 2)
	test.wait(0.2)
	local q = test.asked(p) :: any
	test.check(q ~= nil and string.find(q.text, "Old coin (found by Ada)", 1, true) ~= nil, q and q.text or "no question")
	test.check(string.find(q.text, "1 of " .. relics(), 1, true) ~= nil, "how many: " .. q.text)
end)

test.case("in creative she shows the collection and takes nothing", function()
	local p = test.player("Ada", { carrying = { ["Old coin"] = 1 } })
	local id = hazel(p)
	test.use(p, id)
	local q = test.asked(p) :: any
	test.check(q ~= nil and #q.choices == 1, "only the collection")
	test.answer(p, 1)
	test.wait(0.2)
	local c = test.asked(p) :: any
	test.check(c ~= nil and string.find(c.text, "empty", 1, true) ~= nil, c and c.text or "no question")
end)

test.case("with nothing to give, she says where relics turn up", function()
	local p = test.player("Ada", { survival = true })
	local id = hazel(p)
	test.use(p, id)
	local q = test.asked(p) :: any
	test.check(q ~= nil and string.find(q.text, "old chests", 1, true) ~= nil, q and q.text or "no question")
end)

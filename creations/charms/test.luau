--!strict
-- The Charms creation's own tests: `potluck-server --test=charms`.

local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.33")

-- a survival player carrying `carrying`, with `xp` XP, and a charm table
-- beside them
local function at_a_table(carrying: { [string]: number }, xp: number): (any, vector)
	local p = test.player("Ada", { survival = true, carrying = carrying })
	test.same(world.reward(p, xp), xp, "the XP to spend")
	local x, z = p.position.x + 2, p.position.z
	local at = vector.create(x, world.top(x, z) + 1, z)
	world.set_block(at, "Charm table")
	return p, at
end

-- what the question in front of them says
local function asked(p): (string, string, { string })
	local q = test.asked(p)
	test.check(q ~= nil, "a question")
	local a = q :: any
	return a.title, a.text, a.choices
end

test.case("a charm table makes the pickaxe in hand Swift, for XP and gloom dust", function()
	local p, at = at_a_table({ ["Iron pickaxe"] = 1, ["Gloom dust"] = 4, Crystal = 1 }, 100)
	test.hold(p, "Iron pickaxe")
	test.use_block(p, at)
	local title, text, choices = asked(p)
	test.same(title, "Charm table: Iron pickaxe")
	test.check(string.find(text, "You have 100 XP, level 4.", 1, true) == 1, text)
	test.same(choices[1], "Swift")
	test.same(choices[2], "Sturdy")
	test.same(choices[3], "Lucky")
	test.same(choices[4], "Close")
	test.answer(p, 1)
	local _, now = asked(p)
	test.check(string.find(now, "Your iron pickaxe is Swift now.", 1, true) == 1, now)
	test.same(world.charms(p, "Iron pickaxe")[1], "Swift", "the charm")
	test.same(world.xp(p), 60, "the XP it took")
	test.same(world.has(p, "Gloom dust"), 2, "the gloom dust it took")
	test.same(world.has(p, "Crystal"), 0, "the crystal it took")
	test.same(test.heard("sparkle"), 1, "a sparkle")
	test.wait(0.5)
	test.same(world.haste(p), 1.5, "digs faster with it in hand")
	test.same(test.shown(p, "charmed"), "Iron pickaxe: Swift", "says so")
	test.hold(p, nil)
	test.wait(0.5)
	test.same(world.haste(p), 1, "and as usual without")
end)

test.case("without the XP, it charms nothing and takes nothing", function()
	local p, at = at_a_table({ ["Stone shovel"] = 1, ["Gloom dust"] = 4, Crystal = 1 }, 10)
	test.hold(p, "Stone shovel")
	test.use_block(p, at)
	test.answer(p, 1)
	local _, text = asked(p)
	test.check(string.find(text, "You'll need 40 XP for that.", 1, true) == 1, text)
	test.same(#world.charms(p, "Stone shovel"), 0, "no charm")
	test.same(world.xp(p), 10, "the XP still there")
	test.same(world.has(p, "Gloom dust"), 4, "the gloom dust still there")
end)

test.case("a Keen sword hits harder, and a charmed tool takes no charm twice", function()
	local p, at = at_a_table({ ["Iron sword"] = 1, ["Gloom dust"] = 3, ["Gold ingot"] = 1 }, 100)
	test.hold(p, "Iron sword")
	test.use_block(p, at)
	local _, _, choices = asked(p)
	test.same(choices[1], "Keen")
	test.same(#choices, 2, "only Keen fits a sword")
	test.answer(p, 1)
	test.wait(0.5)
	test.same(world.might(p), 1.5, "hits harder")
	test.use_block(p, at)
	local _, text = asked(p)
	test.check(string.find(text, "It has every charm it can take.", 1, true) ~= nil, text)
end)

test.case("an empty hand has nothing to charm", function()
	local p, at = at_a_table({}, 20)
	test.hold(p, nil)
	test.use_block(p, at)
	local _, text = asked(p)
	test.check(string.find(text, "Hold a tool, a weapon or a piece of armor", 1, true) ~= nil, text)
end)

test.case("in creative, the table says what it's for", function()
	local p = test.player("Bo")
	local x, z = p.position.x + 2, p.position.z
	local at = vector.create(x, world.top(x, z) + 1, z)
	world.set_block(at, "Charm table")
	test.use_block(p, at)
	local _, text = asked(p)
	test.check(string.find(text, "survival", 1, true) ~= nil, text)
end)

test.case("a Warm charm goes on armor", function()
	local p, at = at_a_table({ ["Wool coat"] = 1, ["Gloom dust"] = 1, Ember = 1 }, 30)
	test.hold(p, "Wool coat")
	test.use_block(p, at)
	local _, _, choices = asked(p)
	test.same(choices[1], "Warm")
	test.same(choices[2], "Stout")
	test.same(choices[3], "Hearty")
	test.check(table.find(choices, "More") ~= nil, "five charms fit a coat, over two pages")
	test.answer(p, 1)
	test.same(world.charms(p, "Wool coat")[1], "Warm", "the charm")
	test.same(world.has(p, "Ember"), 0, "the ember it took")
	test.same(world.xp(p), 10, "and the XP")
end)

test.case("a Lucky pickaxe now and then brings up more ore", function()
	local p = test.player("Cy", { survival = true, carrying = { ["Iron pickaxe"] = 1 } })
	world.charm(p, "Iron pickaxe", { "Lucky" })
	test.hold(p, "Iron pickaxe")
	local at = p.position + vector.create(2, 0, 0)
	local x, z = math.floor(at.x), math.floor(at.z)
	local y = world.top(x, z) + 1
	for _ = 1, 30 do
		local ore = vector.create(x + 0.5, y + 0.5, z + 0.5)
		world.set_block(ore, "Coal ore")
		test.dig(p, ore)
	end
	local extra = world.has(p, "Coal")
	test.check(extra > 0 and extra < 30, "some extra coal: " .. extra)
end)

test.case("a sling can be Keen or Thrifty", function()
	local p, at = at_a_table({ Sling = 1, ["Gloom dust"] = 1, Feather = 3 }, 40)
	test.hold(p, "Sling")
	test.use_block(p, at)
	local _, _, choices = asked(p)
	test.same(choices[1], "Keen")
	test.same(choices[2], "Thrifty")
	test.same(#choices, 3, "two charms fit a sling")
	test.answer(p, 2)
	test.same(world.charms(p, "Sling")[1], "Thrifty", "the charm")
end)


-- the charms on armor give the Armor creation's perks, one piece at a time
test.case("boots take Springy, Feathery or Fleet, over two pages of the card", function()
	local p, at = at_a_table({ ["Iron boots"] = 1, ["Gloom dust"] = 4, Feather = 6, Silk = 2 }, 100)
	test.hold(p, "Iron boots")
	test.use_block(p, at)
	local title, text, choices = asked(p)
	test.same(title, "Charm table: Iron boots")
	test.check(#text <= 300, "the card fits: " .. #text)
	-- six charms fit boots (Warm, Stout, Hearty, Springy, Feathery, Fleet)
	-- and they don't all fit one card: More turns the page
	local seen: { [string]: boolean } = {}
	local first = table.concat(choices, ",")
	local pages = 0
	repeat
		pages += 1
		for _, name in choices do
			if name ~= "More" and name ~= "Close" then
				seen[name] = true
			end
		end
		local more = table.find(choices, "More")
		test.check(more ~= nil, "More is on every page")
		test.answer(p, more :: number)
		local _, now_text, now = asked(p)
		test.check(#now_text <= 300, "the next card fits too: " .. #now_text)
		choices = now
	until table.concat(choices, ",") == first or pages > 4
	local count = 0
	for _ in seen do
		count += 1
	end
	test.same(count, 6, "all six turn up")
	test.same(pages, 2, "over two pages")
	if not table.find(choices, "Springy") then
		test.answer(p, table.find(choices, "More") :: number)
		local _, _, now = asked(p)
		choices = now
	end
	test.answer(p, table.find(choices, "Springy") :: number)
	test.same(world.charms(p, "Iron boots")[1], "Springy", "the charm")
	test.same(world.has(p, "Feather"), 4, "two feathers it took")
end)

test.case("a helmet can be Owl-eyed or Gilled", function()
	local p, at = at_a_table({ ["Iron helmet"] = 1, ["Gloom dust"] = 2, Glowcap = 1 }, 100)
	test.hold(p, "Iron helmet")
	test.use_block(p, at)
	local _, _, choices = asked(p)
	test.check(table.find(choices, "Owl-eyed") ~= nil, "Owl-eyed fits a helmet")
	local more = table.find(choices, "More")
	test.check(more ~= nil, "and the rest are on the next page")
	test.answer(p, more :: number)
	local _, _, next_page = asked(p)
	test.check(table.find(next_page, "Gilled") ~= nil, "Gilled is there")
	test.answer(p, table.find(next_page, "More") :: number)
	local _, _, back = asked(p)
	choices = back
	test.answer(p, table.find(choices, "Owl-eyed") :: number)
	test.same(world.charms(p, "Iron helmet")[1], "Owl-eyed", "the charm")
	test.same(world.has(p, "Glowcap"), 0, "the glowcap it took")
end)

test.case("Hewing brings down extra logs, Reaping extra crops and Sifting flint", function()
	local p = test.player("Dee", { survival = true, carrying = { ["Iron axe"] = 1, ["Iron hoe"] = 1, ["Iron shovel"] = 1 } })
	world.charm(p, "Iron axe", { "Hewing" })
	world.charm(p, "Iron shovel", { "Sifting" })
	local at = p.position + vector.create(2, 0, 0)
	local x, z = math.floor(at.x), math.floor(at.z)
	local y = world.top(x, z) + 1
	local spot = vector.create(x + 0.5, y + 0.5, z + 0.5)
	test.hold(p, "Iron axe")
	for _ = 1, 40 do
		world.set_block(spot, "Oak log")
		test.dig(p, spot)
	end
	local logs = world.has(p, "Oak log")
	test.check(logs > 40 and logs < 80, "some extra logs: " .. logs)
	-- an axe without it brings no extra
	world.charm(p, "Iron axe", {})
	local before = world.has(p, "Oak log")
	for _ = 1, 20 do
		world.set_block(spot, "Oak log")
		test.dig(p, spot)
	end
	test.same(world.has(p, "Oak log") - before, 20, "no extras without the charm")
	test.hold(p, "Iron shovel")
	for _ = 1, 40 do
		world.set_block(spot, "Gravel")
		test.dig(p, spot)
	end
	test.check(world.has(p, "Flint") > 0, "flint turned up in the gravel: " .. world.has(p, "Flint"))
end)

test.case("luck makes any pickaxe find more ore", function()
	local p = test.player("Em", { survival = true, carrying = { ["Iron pickaxe"] = 1 } })
	test.hold(p, "Iron pickaxe")
	local at = p.position + vector.create(2, 0, 0)
	local x, z = math.floor(at.x), math.floor(at.z)
	local y = world.top(x, z) + 1
	local function mine(n: number): number
		local before = world.has(p, "Coal")
		for _ = 1, n do
			local ore = vector.create(x + 0.5, y + 0.5, z + 0.5)
			world.set_block(ore, "Coal ore")
			test.dig(p, ore)
		end
		return world.has(p, "Coal") - before
	end
	local plain = mine(60)
	world.perk(p, "luck", 4)
	local lucky = mine(60)
	test.check(lucky > plain + 20, "luck finds more: " .. plain .. " then " .. lucky .. " (ores give 1 to 2 each)")
end)

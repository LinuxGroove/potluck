--!strict
-- Storage's own tests: `potluck-server --test=storage`.

local test = require("@potluck/test@0.13")
local world = require("@potluck/world@0.15")
local store = require("@potluck/store@0.1")

-- the game's container screen answers with numbers: which square or choice
-- and how many (ui 0.5); test.answer counts from one
local function put_in(p, name: string, n: number?)
	local q = test.asked(p)
	local j = q and table.find(q.choices, name)
	test.check(j ~= nil, "you could put in " .. name .. ": " .. table.concat(q and q.choices or {}, ", "))
	test.answer(p, 20000 + ((j or 1) - 1) * 100 + (n or 99) + 1)
end

local function take_out(p, name: string, n: number?)
	local q = test.asked(p)
	local at = 0
	for i, t in (q and q.things or {}) do
		if t.name == name then
			at = i
		end
	end
	test.check(at > 0, "it holds " .. name)
	test.answer(p, 10000 + (at - 1) * 100 + (n or 64) + 1)
end

local function count_of(q, name: string): number
	for _, t in q.things or {} do
		if t.name == name then
			return t.count
		end
	end
	return 0
end

-- a survival player beside a crate they've put down
local function crate(carrying: { [string]: number }): (any, vector)
	carrying.Crate = (carrying.Crate or 0) + 1
	local p = test.player("Ada", { survival = true, carrying = carrying })
	local x, z = p.position.x + 2, p.position.z
	local at = vector.create(x, world.top(x, z) + 1, z)
	test.place(p, at, "Crate")
	return p, at
end

test.case("put in from your backpack, and take it out again", function()
	local p, at = crate({ Planks = 10, Stone = 3 })
	test.same(world.block(at), "Crate", "the crate")
	test.use_block(p, at)
	local q = test.asked(p)
	test.check(q ~= nil and q.slots == 6 and #q.things == 0, "six squares, all empty")
	test.check(table.find(q.choices, "Planks") ~= nil and table.find(q.choices, "Stone") ~= nil, "what you carry could go in")
	put_in(p, "Planks")
	test.same(world.has(p, "Planks"), 0, "planks left the hotbar")
	q = test.asked(p)
	test.same(count_of(q, "Planks"), 10, "a square of ten planks")
	-- half of the three stone
	put_in(p, "Stone", 2)
	q = test.asked(p)
	test.same(count_of(q, "Stone"), 2, "two went in")
	test.same(world.has(p, "Stone"), 1, "one stayed")
	-- take a square back out, a few of it
	take_out(p, "Planks", 4)
	test.same(world.has(p, "Planks"), 4, "four planks back")
	q = test.asked(p)
	test.same(count_of(q, "Planks"), 6, "six left inside")
	take_out(p, "Planks")
	test.same(world.has(p, "Planks"), 10, "all the planks back")
	-- kept in the store by where it is
	local kept = store.get("boxes") or {}
	local box = kept[math.floor(at.x) .. "," .. math.floor(at.y) .. "," .. math.floor(at.z)]
	test.check(box ~= nil and box.Stone == 2 and box.Planks == nil, "kept in the store")
end)

test.case("broken, a crate gives back what it held", function()
	local p, at = crate({ Planks = 5 })
	test.use_block(p, at)
	put_in(p, "Planks")
	test.same(world.has(p, "Planks"), 0)
	test.dig(p, at)
	test.same(world.has(p, "Planks"), 5, "the planks came back")
	test.same(next(store.get("boxes") or {}), nil, "nothing's left in the store")
end)

test.case("in creative, it says what it's for", function()
	local p = test.player("Bo")
	local x, z = p.position.x + 2, p.position.z
	local at = vector.create(x, world.top(x, z) + 1, z)
	test.place(p, at, "Barrel")
	test.use_block(p, at)
	local q = test.asked(p)
	test.check(q ~= nil and string.find(q.text, "In creative", 1, true) ~= nil, "told")
end)

local UP = vector.create(0, 1, 0)

local function held(at: vector): { [string]: number }
	local kept = store.get("boxes") or {}
	return kept[math.floor(at.x) .. "," .. math.floor(at.y) .. "," .. math.floor(at.z)] or {}
end

-- puts what's in their hand into the holder at `at`
local function put(p, at: vector, thing: string)
	test.use_block(p, at)
	put_in(p, thing)
end

test.case("a chute moves things down from one crate into another", function()
	local p, low = crate({ Crate = 1, Chute = 1, Stone = 3 })
	local chute, high = low + UP, low + UP * 2
	world.set_block(chute, "Air")
	world.set_block(high, "Air")
	test.place(p, chute, "Chute")
	test.place(p, high, "Crate")
	put(p, high, "Stone")
	test.same(held(high).Stone, 3, "three in the top crate")
	-- two a second, and kept in the store every two seconds
	test.wait(5)
	test.same(held(low).Stone, 3, "all three moved down")
	test.same(next(held(high)), nil, "the top crate's empty")
	test.same(next(held(chute)), nil, "and the chute")
end)

test.case("a chute holds one kind of thing", function()
	local p, at = crate({ Chute = 1, Stone = 2, Planks = 2 })
	local chute = at + vector.create(0, 0, 2)
	world.set_block(chute, "Air")
	world.set_block(chute - UP, "Stone")
	test.place(p, chute, "Chute")
	put(p, chute, "Stone")
	test.same(world.has(p, "Stone"), 0, "the stone's in")
	put(p, chute, "Planks")
	local q = test.asked(p)
	test.check(q ~= nil and string.find(q.text, "one kind of thing", 1, true) ~= nil, q and q.text or "asked")
	test.same(world.has(p, "Planks"), 2, "the planks stay in hand")
end)

test.case("a dispenser faces away from whoever put it down, and keeps things", function()
	local p, at = crate({ Dispenser = 1, Planks = 4 })
	local d = at + vector.create(0, 0, 2)
	world.set_block(d, "Air")
	test.place(p, d, "Dispenser", "east")
	test.same(world.facing(d), "east")
	put(p, d, "Planks")
	test.same(held(d).Planks, 4, "it holds them")
	test.wait(1)
	test.same(world.block(d + vector.create(1, 0, 0)), "Air", "and gives nothing out without power")
end)

-- survival Ada with two chests put down side by side
local function chests(carrying: { [string]: number }): (any, vector, vector)
	carrying.Chest = 2
	local p = test.player("Ada", { survival = true, carrying = carrying })
	local x, z = p.position.x + 2, p.position.z
	local a = vector.create(x, world.top(x, z) + 1, z)
	local b = a + vector.create(1, 0, 0)
	test.place(p, a, "Chest")
	return p, a, b
end

test.case("a chest holds more kinds of thing than a crate", function()
	local p, at = chests({ Planks = 1, Stone = 1, Dirt = 1, Sand = 1, Gravel = 1, Coal = 1, Hay = 1, Glass = 1 })
	for _, name in { "Planks", "Stone", "Dirt", "Sand", "Gravel", "Coal", "Hay", "Glass" } do
		test.use_block(p, at)
		put_in(p, name)
	end
	local q = test.asked(p)
	test.check(q ~= nil and q.slots == 12 and #q.things == 8, "twelve squares, eight in use")
	test.same(world.has(p, "Glass"), 0, "the eighth kind went in, which a crate would have refused")
end)

test.case("two chests side by side are one double chest", function()
	local p, a, b = chests({ Planks = 10, Stone = 4 })
	test.use_block(p, a)
	put_in(p, "Planks")
	test.place(p, b, "Chest")
	-- the new one shows what the first holds, and is called a double
	test.use_block(p, b)
	local q = test.asked(p)
	test.same(q.title, "Double chest")
	test.same(q.slots, 24, "twice the squares")
	test.same(count_of(q, "Planks"), 10, "the first half's planks")
	put_in(p, "Stone")
	test.use_block(p, a)
	q = test.asked(p)
	test.same(count_of(q, "Stone"), 4, "both halves share what's in it")
	-- breaking one half gives back what that half kept
	test.dig(p, b)
	test.use_block(p, a)
	q = test.asked(p)
	test.same(q.title, "Chest", "alone again")
end)

test.case("find lists what near chests hold and where, takes some out and puts things away", function()
	local p, at = crate({ Planks = 10, Stone = 3 })
	test.use_block(p, at)
	put_in(p, "Planks")
	put_in(p, "Stone", 2)
	test.command(p, "find")
	local q = test.asked(p)
	test.check(q ~= nil and q.find == true, "a search")
	test.same(#q.things, 2, "planks and stone")
	test.same(q.things[1].name, "Planks")
	test.same(q.things[1].count, 10)
	test.check(string.find(q.things[1].where, "Crate", 1, true) ~= nil and string.find(q.things[1].where, "east", 1, true) ~= nil, "says where: " .. q.things[1].where)
	-- take some of the planks out
	test.answer(p, 10000 + 0 * 100 + 6 + 1)
	test.same(world.has(p, "Planks"), 6, "six planks came out")
	test.same(held(at).Planks, 4, "four are left in the crate")
	-- put all of what they carry away: stone has a home, and so do the planks
	q = test.asked(p)
	test.check(q ~= nil and q.find == true, "asked again with what's there now")
	test.answer(p, 30000 + 1)
	test.same(world.has(p, "Planks"), 0, "the planks went home")
	test.same(held(at).Planks, 10, "all ten are back")
	test.same(world.has(p, "Stone"), 0, "and the stone")
	test.same(held(at).Stone, 3)
end)

test.case("find puts one kind away into a near crate with room, and says when nothing is near", function()
	local p, at = crate({ Planks = 5, Coal = 4 })
	test.command(p, "find")
	local q = test.asked(p)
	test.check(q ~= nil and q.find == true, "a search")
	test.same(#q.things, 0, "nothing is kept near yet")
	-- a crate that already holds something takes another kind
	test.use_block(p, at)
	put_in(p, "Planks")
	test.command(p, "find")
	q = test.asked(p)
	local c = table.find(q.choices, "Coal") :: number
	test.answer(p, 20000 + (c - 1) * 100 + 0 + 1)
	test.same(world.has(p, "Coal"), 0, "the coal went into the crate")
	test.same(held(at).Coal, 4)
	test.same(held(at).Planks, 5)
end)

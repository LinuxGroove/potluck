--!strict
-- Rainbows and the lucky pot's own tests: `potluck-server --test=rainbows`.

local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.35")
local sky = require("@potluck/sky@0.2")
local store = require("@potluck/store")

-- Rain, then sun: tries a few times (the chance isn't certain) until a bow
-- is kept. Says it.
local function after_rain(): any
	for _ = 1, 24 do
		sky.set_weather("rain", { strength = 0.7, over = 0 })
		test.wait(2)
		sky.set_weather("clear", { over = 0 })
		test.wait(2)
		if store.get("bow") then
			return store.get("bow")
		end
	end
	return nil
end

local function pot_at(b: any): vector
	return vector.create(b.at.x, b.at.y, b.at.z)
end

test.case("a rainbow comes out when the rain stops in the day, with a pot at its foot", function()
	test.daytime(0.5)
	local p = test.player("Ada", { survival = true })
	local b = after_rain()
	test.check(b ~= nil, "a rainbow came out")
	local now = sky.rainbow()
	test.check(now ~= nil, "the sky has it")
	test.check((now :: any).strength > 0, "and it shows")
	local at = pot_at(b)
	test.same(world.block(at), "Lucky pot", "the pot stands at its foot")
	local d = math.sqrt((at.x - p.position.x) ^ 2 + (at.z - p.position.z) ^ 2)
	test.check(d >= 34 and d <= 58, "a walk away: " .. d)
	test.check(string.find(test.shown(p, "rainbow") or "", "rainbow", 1, true) ~= nil, "players are told")
end)

test.case("none at night, and none when it was never raining", function()
	test.daytime(0.0)
	local p = test.player("Ada", { survival = true })
	test.same(p.name, "Ada")
	test.check(after_rain() == nil, "not at night")
	test.daytime(0.5)
	sky.set_weather("clear", { over = 0 })
	test.wait(8)
	test.same(sky.rainbow(), nil, "no rain, no rainbow")
end)

test.case("each survival player opens the pot once, and it gives finds", function()
	test.daytime(0.5)
	local ada = test.player("Ada", { survival = true })
	local bo = test.player("Bo", { survival = true })
	local b = after_rain()
	test.check(b ~= nil, "a rainbow")
	local at = pot_at(b)
	test.move(ada, at + vector.create(1.5, 0, 0.5))
	test.use_block(ada, at)
	local got = 0
	for _, n in world.pockets(ada) or {} do
		got += n
	end
	test.check(got >= 3, "finds in their pockets: " .. got)
	test.check(string.find(test.shown(ada, "rainbow") or "", "You found", 1, true) ~= nil, test.shown(ada, "rainbow") or "nothing said")
	test.use_block(ada, at)
	test.check(string.find(test.shown(ada, "rainbow") or "", "share", 1, true) ~= nil, "once only")
	test.move(bo, at + vector.create(-1.5, 0, 0.5))
	test.use_block(bo, at)
	local theirs = 0
	for _, n in world.pockets(bo) or {} do
		theirs += n
	end
	test.check(theirs >= 3, "and Bo has their own: " .. theirs)
	test.same(world.block(at), "Lucky pot", "the pot's still there for others")
end)

test.case("a creative player is told it's for survival", function()
	test.daytime(0.5)
	local p = test.player("Ada")
	local b = after_rain()
	test.check(b ~= nil, "a rainbow")
	local at = pot_at(b)
	test.move(p, at + vector.create(1.5, 0, 0.5))
	test.use_block(p, at)
	test.check(string.find(test.shown(p, "rainbow") or "", "survival", 1, true) ~= nil, test.shown(p, "rainbow") or "")
end)

test.case("the rainbow fades and the pot sinks away after", function()
	test.daytime(0.5)
	local p = test.player("Ada", { survival = true })
	test.same(p.name, "Ada")
	local b = after_rain()
	test.check(b ~= nil, "a rainbow")
	local at = pot_at(b)
	test.wait(320)
	test.same(sky.rainbow(), nil, "the bow's gone")
	test.same(world.block(at), "Lucky pot", "the pot waits a while")
	test.wait(130)
	test.same(world.block(at), "Air", "then it's gone")
	test.same(store.get("bow"), nil, "and forgotten")
end)

test.case("rainbow glass is a relic, with its story", function()
	local it = world.item("Rainbow glass") :: any
	test.check(it ~= nil and it.by == "rainbows", "an item of the rainbows'")
	test.check(type(it.relic) == "string" and #it.relic > 20, "its story")
end)

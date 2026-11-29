--!strict
-- Brewing's own tests: `potluck-server --test=brewing`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.30")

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

test.case("a clay pot over a brazier brews mending tea into a vial", function()
	local p = test.player("Ada", { survival = true, carrying = { Berries = 2, Honey = 1, ["Glass vial"] = 1 } })
	test.wait(0.5)
	local at = pot_on(p, "Brazier")
	test.use_block(p, at)
	local q = test.asked(p)
	test.check(q ~= nil and q.title == "Brewing pot", "the pot asks what to brew")
	local tea = choice(p, "Mending tea")
	test.check(tea ~= nil, "mending tea is on the list")
	test.answer(p, tea :: number)
	test.wait(0.2)
	test.same(world.has(p, "Mending tea"), 1, "a mending tea")
	test.same(world.has(p, "Glass vial"), 0, "in the vial")
	test.same(world.has(p, "Berries"), 0, "the berries went in")
	test.same(world.has(p, "Honey"), 0, "and the honey")
	-- with nothing left to brew from, it says what it needs
	test.answer(p, (choice(p, "Mending tea")) :: number)
	test.wait(0.2)
	local again = test.asked(p)
	test.check(again ~= nil and string.find(again.text, "glass vial", 1, true) ~= nil, "it wants a vial: " .. tostring(again and again.text))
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
	test.hold(p, "Mending tea")
	test.use_item(p)
	test.wait(0.3)
	test.check(test.health(p) >= before + 7, "healed: " .. before .. " to " .. test.health(p))
	test.same(world.has(p, "Mending tea"), 0, "drunk")
	test.same(world.has(p, "Glass vial"), 1, "the vial back")
end)

test.case("a digger's tonic digs faster for a while, then wears off", function()
	local p = test.player("Di", { survival = true, carrying = { ["Digger's tonic"] = 1, ["Fireheart draft"] = 1 } })
	test.wait(0.5)
	test.hold(p, "Digger's tonic")
	test.use_item(p)
	test.hold(p, "Fireheart draft")
	test.use_item(p)
	test.wait(1.5)
	test.check(math.abs(world.haste(p) - 1.6) < 0.01, "digging faster: " .. world.haste(p))
	test.check(math.abs(world.might(p) - 1.5) < 0.01, "and hitting harder: " .. world.might(p))
	test.check(string.find(test.shown(p, "brewing") or "", "Digging 3 min", 1, true) ~= nil, "it says so: " .. tostring(test.shown(p, "brewing")))
	test.wait(125)
	test.same(world.might(p), 1, "the draft's worn off")
	test.check(math.abs(world.haste(p) - 1.6) < 0.01, "but not the tonic")
	test.wait(60)
	test.same(world.haste(p), 1, "and now the tonic")
	test.same(test.shown(p, "brewing"), nil, "nothing left working")
end)

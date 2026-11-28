--!strict
-- Music boxes' own tests: `potluck-server --test=music-boxes`.

local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.27")

test.case("a music box wound in hand plays both halves of its tune", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Brass music box"] = 1 } })
	test.hold(p, "Brass music box")
	test.use_item(p, vector.create(0, 1, 0))
	test.wait(0.2)
	test.same(test.shown(p, "music"), "The brass music box plays Island waltz.")
	test.same(test.heard("brass_a"), 1, "the first half")
	test.same(test.heard("brass_b"), 0, "not the second yet")
	test.wait(3.2)
	test.same(test.heard("brass_b"), 1, "then the second")
end)

test.case("winding it again while it plays does nothing until the tune's done", function()
	local p = test.player("Ada", { survival = true, carrying = { ["Moonsilver music box"] = 1 } })
	test.hold(p, "Moonsilver music box")
	test.use_item(p, vector.create(0, 1, 0))
	test.wait(0.5)
	test.use_item(p, vector.create(0, 1, 0))
	test.wait(0.2)
	test.same(test.heard("moonsilver_a"), 1, "it doesn't start over")
	test.wait(6)
	test.use_item(p, vector.create(0, 1, 0))
	test.wait(0.2)
	test.same(test.heard("moonsilver_a"), 2, "but it plays again once it's done")
end)

test.case("every box is an item of its own, one to a slot", function()
	for _, name in { "Brass music box", "Gnome music box", "Moonsilver music box", "Wooden music box" } do
		local it = world.item(name)
		test.check(it ~= nil and it.by == "music-boxes" and it.stack == 1, name)
	end
end)

test.case("other things in hand play nothing", function()
	local p = test.player("Ada", { survival = true, carrying = { Planks = 1 } })
	test.hold(p, "Planks")
	test.use_item(p, vector.create(0, 1, 0))
	test.wait(0.2)
	test.same(test.heard("brass_a") + test.heard("gnome_a") + test.heard("moonsilver_a") + test.heard("wooden_a"), 0, "no tune")
end)

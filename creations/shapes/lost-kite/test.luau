local test = require("@potluck/test@0.18")
local world = require("@potluck/world@0.54")

local START = vector.create(192, 70, -560)

local function somebody(name)
	return test.creature(world.creatures(test.kind(name))[1])
end

-- says "Next" until the page is done
local function listen(p, lines)
	for _ = 1, lines do
		test.from_half(p, "next")
		test.wait(0.2)
	end
end

test.case("talking to Pip starts the story, and it's kept", function()
	local p = test.player("Ada")
	test.wait(2)
	local marrow = somebody("Old Marrow")
	test.use(p, marrow)
	test.wait(0.2)
	test.same(test.stage(p).camera, nil, "Old Marrow has nothing to tell yet")
	local pip = somebody("Pip")
	test.use(p, pip)
	test.wait(0.2)
	test.check(test.stage(p).camera ~= nil, "the camera comes round")
	listen(p, 3)
	test.same(test.saved(p).page, 2, "on to the second page")
	test.same(test.stage(p).camera, nil, "and the camera goes back")
end)

test.case("the top of the tower is a page of its own, and the end comes", function()
	local p = test.player("Ada", { saved = { page = 4 } })
	test.wait(2)
	test.same(world.block(START + vector.create(74, 12, 0)), "Lantern", "the lantern up there")
	test.move(p, START + vector.create(72, 12, 0))
	test.wait(0.5)
	listen(p, 2)
	test.same(test.saved(p).page, 5, "the kite is found")
	local pip = somebody("Pip")
	test.use(p, pip)
	test.wait(0.2)
	listen(p, 2)
	test.same(test.saved(p).page, 6, "the end")
	test.press(p, "again")
	test.wait(0.2)
	test.same(test.saved(p).page, 1, "and it can be told again")
end)

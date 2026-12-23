local test = require("@potluck/test@0.18")
local world = require("@potluck/world@0.54")

local C = vector.create(192, 70, -560)
local LOBBY = C + vector.create(0, 40, 0)
local BOX = C + vector.create(0, 26, 24)

local function begin()
	local a = test.player("Ada", { at = LOBBY + vector.create(0, 1, 0), survival = true })
	local b = test.player("Bo", { at = LOBBY + vector.create(2, 1, 0), survival = true })
	test.wait(35)
	-- one counts in the box, the other hides in the garden
	if vector.magnitude(a.position - BOX) < 5 then
		return a, b
	end
	return b, a
end

test.case("one counts in the box while the other hides", function()
	local seeker, hider = begin()
	test.check(vector.magnitude(seeker.position - BOX) < 5, "the seeker is in the box")
	test.check(hider.position.y < C.y + 5, "the hider is in the garden")
	test.check(test.stage(seeker).dress ~= nil, "seekers are easy to tell")
	test.hit(seeker, hider)
	test.wait(1)
	test.check(test.stage(hider).dress == nil, "nobody is found while the seeker counts")
end)

test.case("finding the last one ends the round", function()
	local seeker, hider = begin()
	test.wait(26)
	test.check(seeker.position.y < C.y + 5, "the seeker is let out")
	test.move(seeker, hider.position)
	test.hit(seeker, hider)
	test.wait(2)
	test.check(test.stage(hider).dress ~= nil, "found, and seeking")
	test.wait(12)
	test.check(seeker.position.y > C.y + 30, "back in the waiting room")
end)

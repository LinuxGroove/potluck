--!strict
-- Sleigh and reindeer's own tests: `potluck-server --test=creations/sleigh`.
-- How a hitched body is dragged and turned is tested in Rust (`tests.rs`,
-- `a_hitched_body_follows_on_a_loose_line_...`); these are the rules and the
-- creation's own start.
local test = require("@potluck/test@0.9")
local world = require("@potluck/world@0.49")

local function the(name: string): number
	return world.creatures(test.kind(name))[1]
end

test.case("they start hitched, the sleigh behind the reindeer", function()
	test.player("Ada", { survival = true })
	test.wait(1.5)
	local r, s = the("Reindeer"), the("Sleigh")
	local lead, behind = world.hitched(s)
	test.same(lead, r, "the sleigh is hitched behind the reindeer")
	local f, b = world.hitched(r)
	test.same(b, s, "and the reindeer knows what's behind it")
	test.same(f, nil, "nothing pulls the reindeer")
end)

test.case("only what has hitch points hitches, never to itself, and a harness takes one", function()
	test.player("Ada", { survival = true })
	test.wait(1.5)
	local r, s = the("Reindeer"), the("Sleigh")
	world.unhitch(s)
	local ok = world.hitch(r, s)
	test.same(ok, false, "a reindeer has no front hitch point")
	local ok2, why = world.hitch(s, s)
	test.same(ok2, false, "not to itself")
	test.check(why ~= nil, "with a reason")
	test.check(world.hitch(s, r), "the sleigh behind the reindeer")
end)

test.case("letting go frees both, and it can be hitched again", function()
	test.player("Ada", { survival = true })
	test.wait(1.5)
	local r, s = the("Reindeer"), the("Sleigh")
	test.check(world.unhitch(s), "let go")
	test.same(world.unhitch(s), false, "nothing left to let go")
	local lead, _ = world.hitched(s)
	test.same(lead, nil, "free")
	test.check(world.hitch(s, r, { slack = 1, rigid = true }), "hitched again, rigidly")
	local _, behind = world.hitched(r)
	test.same(behind, s, "the reindeer has it behind")
end)

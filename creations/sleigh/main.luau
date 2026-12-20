--!strict
-- Sleigh and reindeer: the example for hitching (world 0.49). The reindeer's
-- kind says where it pulls (`hitch.back`, behind its middle) and the
-- sleigh's where it's pulled (`hitch.front`, at the tongue); `self:hitch`
-- joins them, and a player can hitch or free them with Crouch and Interact.
-- Once hitched, the game drags the sleigh after the reindeer on a loose line.

local world = require("@potluck/world@0.49")
local tweak = require("@potluck/tweak")

local knobs = tweak {
	slack = { 0.6, min = 0, max = 3, label = "Spare line", order = 1 },
	speed = { 3.5, min = 1.5, max = 7, label = "How fast the reindeer goes", order = 2 },
}

local WOOD, TRIM, RED = "#6a3a1c", "#d8c8a0", "#a82a2a"

local Reindeer = world.creature {
	name = "Reindeer",
	speed = knobs.speed,
	count = 1,
	home = "green",
	rideable = true,
	seat = 1.5,
	size = { 0.7, 1.9, 0.7 },
	hitch = { back = -0.9 },
	behaviors = { wander = false },
	body = {
		{ "body", size = { 0.6, 0.62, 1.3 }, at = { 0, 1.05, 0.1 }, color = "#8a5a34" },
		{ "chest", size = { 0.5, 0.4, 0.3 }, at = { 0, 1.0, -0.5 }, color = "#e8dcc8" },
		{ "neck", size = { 0.28, 0.56, 0.3 }, at = { 0, 1.5, -0.62 }, color = "#8a5a34", head = true },
		{ "head", size = { 0.32, 0.32, 0.5 }, at = { 0, 1.8, -0.85 }, color = "#8a5a34", head = true },
		{ "nose", size = { 0.14, 0.14, 0.1 }, at = { 0, 1.78, -1.14 }, color = RED, head = true },
		{ "antler_left", size = { 0.06, 0.5, 0.06 }, at = { -0.14, 2.2, -0.78 }, color = TRIM, head = true },
		{ "antler_right", size = { 0.06, 0.5, 0.06 }, at = { 0.14, 2.2, -0.78 }, color = TRIM, head = true },
		{ "tine_left", size = { 0.3, 0.05, 0.05 }, at = { -0.26, 2.3, -0.78 }, color = TRIM, head = true },
		{ "tine_right", size = { 0.3, 0.05, 0.05 }, at = { 0.26, 2.3, -0.78 }, color = TRIM, head = true },
		{ "harness", size = { 0.66, 0.1, 0.12 }, at = { 0, 1.2, 0.5 }, color = RED },
		{ "tail", size = { 0.12, 0.14, 0.1 }, at = { 0, 1.2, 0.8 }, color = "#e8dcc8" },
		{ "leg_front_left", size = { 0.14, 0.8, 0.14 }, at = { -0.18, 0.4, -0.4 }, color = "#6a4224", leg = true },
		{ "leg_front_right", size = { 0.14, 0.8, 0.14 }, at = { 0.18, 0.4, -0.4 }, color = "#6a4224", leg = true },
		{ "leg_back_left", size = { 0.14, 0.8, 0.14 }, at = { -0.18, 0.4, 0.6 }, color = "#6a4224", leg = true },
		{ "leg_back_right", size = { 0.14, 0.8, 0.14 }, at = { 0.18, 0.4, 0.6 }, color = "#6a4224", leg = true },
	},
}

local Sleigh = world.creature {
	name = "Sleigh",
	speed = 0,
	count = 1,
	home = "green",
	rideable = true,
	seat = 0.9,
	size = { 0.6, 1.0, 0.6 },
	-- the tongue's tip, ahead of its middle
	hitch = { front = 1.2 },
	behaviors = { wander = false },
	body = {
		{ "floor", size = { 1.0, 0.12, 1.8 }, at = { 0, 0.25, 0 }, color = WOOD },
		{ "runner_left", size = { 0.1, 0.1, 2.0 }, at = { -0.55, 0.06, 0.05 }, color = TRIM },
		{ "runner_right", size = { 0.1, 0.1, 2.0 }, at = { 0.55, 0.06, 0.05 }, color = TRIM },
		{ "strut_left", size = { 0.08, 0.16, 0.1 }, at = { -0.55, 0.16, -0.5 }, color = TRIM },
		{ "strut_right", size = { 0.08, 0.16, 0.1 }, at = { 0.55, 0.16, -0.5 }, color = TRIM },
		{ "strut_back_left", size = { 0.08, 0.16, 0.1 }, at = { -0.55, 0.16, 0.6 }, color = TRIM },
		{ "strut_back_right", size = { 0.08, 0.16, 0.1 }, at = { 0.55, 0.16, 0.6 }, color = TRIM },
		{ "side_left", size = { 0.1, 0.4, 1.4 }, at = { -0.5, 0.5, 0.2 }, color = RED },
		{ "side_right", size = { 0.1, 0.4, 1.4 }, at = { 0.5, 0.5, 0.2 }, color = RED },
		{ "back", size = { 1.0, 0.6, 0.1 }, at = { 0, 0.6, 0.85 }, color = RED },
		{ "seat", size = { 0.8, 0.1, 0.4 }, at = { 0, 0.4, 0.55 }, color = "#e8dcc8" },
		{ "tongue", size = { 0.1, 0.1, 0.7 }, at = { 0, 0.3, -1.0 }, color = WOOD },
	},
}

-- a new sleigh hitches itself, once, behind the first reindeer with a free harness
function Sleigh:tick()
	if self.tried then
		return
	end
	self.tried = true
	for _, id in world.creatures(Reindeer) do
		if world.hitch(self.id, id, { slack = knobs.slack }) then
			return
		end
	end
end

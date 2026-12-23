--!strict
-- Gnome Gardener: keeps the Green in flowers, a few at a time, and tells
-- anyone who asks how things work around here (a question with choices,
-- from @potluck/ui). Players in survival hear how to get by instead of how
-- to play together (world.pockets is nil in creative). Each player is
-- greeted once, the first time they come to this world, with the island's
-- story and where to start.

local world = require("@potluck/world@0.3")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.1")
local sound = require("@potluck/sound@0.1")
local store = require("@potluck/store")

local knobs = tweak {
	hat = { "#c0392b", label = "Hat color", order = 1 },
	coat = { "#2f6f8f", label = "Coat color", order = 2 },
	plant = { true, label = "Plants flowers", order = 3 },
}

local Gnome = world.creature {
	name = "Gnome Gardener",
	speed = 1.6,
	count = 2,
	home = "green",
	body = {
		{ "boots", size = { 0.44, 0.16, 0.34 }, at = { 0, 0.08, -0.02 }, color = "#4a3424" },
		{ "coat", size = { 0.5, 0.5, 0.4 }, at = { 0, 0.41, 0 }, color = knobs.coat },
		{ "belt", size = { 0.52, 0.06, 0.42 }, at = { 0, 0.42, 0 }, color = "#2b1f16" },
		{ "head", size = { 0.38, 0.34, 0.34 }, at = { 0, 0.83, -0.02 }, color = "#f0c9a6", head = true },
		{ "beard", size = { 0.34, 0.28, 0.1 }, at = { 0, 0.68, -0.2 }, color = "#f4f1e8", head = true },
		{ "nose", size = { 0.1, 0.1, 0.08 }, at = { 0, 0.82, -0.22 }, color = "#e8a888", head = true },
		{ "hat", size = { 0.42, 0.18, 0.4 }, at = { 0, 1.07, 0 }, color = knobs.hat, head = true },
		{ "hat_tip", size = { 0.24, 0.22, 0.24 }, at = { 0, 1.26, 0.04 }, color = knobs.hat, head = true },
		{ "arm_left", size = { 0.12, 0.36, 0.14 }, at = { -0.31, 0.42, 0 }, color = knobs.coat, leg = true },
		{ "arm_right", size = { 0.12, 0.36, 0.14 }, at = { 0.31, 0.42, 0 }, color = knobs.coat, leg = true },
	},
}

local FLOWERS = { "Red flower", "Blue flower", "White flower", "Violet flower" }

-- the island's story, told to newcomers and to anyone who asks
local STORY = "This island had greens like this one once, warm with hearths and full of neighbors. Three of them went cold long ago: one by the shore, one in the woods and one up on the heights.\n\nLight them again and the island starts telling its secrets. Hazel keeps the relics you find, and something under the deepest vaults keeps the dark."

-- what to ask about, and what a gardener says
local TOPICS = {
	{
		"Making things",
		"Everything here is a creation someone made. Even me!\n\nLook inside anything to read how it works (L, or D-pad left on a pad). Tweak turns its knobs, no code needed, and Remix gives you a copy of your own to change in any editor.",
	},
	{
		"Sharing",
		"Share a creation from Look inside and you get a code. Your friends type it in Enter a code.\n\nShare it to Everyone and it goes on the market, once a moderator has had a look.",
	},
	{
		"The arches",
		"The four arches on the north side of the Green show what friends brought into this world, and what the market has: favorites of the jams, this week's jam and what's trending.\n\nWalk up to one and Interact to bring it in.",
	},
	{
		"Exploring",
		STORY .. "\n\nTo light a cold green, take a lantern and something from nearby to its hearth, and use it there. Each gives you something back.",
	},
	{
		"Playing together",
		"Share your world from the pause menu, or join theirs. Servers on the market are always on.\n\nRide a mossback if you dare, and try the Rodeo Ram by the paddock.",
	},
}

-- for survival players, in place of the last
local GETTING_BY = {
	"Getting by",
	"Break blocks to gather them. Any table is a workbench: Interact on it to make planks, lights, tools, even a hot air balloon. Crates keep your things.\n\nInteract on grass to dig farmland, and plant wheat or carrots. Keep food with you, and a lantern by your door: Gloomlings can't bear light.",
}

local function ask(gnome: any?, player)
	local topics = table.clone(TOPICS)
	if world.pockets(player) ~= nil then
		topics[#topics] = GETTING_BY
	end
	local choices = {}
	for _, t in topics do
		table.insert(choices, t[1])
	end
	ui.ask(player, { title = "Gnome Gardener", text = "Hello! What would you like to know?", choices = choices }, function(who, choice)
		local topic = choice and topics[choice]
		if not topic then
			if gnome then
				gnome:say("Happy gardening!")
			end
			return
		end
		ui.ask(who, { title = topic[1], text = topic[2], choices = { "Something else", "Thanks!" } }, function(again, more)
			if more == 1 then
				ask(gnome, again)
			elseif gnome then
				gnome:say("Happy gardening!")
			end
		end)
	end)
end

function Gnome:spawned()
	self.chore = world.random(5, 20)
end

-- a flower on bare grass near the middle of the Green, if there's room
local function plant_near(center: vector): vector?
	for _ = 1, 4 do
		local x = math.floor(center.x + world.random(-10, 10))
		local z = math.floor(center.z + world.random(-10, 10))
		local y = world.top(x, z)
		local ground = vector.create(x, y, z)
		local above = vector.create(x, y + 1, z)
		if world.block(ground) == "Grass" and world.block(above) == "Air" then
			-- keep it a garden, not a meadow: one flower in each patch
			local crowded = false
			for _, f in FLOWERS do
				if world.find_block(above, 3, f) then
					crowded = true
					break
				end
			end
			if not crowded then
				world.set_block(above, FLOWERS[math.floor(world.random(1, #FLOWERS + 1))])
				return above
			end
		end
	end
	return nil
end

function Gnome:tick(dt: number)
	self.chore -= dt
	if self.chore <= 0 then
		self.chore = world.random(30, 60)
		if knobs.plant then
			local spot = plant_near(world.spot("green") or self.position)
			if spot then
				self:walk_to(spot, 1.6)
				self:say("There we are.")
				sound.play("dig", { at = self, volume = 0.5 })
				return
			end
		end
	end
	local p = world.nearest_player(self.position, 5)
	if p then
		self:stop()
		self:face(p.position)
	else
		self:wander()
	end
end

function Gnome:used(player)
	self:face(player.position)
	self:say("Hello there!")
	sound.play("chime", { at = self, volume = 0.5 })
	ask(self, player)
end

function Gnome:hit(player)
	self:hop(0.6)
	self:say("Mind the petunias!")
end

-- a welcome the first time each player comes to this world; the names are
-- kept, a few thousand at most
local greeted: { [string]: boolean } = store.get("greeted") or {}

local function welcome(player)
	if greeted[player.name] then
		return
	end
	greeted[player.name] = true
	local n = 0
	for _ in greeted do
		n += 1
	end
	if n > 3000 then
		greeted = { [player.name] = true }
	end
	store.set("greeted", greeted)
	-- give the world a moment to arrive around them
	world.after(6, function()
		local start = if world.pockets(player) ~= nil
			then "Start small: break a tree for wood, make tools at a workbench, and keep a light by you at night."
			else "In creative you have every block, so build anything. Survival worlds are where the story is played."
		ui.ask(player, {
			title = "Welcome to the Green",
			text = STORY .. "\n\n" .. start .. " Your goals (J, or Pause then Goals) say what's next.",
			choices = { "Ask the gardeners more", "Let's go" },
		}, function(who, choice)
			if choice == 1 then
				ask(nil, who)
			end
		end)
	end)
end

world.on("player_joined", welcome)
-- whoever was here before the gardeners started (the host, in a new world)
world.after(0.2, function()
	for _, p in world.players() do
		welcome(p)
	end
end)

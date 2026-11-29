--!strict
-- Glimmerflies: a glimmer cocoon turns up now and then in a gloom nest
-- (Gloom Hollow) or a crystal bud (Crystal Grottos). Hold it and Interact
-- looking at the sky, and a glimmerfly comes out: a little moth whose
-- glowing tail lights what's around it (a part's `light`, world 0.27), so
-- world.find_light finds it and gloomlings and crawlers keep away. It
-- follows whoever hatched it, a little over their head, and comes back
-- to them if they get far ahead. Use it to have it stay where it is and
-- light the spot, or to follow again. Each player has one, kept by name
-- in the store, and it comes back with them when they come back.

local world = require("@potluck/world@0.27")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	bright = { 0.55, min = 0.1, max = 1, label = "How brightly a glimmerfly glows", order = 1 },
	glow = { "#b8ffd0", label = "Its glow's color", order = 2 },
}

local COCOON = "Glimmer cocoon"
local FAR = 20 -- further from its player than this, it comes back to them
local ABOVE = 2.1 -- how high over its player's feet it flies

local Glimmerfly = world.creature {
	name = "Glimmerfly",
	flies = true,
	speed = 4,
	count = 0,
	home = "here",
	size = { 0.4, 0.4, 0.4 },
	body = {
		{ "body", size = { 0.12, 0.12, 0.26 }, at = { 0, 0.2, 0 }, color = "#3a4a40" },
		{ "head", size = { 0.12, 0.11, 0.1 }, at = { 0, 0.22, -0.17 }, color = "#2a3530", head = true },
		{ "eye", size = { 0.03, 0.03, 0.02 }, at = { -0.04, 0.24, -0.225 }, color = "#101010" },
		{ "eye", size = { 0.03, 0.03, 0.02 }, at = { 0.04, 0.24, -0.225 }, color = "#101010" },
		{ "wing", size = { 0.3, 0.02, 0.2 }, at = { -0.2, 0.27, -0.02 }, color = "#dceef4", leg = true },
		{ "wing", size = { 0.3, 0.02, 0.2 }, at = { 0.2, 0.27, -0.02 }, color = "#dceef4", leg = true },
		{ "tail", size = { 0.14, 0.14, 0.16 }, at = { 0, 0.19, 0.19 }, color = knobs.glow, light = knobs.bright },
	},
}

-- ---- what's kept ----

-- each player's glimmerfly, by their name: where it stays, if it's been
-- told to stay
type Pet = { stay: vector? }
local pets: { [string]: Pet } = store.get("pets") or {}

local function save()
	store.set("pets", pets)
end

-- whose each glimmerfly is, by its id, until its first tick keeps it
local owner_of: { [number]: string } = {}

local function tell(player, text: string)
	ui.show(player, "glimmer", text, { at = "bottom" })
	world.after(4, function()
		ui.hide(player, "glimmer")
	end)
end

local function player_named(name: string)
	for _, p in world.players() do
		if p.name == name then
			return p
		end
	end
	return nil
end

-- the glimmerfly that's this player's, if it's out
local function fly_of(name: string): number?
	for _, id in world.creatures(Glimmerfly) do
		if owner_of[id] == name then
			return id
		end
	end
	return nil
end

-- what a glimmerfly flies through
local function open(at: vector): boolean
	local b = world.block(at)
	return b == "Air" or b == "Water"
end

-- where it flies over a player: over their head, or lower where the roof
-- is low (in a tunnel)
local function over(p, x: number, z: number): vector
	for _, h in { ABOVE, 1.5, 1.0 } do
		local at = p.position + vector.create(x, h, z)
		if open(at) then
			return at
		end
	end
	return p.position + vector.create(0, 1.0, 0)
end

local function bring(name: string, at: vector)
	owner_of[world.spawn(Glimmerfly, at)] = name
end

-- out around each player who has one, where it stays or by them
local function bring_out(p)
	local pet = pets[p.name]
	if pet and not fly_of(p.name) then
		bring(p.name, pet.stay or over(p, 0.8, 0.6))
	end
end

-- ---- flying ----

function Glimmerfly:tick(dt: number)
	if not self.owner then
		self.owner = owner_of[self.id]
	end
	local name = self.owner :: string?
	if not name then
		self:remove()
		return
	end
	owner_of[self.id] = name
	local p = player_named(name)
	local pet = pets[name]
	if not p or not pet then
		owner_of[self.id] = nil
		self:remove()
		return
	end
	local want: vector
	if pet.stay then
		-- hovering where it was told, rising and falling a little
		want = pet.stay + vector.create(0, math.sin(world.time() * 1.1 + self.id) * 0.12, 0)
	else
		-- a slow circle over its player's head
		local a = world.time() * 0.35 + self.id
		want = over(p, math.cos(a) * 1.1, math.sin(a) * 1.1) + vector.create(0, math.sin(world.time() * 1.3) * 0.12, 0)
		if vector.magnitude(want - self.position) > FAR then
			-- left behind: it finds them again
			owner_of[self.id] = nil
			self:remove()
			bring(name, want)
			return
		end
	end
	local off = want - self.position
	local far = vector.magnitude(vector.create(off.x, 0, off.z))
	if far > 0.4 then
		self:walk_to(want, if far > 5 then 7 else 3)
	end
	self:climb(math.clamp(off.y * 1.5, -3, 3))
end

function Glimmerfly:used(player)
	local name = self.owner :: string?
	if name ~= player.name then
		tell(player, if name then name .. "'s glimmerfly." else "A glimmerfly.")
		return
	end
	local pet = pets[name]
	if not pet then
		return
	end
	if pet.stay then
		pet.stay = nil
		tell(player, "Your glimmerfly follows you again.")
	else
		pet.stay = self.position
		tell(player, "Your glimmerfly stays here. Use it again to bring it.")
	end
	save()
	sound.play("flutter", { at = self.position, volume = 0.5 })
end

-- ---- hatching ----

world.on("item_used", function(player, item: string?)
	if item ~= COCOON then
		return
	end
	if pets[player.name] then
		tell(player, "Your glimmerfly is with you already.")
		return
	end
	if not world.take(player, COCOON, 1) then
		return
	end
	pets[player.name] = {}
	save()
	bring(player.name, over(player, 0, -0.6))
	sound.play("flutter", { at = player.position, volume = 0.6 })
	sound.play("chime", { at = player.position, volume = 0.3, pitch = 1.5, caption = "A cocoon opens" })
	tell(player, "A glimmerfly comes out of the cocoon to light your way.")
end)

-- it goes when its player does (on its next tick), and comes back with them
world.on("player_joined", bring_out)

-- after a reload, the glimmerflies still out keep their owners (each
-- keeps its own as a field); anyone here whose isn't out gets it back
world.after(0.2, function()
	for _, p in world.players() do
		bring_out(p)
	end
end)

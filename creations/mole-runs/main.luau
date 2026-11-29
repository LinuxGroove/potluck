--!strict
-- Mole Runs: out in the meadows, far from the Green, a line of fresh
-- molehills turns up on the grass near a player now and then, marking a
-- mole run a few blocks under it. Under each hill the earth is loose (a
-- block of dirt, then the run), so digging down through one drops you in.
-- The run winds from hill to hill and ends at a den: a round room in the
-- earth, lit by a few glowcaps, where the old moles keep their hoard.
--
-- The hoard, in a nest of hay in the middle of the den (a plain hay block,
-- known by where it is), gives what the moles turned up
-- once: seeds, flint, glass, berries, an apple, raw gold, old coins (the
-- Curator's) and now and then a lost ring, a relic (an item of this
-- creation's) that the Curator on the Green collects. Two moles live in
-- each den while someone's near; use one with berries in hand and it takes
-- one, goes off, and comes back with something small, once every few
-- minutes.
--
-- Where each run is, its hills and whether its hoard still holds something
-- are kept with @potluck/store, so each is dug once. Only grass, earth and
-- stone are dug.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	apart = { 160, min = 50, max = 800, label = "How far apart mole runs are", order = 1 },
	hills = { 6, min = 3, max = 10, label = "Molehills on each", order = 2 },
	prizes = { 1, min = 0.5, max = 3, label = "How much is in the hoards", order = 3 },
	fur = { "#4b4038", label = "Fur color", order = 4 },
}

local HILL, HOARD = "Molehill", "Hay"
local MOST = 64 -- runs a world keeps track of
local DEPTH = 3 -- how far under the grass the run goes
local DEN = 2 -- the den's half width
local SPACING = 3.5 -- between hills

-- what may be dug, and what a hill may stand on
local EARTH: { [string]: boolean } = { Dirt = true, Grass = true, Stone = true, Gravel = true, Sand = true, Slate = true, ["Coal ore"] = true, ["Copper ore"] = true, ["Iron ore"] = true }
local PLANTS: { [string]: boolean } = { Air = true, ["Tall grass"] = true, Fern = true, ["Red flower"] = true, ["White flower"] = true, ["Blue flower"] = true, ["Violet flower"] = true }
local UP = vector.create(0, 1, 0)

-- ---- what's in the hoards ----

type Prize = { thing: string, chance: number, least: number, most: number }
local PRIZES: { Prize } = {
	{ thing = "Seeds", chance = 0.7, least = 2, most = 6 },
	{ thing = "Flint", chance = 0.5, least = 1, most = 3 },
	{ thing = "Glass", chance = 0.4, least = 1, most = 3 },
	{ thing = "Berries", chance = 0.4, least = 2, most = 5 },
	{ thing = "Apple", chance = 0.3, least = 1, most = 2 },
	{ thing = "Raw gold", chance = 0.3, least = 1, most = 2 },
	{ thing = "Old coin", chance = 0.5, least = 1, most = 3 },
	{ thing = "Lost ring", chance = 0.35, least = 1, most = 1 },
}
-- what a mole fetches for a berry
local FETCH: { Prize } = {
	{ thing = "Seeds", chance = 0.45, least = 1, most = 3 },
	{ thing = "Flint", chance = 0.25, least = 1, most = 1 },
	{ thing = "Old coin", chance = 0.2, least = 1, most = 1 },
	{ thing = "Raw gold", chance = 0.1, least = 1, most = 1 },
}
local HOARD_XP, FETCH_XP = 5, 1
local FETCH_EVERY = 180 -- seconds between a mole's fetches

-- ---- what's kept ----

-- each run: its den's middle on the floor, its hills, whether it's dug and
-- its hoard still full, and while it's being dug, the run's cells
type Run = { at: vector, hills: { vector }, built: boolean, hoard: boolean, cells: { vector }? }
local runs: { Run } = store.get("runs") or {}

local function save()
	store.set("runs", runs)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether a thing is in this world: old coins are the Curator's.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "moles", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "moles")
		end
	end)
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function cell(at: vector): vector
	return v(math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- ---- finding a place ----

-- Where a hill can go at (x, z): the grass on top, with only plants over
-- it and earth under it down past the run. Says the grass's height.
local function grass_at(x: number, z: number): number?
	local y = world.top(x, z)
	if world.block(v(x, y, z)) ~= "Grass" or not PLANTS[world.block(v(x, y + 1, z))] then
		return nil
	end
	for d = 1, DEPTH + 2 do
		if not EARTH[world.block(v(x, y - d, z))] then
			return nil
		end
	end
	return y
end

-- A line of hills from near a player, wandering, and the den past its end;
-- nil if the meadow isn't open grass all the way.
local function lay_out(p): (vector?, { vector }?)
	local a = world.random(0, 2 * math.pi)
	local r = world.random(8, 14)
	local x, z = p.position.x + math.cos(a) * r, p.position.z + math.sin(a) * r
	local heading = world.random(0, 2 * math.pi)
	local hills: { vector } = {}
	for _ = 1, math.floor(knobs.hills) do
		local gx, gz = math.floor(x), math.floor(z)
		local y = grass_at(gx, gz)
		if not y then
			return nil, nil
		end
		table.insert(hills, v(gx, y, gz))
		heading += world.random(-0.6, 0.6)
		x += math.cos(heading) * SPACING
		z += math.sin(heading) * SPACING
	end
	-- the den, a little past the last hill, a step deeper than the run
	x += math.cos(heading) * 2
	z += math.sin(heading) * 2
	local dx, dz = math.floor(x), math.floor(z)
	local y = grass_at(dx, dz)
	if not y then
		return nil, nil
	end
	local den = v(dx, y - DEPTH - 2, dz)
	for ox = -DEN - 1, DEN + 1 do
		for oz = -DEN - 1, DEN + 1 do
			for oy = -1, 3 do
				if not EARTH[world.block(den + v(ox, oy, oz))] then
					return nil, nil
				end
			end
		end
	end
	return den, hills
end

local function far_from_others(pos: vector, apart: number): boolean
	for _, r in runs do
		if flat(r.at, pos) < apart then
			return false
		end
	end
	return true
end

-- The run's cells (two high): from under each hill to the next, and on to
-- the den, a step at a time.
local function run_cells(den: vector, hills: { vector }): { vector }
	local out: { vector } = {}
	local seen: { [string]: boolean } = {}
	local function add(c: vector)
		local k = key(c)
		if not seen[k] then
			seen[k] = true
			table.insert(out, c)
		end
	end
	local points = {}
	for _, h in hills do
		table.insert(points, v(h.x, h.y - DEPTH, h.z))
	end
	table.insert(points, den)
	local last: vector? = nil
	for i = 1, #points - 1 do
		local a, b = points[i], points[i + 1]
		local n = math.max(1, math.ceil(math.max(math.abs(b.x - a.x), math.abs(b.z - a.z))))
		for t = 0, n do
			local c = cell(a + (b - a) * (t / n) + v(0.5, 0.5, 0.5))
			-- a step across a corner goes around it, so the way stays open
			local prev = last
			if prev and c.x ~= prev.x and c.z ~= prev.z then
				add(v(c.x, prev.y, prev.z))
			end
			add(c)
			last = c
		end
	end
	return out
end

-- ---- digging it ----

type Work = { at: vector, name: string }
local work: { Work } = {}
local done = 0
local digging: Run? = nil

local function plan(r: Run)
	work, done = {}, 0
	local function put(at: vector, name: string)
		table.insert(work, { at = at, name = name })
	end
	for _, c in r.cells or {} do
		put(c, "")
		put(c + UP, "")
	end
	-- under each hill the earth is loose: a block of dirt, then down to the run
	for _, h in r.hills do
		put(h, "Dirt")
		for d = 1, DEPTH - 1 do
			put(h - UP * d, "")
		end
		put(h + UP, HILL)
	end
	-- the den: a round room in the earth, with glowcaps and the hoard's nest
	for ox = -DEN, DEN do
		for oz = -DEN, DEN do
			if ox * ox + oz * oz <= DEN * DEN + 1 then
				for oy = 0, 2 do
					put(r.at + v(ox, oy, oz), "")
				end
				put(r.at + v(ox, -1, oz), "Dirt")
			end
		end
	end
	put(r.at + v(0, 0, 0), HOARD)
	put(r.at + v(DEN, 0, 0), "Glowcap")
	put(r.at + v(-DEN, 0, 1), "Glowcap")
end

local function step()
	local last = math.min(done + 200, #work)
	for i = done + 1, last do
		local w = work[i]
		local b = world.block(w.at)
		if w.name == "" then
			if EARTH[b] or b == "Glowcap" then
				world.set_block(w.at, "Air")
			end
		elseif w.name == HILL then
			if PLANTS[b] then
				world.set_block(w.at, HILL)
			end
		elseif EARTH[b] or b == "Air" then
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		local r = digging
		if r then
			r.built = true
			r.cells = nil
			digging = nil
			save()
		end
	end
end

-- ---- the den's moles ----

local Mole = world.creature {
	name = "Den mole",
	speed = 1.2,
	count = 0,
	home = "here",
	size = { 0.5, 0.4, 0.7 },
	behaviors = {
		chatter = { "*sniff sniff*", "*snuffle*", "*scratches at the earth*" },
		sound = "rustle",
		follow_food = "Berries",
	},
	body = {
		{ "body", size = { 0.5, 0.34, 0.66 }, at = { 0, 0.22, 0.04 }, color = knobs.fur },
		{ "head", size = { 0.32, 0.26, 0.26 }, at = { 0, 0.24, -0.38 }, color = knobs.fur, head = true },
		{ "nose", size = { 0.12, 0.1, 0.1 }, at = { 0, 0.24, -0.55 }, color = "#e7a0a8", head = true },
		{ "whiskers", size = { 0.34, 0.02, 0.02 }, at = { 0, 0.22, -0.52 }, color = "#d8d0c8", head = true },
		{ "paw_left", size = { 0.18, 0.08, 0.2 }, at = { -0.3, 0.06, -0.24 }, color = "#e7a0a8", leg = true },
		{ "paw_right", size = { 0.18, 0.08, 0.2 }, at = { 0.3, 0.06, -0.24 }, color = "#e7a0a8", leg = true },
	},
}

-- the den each mole lives in, by creature, and when each last fetched
local den_of: { [number]: number } = {}
local fetched: { [number]: number } = {}

local function den_near(pos: vector, reach: number): number?
	for i, r in runs do
		if vector.magnitude(pos - r.at) < reach then
			return i
		end
	end
	return nil
end

function Mole:spawned()
	self.den = den_near(self.position, 6)
	self.look_in = world.random(0, 1)
end

function Mole:tick(dt: number)
	if self.den then
		den_of[self.id] = self.den
	end
	self.look_in -= dt
	if self.look_in > 0 then
		return
	end
	self.look_in = 2
	-- nobody near: it goes, and comes back when someone does
	if not world.nearest_player(self.position, 60) then
		den_of[self.id] = nil
		self:remove()
	end
end

local function roll(list: { Prize }, scale: number): { { thing: string, n: number } }
	local out = {}
	for _, p in list do
		if exists(p.thing) and world.random() < math.min(1, p.chance * scale) then
			local n = math.floor(world.random(p.least, p.most + 0.999) * scale)
			table.insert(out, { thing = p.thing, n = math.clamp(n, 1, if p.most == 1 then 1 else 64) })
		end
	end
	return out
end

function Mole:used(player)
	if world.pockets(player) == nil or world.held(player) ~= "Berries" then
		return
	end
	local last = fetched[self.id] or -math.huge
	if world.time() - last < FETCH_EVERY then
		tell(player, "The mole's full of berries for now.")
		return
	end
	if not world.take(player, "Berries", 1) then
		return
	end
	fetched[self.id] = world.time()
	self:say("*munch*")
	sound.play("rustle", { at = self, caption = "A mole goes off digging" })
	local me = self
	world.after(3, function()
		local finds = roll(FETCH, 1)
		local f = finds[1] or { thing = "Seeds", n = 1 }
		local n = world.give(player, f.thing, f.n)
		if n > 0 then
			world.reward(player, FETCH_XP)
			tell(player, "The mole brings you " .. n .. " " .. string.lower(f.thing) .. ".")
			pcall(function()
				me:say("*proud snuffle*")
			end)
		end
	end)
end

-- ---- the hoard ----

-- what's still in hoards players' pockets were too full for, by run
local leftover: { [string]: { { thing: string, n: number } } } = {}

local function say(finds): string
	local parts = {}
	for _, f in finds do
		table.insert(parts, f.n .. " " .. string.lower(f.thing))
	end
	return table.concat(parts, ", ")
end

local function rummage(player, r: Run)
	local k = key(r.at)
	local finds = leftover[k] or roll(PRIZES, knobs.prizes)
	if #finds == 0 then
		finds = { { thing = "Seeds", n = 3 } }
	end
	local got, still = {}, {}
	for _, f in finds do
		local n = world.give(player, f.thing, f.n)
		if n > 0 then
			table.insert(got, { thing = f.thing, n = n })
		end
		if n < f.n then
			table.insert(still, { thing = f.thing, n = f.n - n })
		end
	end
	if #got > 0 then
		ui.ask(player, { title = "The mole hoard", text = "You found " .. say(got) .. "." }, function() end)
	end
	if #still > 0 then
		leftover[k] = still
		tell(player, "Your pockets are full.")
		return
	end
	leftover[k] = nil
	r.hoard = false
	save()
	world.reward(player, HOARD_XP)
	sound.play("sparkle", { at = r.at, caption = "Treasure in the mole hoard" })
	tell(player, "You've found the moles' hoard.")
end

world.drops(HILL, { gives = "Dirt" })

-- the run whose den's nest is at at, if it's there
local function nest_at(at: vector): Run?
	local i = den_near(at, 3)
	local r = i and runs[i]
	if r and key(r.at) == key(at) then
		return r
	end
	return nil
end

world.on("block_used", function(player, at: vector, block: string)
	local r = if block == HOARD then nest_at(at) else nil
	if not r then
		return
	end
	if world.pockets(player) == nil then
		tell(player, "Mole hoards hold prizes for survival.")
	elseif r.hoard then
		rummage(player, r)
	else
		tell(player, "Just old hay now.")
	end
end)

world.on("block_broken", function(player, at: vector, block: string)
	local r = if block == HOARD then nest_at(at) else nil
	if r and r.hoard and world.pockets(player) ~= nil then
		rummage(player, r)
		r.hoard = false
		leftover[key(r.at)] = nil
		save()
	end
end)

-- ---- watching players ----

local told: { [string]: boolean } = {}
local turn = 0
world.every(0.1, function()
	if #work > 0 then
		step()
		return
	end
	turn += 1
	-- a word to whoever comes on a run's hills or its den, and moles in the
	-- dens somebody's near
	if turn % 10 == 0 then
		local live: { [number]: number } = {}
		for id, i in den_of do
			live[i] = (live[i] or 0) + 1
		end
		den_of = {}
		for i, r in runs do
			if r.built then
				local near = nil
				for _, p in world.players() do
					if vector.magnitude(p.position - r.at) < 40 then
						near = p
					end
					local k = p.name .. "/" .. i
					if not told[k] then
						for _, h in r.hills do
							if flat(p.position, h) < 4 and math.abs(p.position.y - h.y) < 4 then
								told[k] = true
								tell(p, "Fresh molehills. There's a mole run under here.")
								break
							end
						end
					end
				end
				if near and (live[i] or 0) == 0 then
					for n = 1, 2 do
						pcall(world.spawn, Mole, r.at + v(if n == 1 then 1.5 else -0.5, 0.05, 0.5))
					end
				end
			end
		end
	end
	if turn % 30 ~= 0 then
		return
	end
	local players = world.players()
	if #players == 0 or #runs >= MOST then
		return
	end
	local p = players[(turn // 30) % #players + 1]
	local pos = p.position
	-- the Long Dusk has finds of its own
	if world.place(pos) == "dusk" then
		return
	end
	-- only out on the grass, well away from the Green
	if world.top(pos.x, pos.z) > pos.y + 1 then
		return
	end
	for _, name in { "green", "start" } do
		local at = world.spot(name)
		if at and flat(pos, at) < 90 then
			return
		end
	end
	if not far_from_others(pos, knobs.apart) then
		return
	end
	local den, hills = nil, nil
	for _ = 1, 6 do
		den, hills = lay_out(p)
		if den then
			break
		end
	end
	if den and hills then
		local r: Run = { at = den, hills = hills, built = false, hoard = true, cells = run_cells(den, hills) }
		table.insert(runs, r)
		digging = r
		plan(r)
		save()
	end
end)

-- a run left half dug (the world stopped mid-way) is dug on
for _, r in runs do
	if not r.built then
		digging = r
		plan(r)
		break
	end
end

world.on("player_left", function(p)
	shown[p.id] = nil
end)

--!strict
-- Power: generators, cables and things that need watts, next to Circuits.
-- Specification by Phqen1x; plan in docs/power.md.
--
-- Circuits carries a signal, on or off. Power carries watts, with a budget.
-- Power cable joins into grids (with anything that gives or uses power
-- touching it). A grid's generators burn fuel only as fast as its loads
-- want; when they want more than there is, the least important loads go
-- without (lights are last to go). A Grid tap, which Circuits owns, turns on
-- when its grid has enough, so a lever and copper wire can read the grid.
--
-- Everything here is worked out ten times a second, and the grids only again
-- when something is put down or taken away. What the generators hold is
-- kept in the world's store.

local world = require("@potluck/world@0.23")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")

local knobs = tweak {
	dusk = { 0.3, min = 0.05, max = 0.9, label = "How dark it is when lamps come on", order = 1 },
	burn = { 1, min = 0.25, max = 4, label = "How fast generators burn fuel", order = 2 },
	lamp = { 4, min = 1, max = 20, label = "Watts a street lamp takes", order = 3 },
}

-- Generators by tier. `watts` is what it makes at full tilt, `seconds` how
-- long one coal lasts at that, and `held` how many coal's worth it holds.
type Tier = { name: string, lit: string, watts: number, seconds: number, held: number }
local TIERS: { Tier } = {
	{ name = "Pity generator", lit = "Lit pity generator", watts = 20, seconds = 60, held = 16 },
}

-- What each part is, by its blocks' names: [off, on].
local BLOCKS: { [string]: { string } } = {
	cable = { "Power cable", "Live cable" },
	lamp = { "Street lamp", "Lit street lamp" },
	meter = { "Power meter" },
	tap = { "Grid tap", "Live grid tap" },
}
local KIND: { [string]: { kind: string, on: boolean, tier: number? } } = {}
for kind, names in BLOCKS do
	for i, name in names do
		KIND[name] = { kind = kind, on = i == 2 }
	end
end
for i, t in TIERS do
	KIND[t.name] = { kind = "gen", on = false, tier = i }
	KIND[t.lit] = { kind = "gen", on = true, tier = i }
end

-- What burns, and how much of a coal each is worth.
local FUELS: { { name: string, worth: number } } = {
	{ name = "Coal", worth = 1 },
	{ name = "Charcoal", worth = 1 },
	{ name = "Ember", worth = 0.75 },
	{ name = "Peat", worth = 0.6 },
	{ name = "Oak log", worth = 0.25 },
	{ name = "Birch log", worth = 0.25 },
	{ name = "Pine log", worth = 0.25 },
	{ name = "Maple log", worth = 0.25 },
	{ name = "Willow log", worth = 0.25 },
	{ name = "Palm log", worth = 0.25 },
	{ name = "Redwood log", worth = 0.25 },
	{ name = "Planks", worth = 0.125 },
}

-- Loads shed last-class first: lights, farm, machines, heavy.
local CLASSES = 4
local LOADS: { [string]: { class: number } } = { lamp = { class = 1 } }

local SIDES = {
	vector.create(1, 0, 0),
	vector.create(-1, 0, 0),
	vector.create(0, 1, 0),
	vector.create(0, -1, 0),
	vector.create(0, 0, 1),
	vector.create(0, 0, -1),
}
-- Cable also joins cable a step up or down.
local STEPS = {}
for _, d in { vector.create(1, 0, 0), vector.create(-1, 0, 0), vector.create(0, 0, 1), vector.create(0, 0, -1) } do
	table.insert(STEPS, d + vector.create(0, 1, 0))
	table.insert(STEPS, d - vector.create(0, 1, 0))
end

-- One part: what it is, where, whether it's on, and for a generator its
-- tier, the fuel it holds (in coal) and the watts it makes now; for a load
-- the watts it gets (0 to its draw).
type Part = {
	at: vector,
	kind: string,
	on: boolean,
	tier: number,
	fuel: number,
	out: number,
	wants: number,
	got: number,
	class: number,
}
local parts: { [string]: Part } = {}
-- A grid: everything one piece of cable can reach, and what's on it.
type Grid = { nodes: { Part }, making: number, using: number, cap: number, fuel: number, devices: number }
local grids: { Grid } = {}
local grid_of: { [string]: Grid } = {}
local shaped = false
local changed = false

local function key(at: vector): string
	return math.floor(at.x) .. "," .. math.floor(at.y) .. "," .. math.floor(at.z)
end

local function middle(at: vector): vector
	return vector.create(math.floor(at.x) + 0.5, math.floor(at.y) + 0.5, math.floor(at.z) + 0.5)
end

local function add(at: vector, block: string): Part?
	local k = KIND[block]
	if not k then
		return nil
	end
	local p: Part = {
		at = middle(at),
		kind = k.kind,
		on = k.on,
		tier = k.tier or 1,
		fuel = 0,
		out = 0,
		wants = 0,
		got = 0,
		class = if LOADS[k.kind] then LOADS[k.kind].class else 1,
	}
	parts[key(at)] = p
	shaped, changed = true, true
	return p
end

-- Picks up the parts beside one that was just put down, and theirs.
local function join(from: vector)
	local todo = { from }
	local n = 0
	while #todo > 0 and n < 512 do
		local at = table.remove(todo) :: vector
		local p = parts[key(at)]
		for _, list in { SIDES, STEPS } do
			for _, d in list do
				local q = at + d
				if not parts[key(q)] then
					local b = world.block(q)
					local k = KIND[b]
					if k and (list == SIDES or (k.kind == "cable" and p ~= nil and p.kind == "cable")) and add(q, b) then
						n += 1
						table.insert(todo, q)
					end
				end
			end
		end
	end
end

-- Parts into grids: anything touching cable or another part is on its grid.
local function shape()
	shaped = false
	grids, grid_of = {}, {}
	for k, p in parts do
		if grid_of[k] then
			continue
		end
		local g: Grid = { nodes = {}, making = 0, using = 0, cap = 0, fuel = 0, devices = 0 }
		table.insert(grids, g)
		local todo = { p }
		grid_of[k] = g
		while #todo > 0 do
			local q = table.remove(todo) :: Part
			table.insert(g.nodes, q)
			for _, list in { SIDES, STEPS } do
				for _, d in list do
					local o = q.at + d
					local ok = key(o)
					local other = parts[ok]
					if other and not grid_of[ok] and (list == SIDES or (q.kind == "cable" and other.kind == "cable")) then
						grid_of[ok] = g
						table.insert(todo, other)
					end
				end
			end
		end
	end
end

-- Shows a part's state with its own block.
local function show(p: Part, on: boolean)
	local want: string
	if p.kind == "gen" then
		local t = TIERS[p.tier]
		want = if on then t.lit else t.name
	else
		local names = BLOCKS[p.kind]
		want = names[if on and #names > 1 then 2 else 1]
	end
	if world.block(p.at) ~= want then
		world.set_block(p.at, want)
	end
end

-- Whether a lamp wants to be on: it's dark, or a live wire beside it says so.
local function wants_on(p: Part): boolean
	if world.daylight(p.at) < knobs.dusk then
		return true
	end
	for _, d in SIDES do
		if world.block(p.at + d) == "Live wire" then
			return true
		end
	end
	return false
end

-- One tick of a grid: what's wanted, what the generators make, who gets it.
local function work(g: Grid, dt: number)
	local loads: { { Part } } = {}
	for c = 1, CLASSES do
		loads[c] = {}
	end
	local cap, devices = 0, 0
	for _, p in g.nodes do
		if p.kind == "gen" then
			local t = TIERS[p.tier]
			if p.fuel > 0 then
				cap += t.watts
			end
			devices += 1
		elseif LOADS[p.kind] then
			p.wants = if p.kind == "lamp" and wants_on(p) then knobs.lamp else 0
			table.insert(loads[p.class], p)
			devices += 1
		end
	end
	-- shed from the last class: each load gets all it wants, or what's left
	local wanted, left = 0, cap
	for c = 1, CLASSES do
		table.sort(loads[c], function(a: Part, b: Part)
			return key(a.at) < key(b.at)
		end)
		for _, p in loads[c] do
			wanted += p.wants
			if p.wants > 0 and left >= p.wants then
				p.got = p.wants
				left -= p.wants
			else
				p.got = 0
			end
		end
	end
	local making = cap - left
	-- the generators share the work by their size and burn what they make
	for _, p in g.nodes do
		if p.kind == "gen" then
			local t = TIERS[p.tier]
			p.out = if cap > 0 and p.fuel > 0 then making * t.watts / cap else 0
			p.fuel = math.max(0, p.fuel - p.out * dt * knobs.burn / (t.watts * t.seconds))
			local on = p.out > 0
			if on ~= p.on then
				p.on = on
				show(p, on)
			end
			changed = changed or on
		elseif LOADS[p.kind] then
			local on = p.got > 0
			if on ~= p.on then
				p.on = on
				show(p, on)
			end
		elseif p.kind == "cable" then
			local on = making > 0
			if on ~= p.on then
				p.on = on
				show(p, on)
			end
		elseif p.kind == "tap" then
			-- live when the grid is making all it's asked
			local on = cap > 0 and wanted <= cap
			if on ~= p.on then
				p.on = on
				show(p, on)
			end
		end
	end
	local fuel = 0
	for _, p in g.nodes do
		if p.kind == "gen" then
			fuel += p.fuel
		end
	end
	g.making, g.using, g.cap, g.fuel, g.devices = making, wanted, cap, fuel, devices
end

world.every(0.1, function()
	if shaped then
		shape()
	end
	for _, g in grids do
		work(g, 0.1)
	end
end)

-- Loads what burns from a player's pockets into a generator, to what it holds.
local function stoke(player, p: Part): number
	local t = TIERS[p.tier]
	local took = 0
	for _, f in FUELS do
		if (pcall(world.kind, f.name)) then
			while p.fuel + f.worth <= t.held and world.has(player, f.name) >= 1 do
				world.take(player, f.name, 1)
				p.fuel += f.worth
				took += 1
			end
		end
	end
	if took > 0 then
		changed = true
	end
	return took
end

local function say(player, id: string, text: string)
	ui.show(player, id, text, { at = "bottom" })
	world.after(3, function()
		ui.hide(player, id)
	end)
end

local function watts(n: number): string
	return string.format("%d W", math.floor(n + 0.5))
end

world.on("block_placed", function(_player, at: vector, block: string)
	if parts[key(at)] then
		parts[key(at)] = nil
		shaped, changed = true, true
	end
	if add(at, block) then
		join(at)
	end
end)

world.on("block_broken", function(_player, at: vector, _block: string)
	if parts[key(at)] then
		parts[key(at)] = nil
		shaped, changed = true, true
	end
end)

world.on("block_used", function(player, at: vector, block: string)
	local p = parts[key(at)]
	if not p then
		if not KIND[block] then
			return
		end
		p = add(at, block)
		join(at)
	end
	if not p then
		return
	end
	local g = grid_of[key(at)]
	if p.kind == "gen" then
		local took = stoke(player, p)
		local t = TIERS[p.tier]
		local text = string.format("%s: %.1f coal's worth of fuel", t.name, p.fuel)
		if took > 0 then
			text ..= ", filled"
		elseif p.fuel <= 0 then
			text ..= ". Use it with coal, charcoal or logs in your pockets."
		end
		say(player, "power", text)
	elseif p.kind == "meter" and g then
		say(
			player,
			"power",
			string.format(
				"Making %s of %s · Using %s · Fuel %.1f coal · %d devices",
				watts(g.making),
				watts(g.cap),
				watts(g.using),
				g.fuel,
				g.devices
			)
		)
	end
end)

-- What's lit breaks into what it is.
for _, names in BLOCKS do
	if #names > 1 and names[1] ~= "Grid tap" then
		world.drops(names[2], { gives = names[1] })
	end
end
for _, t in TIERS do
	world.drops(t.lit, { gives = t.name })
end

-- Forget parts that aren't there any more, a few at a time.
local checking: { string } = {}
world.every(0.5, function()
	if #checking == 0 then
		for k in parts do
			table.insert(checking, k)
		end
		return
	end
	for _ = 1, 32 do
		local k = table.remove(checking)
		if not k then
			break
		end
		local p = parts[k]
		local k2 = p and KIND[world.block(p.at)]
		if p and not (k2 and k2.kind == p.kind) then
			parts[k] = nil
			shaped, changed = true, true
		end
	end
end)

-- The generators' fuel is kept in the world's store.
world.every(2, function()
	if not changed then
		return
	end
	changed = false
	local kept = {}
	for _, p in parts do
		if p.kind == "gen" then
			table.insert(kept, { p.at.x, p.at.y, p.at.z, p.tier, math.floor(p.fuel * 1000 + 0.5) / 1000 })
		end
	end
	store.set("gens", kept)
end)

do
	for _, s in (store.get("gens") or {}) :: { { number } } do
		local at = vector.create(s[1], s[2], s[3])
		local k = KIND[world.block(at)]
		if k and k.kind == "gen" then
			local p = add(at, world.block(at)) :: Part
			p.tier = s[4] or 1
			p.fuel = s[5] or 0
		end
	end
	changed = false
end

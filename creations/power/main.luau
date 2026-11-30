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

local world = require("@potluck/world@0.37")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sky = require("@potluck/sky@0.2")
local power = require("@potluck/power")

local knobs = tweak {
	dusk = { 0.3, min = 0.05, max = 0.9, label = "How dark it is when lamps come on", order = 1 },
	burn = { 1, min = 0.25, max = 4, label = "How fast generators burn fuel", order = 2 },
	lamp = { 4, min = 1, max = 20, label = "Watts a street lamp takes", order = 3 },
	solar = { 8, min = 1, max = 40, label = "Watts a solar panel makes at noon", order = 4 },
	lantern = { 2, min = 1, max = 10, label = "Watts a wall lantern takes", order = 5 },
	flood = { 12, min = 2, max = 50, label = "Watts a floodlight takes", order = 6 },
	neon = { 3, min = 1, max = 20, label = "Watts a neon tube takes", order = 7 },
	grow = { 10, min = 2, max = 50, label = "Watts a grow lamp takes", order = 8 },
	heater = { 20, min = 5, max = 100, label = "Watts a heater takes", order = 9 },
	crusher_w = { 120, min = 1, max = 2000, label = "Watts a rock crusher takes", order = 20 },
	arc_w = { 300, min = 1, max = 2000, label = "Watts a arc furnace takes", order = 21 },
	door_w = { 5, min = 1, max = 2000, label = "Watts a powered door takes", order = 22 },
	lift_w = { 40, min = 1, max = 2000, label = "Watts a lift pad takes", order = 23 },
	pump_w = { 25, min = 1, max = 2000, label = "Watts a pump takes", order = 24 },
	quarry_w = { 400, min = 1, max = 2000, label = "Watts a quarry drill takes", order = 25 },
	greenhouse_w = { 350, min = 1, max = 2000, label = "Watts a greenhouse array takes", order = 26 },
	tele_w = { 600, min = 1, max = 2000, label = "Watts a teleport pad takes", order = 27 },
	beacon = { 250, min = 50, max = 1000, label = "Watts a beacon tower takes", order = 12 },
	furnace = { 30, min = 5, max = 100, label = "Watts an electric furnace takes", order = 11 },
	sprinkler = { 8, min = 2, max = 40, label = "Watts a sprinkler takes", order = 10 },
}

-- Generators by tier. `watts` is what it makes at full tilt, `seconds` how
-- long one coal lasts at that, and `held` how many coal's worth it holds.
-- `chimney` is how many Chimney blocks it needs stacked on top, open to the
-- sky, or it makes half as much.
type Tier = { name: string, lit: string, watts: number, seconds: number, held: number, chimney: number }
local TIERS: { Tier } = {
	{ name = "Pity generator", lit = "Lit pity generator", watts = 20, seconds = 60, held = 16, chimney = 0 },
	{ name = "Basic generator", lit = "Lit basic generator", watts = 60, seconds = 60, held = 32, chimney = 2 },
	{ name = "Intermediate generator", lit = "Lit mid generator", watts = 160, seconds = 60, held = 64, chimney = 3 },
	{ name = "Superior generator", lit = "Lit superior generator", watts = 400, seconds = 60, held = 128, chimney = 6 },
}
-- Upgrade kits, by the tier they make.
local KITS: { [string]: number } = {
	["Basic upgrade kit"] = 2,
	["Intermediate upgrade kit"] = 3,
	["Superior upgrade kit"] = 4,
}
-- A battery holds this many watt-seconds, takes at most CHARGE_RATE watts and
-- gives at most GIVE_RATE.
local BATTERY_MAX, CHARGE_RATE, GIVE_RATE = 1200, 30, 60
local BATTERY_LOOKS = { "Battery", "Charged battery", "Full battery" }

-- What each part is, by its blocks' names: [off, on].
local BLOCKS: { [string]: { string } } = {
	cable = { "Power cable", "Live cable" },
	lamp = { "Street lamp", "Lit street lamp" },
	meter = { "Power meter" },
	tap = { "Grid tap", "Live grid tap" },
	breaker = { "Open breaker", "Breaker" },
	solar = { "Dark solar panel", "Solar panel" },
	mast = { "Tracker mast" },
	lantern = { "Wall lantern", "Lit wall lantern" },
	flood = { "Floodlight", "Lit floodlight" },
	neonr = { "Red neon tube", "Lit red neon tube" },
	neong = { "Green neon tube", "Lit green neon tube" },
	neonb = { "Blue neon tube", "Lit blue neon tube" },
	grow = { "Grow lamp", "Lit grow lamp" },
	heater = { "Heater", "Lit heater" },
	sprinkler = { "Sprinkler", "Lit sprinkler" },
	efurnace = { "Electric furnace", "Lit electric furnace" },
	beacon = { "Beacon tower", "Lit beacon tower" },
	crusher = { "Rock crusher", "Lit rock crusher" },
	arc = { "Arc furnace", "Lit arc furnace" },
	door = { "Powered door", "Open powered door" },
	lift = { "Lift pad", "Lit lift pad" },
	pump = { "Pump", "Lit pump" },
	quarry = { "Quarry drill", "Lit quarry drill" },
	greenhouse = { "Greenhouse array", "Lit greenhouse array" },
	tele = { "Teleport pad", "Lit teleport pad" },
	battery = { "Battery", "Charged battery", "Full battery" },
}
local KIND: { [string]: { kind: string, on: boolean, tier: number? } } = {}
for kind, names in BLOCKS do
	for i, name in names do
		KIND[name] = { kind = kind, on = i > 1 }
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
local LOADS: { [string]: { class: number } } = {
	lamp = { class = 1 },
	lantern = { class = 1 },
	flood = { class = 1 },
	neonr = { class = 1 },
	neong = { class = 1 },
	neonb = { class = 1 },
	grow = { class = 2 },
	sprinkler = { class = 2 },
	heater = { class = 3 },
	efurnace = { class = 3 },
	beacon = { class = 4 },
	crusher = { class = 4 },
	arc = { class = 4 },
	door = { class = 3 },
	lift = { class = 3 },
	pump = { class = 3 },
	quarry = { class = 4 },
	greenhouse = { class = 2 },
	tele = { class = 4 },
	mast = { class = 2 },
}
local MAST_W = 3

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
	flue: number,
	awake: number,
	run: boolean,
	idx: number,
	owner: string,
}
local parts: { [string]: Part } = {}
-- A grid: everything one piece of cable can reach, and what's on it.
type Grid = { nodes: { Part }, making: number, using: number, cap: number, fuel: number, devices: number, stored: number, room: number, solar: number, extra: { Part } }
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
		flue = 1,
		awake = 0,
		run = false,
		idx = 0,
		owner = "",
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
		local g: Grid = { nodes = {}, making = 0, using = 0, cap = 0, fuel = 0, devices = 0, stored = 0, room = 0, solar = 0, extra = {} }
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
					local cut = (q.kind == "breaker" and not q.on) or (other ~= nil and other.kind == "breaker" and not other.on)
					if other and not cut and not grid_of[ok] and (list == SIDES or (q.kind == "cable" and other.kind == "cable")) then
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
	elseif p.kind == "battery" then
		local f = p.fuel / BATTERY_MAX
		want = BATTERY_LOOKS[if f < 0.1 then 1 elseif f < 0.9 then 2 else 3]
	else
		local names = BLOCKS[p.kind]
		want = names[if on and #names > 1 then 2 else 1]
	end
	if world.block(p.at) ~= want then
		world.set_block(p.at, want)
	end
end

-- What each kind of light takes.
local function draw(kind: string): number
	if kind == "lamp" then
		return knobs.lamp
	elseif kind == "lantern" then
		return knobs.lantern
	elseif kind == "flood" then
		return knobs.flood
	end
	return knobs.neon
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

-- How much of its power a generator gets: half without its chimney open to the sky.
local function flue(p: Part): number
	local need = TIERS[p.tier].chimney
	if need == 0 then
		return 1
	end
	local x, y, z = p.at.x, math.floor(p.at.y), p.at.z
	local n = 0
	while n < need and world.block(vector.create(x, y + 1 + n, z)) == "Chimney" do
		n += 1
	end
	if n < need or world.top(x, z) > y + n then
		return 0.5
	end
	return 1
end

-- Machines wake when used and sleep after a while, so they draw power only
-- when they're being used. A door draws while someone's near it, a
-- greenhouse in the dark, a teleport pad while it charges.
local MACHINE: { [string]: boolean } = { crusher = true, arc = true, door = true, lift = true, pump = true, quarry = true, greenhouse = true, tele = true }
local TELE_COST = 18000

local function machine_wants(p: Part): number
	local w = (knobs :: any)[p.kind .. "_w"] :: number
	if p.kind == "door" then
		return if world.nearest_player(p.at, 6) then w else 0
	elseif p.kind == "greenhouse" then
		return if world.daylight(p.at) < 0.6 then w else 0
	elseif p.kind == "tele" then
		return if p.fuel < TELE_COST then w else 0
	end
	return if world.time() < p.awake then w else 0
end

local ticks = 0
local external: { [string]: Part } = {}

-- How much sky a panel sees: all of it, half through leaves, none under a roof.
local function sky_open(p: Part): number
	local x, y, z = p.at.x, math.floor(p.at.y), p.at.z
	local top = world.top(x, z)
	if top <= y then
		return 1
	end
	local seen = 1
	for h = y + 1, math.min(top, y + 24) do
		local b = world.block(vector.create(x, h, z))
		if b ~= "Air" then
			if string.find(b, "leaves", 1, true) or b == "Water" then
				seen = 0.5
			else
				return 0
			end
		end
	end
	return seen
end

-- What the weather lets through.
local WEATHER: { [string]: number } = { clear = 1, cloudy = 0.8, rain = 0.3, storm = 0.15, snow = 0.5, fog = 0.6 }

-- One tick of a grid: what's wanted, what the generators and batteries make,
-- who gets it, and what the surplus charges.
local function work(g: Grid, dt: number)
	local loads: { { Part } } = {}
	for c = 1, CLASSES do
		loads[c] = {}
	end
	local cap, devices, give, solar = 0, 0, 0, 0
	local weather = WEATHER[sky.weather().kind] or 1
	local batteries: { Part } = {}
	for _, p in g.nodes do
		if p.kind == "gen" then
			if ticks % 20 == 0 then
				p.flue = flue(p)
			end
			if p.fuel > 0 then
				cap += TIERS[p.tier].watts * p.flue
			end
			devices += 1
		elseif p.kind == "solar" then
			if ticks % 20 == 0 then
				p.flue = sky_open(p)
			end
			local bonus = 1
			for dx = -1, 1 do
				for dz = -1, 1 do
					local m = parts[key(p.at + vector.create(dx, 0, dz))]
					if m and m.kind == "mast" and m.got > 0 then
						bonus = 1.5
					end
				end
			end
			p.out = knobs.solar * world.daylight(p.at) * weather * p.flue * bonus
			solar += p.out
			devices += 1
		elseif p.kind == "battery" then
			table.insert(batteries, p)
			give += math.min(GIVE_RATE, p.fuel / dt)
			devices += 1
		elseif LOADS[p.kind] then
			if p.kind == "mast" then
				p.wants = if world.daylight(p.at) > 0.05 then MAST_W else 0
			elseif p.kind == "heater" then
				local winter = sky.season() == "winter"
				p.wants = if winter or world.daylight(p.at) < 0.3 then knobs.heater else 0
			elseif MACHINE[p.kind] then
				p.wants = machine_wants(p)
			elseif p.kind == "beacon" then
				p.wants = if wants_on(p) then knobs.beacon else 0
			elseif p.kind == "efurnace" then
				p.wants = knobs.furnace
			elseif p.kind == "sprinkler" then
				p.wants = if world.daylight(p.at) > 0.2 then knobs.sprinkler else 0
			elseif p.kind == "grow" then
				p.wants = if world.daylight(p.at) < 0.6 then knobs.grow else 0
			else
				p.wants = if wants_on(p) then draw(p.kind) else 0
			end
			table.insert(loads[p.class], p)
			devices += 1
		end
	end
	for _, x in g.extra do
		table.insert(loads[x.class], x)
		devices += 1
	end
	-- shed from the last class: each load gets all it wants, or what's left
	local wanted, left = 0, cap + give + solar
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
	local used = cap + give + solar - left
	local from_solar = math.min(used, solar)
	local from_gen = math.min(used - from_solar, cap)
	local from_bat = used - from_solar - from_gen
	-- batteries give what the rest can't, and take what they have over
	local solar_spare = solar - from_solar
	local surplus = cap - from_gen + solar_spare
	local stored, room, charged = 0, 0, 0
	for _, b in batteries do
		if from_bat > 0 and give > 0 then
			b.fuel = math.max(0, b.fuel - from_bat * math.min(GIVE_RATE, b.fuel / dt) / give * dt)
		elseif surplus > 0 then
			local take = math.min(CHARGE_RATE, (BATTERY_MAX - b.fuel) / dt, surplus)
			b.fuel += take * dt
			surplus -= take
			charged += take
		end
		stored += b.fuel
		room += BATTERY_MAX - b.fuel
		show(b, true)
	end
	local making = from_solar + from_gen + from_bat + charged
	-- the generators share the work by their size and burn what they make;
	-- sun that's going spare charges batteries first
	local gen_made = from_gen + math.max(0, charged - solar_spare)
	for _, p in g.nodes do
		if p.kind == "gen" then
			local t = TIERS[p.tier]
			p.out = if cap > 0 and p.fuel > 0 then gen_made * t.watts * p.flue / cap else 0
			p.fuel = math.max(0, p.fuel - p.out * dt * knobs.burn / (t.watts * t.seconds))
			local on = p.out > 0
			if on ~= p.on then
				p.on = on
				show(p, on)
			end
			changed = changed or on
		elseif LOADS[p.kind] then
			local on = p.got > 0
			if p.kind == "tele" then
				p.fuel = math.min(TELE_COST, p.fuel + p.got * dt)
				on = p.fuel >= TELE_COST
				changed = true
			end
			if on ~= p.on then
				p.on = on
				show(p, on)
			end
		elseif p.kind == "solar" then
			local on = p.out > 0.05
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
			local on = cap + give + solar > 0 and wanted <= cap + give + solar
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
	if from_bat > 0 or charged > 0 then
		changed = true
	end
	g.making, g.using, g.cap, g.fuel, g.devices = making, wanted, cap + give + solar, fuel, devices
	g.solar = solar
	g.stored, g.room = stored, room
end

world.every(0.1, function()
	if shaped then
		shape()
	end
	ticks += 1
	for _, g in grids do
		g.extra = {}
	end
	-- loads other creations registered (@potluck/power), on the grid they touch
	local seen: { [string]: boolean } = {}
	for _, l in power.loads() do
		local k = key(l.at)
		seen[k] = true
		local x = external[k]
		if not x then
			x = { at = l.at, kind = "ext", on = false, tier = 1, fuel = 0, out = 0, wants = 0, got = 0, class = l.class, flue = 1, awake = 0, run = false, idx = 0, owner = "" } :: Part
			external[k] = x
		end
		x.wants, x.class = l.watts, l.class
		for _, d in SIDES do
			local g = grid_of[key(l.at + d)]
			if g then
				table.insert(g.extra, x)
				break
			end
		end
	end
	for k in external do
		if not seen[k] then
			external[k] = nil
		end
	end
	for _, g in grids do
		work(g, 0.1)
		for _, x in g.extra do
			power.deliver(x.at, x.got)
		end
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

-- Things machines take and give.
local CRUSH: { [string]: string } = { Stone = "Gravel", Cobblestone = "Gravel", Gravel = "Sand" }
local ORES: { [string]: string } = {
	["Raw copper"] = "Copper ingot",
	["Raw iron"] = "Iron ingot",
	["Raw gold"] = "Gold ingot",
	["Raw moonsilver"] = "Moonsilver ingot",
}

local function exists(name: string): boolean
	return (pcall(world.kind, name))
end

local function use_machine(player, p: Part)
	local held = world.held(player) or ""
	if p.kind == "tele" then
		if p.fuel < TELE_COST then
			say(player, "power", string.format("Teleport pad: charging, %d%%", math.floor(p.fuel / TELE_COST * 100)))
			return
		end
		local mine = key(p.at)
		local keys: { string } = {}
		for k, q in parts do
			if q.kind == "tele" and world.place(q.at) == world.place(p.at) then
				table.insert(keys, k)
			end
		end
		table.sort(keys)
		local at = table.find(keys, mine)
		if #keys < 2 or not at then
			say(player, "power", "Teleport pad: build a second one to go to.")
			return
		end
		local to = parts[keys[at % #keys + 1]]
		if to and world.send(player, to.at + vector.create(0, 1, 0), "the teleport pad") then
			p.fuel = 0
			changed = true
		end
		return
	end
	p.awake = world.time() + 15
	if not p.on then
		say(player, "power", "Powering up: use it again in a moment. It needs a grid with power.")
		return
	end
	if p.kind == "crusher" then
		local from = CRUSH[held]
		if from and exists(from) then
			local n = math.min(16, world.has(player, held))
			if world.take(player, held, n) then
				world.give(player, from, n)
				say(player, "power", string.format("Crushed %d %s into %s", n, held, from))
			end
		elseif ORES[held] then
			local n = math.floor(math.min(16, world.has(player, held)) / 2) * 2
			if n >= 2 and world.take(player, held, n) then
				world.give(player, held, n * 3 / 2)
				say(player, "power", string.format("Crushed %d into %d", n, n * 3 / 2))
			end
		else
			say(player, "power", "Crusher: hold stone, cobblestone, gravel or raw ore.")
		end
	elseif p.kind == "arc" then
		local out = ORES[held]
		if out and exists(out) then
			local n = math.min(16, world.has(player, held))
			if world.take(player, held, n) then
				world.give(player, out, n)
				say(player, "power", string.format("Smelted %d %s", n, out))
			end
		else
			say(player, "power", "Arc furnace: hold raw copper, iron, gold or moonsilver.")
		end
	elseif p.kind == "pump" then
		if held == "Bucket" and world.take(player, "Bucket", 1) then
			world.give(player, "Water bucket", 1)
			say(player, "power", "Filled a bucket")
		else
			say(player, "power", "Pump: use it with a Bucket in hand.")
		end
	elseif p.kind == "lift" then
		local best: Part? = nil
		local down: Part? = nil
		for _, q in parts do
			if q.kind == "lift" and q ~= p and q.at.x == p.at.x and q.at.z == p.at.z then
				if q.at.y > p.at.y and (best == nil or q.at.y < best.at.y) then
					best = q
				elseif q.at.y < p.at.y and (down == nil or q.at.y < down.at.y) then
					down = q
				end
			end
		end
		local to = best or down
		if to then
			say(player, "power", if to.at.y > p.at.y then "Lift: going up" else "Lift: going down")
			world.send(player, to.at + vector.create(0, 1, 0), "the lift")
		else
			say(player, "power", "Lift: put another lift pad above or below it.")
		end
	elseif p.kind == "quarry" then
		p.run = not p.run
		p.idx = 0
		p.owner = player.name
		say(player, "power", if p.run then "Quarry started: it digs a 5 by 5 shaft down." else "Quarry stopped.")
	end
end

-- A running quarry digs a block a tick, layer by layer, and hands what it
-- digs to whoever started it. It only breaks natural soft and hard blocks.
world.every(0.5, function()
	for _, p in parts do
		if p.kind ~= "quarry" or not p.run then
			continue
		end
		p.awake = world.time() + 2
		if not p.on then
			continue
		end
		local who
		for _, pl in world.players() do
			if pl.name == p.owner then
				who = pl
			end
		end
		if not who then
			continue
		end
		for _ = 1, 3 do
			local layer = math.floor(p.idx / 25)
			local cell = p.idx % 25
			local at = vector.create(p.at.x + cell % 5 - 2, math.floor(p.at.y) - 1 - layer, p.at.z + math.floor(cell / 5) - 2)
			if layer > 60 or at.y < -120 then
				p.run = false
				break
			end
			local b = world.block(at)
			local kind = world.kind(b)
			if b ~= "Air" and b ~= "Bedrock" and not KIND[b] and (kind == "soft" or kind == "hard") then
				world.set_block(at, "Air")
				world.give(who, b, 1)
			end
			p.idx += 1
		end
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
	if p.kind == "breaker" then
		p.on = not p.on
		show(p, p.on)
		shaped = true
		say(player, "power", if p.on then "Breaker closed: the grids are joined." else "Breaker open: the grids are apart.")
	elseif p.kind == "gen" then
		local held = world.held(player) or ""
		local up = KITS[held]
		if up and p.tier == up - 1 then
			if world.take(player, held, 1) then
				p.tier = up
				show(p, p.on)
				changed = true
				say(player, "power", string.format("Upgraded to %s", TIERS[up].name))
			end
			return
		end
		local took = stoke(player, p)
		local t = TIERS[p.tier]
		local text = string.format("%s: %.1f coal's worth of fuel", t.name, p.fuel)
		if took > 0 then
			text ..= ", filled"
		elseif p.fuel <= 0 then
			text ..= ". Use it with coal, charcoal or logs in your pockets."
		end
		say(player, "power", text)
	elseif MACHINE[p.kind] and p.kind ~= "door" and p.kind ~= "greenhouse" then
		use_machine(player, p)
	elseif p.kind == "meter" and g then
		say(
			player,
			"power",
			string.format(
				"Making %s of %s · Using %s · Fuel %.1f coal · Solar %s · Stored %d%% · %d devices",
				watts(g.making),
				watts(g.cap),
				watts(g.using),
				g.fuel,
				watts(g.solar),
				if g.stored + g.room > 0 then math.floor(g.stored / (g.stored + g.room) * 100 + 0.5) else 0,
				g.devices
			)
		)
	end
end)

-- What's lit breaks into what it is.
-- what's lit breaks into what it is
for kind, names in BLOCKS do
	if #names > 1 and kind ~= "tap" and kind ~= "solar" and kind ~= "breaker" and kind ~= "battery" then
		world.drops(names[2], { gives = names[1] })
	end
end
world.drops("Dark solar panel", { gives = "Solar panel" })
world.drops("Open breaker", { gives = "Breaker" })
for _, n in { "Charged battery", "Full battery" } do
	world.drops(n, { gives = "Battery" })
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
		if p.kind == "gen" or p.kind == "battery" or p.kind == "tele" then
			table.insert(kept, { p.at.x, p.at.y, p.at.z, p.tier, math.floor(p.fuel * 1000 + 0.5) / 1000 })
		end
	end
	store.set("gens", kept)
end)

do
	for _, s in (store.get("gens") or {}) :: { { number } } do
		local at = vector.create(s[1], s[2], s[3])
		local k = KIND[world.block(at)]
		if k and (k.kind == "gen" or k.kind == "battery" or k.kind == "tele") then
			local p = add(at, world.block(at)) :: Part
			p.tier = if k.kind == "gen" then (s[4] or 1) else 1
			p.fuel = s[5] or 0
			join(at)
		end
	end
	changed = false
end

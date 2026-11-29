--!strict
-- Crystal Grottos: geodes beside the caves, and grottos of crystal deep
-- down.
--
-- When a player is underground, now and then a geode forms in the rock
-- beside a cave near them, its shell of slate just showing in the cave wall.
-- Break in and it's hollow, lined with grotto crystal that shines a little
-- in the dark, with crystal buds on its floor. A bud breaks into crystal
-- (with an iron pickaxe, as crystal ore does), and sometimes glimmer seeds
-- or, rarely, a singing crystal: a relic (world 0.26) that the Curator on
-- the Green collects.
--
-- Far deeper (below DEEP_GROTTO), a whole grotto opens near a player, with
-- a low passage to where they stand: a great round cave walled with grotto
-- crystal and its floor thick with buds.
--
-- Glimmer seeds grow where they're planted, on grass, dirt or farmland,
-- into a little green shoot and then a glimmer bloom: a pale flower that
-- glows like a lantern. Break a shoot or a bloom and it gives a seed back.
-- The shell is plain slate and the shoot a plain fern, known by where they
-- are, so the base game's blocks leave room for players' own.
--
-- Geodes and grottos are kept with @potluck/store, so each forms once, and
-- only natural rock is used.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	geodes = { 64, min = 16, max = 300, label = "How far apart geodes are", order = 1 },
	grottos = { 260, min = 80, max = 1000, label = "How far apart grottos are", order = 2 },
	seeds = { 0.15, min = 0, max = 1, label = "Chance a bud has glimmer seeds", order = 3 },
	grow = { 4, min = 0.5, max = 30, label = "Minutes a glimmer bloom takes to grow", order = 4 },
}

local SHELL, CRYSTAL, BUD = "Slate", "Grotto crystal", "Crystal bud"
local SPROUT, BLOOM, SEEDS, RELIC = "Fern", "Glimmer bloom", "Glimmer seeds", "Singing crystal"
local MOST_GEODES, MOST_GROTTOS = 200, 32
local DEEP_GROTTO = -40 -- grottos only open below here
local RELIC_CHANCE = 0.03 -- a singing crystal in a bud
local COCOON, COCOON_CHANCE = "Glimmer cocoon", 0.04 -- the Glimmerflies', in a bud

-- what may be used
local NATURAL: { [string]: boolean } = {
	Stone = true, Dirt = true, Gravel = true, Sand = true, Slate = true, Sandstone = true,
	["Coal ore"] = true, ["Copper ore"] = true, ["Iron ore"] = true, ["Gold ore"] = true, ["Crystal ore"] = true, ["Moonsilver ore"] = true,
}
-- what glimmer seeds grow on
local SOIL: { [string]: boolean } = { Grass = true, Dirt = true, Farmland = true }

-- ---- what's kept ----

-- each geode's middle; each grotto's middle, whether it's dug, and the way in
type Grotto = { at: vector, built: boolean, way: { vector }? }
local geodes: { vector } = store.get("geodes") or {}
local grottos: { Grotto } = store.get("grottos") or {}
-- what glimmer seeds were planted, by place: seconds they've grown
local sprouts: { [string]: number } = store.get("sprouts") or {}

local function save()
	store.set("geodes", geodes)
	store.set("grottos", grottos)
	store.set("sprouts", sprouts)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

local function from_key(k: string): vector
	local x, y, z = string.match(k, "(-?%d+),(-?%d+),(-?%d+)")
	return vector.create(tonumber(x) :: number, tonumber(y) :: number, tonumber(z) :: number)
end

-- the same number every time, for a place
local function hash(x: number, y: number, z: number): number
	local h = (math.floor(x) * 73856093 + math.floor(y) * 19349663 + math.floor(z) * 83492791) % 1000003
	return (h * 7919 % 1000003) / 1000003
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "crystal", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(4, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "crystal")
		end
	end)
end

local function near_any(list: { any }, pos: vector, apart: number): boolean
	for _, g in list do
		local at = if type(g) == "vector" then g else g.at
		if vector.magnitude(at - pos) < apart then
			return true
		end
	end
	return false
end

-- ---- building, a few hundred blocks a tick ----

type Work = { at: vector, name: string }
local work: { Work } = {}
local done = 0
local digging: Grotto? = nil
-- Plans are fed in a few hundred cells at a time, so that working one out
-- never takes more than a slice of a tick: it adds to the list it's given
-- and says whether there's more to come.
local feeder: ((out: { Work }) -> boolean)? = nil
local FEED = 200

local function step()
	if done >= #work and feeder then
		work, done = {}, 0
		if not feeder(work) then
			feeder = nil
		end
	end
	local last = math.min(done + 250, #work)
	for i = done + 1, last do
		local w = work[i]
		local b = world.block(w.at)
		if w.name == "" then
			if NATURAL[b] then
				world.set_block(w.at, "Air")
			end
		elseif w.name == BUD then
			-- on the floor, never in the wall
			if b == "Air" and world.block(w.at - vector.create(0, 1, 0)) == CRYSTAL then
				world.set_block(w.at, BUD)
			end
		elseif NATURAL[b] then
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work and not feeder then
		work, done = {}, 0
		local g = digging
		if g then
			g.built = true
			g.way = nil
			digging = nil
			save()
		end
	end
end

-- ---- geodes ----

local SHELL_R, LINING_R, HOLLOW_R = 3.3, 2.5, 1.6

-- A place for a geode near a player: a cave's air cell, and solid rock
-- beyond it in one of six ways, so the shell shows in the cave wall.
local DIRS = {
	vector.create(1, 0, 0), vector.create(-1, 0, 0), vector.create(0, 0, 1),
	vector.create(0, 0, -1), vector.create(0, 1, 0), vector.create(0, -1, 0),
}
local function geode_near(p): vector?
	for _ = 1, 10 do
		local at = vector.create(
			math.floor(p.position.x + world.random(-12, 12)),
			math.floor(p.position.y + world.random(-4, 4)),
			math.floor(p.position.z + world.random(-12, 12))
		)
		if world.block(at) == "Air" and world.top(at.x, at.z) > at.y + 6 then
			local d = DIRS[math.floor(world.random(1, 6.999))]
			local c = at + d * 4
			local ok = true
			for _, e in DIRS do
				for _, r in { 1, 3 } do
					local b = world.block(c + e * r)
					if not NATURAL[b] then
						ok = false
					end
				end
			end
			if ok and NATURAL[world.block(c)] then
				return c
			end
		end
	end
	return nil
end

local function plan_geode(c: vector)
	local x = -5
	feeder = function(out: { Work }): boolean
		x += 1
		for y = -4, 4 do
			for z = -4, 4 do
				local r = math.sqrt(x * x + y * y + z * z) + hash(c.x + x, c.y + y, c.z + z) * 0.3
				local at = c + vector.create(x, y, z)
				if r <= HOLLOW_R then
					table.insert(out, { at = at, name = "" })
				elseif r <= LINING_R then
					table.insert(out, { at = at, name = CRYSTAL })
				elseif r <= SHELL_R then
					table.insert(out, { at = at, name = SHELL })
				end
			end
		end
		if x < 4 then
			return true
		end
		-- buds on the lining's floor
		for _, d in { vector.create(0, -1, 0), vector.create(1, -1, 0), vector.create(-1, -1, 0), vector.create(0, -1, 1), vector.create(0, -1, -1) } do
			table.insert(out, { at = c + d, name = BUD })
		end
		return false
	end
end

-- ---- grottos ----

local RX, RY, FLOOR = 8, 5, -3

local function inside(x: number, y: number, z: number): boolean
	if y < FLOOR or y > RY then
		return false
	end
	local e = (x / RX) ^ 2 + (y / (RY + 0.5)) ^ 2 + (z / RX) ^ 2
	return e <= 1 - hash(x * 5, y, z * 3) * 0.15
end

local function fits(c: vector): boolean
	if world.top(c.x, c.z) < c.y + RY + 10 then
		return false
	end
	local air, n = 0, 0
	for _, dx in { -RX, -4, 0, 4, RX } do
		for _, dz in { -RX, -4, 0, 4, RX } do
			for _, dy in { FLOOR - 1, 0, RY } do
				if dy == FLOOR - 1 or inside(dx, dy, dz) or (dx == 0 and dz == 0) then
					local b = world.block(c + vector.create(dx, dy, dz))
					n += 1
					if b == "Air" then
						if dy == FLOOR - 1 then
							return false
						end
						air += 1
					elseif not NATURAL[b] then
						return false
					end
				end
			end
		end
	end
	return air * 3 <= n
end

-- the cells to dig from a grotto's middle to the open air where a player
-- is, or nil
local function passage(c: vector, to: vector): { vector }?
	local d = to - c
	local len = vector.magnitude(d)
	if len < 1 then
		return nil
	end
	local step = d / len
	local out = {}
	for t = 0, 44 do
		local at = c + step * t
		local y = c.y + FLOOR + (math.floor(to.y) - (c.y + FLOOR)) * math.clamp((t - RX) / math.max(len - RX, 1), 0, 1)
		local cell = vector.create(math.floor(at.x), math.floor(y), math.floor(at.z))
		local rel = cell - c
		if not inside(rel.x, rel.y, rel.z) then
			local b, above = world.block(cell), world.block(cell + vector.create(0, 1, 0))
			if b == "Air" and above == "Air" then
				return out
			end
			if (b ~= "Air" and not NATURAL[b]) or (above ~= "Air" and not NATURAL[above]) then
				return nil
			end
			table.insert(out, cell)
		end
	end
	return nil
end

-- A grotto's shape around its middle is the same for every grotto: the
-- hollow, and the wall of crystal around it. It's worked out once, when the
-- creation starts, since working it out cell by cell for each grotto was
-- more than one tick's work on a slow machine.
local HOLLOW: { vector } = {}
local WALL: { vector } = {}
do
	local function k(x: number, y: number, z: number): number
		return (x + 16) * 1024 + (y + 16) * 32 + (z + 16)
	end
	local is: { [number]: boolean } = {}
	for x = -RX, RX do
		for z = -RX, RX do
			for y = FLOOR, RY do
				if inside(x, y, z) then
					is[k(x, y, z)] = true
					table.insert(HOLLOW, vector.create(x, y, z))
				end
			end
		end
	end
	for x = -RX - 1, RX + 1 do
		for z = -RX - 1, RX + 1 do
			for y = FLOOR - 1, RY + 1 do
				if not is[k(x, y, z)] and (is[k(x + 1, y, z)] or is[k(x - 1, y, z)] or is[k(x, y + 1, z)] or is[k(x, y - 1, z)] or is[k(x, y, z + 1)] or is[k(x, y, z - 1)]) then
					table.insert(WALL, vector.create(x, y, z))
				end
			end
		end
	end
end

local function plan_grotto(g: Grotto)
	local c = g.at
	local way = g.way or {}
	-- the walls first, then the hollow inside them, then the way in, then the buds
	local phase, i = 1, 0
	feeder = function(out: { Work }): boolean
		for _ = 1, FEED do
			i += 1
			if phase == 1 then
				local d = WALL[i]
				if d then
					table.insert(out, { at = c + d, name = CRYSTAL })
				else
					phase, i = 2, 0
				end
			elseif phase == 2 then
				local d = HOLLOW[i]
				if d then
					table.insert(out, { at = c + d, name = "" })
				else
					phase, i = 3, 0
				end
			elseif phase == 3 then
				local cell = way[i]
				if cell then
					table.insert(out, { at = cell, name = "" })
					table.insert(out, { at = cell + vector.create(0, 1, 0), name = "" })
				else
					phase, i = 4, 0
				end
			else
				local d = HOLLOW[i]
				if not d then
					return false
				end
				if d.y == FLOOR and hash(c.x + d.x, 7, c.z + d.z) < 0.22 then
					table.insert(out, { at = c + d, name = BUD })
				end
			end
		end
		return true
	end
end

local function grotto_near(p): (vector?, { vector }?)
	-- one try a time: each is dozens of looks at the rock
	for _ = 1, 1 do
		local a = world.random(0, 2 * math.pi)
		local r = world.random(16, 24)
		local c = vector.create(
			math.floor(p.position.x + math.cos(a) * r),
			math.floor(p.position.y + world.random(-3, 2)),
			math.floor(p.position.z + math.sin(a) * r)
		)
		if fits(c) then
			local way = passage(c, p.position)
			if way then
				return c, way
			end
		end
	end
	return nil, nil
end

-- ---- watching players ----

local turn = 0
world.every(0.1, function()
	if #work > 0 or feeder then
		step()
		return
	end
	turn += 1
	if turn % 15 ~= 0 then
		return
	end
	local players = world.players()
	if #players == 0 then
		return
	end
	local p = players[(turn // 15) % #players + 1]
	local pos = p.position
	-- the Long Dusk has finds of its own
	if world.place(pos) == "dusk" then
		return
	end
	if world.top(pos.x, pos.z) < pos.y + 8 or pos.y > 10 then
		return
	end
	local green = world.spot("green")
	if green and vector.magnitude(vector.create(pos.x - green.x, 0, pos.z - green.z)) < 60 then
		return
	end
	-- deep down, a grotto now and then
	if pos.y < DEEP_GROTTO and #grottos < MOST_GROTTOS and not near_any(grottos, pos, knobs.grottos) then
		local c, way = grotto_near(p)
		if c and way then
			local g: Grotto = { at = c, built = false, way = way }
			table.insert(grottos, g)
			digging = g
			plan_grotto(g)
			save()
		end
		return
	end
	-- and geodes beside caves
	if #geodes < MOST_GEODES and not near_any(geodes, pos, knobs.geodes) then
		local c = geode_near(p)
		if c and not near_any(geodes, c, knobs.geodes) then
			table.insert(geodes, c)
			work, done = {}, 0
			plan_geode(c)
			save()
		end
	end
end)

-- a grotto left half dug is dug on
for _, g in grottos do
	if not g.built then
		digging = g
		plan_grotto(g)
		break
	end
end

-- ---- buds and blooms ----

-- a bud breaks into crystal with an iron pickaxe or better, as crystal ore
-- does; now and then seeds or a singing crystal come with it
world.drops(BUD, { gives = "Crystal", count = { 1, 2 }, level = 4 })

world.on("block_broken", function(player, at: vector, block: string)
	-- a fern is only a shoot where glimmer seeds were planted
	local shoot = block == SPROUT and sprouts[key(at)] ~= nil
	if (shoot or block == BLOOM) and sprouts[key(at)] then
		sprouts[key(at)] = nil
		save()
	end
	if world.pockets(player) == nil then
		return
	end
	if shoot then
		world.give(player, SEEDS, 1)
	elseif block == BUD then
		if world.random() < knobs.seeds then
			world.give(player, SEEDS, math.floor(world.random(1, 2.999)))
			tell(player, "There were glimmer seeds in the crystal.")
		end
		if (pcall(world.kind, COCOON)) and world.random() < COCOON_CHANCE and world.give(player, COCOON, 1) > 0 then
			tell(player, "A glimmer cocoon was in the crystal.")
		end
		if world.random() < RELIC_CHANCE and world.give(player, RELIC, 1) > 0 then
			sound.play("chime", { at = at, caption = "A crystal hums" })
			tell(player, "A singing crystal! Hazel on the Green would love to see it.")
		end
		world.reward(player, 1)
	elseif block == BLOOM then
		world.give(player, SEEDS, 1)
	end
end)

-- planting glimmer seeds: use them on grass, dirt or farmland
world.on("block_used", function(player, at: vector, block: string)
	if world.held(player) ~= SEEDS or not SOIL[block] then
		return
	end
	local above = at + vector.create(0, 1, 0)
	if world.block(above) ~= "Air" then
		return
	end
	if world.pockets(player) ~= nil and not world.take(player, SEEDS, 1) then
		return
	end
	world.set_block(above, SPROUT)
	sprouts[key(above)] = 0
	save()
	sound.play("pop", { at = above, volume = 0.4, caption = "Seeds planted" })
end)

-- sprouts grow into blooms
local GROW_EVERY = 5
world.every(GROW_EVERY, function()
	local changed = false
	for k, grown in sprouts do
		local at = from_key(k)
		local b = world.block(at)
		if b ~= SPROUT then
			-- dug up, or the land isn't here just now: a bloom's done
			if b == BLOOM then
				sprouts[k] = nil
				changed = true
			end
		else
			grown += GROW_EVERY
			if grown >= knobs.grow * 60 then
				world.set_block(at, BLOOM)
				sprouts[k] = nil
				sound.play("sparkle", { at = at, volume = 0.4, caption = "A glimmer bloom opens" })
			else
				sprouts[k] = grown
			end
			changed = true
		end
	end
	if changed then
		save()
	end
end)

world.on("player_left", function(p)
	shown[p.id] = nil
end)

--!strict
-- Lost Workshops: long ago tinkerers worked down in the rock. When a player
-- wanders deep enough underground, an old workshop opens in the stone near
-- them with a low passage to where they are: mossy brick walls, a plank
-- floor under oak beams, bookshelves, a table with the tinker's pot on it,
-- crates, a candle, and on the far wall a vault in riveted iron that no
-- pickaxe can cut.
--
-- The vault opens with power: a live wire, a pulled lever, or a lit
-- inverter or delay facing it, beside its door (the blocks the Circuits
-- creation makes, read by name as Rails reads them). A lever stands in the
-- workshop with an old copper wire from it to the vault door, broken in
-- two places; the tinker's pot holds a few pieces of wire to mend it, and
-- a pair of tinker's goggles. Mend it, pull the lever, and the door swings
-- open, for good. The vault chest inside holds ingots, circuit parts, a
-- tool or two and now and then a clockwork bird, a relic (an item of this
-- creation's) that the Curator on the Green collects. Use the bird in hand
-- and it sings.
--
-- Where each workshop is, whether its vault is open and what's left in its
-- box and chest are kept with @potluck/store, so each is built once. Only
-- natural stone is dug.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	apart = { 240, min = 80, max = 1000, label = "How far apart workshops are", order = 1 },
	prizes = { 1, min = 0.5, max = 3, label = "How much is in the vaults", order = 2 },
	gaps = { 2, min = 0, max = 4, label = "Breaks in the old wire", order = 3 },
}

-- the tinker's pot is a plain clay pot on the table, known by where it is
-- (a crate would be Storage's)
local IRON, DOOR, CHEST, BOX = "Riveted iron", "Vault door", "Vault chest", "Clay pot"
local WALL, FLOOR, BEAM = "Mossy brick", "Planks", "Oak log"
local MOST = 48 -- workshops a world keeps track of
local RX, RZ, TOP = 5, 4, 3 -- the room's half width and depth, and its top, from its middle on the floor
local DEEP = 6 -- how much rock is over a player before a workshop opens near them

-- what may be dug
local NATURAL: { [string]: boolean } = {
	Stone = true, Dirt = true, Gravel = true, Sand = true, Slate = true, Sandstone = true, Cobblestone = true,
	["Coal ore"] = true, ["Copper ore"] = true, ["Iron ore"] = true, ["Gold ore"] = true, ["Crystal ore"] = true, ["Moonsilver ore"] = true,
	Glowcap = true,
}

-- The way each facing points, and power that comes through a block.
local AHEAD: { [string]: vector } = {
	north = vector.create(0, 0, -1),
	east = vector.create(1, 0, 0),
	south = vector.create(0, 0, 1),
	west = vector.create(-1, 0, 0),
}
local SIDES = {
	vector.create(1, 0, 0), vector.create(-1, 0, 0), vector.create(0, 1, 0),
	vector.create(0, -1, 0), vector.create(0, 0, 1), vector.create(0, 0, -1),
}
local UP = vector.create(0, 1, 0)

-- ---- what's in the vaults ----

type Prize = { thing: string, chance: number, least: number, most: number }
local PRIZES: { Prize } = {
	{ thing = "Iron ingot", chance = 0.8, least = 2, most = 4 },
	{ thing = "Copper ingot", chance = 0.7, least = 3, most = 6 },
	{ thing = "Gold ingot", chance = 0.5, least = 1, most = 3 },
	{ thing = "Moonsilver ingot", chance = 0.2, least = 1, most = 1 },
	{ thing = "Piston", chance = 0.4, least = 1, most = 2 },
	{ thing = "Note block", chance = 0.4, least = 1, most = 3 },
	{ thing = "Copper lamp", chance = 0.4, least = 2, most = 3 },
	{ thing = "Delay", chance = 0.3, least = 1, most = 2 },
	{ thing = "Hammer", chance = 0.2, least = 1, most = 1 },
	{ thing = "Iron pickaxe", chance = 0.15, least = 1, most = 1 },
	{ thing = "Old coin", chance = 0.3, least = 1, most = 3 },
	{ thing = "Clockwork bird", chance = 0.45, least = 1, most = 1 },
	{ thing = "Brass music box", chance = 0.3, least = 1, most = 1 },
}
local VAULT_XP, CHEST_XP = 10, 8
local WIRE_IN_BOX = 3

-- ---- what's kept ----

-- each workshop: its middle on the floor, which way its lever stands (1
-- east, -1 west), whether it's built and its vault open, whether its box
-- and chest still hold something, and while it's being built, the way in
type Workshop = { at: vector, side: number, built: boolean, open: boolean, box: boolean, chest: boolean, way: { vector }? }
local workshops: { Workshop } = store.get("workshops") or {}

local function save()
	store.set("workshops", workshops)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether a thing is in this world: wire and levers are the Circuits
-- creation's, old coins the Curator's.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

-- the same number every time, for a place
local function hash(x: number, y: number, z: number): number
	local h = (math.floor(x) * 73856093 + math.floor(y) * 19349663 + math.floor(z) * 83492791) % 1000003
	return (h * 7919 % 1000003) / 1000003
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "workshop", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "workshop")
		end
	end)
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

-- ---- where things are in a workshop ----

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- the vault's door (two blocks high, in the north wall), and its chest
local function door_cells(w: Workshop): { vector }
	return { w.at + v(0, 0, -RZ - 1), w.at + v(0, 1, -RZ - 1) }
end
local function chest_at(w: Workshop): vector
	return w.at + v(0, 0, -RZ - 3)
end
local function box_at(w: Workshop): vector
	return w.at + v(-3 * w.side, 1, 3)
end
local function lever_at(w: Workshop): vector
	return w.at + v(4 * w.side, 0, 2)
end

-- the old wire, from the lever to the door, a cell at a time
local function wire_cells(w: Workshop): { vector }
	local out = {}
	for x = 3, 1, -1 do
		table.insert(out, w.at + v(x * w.side, 0, 2))
	end
	for z = 2, -RZ, -1 do
		table.insert(out, w.at + v(0, 0, z))
	end
	return out
end

-- which of them are broken: the same every time for a workshop, never the
-- first, and never two side by side
local function broken(w: Workshop): { [number]: boolean }
	local cells = wire_cells(w)
	local out: { [number]: boolean } = {}
	local n, tries = 0, 0
	while n < math.floor(knobs.gaps) and tries < 40 do
		tries += 1
		local i = 2 + math.floor(hash(w.at.x + tries * 11, w.at.y, w.at.z - tries * 5) * (#cells - 1))
		if not out[i] and not out[i - 1] and not out[i + 1] then
			out[i] = true
			n += 1
		end
	end
	return out
end

-- inside the room, from its middle on the floor
local function inside(x: number, y: number, z: number): boolean
	return math.abs(x) <= RX and math.abs(z) <= RZ and y >= 0 and y <= TOP
end

-- ---- finding a place ----

-- Whether a workshop and its vault fit around `c`: deep in natural rock (a
-- cave through it is fine), with nothing built and no water.
local function fits(c: vector): boolean
	if world.top(c.x, c.z) < c.y + TOP + DEEP then
		return false
	end
	local air, n = 0, 0
	for _, dx in { -RX - 1, -3, 0, 3, RX + 1 } do
		for _, dz in { -RZ - 5, -RZ - 1, 0, RZ + 1 } do
			for _, dy in { -1, 1, TOP + 1 } do
				local b = world.block(c + v(dx, dy, dz))
				n += 1
				if b == "Air" then
					air += 1
				elseif not NATURAL[b] then
					return false
				end
			end
		end
	end
	return air * 3 <= n
end

-- The way from a workshop's middle out to where a player is: the cells to
-- dig, up to the first open air outside it, or nil if it's built or wet in
-- between, or too far.
local function passage(c: vector, to: vector): { vector }?
	local d = to - c
	local len = vector.magnitude(d)
	if len < 1 then
		return nil
	end
	local step = d / len
	local out = {}
	for t = 0, 40 do
		local at = c + step * t
		local y = c.y + (to.y - c.y) * math.clamp((t - RX) / math.max(len - RX, 1), 0, 1)
		local cell = v(math.floor(at.x), math.floor(y), math.floor(at.z))
		local rel = cell - c
		if not inside(rel.x, rel.y, rel.z) then
			local b, above = world.block(cell), world.block(cell + UP)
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

-- A place for a workshop near a player deep underground, north of them so
-- the way in comes from the south and the vault's behind, and the way to it.
local function look_near(p): (vector?, { vector }?)
	for _ = 1, 8 do
		local a = world.random(math.pi + 0.5, 2 * math.pi - 0.5)
		local r = world.random(12, 18)
		local c = v(
			math.floor(p.position.x + math.cos(a) * r),
			math.floor(p.position.y + world.random(-2, 1)),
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

local function far_from_others(pos: vector, apart: number): boolean
	for _, w in workshops do
		if flat(w.at, pos) < apart then
			return false
		end
	end
	return true
end

-- ---- building it ----

-- what's left to put down: a place and a block ("" to dig)
type Work = { at: vector, name: string }
local work: { Work } = {}
local done = 0
local building: Workshop? = nil
-- what it may put its own blocks over while it builds
local OURS: { [string]: boolean } = { Air = true, [WALL] = true, [FLOOR] = true, [BEAM] = true }

local function plan(w: Workshop)
	local c = w.at
	local s = w.side
	work, done = {}, 0
	local function put(at: vector, name: string)
		table.insert(work, { at = at, name = name })
	end
	-- the room, in its shell
	for x = -RX - 1, RX + 1 do
		for z = -RZ - 1, RZ + 1 do
			for y = -1, TOP + 1 do
				if inside(x, y, z) then
					put(c + v(x, y, z), "")
				elseif y == -1 then
					put(c + v(x, y, z), FLOOR)
				elseif y == TOP + 1 then
					put(c + v(x, y, z), if x % 3 == 0 then BEAM else WALL)
				else
					put(c + v(x, y, z), WALL)
				end
			end
		end
	end
	-- the vault behind the north wall, all in riveted iron
	for x = -2, 2 do
		for z = -RZ - 5, -RZ - 1 do
			for y = -1, 2 do
				local hollow = math.abs(x) <= 1 and z >= -RZ - 4 and z <= -RZ - 2 and y >= 0 and y <= 1
				put(c + v(x, y, z), if hollow then "" else IRON)
			end
		end
	end
	for _, at in door_cells(w) do
		put(at, DOOR)
	end
	put(chest_at(w), CHEST)
	-- the way in
	for i, cell in w.way or {} do
		put(cell, "")
		put(cell + UP, "")
		if i <= 3 then
			put(cell - UP, FLOOR)
		end
	end
	-- what's in it
	for z = -3, -1 do
		for y = 0, 1 do
			put(c + v(-RX * s, y, z), "Bookshelf")
		end
	end
	put(c + v(-3 * s, 0, 3), "Table")
	put(box_at(w), BOX)
	put(c + v(-2 * s, 0, 3), "Stool")
	put(c + v(-4 * s, 0, 3), "Stool")
	put(c + v(RX * s, 0, -RZ), "Crate")
	put(c + v(RX * s, 1, -RZ), "Crate")
	put(c + v((RX - 1) * s, 0, -RZ), "Barrel")
	put(c + v((RX - 1) * s, 1, -RZ), "Candle")
	-- the lever and the old wire, if there are circuits in this world
	if exists("Lever") and exists("Copper wire") then
		put(lever_at(w), "Lever")
		local gaps = broken(w)
		for i, cell in wire_cells(w) do
			if not gaps[i] then
				put(cell, "Copper wire")
			end
		end
	end
end

-- puts down a few hundred blocks a tick
local function step()
	local last = math.min(done + 250, #work)
	for i = done + 1, last do
		local w = work[i]
		local b = world.block(w.at)
		if w.name == "" then
			if NATURAL[b] or OURS[b] then
				world.set_block(w.at, "Air")
			end
		elseif NATURAL[b] or OURS[b] or b == IRON then
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		local w = building
		if w then
			w.built = true
			w.way = nil
			building = nil
			save()
		end
	end
end

-- ---- the vault ----

-- the workshop a place belongs to
local function workshop_at(pos: vector, reach: number): Workshop?
	for _, w in workshops do
		if vector.magnitude(pos - w.at) < reach then
			return w
		end
	end
	return nil
end

-- Whether power reaches `at` from beside it, by the Circuits creation's
-- blocks: live wire and a pulled lever every way, a lit inverter or delay
-- only in front.
local function powered(at: vector): boolean
	for _, d in SIDES do
		local q = at + d
		local b = world.block(q)
		if b == "Live wire" or b == "Pulled lever" then
			return true
		end
		if b == "Lit inverter" or b == "Lit delay" then
			local f = world.facing(q)
			if f and key(q + AHEAD[f]) == key(at) then
				return true
			end
		end
	end
	return false
end

local function open(w: Workshop)
	w.open = true
	save()
	for _, at in door_cells(w) do
		if world.block(at) == DOOR then
			world.set_block(at, "Air")
		end
	end
	sound.play("creak", { at = door_cells(w)[1] })
	for _, p in world.players() do
		if vector.magnitude(p.position - w.at) < 16 then
			tell(p, "The vault door swings open!")
			world.reward(p, VAULT_XP)
		end
	end
end

-- the vault door can't be cut or broken, nor its walls
world.drops(IRON, { gives = false, level = 9 })
world.drops(DOOR, { gives = false, level = 9 })

-- ---- the box and the chest ----

type Find = { thing: string, n: number }
-- what's still in chests players' pockets were too full for, by workshop
local leftover: { [string]: { Find } } = {}

local function roll(): { Find }
	local out: { Find } = {}
	for _, p in PRIZES do
		if exists(p.thing) and world.random() < math.min(1, p.chance * knobs.prizes) then
			local n = math.floor(world.random(p.least, p.most + 0.999) * knobs.prizes)
			table.insert(out, { thing = p.thing, n = math.clamp(n, 1, if p.most == 1 then 1 else 64) })
		end
	end
	if #out == 0 then
		table.insert(out, { thing = "Iron ingot", n = 2 })
	end
	return out
end

local function say(finds: { Find }): string
	local parts = {}
	for _, f in finds do
		table.insert(parts, f.n .. " " .. string.lower(f.thing))
	end
	return table.concat(parts, ", ")
end

-- Gives what's in a vault chest; true when it's all given.
local function rummage(player, w: Workshop): boolean
	local k = key(w.at)
	local finds = leftover[k] or roll()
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
		ui.ask(player, { title = "The vault chest", text = "You found " .. say(got) .. "." }, function() end)
	end
	if #still > 0 then
		leftover[k] = still
		tell(player, "Your pockets are full.")
		return false
	end
	leftover[k] = nil
	w.chest = false
	save()
	world.reward(player, CHEST_XP)
	sound.play("sparkle", { at = chest_at(w), caption = "Treasure in the vault" })
	tell(player, "The vault's treasure is yours.")
	return true
end

-- the note in the tinker's pot, when there's wire in it
local NOTE = "A note in a careful hand: \"The roof came down and broke the wire to the vault. Mend it with these and pull the lever. And don't lose the bird.\""

-- What's in the tinker's pot: wire to mend the old line, and the goggles.
local function open_box(player, w: Workshop)
	local got = {}
	local wire = exists("Copper wire") and world.give(player, "Copper wire", WIRE_IN_BOX) > 0
	if wire then
		table.insert(got, WIRE_IN_BOX .. " copper wire")
	end
	if world.give(player, "Tinker's goggles", 1) > 0 then
		table.insert(got, "tinker's goggles")
	end
	if #got == 0 then
		tell(player, "Your pockets are full.")
		return
	end
	w.box = false
	save()
	sound.play("click", { at = box_at(w), pitch = 1.5, caption = "Rummaging in a pot" })
	tell(player, "You found " .. table.concat(got, " and ") .. ".")
	if wire then
		ui.ask(player, { title = "The tinker's pot", text = NOTE }, function() end)
	end
end

-- the chest breaks into nothing: what's in it comes out instead (the pot
-- is a pot, so it stays one)
world.drops(CHEST, { gives = false })

world.on("block_used", function(player, at: vector, block: string)
	if block ~= BOX and block ~= CHEST and block ~= DOOR then
		return
	end
	local w = workshop_at(at, 12)
	if block == BOX and not (w and key(at) == key(box_at(w))) then
		return -- just a pot
	end
	if block == DOOR then
		tell(player, if exists("Lever") then "It's shut fast. It opens with power." else "It's shut fast.")
		return
	end
	if world.pockets(player) == nil then
		tell(player, "Lost workshops hold prizes for survival.")
		return
	end
	if block == BOX then
		if w and w.box then
			open_box(player, w)
		else
			tell(player, "The tinker's pot is empty.")
		end
	elseif w and w.chest and key(at) == key(chest_at(w)) then
		rummage(player, w)
	else
		tell(player, "An empty chest.")
	end
end)

world.on("block_broken", function(player, at: vector, block: string)
	if block ~= BOX and block ~= CHEST then
		return
	end
	local w = workshop_at(at, 12)
	if not w or world.pockets(player) == nil then
		return
	end
	if block == BOX and w.box and key(at) == key(box_at(w)) then
		open_box(player, w)
		w.box = false
		save()
	elseif block == CHEST and w.chest and key(at) == key(chest_at(w)) then
		rummage(player, w)
		w.chest = false
		leftover[key(w.at)] = nil
		save()
	end
end)

-- ---- the clockwork bird ----

world.on("item_used", function(player, item: string?)
	if item ~= "Clockwork bird" then
		return
	end
	for i, pitch in { 1, 1.26, 0.84 } do
		world.after((i - 1) * 0.35, function()
			sound.play("tweet", { at = player.position, pitch = pitch })
		end)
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
	-- vaults with somebody near, twice a second
	if turn % 5 == 0 then
		for i, w in workshops do
			if w.built and not w.open and world.nearest_player(w.at, 32) then
				for _, at in door_cells(w) do
					if powered(at) then
						open(w)
						break
					end
				end
			end
			if w.built then
				for _, p in world.players() do
					local k = p.name .. "/" .. i
					if not told[k] and vector.magnitude(p.position - w.at) < RX + 3 then
						told[k] = true
						-- not over something they've just been told
						if shown[p.id] then
							continue
						end
						tell(p, if w.open then "A lost workshop. Its vault stands open." else "A lost workshop. Its vault opens with power.")
					end
				end
			end
		end
	end
	if turn % 20 ~= 0 then
		return
	end
	local players = world.players()
	if #players == 0 or #workshops >= MOST then
		return
	end
	local p = players[(turn // 20) % #players + 1]
	local pos = p.position
	-- the Long Dusk has finds of its own
	if world.place(pos) == "dusk" then
		return
	end
	-- only underground, well away from the Green
	if world.top(pos.x, pos.z) < pos.y + DEEP or pos.y > 24 then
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
	local c, way = look_near(p)
	if c and way then
		local w: Workshop = {
			at = c,
			side = if hash(c.x, c.y, c.z) < 0.5 then 1 else -1,
			built = false,
			open = false,
			box = true,
			chest = true,
			way = way,
		}
		table.insert(workshops, w)
		building = w
		plan(w)
		save()
	end
end)

-- a workshop left half built (the world stopped mid-way) is built on
for _, w in workshops do
	if not w.built then
		building = w
		plan(w)
		break
	end
end

world.on("player_left", function(p)
	shown[p.id] = nil
end)

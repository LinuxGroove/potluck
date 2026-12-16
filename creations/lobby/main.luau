--!strict
-- Lobby: on a server of several worlds whose Lobby it made itself
-- ([lobby] mode = "auto"), this builds a plaza north of the Green with a
-- rising Rift veil in a dark frame for each world, and its name sprayed over it as a
-- graffiti title (the kind of world and who's playing on the little plaque
-- under it). The gate and plaque are tinted by how the world is doing
-- (green open, blue waking, gray asleep, orange full, red down or closed);
-- walking up shows its name and players, and walking through sends you
-- there. Other gate and title styles are in docs/portals.md. The
-- server checks every trip as it checks the Worlds menu (ages, full worlds,
-- maintenance), so an arch never takes anyone a menu wouldn't. Anywhere
-- else this does nothing.

local world = require("@potluck/world@0.39")
local ui = require("@potluck/ui@0.1")
local store = require("@potluck/store@0.1")
local portals = require("@potluck/portals@0.2")
local holo = require("@potluck/holo@0.1")

local MIDDLE_X = 192 -- the Green's middle
local ROW_Z = 222 -- the first row of arches, north of the Green
local APART = 14 -- between gates' middles (their names are wide)
local PER_ROW = 5
local ROW_APART = 12
local FLOOR = 23 -- the plaza's (and the Green's) paving
local NEAR = 9 -- how close shows a gate's name
local AGAIN = 4 -- seconds before the same player goes through again

local PAD = "Smooth stone"
local OPEN_W = 3 -- the gate's opening, in blocks
local FRAME = "Basalt bricks" -- its dark frame
local OPEN_H = 5
local TITLE_WIDTH = 7 -- a name's width in blocks from 20 blocks away
-- how each state tints a gate and its plaque: { the light, the glow }
local TINTS: { [string]: { string } } = {
	open = { "#3ddc84", "#b8ffd8" },
	waking = { "#4aa3ff", "#bfe0ff" },
	asleep = { "#9aa0a6", "#dfe3e8" },
	full = { "#ff9d2e", "#ffe0b0" },
}
local DOWN_TINT = { "#ff4d4d", "#ffc0c0" }

-- blocks an older Lobby built: pillars, a lintel, a light and a sign
local OLD_PILLAR = "Stone bricks"
local OLD_LIGHTS = { "Lime wool", "Light blue wool", "Gray wool", "Orange wool", "Red wool" }

type Arch = { id: string, x: number, y: number, z: number }
type Portal = { id: string, name: string, state: string, players: number, max: number, mode: string, about: string, danger: string, all_ages: boolean, here: boolean, lobby: boolean, plaza: boolean }

-- the arches as built, kept so a reload or a changed list takes them down first
local built: { Arch } = store.get("arches") or {}
-- 2: gates drawn by the game (1 was blocks, a light and a sign)
local VERSION = 3
local last_went: { [number]: number } = {}
local showing: { [number]: string } = {}

local function plaza_here(list: { Portal }): boolean
	for _, p in list do
		if p.here and p.plaza then
			return true
		end
	end
	return false
end

local function wanted(list: { Portal }): { Portal }
	local out = {}
	for _, p in list do
		if not p.here and not p.lobby then
			table.insert(out, p)
		end
	end
	return out
end

local function same(a: { Arch }, b: { Portal }): boolean
	if #a ~= #b then
		return false
	end
	for i, p in b do
		-- (an arch that sank into the floor is built again too)
		if a[i].id ~= p.id or a[i].y ~= FLOOR + 1 then
			return false
		end
	end
	return true
end

-- The pad a gate stands on (the gate is drawn by the game).
local function shape(a: Arch, put: (vector, string) -> ())
	for dx = -2, 2 do
		for dz = -1, 1 do
			put(vector.create(a.x + dx, a.y - 1, a.z + dz), PAD)
		end
	end
	-- the dark frame round the opening: two posts and a lintel
	for dy = 0, OPEN_H do
		put(vector.create(a.x - 2, a.y + dy, a.z), FRAME)
		put(vector.create(a.x + 2, a.y + dy, a.z), FRAME)
	end
	for dx = -1, 1 do
		put(vector.create(a.x + dx, a.y + OPEN_H, a.z), FRAME)
	end
end

local function tint_of(state: string): { string }
	return TINTS[state] or DOWN_TINT
end

local MODES: { [string]: string } = { survival = "Survival", creative = "Creative", choose = "Survival or not" }
local DANGERS: { [string]: string } = { peaceful = "Peaceful", gentle = "Gentle", normal = "Normal danger", hard = "Hard" }

-- The short line on a gate's plaque: the kind of world and who's there.
local function plaque_of(p: Portal): string
	local kind = MODES[p.mode] or "World"
	local line
	if p.state == "asleep" then
		line = `{kind} - asleep`
	elseif p.state == "waking" then
		line = `{kind} - waking up`
	elseif p.state == "full" then
		line = `{kind} - full`
	elseif p.state == "open" then
		line = `{kind} - {p.players} playing`
	else
		line = `{kind} - closed`
	end
	return string.sub(line, 1, 40)
end

-- Where an older Lobby hung a sign on its arch (taken down now).
local function sign_at(a: Arch): vector
	return vector.create(a.x + 2, a.y + 1, a.z + 1)
end

local function take_down()
	for _, a in built do
		holo.remove("gate:" .. a.id)
		holo.remove("title:" .. a.id)
		for dy = 0, OPEN_H do
			for _, dx in { -2, -1, 0, 1, 2 } do
				local at = vector.create(a.x + dx, a.y + dy, a.z)
				if world.block(at) == FRAME then
					world.set_block(at, "Air")
				end
			end
		end
		-- an older Lobby's arch, if one still stands
		if world.block(sign_at(a)) == "Sign" or world.block(sign_at(a)) == "Wall sign" then
			world.set_block(sign_at(a), "Air")
		end
		for dy = 0, 4 do
			for _, dx in { -2, 2 } do
				local at = vector.create(a.x + dx, a.y + dy, a.z)
				if world.block(at) == OLD_PILLAR then
					world.set_block(at, "Air")
				end
			end
		end
		for dx = -2, 2 do
			local at = vector.create(a.x + dx, a.y + 4, a.z)
			if world.block(at) == OLD_PILLAR or table.find(OLD_LIGHTS, world.block(at)) then
				world.set_block(at, "Air")
			end
		end
	end
	built = {}
	store.set("arches", built)
end

-- Fills any holes in the floor where the arches stand and have stood.
local function mend(rows: number)
	for row = 0, rows - 1 do
		local z = ROW_Z - row * ROW_APART
		for x = MIDDLE_X - 44, MIDDLE_X + 44 do
			for dz = -1, 1 do
				for y = FLOOR - 3, FLOOR do
					local at = vector.create(x, y, z + dz)
					if world.block(at) == "Air" then
						world.set_block(at, if y == FLOOR then PAD else "Stone")
					end
				end
			end
		end
	end
end

local function put_up(list: { Portal })
	mend(math.max(1, math.ceil(#list / PER_ROW)))
	for i, p in list do
		local row = (i - 1) // PER_ROW
		local col = (i - 1) % PER_ROW
		local in_row = math.min(PER_ROW, #list - row * PER_ROW)
		local x = MIDDLE_X + (col - (in_row - 1) / 2) * APART
		x = math.floor(x)
		local z = ROW_Z - row * ROW_APART
		local y = FLOOR + 1
		local a: Arch = { id = p.id, x = x, y = y, z = z }
		shape(a, function(at, block)
			world.set_block(at, block)
		end)
		for dy = 0, OPEN_H - 1 do
			for dx = -1, 1 do
				world.set_block(vector.create(x + dx, y + dy, z), "Air")
			end
		end
		table.insert(built, a)
	end
	store.set("arches", built)
end

local function by_id(list: { Portal }): { [string]: Portal }
	local m = {}
	for _, p in list do
		m[p.id] = p
	end
	return m
end

-- What walking up shows: the kind of world, then who's there.
local function words(p: Portal): (string, string)
	local state = if p.state == "asleep" then "asleep, wakes as you go" else p.state
	local kind = {}
	if MODES[p.mode] then
		table.insert(kind, MODES[p.mode])
	end
	if DANGERS[p.danger] then
		table.insert(kind, DANGERS[p.danger])
	end
	table.insert(kind, if p.all_ages then "all ages" else "13 and up")
	local first = `{p.name}: {table.concat(kind, ", ")}`
	local second = `{p.players} of {p.max} playing, {state}`
	if p.about ~= "" then
		second = `{p.about} ({second})`
	end
	return string.sub(first, 1, 60), string.sub(second, 1, 60)
end

-- The plaza follows the server's list of worlds.
local function tend()
	local list = portals.list() :: { Portal }
	if not plaza_here(list) then
		if #built > 0 then
			take_down()
		end
		return
	end
	local want = wanted(list)
	if store.get("version") ~= VERSION or not same(built, want) then
		take_down()
		put_up(want)
		store.set("version", VERSION)
	end
	local m = by_id(want)
	for _, a in built do
		local p = m[a.id]
		if p then
			local tint = tint_of(p.state)
			holo.gate("gate:" .. a.id, {
				style = "rift",
				at = vector.create(a.x + 0.5, a.y, a.z + 0.5),
				facing = "south",
				width = OPEN_W,
				height = OPEN_H,
				color = tint[1],
				color2 = tint[2],
				frame = false,
			})
			holo.title("title:" .. a.id, {
				style = "graffiti",
				text = string.upper(p.name),
				line2 = plaque_of(p),
				at = vector.create(a.x + 0.5, a.y + OPEN_H + 2.5, a.z + 0.5),
				width = TITLE_WIDTH,
				color = tint[1],
			})
		end
	end
end

-- Who's near an arch, and who walked through one.
local function watch()
	if #built == 0 then
		return
	end
	local m = by_id(portals.list() :: { Portal })
	local now = world.time()
	for _, player in world.players() do
		local pos = player.position
		local near: Arch? = nil
		local best = NEAR
		for _, a in built do
			local d = math.sqrt((pos.x - (a.x + 0.5)) ^ 2 + (pos.z - (a.z + 0.5)) ^ 2)
			if d < best then
				best = d
				near = a
			end
		end
		local p = if near then m[near.id] else nil
		if near and p then
			local line, more = words(p)
			if showing[player.id] ~= line .. more then
				ui.show(player, "arch", line, { at = "bottom" })
				ui.show(player, "arch_more", more, { at = "bottom" })
				showing[player.id] = line .. more
			end
			local inside = math.abs(pos.x - (near.x + 0.5)) < 1.5 and math.abs(pos.z - (near.z + 0.5)) < 0.6 and pos.y >= near.y - 0.5 and pos.y < near.y + 3
			if inside and now - (last_went[player.id] or -AGAIN) >= AGAIN then
				last_went[player.id] = now
				portals.send(player.id, near.id)
			end
		elseif showing[player.id] then
			ui.hide(player, "arch")
			ui.hide(player, "arch_more")
			showing[player.id] = nil
		end
	end
end

world.on("player_left", function(player)
	last_went[player.id] = nil
	showing[player.id] = nil
end)

world.every(2, tend)
world.every(0.2, watch)

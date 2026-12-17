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
local portals = require("@potluck/portals@0.3")
local holo = require("@potluck/holo@0.2")

-- The gates stand on an arc round the plaza's middle, north of it, each
-- turned to face the middle: worlds ahead to the left, mini games ahead to the right, all in view
-- from where players arrive. A side with more than fits on the arc goes on
-- to a second arc behind, set between the first one's gates.
local MIDDLE_X = 192 -- the plaza's middle (the Green's too)
local MIDDLE_Z = 240
local RADII = { 44, 55 } -- the arcs (the plaza's edge is at 60)
local APART = 15 -- between gates' middles along an arc (their names are wide)
local FIRST = 13 -- degrees off north of each side's first gate
local LAST = 86 -- and the furthest one goes
local FLOOR = 23 -- the plaza's (and the Green's) paving
local NEAR = 9 -- how close shows a gate's name
local AGAIN = 4 -- seconds before the same player goes through again

local PAD = "Smooth stone"
local OPEN_W = 3 -- the gate's opening, in blocks
local FRAME = "Basalt bricks" -- the block frame an older Lobby built (the game draws one now)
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

-- x and z: the middle of the opening (a block's corner before version 6,
-- when `round` wasn't set); facing: the way an older gate's open side
-- looked ("south" when not said). A round one faces the plaza's middle.
type Arch = { id: string, x: number, y: number, z: number, facing: string?, round: boolean? }
type Portal = { id: string, name: string, state: string, players: number, max: number, mode: string, about: string, danger: string, all_ages: boolean, here: boolean, lobby: boolean, plaza: boolean, game: boolean? }

-- the arches as built, kept so a reload or a changed list takes them down first
local built: { Arch } = store.get("arches") or {}
-- 2: gates drawn by the game (1 was blocks, a light and a sign)
-- 5: on arcs, worlds and mini games apart
-- 6: each gate turned to face the middle, in a frame the game draws
local VERSION = 6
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

-- Whether an older gate's opening runs north to south (it faced east or west).
local function sideways(a: Arch): boolean
	return a.facing == "east" or a.facing == "west"
end

-- The middle of a gate's opening, on the ground.
local function center(a: Arch): (number, number)
	if a.round then
		return a.x, a.z
	end
	return a.x + 0.5, a.z + 0.5
end

-- The way a gate's front looks (toward the plaza's middle), and across it.
local function axes(a: Arch): (number, number, number, number)
	local x, z = center(a)
	local nx, nz = MIDDLE_X - x, MIDDLE_Z - z
	local l = math.sqrt(nx * nx + nz * nz)
	nx, nz = nx / l, nz / l
	return nx, nz, nz, -nx
end

-- A spot `along` blocks across the gate's opening from its middle, and
-- `out` blocks out of it.
local function at_of(a: Arch, along: number, y: number, out: number): vector
	if sideways(a) then
		return vector.create(a.x + out, y, a.z + along)
	end
	return vector.create(a.x + along, y, a.z + out)
end

-- The round pad a gate stands on (the gate and its frame are drawn by the game).
local function pad(a: Arch)
	local x, z = center(a)
	for bx = math.floor(x - 3), math.floor(x + 3) do
		for bz = math.floor(z - 3), math.floor(z + 3) do
			if (bx + 0.5 - x) ^ 2 + (bz + 0.5 - z) ^ 2 <= 2.6 ^ 2 then
				world.set_block(vector.create(bx, a.y - 1, bz), PAD)
			end
		end
	end
end

local function tint_of(state: string): { string }
	return TINTS[state] or DOWN_TINT
end

local MODES: { [string]: string } = { survival = "Survival", creative = "Creative", choose = "Survival or not" }
local function kind_of(p: Portal): string
	if p.game then
		return "Mini game"
	end
	return MODES[p.mode] or "World"
end
local DANGERS: { [string]: string } = { peaceful = "Peaceful", gentle = "Gentle", normal = "Normal danger", hard = "Hard" }

-- The short line on a gate's plaque: the kind of world and who's there.
local function plaque_of(p: Portal): string
	local kind = kind_of(p)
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
		if a.round then
			continue -- (its pad stays: it's floor)
		end
		for dy = 0, OPEN_H do
			for _, d in { -2, -1, 0, 1, 2 } do
				local at = at_of(a, d, a.y + dy, 0)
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

-- Fills any holes in the floor under a gate.
local function mend(a: Arch)
	local x, z = center(a)
	for bx = math.floor(x - 3), math.floor(x + 3) do
		for bz = math.floor(z - 3), math.floor(z + 3) do
			for y = FLOOR - 3, FLOOR do
				local at = vector.create(bx, y, bz)
				if world.block(at) == "Air" then
					world.set_block(at, if y == FLOOR then PAD else "Stone")
				end
			end
		end
	end
end

-- Where one side's gates go: from just off north outwards, `side` -1 to
-- the west and 1 to the east, round arcs that fit as many as they can.
local function spots(n: number, side: number): { { x: number, z: number } }
	local out = {}
	local ring = 1
	local i = 0
	while #out < n and ring <= #RADII do
		local r = RADII[ring]
		local step = math.deg(APART / r)
		-- the second arc's gates stand between the first's, so none hides another
		local deg = FIRST + (if ring > 1 then step / 2 else 0) + i * step
		if deg > LAST then
			ring += 1
			i = 0
			continue
		end
		local a = math.rad(deg * side)
		table.insert(out, { x = MIDDLE_X + r * math.sin(a), z = MIDDLE_Z - r * math.cos(a) })
		i += 1
	end
	-- more than both arcs hold: carry on round the outer one
	while #out < n do
		local r = RADII[#RADII]
		local a = math.rad((LAST + (#out + 1) * 4) * side)
		table.insert(out, { x = MIDDLE_X + r * math.sin(a), z = MIDDLE_Z - r * math.cos(a) })
	end
	return out
end

-- Worlds first (the west side), then mini games (the east).
local function in_order(list: { Portal }): { Portal }
	local out = {}
	for _, p in list do
		if not p.game then
			table.insert(out, p)
		end
	end
	for _, p in list do
		if p.game then
			table.insert(out, p)
		end
	end
	return out
end

local function put_side(ps: { Portal }, side: number)
	local where = spots(#ps, side)
	for i, p in ps do
		local s = where[i]
		local a: Arch = { id = p.id, x = s.x, y = FLOOR + 1, z = s.z, round = true }
		mend(a)
		pad(a)
		table.insert(built, a)
	end
end

-- `list` is in_order's: the worlds, then the mini games.
local function put_up(list: { Portal })
	local worlds, games = {}, {}
	for _, p in list do
		table.insert(if p.game then games else worlds, p)
	end
	put_side(worlds, -1)
	put_side(games, 1)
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
	if p.game then
		table.insert(kind, "Mini game")
	elseif MODES[p.mode] then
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
	local want = in_order(wanted(list))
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
			local x, z = center(a)
			holo.gate("gate:" .. a.id, {
				style = "rift",
				at = vector.create(x, a.y, z),
				toward = vector.create(MIDDLE_X, a.y, MIDDLE_Z),
				width = OPEN_W,
				height = OPEN_H,
				color = tint[1],
				color2 = tint[2],
				frame = true,
			})
			-- its name hangs right over the middle of the opening
			holo.title("title:" .. a.id, {
				style = "graffiti",
				text = string.upper(p.name),
				line2 = plaque_of(p),
				at = vector.create(x, a.y + OPEN_H + 3, z),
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
			local cx, cz = center(a)
			local d = math.sqrt((pos.x - cx) ^ 2 + (pos.z - cz) ^ 2)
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
			local cx, cz = center(near)
			local dx, dz = pos.x - cx, pos.z - cz
			local across, through
			if near.round then
				local nx, nz, tx, tz = axes(near)
				across, through = dx * tx + dz * tz, dx * nx + dz * nz
			else
				across, through = dx, dz
				if sideways(near) then
					across, through = through, across
				end
			end
			local inside = math.abs(across) < 1.5 and math.abs(through) < 0.6 and pos.y >= near.y - 0.5 and pos.y < near.y + 3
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

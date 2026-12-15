--!strict
-- Lobby: on a server of several worlds whose Lobby it made itself
-- ([lobby] mode = "auto"), this builds a plaza north of the Green with an
-- arch for each world. The stone over each arch is lit by how the world is
-- doing (green open, amber full, gray asleep, red down or closed); walking
-- up shows its name and players, and walking through sends you there. The
-- server checks every trip as it checks the Worlds menu (ages, full worlds,
-- maintenance), so an arch never takes anyone a menu wouldn't. Anywhere
-- else this does nothing.

local world = require("@potluck/world@0.39")
local ui = require("@potluck/ui@0.1")
local store = require("@potluck/store@0.1")
local portals = require("@potluck/portals@0.2")

local MIDDLE_X = 192 -- the Green's middle
local ROW_Z = 206 -- the first row of arches, north of the Green
local APART = 8 -- between arches' middles
local PER_ROW = 7
local ROW_APART = 12
local FLOOR = 23 -- the plaza's (and the Green's) paving
local NEAR = 7 -- how close shows an arch's name
local AGAIN = 4 -- seconds before the same player goes through again

local PILLAR = "Stone bricks"
local PAD = "Smooth stone"
local LIGHTS: { [string]: string } = {
	open = "Lime wool",
	waking = "Light blue wool",
	asleep = "Gray wool",
	full = "Orange wool",
}

type Arch = { id: string, x: number, y: number, z: number }
type Portal = { id: string, name: string, state: string, players: number, max: number, mode: string, about: string, danger: string, all_ages: boolean, here: boolean, lobby: boolean, plaza: boolean }

-- the arches as built, kept so a reload or a changed list takes them down first
local built: { Arch } = store.get("arches") or {}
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

-- Every block of an arch: two pillars, a lintel and the light, on a pad.
local function shape(a: Arch, put: (vector, string) -> ())
	for dx = -2, 2 do
		for dz = -1, 1 do
			put(vector.create(a.x + dx, a.y - 1, a.z + dz), PAD)
		end
	end
	for dy = 0, 3 do
		put(vector.create(a.x - 2, a.y + dy, a.z), PILLAR)
		put(vector.create(a.x + 2, a.y + dy, a.z), PILLAR)
	end
	for dx = -2, 2 do
		put(vector.create(a.x + dx, a.y + 4, a.z), PILLAR)
	end
end

local function light_of(state: string): string
	return LIGHTS[state] or "Red wool"
end

local MODES: { [string]: string } = { survival = "Survival", creative = "Creative", choose = "Survival or not" }
local DANGERS: { [string]: string } = { peaceful = "Peaceful", gentle = "Gentle", normal = "Normal danger", hard = "Hard" }

-- What the sign over an arch says.
local function sign_of(p: Portal): { string }
	return {
		p.name,
		MODES[p.mode] or "",
		DANGERS[p.danger] or "",
		if p.all_ages then "All ages" else "13 and up",
	}
end

-- The sign hangs on the front of the right pillar, at eye height, facing
-- those who walk up.
local function sign_at(a: Arch): vector
	return vector.create(a.x + 2, a.y + 1, a.z + 1)
end

local function take_down()
	for _, a in built do
		if world.block(sign_at(a)) == "Sign" then
			world.set_block(sign_at(a), "Air")
		end
		shape(a, function(at, block)
			-- the pad is part of the floor, and stays
			if at.y >= a.y and world.block(at) == block then
				world.set_block(at, "Air")
			end
		end)
		world.set_block(vector.create(a.x, a.y + 4, a.z), "Air")
	end
	built = {}
	store.set("arches", built)
end

-- Fills any holes in the floor where the arches stand and have stood.
local function mend(rows: number)
	for row = 0, rows - 1 do
		local z = ROW_Z - row * ROW_APART
		for x = MIDDLE_X - 30, MIDDLE_X + 30 do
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
		for dy = 0, 3 do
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
	if not same(built, want) then
		take_down()
		put_up(want)
	end
	local m = by_id(want)
	for _, a in built do
		local p = m[a.id]
		if p then
			local at = vector.create(a.x, a.y + 4, a.z)
			local light = light_of(p.state)
			if world.block(at) ~= light then
				world.set_block(at, light)
			end
			portals.sign(sign_at(a), sign_of(p))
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

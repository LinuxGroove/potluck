--!strict
-- Gates: glowing gates players build and link. Make Rift, Glyph or Voxel
-- stone at a workbench and build a closed rectangular frame of one kind,
-- from 3 wide and 4 tall up to 7 wide and 9 tall, with an open middle. Aim
-- at the frame with flint and steel (or an ember) and the middle fills with
-- a glowing hologram in that stone's style. Write a name on a sign (any sign
-- with a name on its first line) over the frame, and use a title plaque on
-- the sign: the name floats over the gate as a hologram. Two lit gates with
-- the same name lead to each other; a third with that name is refused.
-- Walking into the opening takes you out of the other gate's front, and you
-- can't be sent back for three seconds. Break a stone of the frame, or the
-- sign, and the gate closes. Everything stays in this world.
-- The holograms are drawn by the game (`@potluck/holo`); this keeps the
-- rules. See docs/portals.md.

local world = require("@potluck/world@0.44")
local ui = require("@potluck/ui@0.1")
local store = require("@potluck/store@0.1")
local holo = require("@potluck/holo@0.1")

local MIN_W, MAX_W = 3, 7 -- the open middle's width
local MIN_H, MAX_H = 4, 9 -- and height
local HEIGHT_OVER = 6 -- how far above a frame its sign may hang
local COOLDOWN = 3 -- seconds before the same player is sent again
local LIGHTERS = { ["Flint and steel"] = true, Ember = true }

type Kind = { style: string, color: string, color2: string, plaque: string }
local KINDS: { [string]: Kind } = {
	["Rift stone"] = { style = "rift", color = "#b46bff", color2 = "#ff8fe6", plaque = "Rift plaque" },
	["Glyph stone"] = { style = "glyph", color = "#4fe0ff", color2 = "#c8ffff", plaque = "Glyph plaque" },
	["Voxel stone"] = { style = "voxel", color = "#8dff3a", color2 = "#ffd24a", plaque = "Voxel plaque" },
}
local PLAQUES: { [string]: string } = {
	["Rift plaque"] = "rift",
	["Glyph plaque"] = "glyph",
	["Voxel plaque"] = "voxel",
	["Graffiti plaque"] = "graffiti",
}
local SIGNS = { Sign = true, ["Wall sign"] = true }

-- A lit gate. `x, y, z` is the lowest, lowest-coordinate cell of the open
-- middle; `axis` is the way the frame runs ("x" or "z"); `n` counts lit
-- gates in the order they were lit.
type Gate = { id: string, stone: string, axis: string, x: number, y: number, z: number, w: number, h: number, n: number }
type Plaque = { x: number, y: number, z: number, style: string }

local gates: { [string]: Gate } = store.get("gates") or {}
local plaques: { [string]: Plaque } = store.get("plaques") or {}
local counter: number = store.get("counter") or 0
local last_went: { [number]: number } = {}
local told: { [string]: boolean } = {}

local function save()
	store.set("gates", gates)
	store.set("plaques", plaques)
	store.set("counter", counter)
end

local function key(x: number, y: number, z: number): string
	return `{x},{y},{z}`
end

-- the cell of the open middle at offset (i, j) from its corner
local function cell(g: Gate, i: number, j: number): vector
	if g.axis == "x" then
		return vector.create(g.x + i, g.y + j, g.z)
	end
	return vector.create(g.x, g.y + j, g.z + i)
end

-- Whether every stone of the frame stands and the middle is open.
local function whole(g: Gate): boolean
	for i = -1, g.w do
		for j = -1, g.h do
			local at = cell(g, i, j)
			local edge = i == -1 or i == g.w or j == -1 or j == g.h
			local corner = (i == -1 or i == g.w) and (j == -1 or j == g.h)
			if edge and not corner then
				if world.block(at) ~= g.stone then
					return false
				end
			elseif not edge and world.block(at) ~= "Air" then
				return false
			end
		end
	end
	return true
end

-- Looks for a frame of `stone` with the stone at `p` in it, in the plane
-- that runs along `axis`: the first closed rectangle found.
local function find_frame(p: vector, stone: string, axis: string): Gate?
	local along = if axis == "x" then p.x else p.z
	for w = MIN_W, MAX_W do
		for h = MIN_H, MAX_H do
			-- the frame takes in p: its middle starts within w + 2 cells of it
			for a = along - w, along + 1 do
				for y = p.y - h, p.y + 1 do
					local g: Gate = { id = "", stone = stone, axis = axis, x = if axis == "x" then a else p.x, y = y, z = if axis == "x" then p.z else a, w = w, h = h, n = 0 }
					if whole(g) then
						g.id = `{g.x},{g.y},{g.z}{axis}`
						return g
					end
				end
			end
		end
	end
	return nil
end

-- The plaque that names a gate: the nearest sign with a plaque used on it,
-- over the frame (or on the wall just above) with a name on its first line.
local function name_of(g: Gate): string?
	local top = g.y + g.h + 1
	for k, pl in plaques do
		local ok = pl.y > top - 1 and pl.y <= top + HEIGHT_OVER
		local across = if g.axis == "x" then pl.x else pl.z
		local from = if g.axis == "x" then g.x else g.z
		local depth = if g.axis == "x" then pl.z - g.z else pl.x - g.x
		if ok and across >= from - 1 and across <= from + g.w and math.abs(depth) <= 1 then
			local lines = holo.sign(vector.create(pl.x, pl.y, pl.z))
			if lines and lines[1] and lines[1] ~= "" then
				return string.lower((string.gsub(lines[1], "^%s+", "")))
			end
		end
	end
	return nil
end

local function gate_at_middle(g: Gate): (number, number, number)
	if g.axis == "x" then
		return g.x + g.w / 2, g.y, g.z + 0.5
	end
	return g.x + 0.5, g.y, g.z + g.w / 2
end

local function show(g: Gate, refused: boolean)
	local k = KINDS[g.stone]
	local x, y, z = gate_at_middle(g)
	holo.gate("gate:" .. g.id, {
		style = k.style,
		at = vector.create(x, y, z),
		facing = if g.axis == "x" then "south" else "east",
		width = g.w,
		height = g.h,
		color = if refused then "#ff5050" else k.color,
		color2 = if refused then "#ffc0c0" else k.color2,
		frame = false,
	})
end

-- the front of a gate: a step out of its middle, on the south or east side
local function front(g: Gate): vector
	local x, y, z = gate_at_middle(g)
	if g.axis == "x" then
		return vector.create(x, y + 0.1, z + 2)
	end
	return vector.create(x + 2, y + 0.1, z)
end

local function close(g: Gate)
	holo.remove("gate:" .. g.id)
	gates[g.id] = nil
	told[g.id] = nil
end

-- Gates by name, the order lit: the first two share a name, a third is refused.
local function pairs_by_name(): ({ [string]: { Gate } }, { [string]: string })
	local names: { [string]: string } = {}
	local by: { [string]: { Gate } } = {}
	for id, g in gates do
		local nm = name_of(g)
		if nm then
			names[id] = nm
			by[nm] = by[nm] or {}
			table.insert(by[nm], g)
		end
	end
	for _, list in by do
		table.sort(list, function(a: Gate, b: Gate)
			return a.n < b.n
		end)
	end
	return by, names
end

-- The gate a player at `g` would be taken to, if it's linked.
local function partner(g: Gate, by: { [string]: { Gate } }, names: { [string]: string }): Gate?
	local nm = names[g.id]
	if not nm then
		return nil
	end
	local list = by[nm]
	if list[1] == g and list[2] then
		return list[2]
	elseif list[2] == g then
		return list[1]
	end
	return nil
end

local function refused(g: Gate, by: { [string]: { Gate } }, names: { [string]: string }): boolean
	local nm = names[g.id]
	if not nm then
		return false
	end
	local list = by[nm]
	for i = 3, #list do
		if list[i] == g then
			return true
		end
	end
	return false
end

-- Keeps the plaques' titles up and the gates drawn: closes any gate whose
-- frame was broken, and takes the title down where a sign went.
local function tend()
	local changed = false
	for id, g in gates do
		if not whole(g) then
			close(g)
			changed = true
		end
	end
	for k, p in plaques do
		local lines = holo.sign(vector.create(p.x, p.y, p.z))
		if not lines then
			holo.remove("title:" .. k)
			plaques[k] = nil
			changed = true
		else
			holo.title("title:" .. k, {
				style = p.style,
				text = lines[1] or "",
				line2 = lines[2] or "",
				at = vector.create(p.x + 0.5, p.y + 1.1, p.z + 0.5),
				width = 8,
				color = "#9fe8ff",
			})
		end
	end
	local by, names = pairs_by_name()
	for id, g in gates do
		local no = refused(g, by, names)
		show(g, no)
		if no and not told[id] then
			told[id] = true
			local x, y, z = gate_at_middle(g)
			for _, player in world.players() do
				if vector.magnitude(player.position - vector.create(x, y, z)) < 16 then
					ui.show(player, "gates_say", "Two gates already have that name.", { at = "bottom" })
					world.after(4, function()
						ui.hide(player, "gates_say")
					end)
				end
			end
		elseif not no then
			told[id] = nil
		end
	end
	if changed then
		save()
	end
end

local function say(player, text: string)
	ui.show(player, "gates_say", text, { at = "bottom" })
	world.after(4, function()
		ui.hide(player, "gates_say")
	end)
end

-- Lights the frame the stone at `at` belongs to, if it is a closed one.
local function light(player, at: vector, stone: string)
	for _, axis in { "x", "z" } do
		local g = find_frame(at, stone, axis)
		if g then
			if gates[g.id] then
				say(player, "That gate is already lit.")
				return
			end
			counter += 1
			g.n = counter
			gates[g.id] = g
			save()
			tend()
			say(player, "The gate lights up.")
			return
		end
	end
	say(player, "This needs a closed frame, 3 by 4 up to 7 by 9, with an open middle.")
end

world.on("block_used", function(player, at: vector, block: string)
	local held = world.held(player)
	if KINDS[block] and held and LIGHTERS[held] then
		light(player, at, block)
		return
	end
	-- a plaque used on a sign hangs a title over it
	local style = if held then PLAQUES[held] else nil
	if style and SIGNS[block] then
		plaques[key(at.x, at.y, at.z)] = { x = at.x, y = at.y, z = at.z, style = style }
		if world.pockets(player) ~= nil then
			world.take(player, held :: string, 1)
		end
		save()
		tend()
		say(player, "The title is up. Write the name on the sign's first line.")
	end
end)

world.on("block_broken", function(player, at: vector, block: string)
	if KINDS[block] or SIGNS[block] then
		world.after(0.1, tend)
	end
end)

-- Who's in an opening, and where it takes them.
local function watch()
	if next(gates) == nil then
		return
	end
	local by, names = pairs_by_name()
	local now = world.time()
	for _, player in world.players() do
		if now - (last_went[player.id] or -COOLDOWN) >= COOLDOWN then
			local pos = player.position
			for _, g in gates do
				local lx = if g.axis == "x" then pos.x - g.x else pos.z - g.z
				local depth = if g.axis == "x" then pos.z - (g.z + 0.5) else pos.x - (g.x + 0.5)
				if lx > -0.2 and lx < g.w + 0.2 and math.abs(depth) < 0.7 and pos.y >= g.y - 0.5 and pos.y < g.y + g.h then
					local other = partner(g, by, names)
					if other and not refused(g, by, names) then
						if world.may_travel(player) then
							last_went[player.id] = now
							world.send(player, front(other))
						else
							last_went[player.id] = now
							say(player, "Travel is turned off in this world.")
						end
					end
					break
				end
			end
		end
	end
end

world.on("player_left", function(player)
	last_went[player.id] = nil
end)

world.every(0.5, tend)
world.every(0.2, watch)

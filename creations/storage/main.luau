--!strict
-- Storage: chests, crates and barrels keep what you put in them, in survival. Use
-- one (Interact while aiming at it) holding something to put it in, or pick
-- something to take out. What each one holds is kept in the store by where
-- it stands, so a crate keeps its things across a reload, and on a server
-- across restarts. A chest holds more than a crate, and two chests side by
-- side are one double chest that holds twice as much (the lower one, by x
-- then z, keeps it).
--
-- A dispenser holds things too, and gives one out each time power reaches
-- it (from the Circuits creation: live wire, a pulled lever, or a lit
-- inverter or delay facing it): a block is put down in front of it, a
-- water bucket poured (the bucket stays in it), a bucket filled from water
-- in front, and anything else handed to the nearest player. A chute holds
-- one kind of thing, and moves things down from the crate, barrel,
-- dispenser or chute over it into the one under it, until power reaches
-- it.

local world = require("@potluck/world@0.39")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.6")
local sound = require("@potluck/sound@0.1")
local store = require("@potluck/store@0.1")

local knobs = tweak {
	kinds = { 6, min = 1, max = 7, label = "Kinds of thing a crate or barrel holds", order = 1 },
	chest = { 12, min = 1, max = 24, label = "Kinds of thing a chest holds (a double chest, twice)", order = 4 },
	moves = { 2, min = 0.5, max = 8, label = "Things a chute moves a second", order = 2 },
	reach = { 3, min = 1, max = 8, label = "How near a dispenser hands things to someone", order = 3 },
}

-- the blocks that hold things
local HOLDERS: { [string]: boolean } = { Chest = true, Crate = true, Barrel = true, Dispenser = true, Chute = true }
-- kinds of thing a chute holds (the others hold the knob's)
local CHUTE_KINDS = 1
-- how many can hold things in one world (the store has 64 KB)
local MOST = 200
-- the most moved at a time (world.give and world.take move 64 at most)
local LOAD = 64

-- what each holds, by where it is: { ["10,20,30"] = { Planks = 12 } }
type Box = { [string]: number }
local boxes: { [string]: Box } = store.get("boxes") or {}

local function save()
	store.set("boxes", boxes)
end

local function key(at: vector): string
	return math.floor(at.x) .. "," .. math.floor(at.y) .. "," .. math.floor(at.z)
end

-- the four ways a chest can have a neighbor, in the order they're tried
local SIDES = { vector.create(-1, 0, 0), vector.create(0, 0, -1), vector.create(1, 0, 0), vector.create(0, 0, 1) }

-- the chest beside a chest that it's one double chest with: each takes the
-- first chest it finds beside it, and they're a pair when each took the
-- other (so of three in a row, the first two are a double and the third
-- stands alone)
local function first_chest(at: vector): vector?
	for _, d in SIDES do
		local q = at + d
		if world.block(q) == "Chest" then
			return q
		end
	end
	return nil
end

local function partner(at: vector): vector?
	if world.block(at) ~= "Chest" then
		return nil
	end
	local q = first_chest(at)
	if q == nil then
		return nil
	end
	local back = first_chest(q)
	if back ~= nil and key(back) == key(at) then
		return q
	end
	return nil
end

local function lower(a: vector, b: vector): boolean
	return a.x < b.x or (a.x == b.x and a.z < b.z)
end

-- where what's held at `at` is kept: where it stands, or for a double
-- chest at its lower half, taking in what the other half held on its own
local function slot(at: vector): string
	local q = partner(at)
	if q == nil then
		return key(at)
	end
	local home, other = at, q
	if lower(q, at) then
		home, other = q, at
	end
	local ok, hk = key(other), key(home)
	local extra = boxes[ok]
	if extra then
		local box = boxes[hk] or {}
		for name, n in extra do
			box[name] = (box[name] or 0) + n
		end
		boxes[hk] = box
		boxes[ok] = nil
	end
	return hk
end

local function names(box: Box): { string }
	local list = {}
	for name in box do
		table.insert(list, name)
	end
	table.sort(list)
	return list
end

local function filled(): number
	local n = 0
	for _ in boxes do
		n += 1
	end
	return n
end

local open

-- How many kinds of thing a block holds, and how many of each (nil for
-- as many as you like).
local function room(block: string, at: vector): (number, number?)
	if block == "Chute" then
		return CHUTE_KINDS, LOAD
	end
	if block == "Chest" then
		return math.floor(knobs.chest) * (if partner(at) then 2 else 1), nil
	end
	return math.floor(knobs.kinds), nil
end

-- How many more of `thing` the holder at `at`, a `block`, takes.
local function takes(at: vector, block: string, thing: string): number
	local box = boxes[slot(at)] or {}
	local kinds, each = room(block, at)
	if box[thing] == nil and #names(box) >= kinds then
		return 0
	end
	if boxes[slot(at)] == nil and filled() >= MOST then
		return 0
	end
	return if each then math.max(each - (box[thing] or 0), 0) else LOAD
end

-- Puts what's in their hand in, or says why not.
local function put_in(player, at: vector, block: string, thing: string, most: number?): string
	local k = slot(at)
	local box = boxes[k] or {}
	local kinds = room(block, at)
	if box[thing] == nil and #names(box) >= kinds then
		return if kinds == 1 then "It holds one kind of thing, and has some " .. names(box)[1] .. " in it." else "It's full: it holds " .. #names(box) .. " kinds of thing already."
	end
	if boxes[k] == nil and filled() >= MOST then
		return "There's no more room in this world's crates and barrels."
	end
	if takes(at, block, thing) <= 0 then
		return "It's full."
	end
	local n = math.min(world.has(player, thing), takes(at, block, thing), most or LOAD)
	if n <= 0 or not world.take(player, thing, n) then
		return "You've no " .. thing .. " to put in."
	end
	box[thing] = (box[thing] or 0) + n
	boxes[k] = box
	save()
	sound.play("click", { at = at, caption = "Something's put away" })
	return "Put in " .. n .. " " .. thing .. "."
end

-- Takes one kind of thing out, as much as their hotbar has room for.
local function take_out(player, at: vector, thing: string, most: number?): string
	local k = slot(at)
	local box = boxes[k]
	if box == nil or box[thing] == nil then
		return "There's no " .. thing .. " in it now."
	end
	local given = world.give(player, thing, math.min(box[thing], most or LOAD, LOAD))
	if given == 0 then
		return "Your hotbar is full. Make some room first."
	end
	box[thing] -= given
	if box[thing] <= 0 then
		box[thing] = nil
	end
	if next(box) == nil then
		boxes[k] = nil
	end
	save()
	sound.play("click", { at = at, caption = "Something's taken out" })
	return "Took out " .. given .. " " .. thing .. "."
end

function open(player, at: vector, block: string, said: string?)
	local title = if block == "Chest" and partner(at) then "Double chest" else block
	if world.pockets(player) == nil then
		ui.ask(player, {
			title = title,
			text = "In creative you've every block already. In survival, chests, crates, barrels, dispensers and chutes keep what you put in them; two chests side by side are a double chest.",
			choices = { "OK" },
		}, function() end)
		return
	end
	local box = boxes[slot(at)] or {}
	-- squares of what's inside, and the names of what they could put in: the
	-- game draws both with the backpack beside, and answers with a number
	-- that says which, how many and which way (ui 0.5)
	local things: { { name: string, count: number } } = {}
	for _, name in names(box) do
		table.insert(things, { name = name, count = box[name] })
	end
	local carried: { string } = {}
	for name in world.pockets(player) or {} do
		table.insert(carried, name)
	end
	table.sort(carried)
	local kinds = room(block, at)
	ui.ask(player, { title = title, text = said or "", slots = kinds, things = things, choices = carried }, function(who, choice)
		if not choice then
			return
		end
		local c = choice - 1
		local which, index, n = c // 10000, (c % 10000) // 100, c % 100
		local result: string?
		if which == 1 and things[index + 1] then
			result = take_out(who, at, things[index + 1].name, n)
		elseif which == 2 and carried[index + 1] then
			result = put_in(who, at, block, carried[index + 1], n)
		end
		-- ask again with what's there now, so moving several things is quick
		if result then
			open(who, at, block, result)
		end
	end)
end

-- ---- dispensers and chutes ----

local AHEAD: { [string]: vector } = {
	north = vector.create(0, 0, -1),
	east = vector.create(1, 0, 0),
	south = vector.create(0, 0, 1),
	west = vector.create(-1, 0, 0),
}
local BACK = { north = "south", east = "west", south = "north", west = "east" }
local UP = vector.create(0, 1, 0)
-- what a dispenser can put a block down into
local OPEN: { [string]: boolean } = { Air = true, Water = true, ["Tall grass"] = true, Fern = true, Bush = true }

-- dispensers and chutes, by where they are, and whether power reaches them
type Machine = { at: vector, block: string, on: boolean }
local machines: { [string]: Machine } = {}
for _, t in (store.get("machines") or {}) :: { { any } } do
	local at = vector.create(t[1], t[2], t[3])
	machines[key(at)] = { at = at, block = t[4], on = t[5] == 1 }
end
local dirty = false

local function keep()
	local list = {}
	for _, m in machines do
		table.insert(list, { m.at.x, m.at.y, m.at.z, m.block, if m.on then 1 else 0 })
	end
	store.set("machines", list)
end

local function corner(at: vector): vector
	return vector.create(math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether power reaches c: live wire or a pulled lever beside, under or
-- over it, or a lit inverter or delay beside it facing it.
local function powered(c: vector): boolean
	for side, d in AHEAD do
		local q = c + d
		local b = world.block(q)
		if b == "Live wire" or b == "Pulled lever" then
			return true
		end
		if (b == "Lit inverter" or b == "Lit delay") and world.facing(q) == BACK[side] then
			return true
		end
	end
	for _, q in { c + UP, c - UP } do
		local b = world.block(q)
		if b == "Live wire" or b == "Pulled lever" then
			return true
		end
	end
	return false
end

-- Takes n of a thing out of what the holder at k holds.
local function remove(k: string, thing: string, n: number)
	local box = boxes[k]
	if not box or not box[thing] then
		return
	end
	box[thing] -= n
	if box[thing] <= 0 then
		box[thing] = nil
	end
	if next(box) == nil then
		boxes[k] = nil
	end
end

local function add(k: string, thing: string, n: number)
	local box = boxes[k] or {}
	box[thing] = (box[thing] or 0) + n
	boxes[k] = box
end

-- Gives out one thing: the first it holds, by name.
local function dispense(m: Machine)
	local k = key(m.at)
	local box = boxes[k]
	local front = m.at + AHEAD[world.facing(m.at) or "north"]
	local mid = front + vector.create(0.5, 0.5, 0.5)
	if box == nil then
		sound.play("click", { at = m.at, pitch = 0.6, caption = "A dispenser clicks, empty" })
		return
	end
	local thing = names(box)[1]
	local b = world.block(front)
	local done = false
	if thing == "Water bucket" and OPEN[b] and b ~= "Water" then
		world.set_block(front, "Water")
		remove(k, thing, 1)
		add(k, "Bucket", 1)
		done = true
	elseif thing == "Bucket" and b == "Water" then
		remove(k, thing, 1)
		add(k, "Water bucket", 1)
		done = true
	elseif OPEN[b] and pcall(function()
		world.set_block(front, thing)
	end) then
		-- a block: put down in front
		remove(k, thing, 1)
		done = true
	else
		-- anything else is handed to whoever's near
		local p = world.nearest_player(mid, knobs.reach)
		if p and world.pockets(p) ~= nil and world.give(p, thing, 1) > 0 then
			remove(k, thing, 1)
			done = true
		end
	end
	dirty = true
	if done then
		sound.play("click", { at = m.at, pitch = 1.3, caption = "A dispenser gives something out" })
	else
		sound.play("click", { at = m.at, pitch = 0.6, caption = "A dispenser clicks" })
	end
end

-- Moves one thing from the holder at `from` (if any) into the one at `to`.
local function move(from: vector, to: vector): boolean
	local fk = slot(from)
	local box = boxes[fk]
	local into = world.block(to)
	if box == nil or not HOLDERS[into] or not HOLDERS[world.block(from)] then
		return false
	end
	for _, thing in names(box) do
		if takes(to, into, thing) > 0 then
			remove(fk, thing, 1)
			add(slot(to), thing, 1)
			dirty = true
			return true
		end
	end
	return false
end

world.every(0.1, function()
	for k, m in machines do
		if m.block == "Dispenser" then
			local on = powered(m.at)
			if on ~= m.on then
				m.on = on
				dirty = true
				if on then
					dispense(m)
				end
			end
		end
	end
end)

-- chutes move a thing down, then take one from over them, so things go
-- down a line of them a block at a time
local since = 0
world.every(0.1, function()
	since += 0.1
	if since < 1 / knobs.moves then
		return
	end
	since = 0
	for _, m in machines do
		if m.block == "Chute" then
			m.on = powered(m.at)
			if not m.on then
				move(m.at, m.at - UP)
				move(m.at + UP, m.at)
			end
		end
	end
end)

world.every(2, function()
	if dirty then
		dirty = false
		save()
		keep()
	end
end)

world.on("block_placed", function(_player, middle: vector, block: string)
	if block == "Dispenser" or block == "Chute" then
		local at = corner(middle)
		machines[key(at)] = { at = at, block = block, on = false }
		keep()
	end
end)

world.on("block_used", function(player, at: vector, block: string)
	if HOLDERS[block] then
		if (block == "Dispenser" or block == "Chute") and not machines[key(at)] then
			-- one put down before this creation was here
			local c = corner(at)
			machines[key(c)] = { at = c, block = block, on = false }
			keep()
		end
		open(player, at, block)
	end
end)

-- Broken, a crate gives what it held to whoever broke it, as much as fits;
-- the rest stays there, for a crate put back in its place.
world.on("block_broken", function(player, at: vector, block: string)
	local k = key(at)
	local box = boxes[k]
	if machines[k] then
		machines[k] = nil
		keep()
	end
	if not HOLDERS[block] or box == nil or world.pockets(player) == nil then
		return
	end
	for _, name in names(box) do
		while box[name] and box[name] > 0 do
			local given = world.give(player, name, math.min(box[name], LOAD))
			if given == 0 then
				break
			end
			box[name] -= given
			if box[name] <= 0 then
				box[name] = nil
			end
		end
	end
	if next(box) == nil then
		boxes[k] = nil
	else
		ui.show(player, "storage", "Your hotbar's full: the rest waits here", { at = "left" })
		world.after(6, function()
			ui.hide(player, "storage")
		end)
	end
	save()
end)

-- machines kept from before that are gone (the world was changed while
-- this creation was off) are forgotten
world.after(0.2, function()
	local gone = false
	for k, m in machines do
		if world.block(m.at) ~= m.block then
			machines[k] = nil
			gone = true
		end
	end
	if gone then
		keep()
	end
end)

-- The item guide's + (recipe_fetch): what a recipe takes and the player is
-- short of comes to their pockets from chests, crates and barrels near them,
-- so the bench can take it as usual. Only holders near the player are
-- touched, and only the player's own pockets are given to: never another
-- player's.
local FETCH_REACH = 8
world.on("recipe_fetch", function(player, wants: { [string]: number }, at: vector)
	if world.pockets(player) == nil then
		return
	end
	local near: { string } = {}
	for k in boxes do
		local x, y, z = string.match(k, "^(-?%d+),(-?%d+),(-?%d+)$")
		if x and math.abs(tonumber(x) :: number - at.x) <= FETCH_REACH and math.abs(tonumber(y) :: number - at.y) <= FETCH_REACH and math.abs(tonumber(z) :: number - at.z) <= FETCH_REACH then
			table.insert(near, k)
		end
	end
	table.sort(near)
	local moved = false
	for thing, n in wants do
		local ok, have = pcall(world.has, player, thing)
		local short = if ok then n - (have :: number) else 0
		for _, k in near do
			local box = boxes[k]
			while short > 0 and box and box[thing] and box[thing] > 0 do
				local given = world.give(player, thing, math.min(box[thing], short, LOAD))
				if given == 0 then
					break
				end
				remove(k, thing, given)
				box = boxes[k]
				short -= given
				moved = true
			end
		end
	end
	if moved then
		save()
		sound.play("click", { at = at, caption = "Something's taken out" })
	end
end)

-- ---- finding things (ui 0.6) ----
-- `/find`, or Find in chests on the backpack, lists what the chests, crates
-- and barrels near the player hold and where each is, to take out, and puts
-- away what they carry where it's already kept. Only the player's own
-- pockets are touched: never another player's.
local FIND_REACH = 16
local CONTAINERS: { [string]: boolean } = { Chest = true, Crate = true, Barrel = true }

type Found = { key: string, at: vector, block: string, away: number }

-- the containers with something in them near `from`, nearest first
local function nearby(from: vector): { Found }
	local list: { Found } = {}
	for k in boxes do
		local x, y, z = string.match(k, "^(-?%d+),(-?%d+),(-?%d+)$")
		if x and y and z then
			local at = vector.create(tonumber(x) :: number, tonumber(y) :: number, tonumber(z) :: number)
			local away = math.max(math.abs(at.x - from.x), math.abs(at.y - from.y), math.abs(at.z - from.z))
			if away <= FIND_REACH then
				local block = world.block(at)
				if CONTAINERS[block] then
					table.insert(list, { key = k, at = at, block = block, away = away })
				end
			end
		end
	end
	table.sort(list, function(a: Found, b: Found)
		if a.away ~= b.away then
			return a.away < b.away
		end
		return a.key < b.key
	end)
	return list
end

-- where a container is from the player, in words: "Chest, 5 blocks east, 2 up"
local function words(f: Found, from: vector): string
	local dx, dy, dz = math.floor(f.at.x - from.x + 0.5), math.floor(f.at.y - from.y + 0.5), math.floor(f.at.z - from.z + 0.5)
	local parts: { string } = {}
	local function add(n: number, plus: string, minus: string)
		if n ~= 0 then
			table.insert(parts, math.abs(n) .. " " .. (if n > 0 then plus else minus))
		end
	end
	add(dx, "east", "west")
	add(dz, "south", "north")
	add(dy, "up", "down")
	local kind = if f.block == "Chest" and partner(f.at) then "Double chest" else f.block
	if #parts == 0 then
		return kind .. ", right here"
	end
	return kind .. ", " .. table.concat(parts, ", ")
end

-- Puts up to `most` of `thing` from their pockets into the containers near
-- them that keep it already (or, with `any`, any with room), and says how many.
local function put_away(player, found: { Found }, thing: string, most: number, any: boolean): number
	local moved = 0
	for _, pass in { true, false } do
		if pass == false and not any then
			break
		end
		for _, f in found do
			local box = boxes[slot(f.at)]
			local keeps = box ~= nil and box[thing] ~= nil
			if keeps == pass then
				while moved < most and world.has(player, thing) > 0 and takes(f.at, f.block, thing) > 0 do
					local before = world.has(player, thing)
					put_in(player, f.at, f.block, thing, math.min(most - moved, 99))
					local n = before - world.has(player, thing)
					if n <= 0 then
						break
					end
					moved += n
				end
			end
		end
	end
	return moved
end

local find

function find(player, said: string?)
	if world.pockets(player) == nil then
		ui.ask(player, { title = "Find", text = "In creative you've every block already. In survival, this looks in the chests, crates and barrels near you.", choices = { "OK" } }, function() end)
		return
	end
	local from: vector = player.position
	local list = nearby(from)
	local rows: { { name: string, count: number, where: string } } = {}
	local owners: { { at: vector, block: string, thing: string } } = {}
	for _, f in list do
		for _, name in names(boxes[slot(f.at)] or {}) do
			if #rows < 96 then
				table.insert(rows, { name = name, count = (boxes[slot(f.at)] :: Box)[name], where = words(f, from) })
				table.insert(owners, { at = f.at, block = f.block, thing = name })
			end
		end
	end
	local carried: { string } = {}
	for name in world.pockets(player) or {} do
		table.insert(carried, name)
	end
	table.sort(carried)
	ui.ask(player, { title = "Find", text = said or "", find = true, things = rows, choices = carried }, function(who, choice)
		if not choice then
			return
		end
		local c = choice - 1
		local result: string?
		if c == 30000 then
			local total = 0
			for _, name in carried do
				total += put_away(who, nearby(who.position), name, world.has(who, name), false)
			end
			result = if total > 0 then "Put away " .. total .. " things where they're kept." else "Nothing you carry has a place near you."
		else
			local which, index, n = c // 10000, (c % 10000) // 100, c % 100
			if which == 1 and owners[index + 1] then
				local o = owners[index + 1]
				result = take_out(who, o.at, o.thing, if n > 0 then n else nil)
			elseif which == 2 and carried[index + 1] then
				local name = carried[index + 1]
				local moved = put_away(who, nearby(who.position), name, if n > 0 then n else world.has(who, name), true)
				result = if moved > 0 then "Put away " .. moved .. " " .. name .. "." else "No room for " .. name .. " near you."
			end
		end
		if result then
			find(who, result)
		end
	end)
end

world.on("command", function(player, name: string)
	if name == "find" then
		find(player)
	end
end)

--!strict
-- Sky Wars: up to eight teams of two (or solo, by the team size knob), each
-- starting in glass cages on an island of their own in a ring round a bigger
-- middle island. The cages open, and
-- everyone loots their crates, bridges, fights and knocks the others into
-- the void: the last team standing wins. Teammates can't hurt each other.
--
-- Every island's crates hold the same as every other's in a round, so
-- nobody's start is luckier than anyone's; the middle's crates hold
-- better, and fill again twice as the round goes on. After nine minutes
-- the void starts rising, a block every few seconds, so a round always
-- ends.
--
-- It runs only in a world that asks for it (a server's `base = "only"`
-- with `base_only = ["skywars"]`), and takes that world over, as Bed Wars
-- does.

local world = require("@potluck/world@0.44")
local ui = require("@potluck/ui@0.3")
local game = require("@potluck/game@0.2")
local sound = require("@potluck/sound@0.2")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.1")
local holo = require("@potluck/holo@0.1")
local round = require("./round")

local knobs = tweak {
	min = { 2, min = 2, max = 24, label = "Players needed to start", order = 1 },
	max = { 16, min = 2, max = 24, label = "Most players in a round", order = 2 },
	size = { 2, min = 1, max = 3, label = "Players on a team", order = 7 },
	wait = { 30, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	refill = { 180, min = 60, max = 600, label = "Seconds between middle refills", order = 4 },
	rising = { 0, min = 0, max = 1200, label = "Seconds before the void rises (0: never)", order = 5 },
	limit = { 0, min = 0, max = 60, label = "Time limit, minutes (0: none)", order = 6 },
}

-- tools dig as the base game's Tools creation has them (it doesn't run here)
for i, tier in { "Wooden", "Stone", "Iron", "Moonsilver" } do
	world.digging(tier .. " pickaxe", { hard = 1.5 + 1.5 * i, level = i })
	world.digging(tier .. " axe", { wood = 1.5 + 1.5 * i, level = i })
end

-- ---- the map ----

local C = vector.create(192, 80, -560)
local RING = 34
local SEATS = 8
local LOBBY = C + vector.create(0, 34, 0)
local WATCH = C + vector.create(0, 18, 0)
local VOID = C.y - 26
local CRATE = "Loot crate"
local OPENED = "Opened crate"

-- the eight islands, clockwise from the north: Okabe-Ito colors, picked to
-- stay apart for colorblind players (a team's name is on its island and in
-- every line about it as well)
local TEAM_LOOKS = {
	{ "Orange", "#e69f00" },
	{ "Light blue", "#56b4e9" },
	{ "Yellow", "#f0e442" },
	{ "Blue", "#2f7fd0" },
	{ "White", "#f2f2f2" },
	{ "Magenta", "#cc79a7" },
	{ "Green", "#00a97f" },
	{ "Black", "#555555" },
}

-- which islands a round of `n` teams uses, spread evenly round the ring
local function slots_for(n: number): { number }
	local out = {}
	for k = 1, n do
		table.insert(out, math.floor((k - 1) * SEATS / n) + 1)
	end
	return out
end

local seats: { vector } = {}
for i = 1, SEATS do
	local a = (i - 1) / SEATS * math.pi * 2
	table.insert(seats, C + vector.create(math.floor(math.sin(a) * RING + 0.5), 0, math.floor(-math.cos(a) * RING + 0.5)))
end

-- toward the middle from an island, and across it
local function axes(at: vector): (vector, vector)
	local d = C - at
	local inward = if math.abs(d.x) > math.abs(d.z) then vector.create(math.sign(d.x), 0, 0) else vector.create(0, 0, math.sign(d.z))
	return inward, vector.create(inward.z, 0, -inward.x)
end

-- where crates stand: two on each island, toward the middle
local function crates_of(at: vector): { vector }
	local inward, side = axes(at)
	return { at + inward * 3 + side + vector.create(0, 1, 0), at + inward * 3 - side + vector.create(0, 1, 0) }
end

-- where a team's cages stand: across the island, then its middle
local function cage_spots(at: vector): { vector }
	local _, side = axes(at)
	return { at + side * 3, at - side * 3, at }
end
local MIDDLE_CRATES = { C + vector.create(3, 3, 3), C + vector.create(-3, 3, 3), C + vector.create(3, 3, -3), C + vector.create(-3, 3, -3) }

local function island(at: vector, r: number, top: string)
	for dy = 0, 4 do
		local rr = r - dy
		if rr < 1 then
			break
		end
		for x = -rr, rr do
			for z = -rr, rr do
				if x * x + z * z <= rr * rr + rr then
					world.set_block(at + vector.create(x, -dy, z), if dy == 0 then top elseif dy == 1 then "Dirt" else "Stone")
				end
			end
		end
	end
end

local function tree(at: vector)
	arena.fill(at + vector.create(-2, 3, -2), at + vector.create(2, 4, 2), "Oak leaves")
	arena.fill(at + vector.create(-1, 5, -1), at + vector.create(1, 5, 1), "Oak leaves")
	arena.fill(at, at + vector.create(0, 4, 0), "Oak log")
end

local function cage(at: vector, block: string)
	arena.fill(at + vector.create(-1, 1, -1), at + vector.create(1, 4, 1), block)
	if block ~= "Air" then
		arena.fill(at + vector.create(0, 1, 0), at + vector.create(0, 3, 0), "Air")
	end
end

-- the waiting room, up before the map so players wait in it
local function room()
	round.waiting_room(LOBBY, round.ROOM, "Glass", "Glass")
	arena.keep("waiting")
	holo.title("name", { style = "graffiti", text = "Sky Wars", line2 = "Last one standing", at = LOBBY + vector.create(0, 9, -8), width = 16, color = "#5ab4ff" })
end

local function build_map(done: () -> ())
	arena.area("map", { min = C + vector.create(-60, -30, -60), max = C + vector.create(60, 30, 60), rule = "placed" })
	arena.area("waiting", { min = LOBBY + vector.create(-8, -1, -8), max = LOBBY + vector.create(8, 7, 8), rule = "all" })
	round.clear(C + vector.create(-60, -30, -60), C + vector.create(60, 39, 60), LOBBY, function()
		-- an island a tick, then the middle
		local steps: { () -> () } = {}
		for _, s in seats do
			table.insert(steps, function()
				island(s, 5, "Grass")
				local d = C - s
				local back = s - vector.normalize(vector.create(d.x, 0, d.z)) * 3
				tree(vector.create(math.floor(back.x), s.y + 1, math.floor(back.z)))
				for _, c in crates_of(s) do
					world.set_block(c, CRATE)
				end
			end)
		end
		table.insert(steps, function()
			island(C, 9, "Smooth stone")
			arena.fill(C + vector.create(-5, 1, -5), C + vector.create(5, 2, 5), "Stone bricks")
			for _, c in MIDDLE_CRATES do
				world.set_block(c, CRATE)
			end
		end)
		local i = 0
		local id
		id = world.every(0.1, function()
			i += 1
			local step = steps[i]
			if step then
				step()
				return
			end
			world.cancel(id)
			arena.keep("map")
			done()
		end)
	end)
end

-- ---- loot ----

type Loot = { { string | number } }

-- what every island's crates hold this round: one roll, the same for all
local island_loot: { Loot } = {}
local POOL_ISLAND = {
	{ { "Stone sword", 1 }, { "Cobblestone", 32 }, { "Leather cap", 1 }, { "Leather boots", 1 } },
	{ { "Wooden sword", 1 }, { "Planks", 32 }, { "Copper coat", 1 }, { "Bread", 3 } },
	{ { "Stone pickaxe", 1 }, { "Cobblestone", 24 }, { "Copper helmet", 1 }, { "Sky apple", 1 } },
	{ { "Iron sword", 1 }, { "Planks", 16 }, { "Leather coat", 1 }, { "Leather leggings", 1 } },
	{ { "Stone axe", 1 }, { "Cobblestone", 32 }, { "Copper leggings", 1 }, { "Blink pearl", 1 } },
}
local POOL_MIDDLE = {
	{ { "Moonsilver sword", 1 }, { "Iron coat", 1 }, { "Sky apple", 2 } },
	{ { "Iron sword", 1 }, { "Iron helmet", 1 }, { "Iron leggings", 1 }, { "Blink pearl", 2 } },
	{ { "Iron pickaxe", 1 }, { "Iron boots", 1 }, { "Moonsilver helmet", 1 }, { "Stone bricks", 32 } },
	{ { "Moonsilver coat", 1 }, { "Sky apple", 2 }, { "Blink pearl", 1 }, { "Planks", 32 } },
	{ { "Iron sword", 1 }, { "Moonsilver boots", 1 }, { "Iron coat", 1 } },
}

local function roll(pool: { Loot }, n: number): { Loot }
	local idx = {}
	for i = 1, #pool do
		table.insert(idx, i)
	end
	local out = {}
	for _ = 1, n do
		local j = math.floor(world.random(1, #idx + 0.999))
		table.insert(out, pool[idx[j]])
		table.remove(idx, j)
	end
	return out
end

local opened: { [string]: boolean } = {}
local function key(p: vector): string
	return string.format("%d,%d,%d", math.floor(p.x), math.floor(p.y), math.floor(p.z))
end

local function loot_for(at: vector): Loot?
	for _, s in seats do
		for i, c in crates_of(s) do
			if key(c) == key(at) then
				return island_loot[i]
			end
		end
	end
	for _, c in MIDDLE_CRATES do
		if key(c) == key(at) then
			return roll(POOL_MIDDLE, 1)[1]
		end
	end
	return nil
end

local function refill_middle()
	for _, c in MIDDLE_CRATES do
		opened[key(c)] = nil
		world.set_block(c, CRATE)
	end
end

-- ---- armor ----

local TIERS = { Leather = 1, Copper = 2, Iron = 3, Moonsilver = 4 }
local SLOTS = { cap = "head", helmet = "head", coat = "body", leggings = "legs", boots = "feet" }
local worn: { [number]: { [string]: number } } = {}

local function guard(id: number)
	local points = 0
	for _, t in worn[id] or {} do
		points += t
	end
	world.guard(id, math.max(0.3, 1 - points * 0.045))
end

local function armor_of(item: string): (string?, number?)
	local tier, piece = string.match(item, "^(%a+) (%a+)$")
	if tier and piece and TIERS[tier] and SLOTS[piece] then
		return SLOTS[piece], TIERS[tier]
	end
	return nil, nil
end

-- ---- the round's state ----

local alive: { [number]: boolean } = {}
local slot_of: { [number]: number } = {} -- player -> island
local members: { [number]: { number } } = {} -- island -> players
local last_hit: { [number]: { by: number, at: number } } = {}
local safe_until: { [number]: number } = {}
local kills: { [number]: number } = {}
local cages_open = false
local refills = 0
-- when the void starts to rise this round: sooner once only two are left, so nobody hides it out
local rising_at = 0
local r: round.Round

local SWORDS: { [string]: number } = { ["Wooden sword"] = 2, ["Stone sword"] = 3, ["Iron sword"] = 4, ["Moonsilver sword"] = 6, ["Stone axe"] = 3, ["Iron axe"] = 4 }

local function stat(id: number, k: string, add: number)
	-- counts add up on the server's boards, across every copy of this world
	local p = round.player(id)
	local board = ({ wins = "Wins", kills = "Kills", played = "Games played" })[k]
	if p and board then
		game.add(board, p, add)
	end
end

local function left_alive(): { number }
	local out = {}
	for id in alive do
		table.insert(out, id)
	end
	return out
end

-- the islands that still have someone alive
local function teams_left(): { number }
	local seen: { [number]: boolean } = {}
	local out = {}
	for id in alive do
		local slot = slot_of[id]
		if slot and not seen[slot] then
			seen[slot] = true
			table.insert(out, slot)
		end
	end
	return out
end

local function team_text(slot: number): string
	local names = {}
	for _, id in members[slot] or {} do
		table.insert(names, r.names[id] or "?")
	end
	return table.concat(names, ", ")
end

local function check_end()
	local left = teams_left()
	if #left == 1 then
		local slot = left[1]
		for _, id in members[slot] do
			stat(id, "wins", 1)
		end
		local who = TEAM_LOOKS[slot][1]
		if #members[slot] == 1 then
			round.finish(r, (r.names[members[slot][1]] or "Someone") .. " wins Sky Wars!")
		else
			round.finish(r, who .. " wins Sky Wars! " .. team_text(slot))
		end
		sound.play("fanfare")
	elseif #left == 0 then
		round.finish(r, "Nobody's left: a draw.")
	end
end

local function out(id: number)
	if not alive[id] then
		return
	end
	alive[id] = nil
	local now = world.time()
	local h = last_hit[id]
	local by = if h and now - h.at < 12 then h.by else nil
	local name = r.names[id] or "Someone"
	if by and r.names[by] then
		world.say(name .. " was knocked out by " .. r.names[by] .. ".")
		stat(by, "kills", 1)
		kills[by] = (kills[by] or 0) + 1
		world.reward(by, 10)
	else
		world.say(name .. " fell out.")
	end
	round.empty(id)
	world.guard(id, 1)
	for _, slot in { "head", "body", "legs", "feet" } do
		world.wear(id, slot, nil)
	end
	worn[id] = nil
	round.watch(r, id)
	ui.show(id, "note", "You're out. Watch the rest, and play again next round.", { at = "bottom" })
	check_end()
end

world.on("player_fell", function(player)
	out(player.id)
end)

world.on("player_hit", function(attacker, victim)
	if r.phase ~= "playing" or not cages_open or not alive[attacker.id] or not alive[victim.id] then
		return
	end
	if slot_of[attacker.id] == slot_of[victim.id] then
		return
	end
	local now = world.time()
	if (safe_until[victim.id] or 0) > now then
		return
	end
	local held = world.held(attacker)
	local power = if held and SWORDS[held] then SWORDS[held] else 1
	if world.hurt(victim, power, { from = attacker.position }) then
		safe_until[victim.id] = now + 0.5
		last_hit[victim.id] = { by = attacker.id, at = now }
		sound.play("thud", { at = victim.position, volume = 0.7 })
	end
end)

world.on("block_used", function(player, at, block)
	if r.phase ~= "playing" or not alive[player.id] then
		return
	end
	if block == CRATE and not opened[key(at)] then
		local loot = loot_for(at)
		if not loot then
			return
		end
		opened[key(at)] = true
		world.set_block(at, OPENED)
		local got = {}
		for _, l in loot do
			local name, n = l[1] :: string, l[2] :: number
			world.give(player.id, name, n, { pockets = true })
			table.insert(got, if n > 1 then string.format("%d %s", n, name) else name)
		end
		ui.show(player.id, "note", table.concat(got, ", "), { at = "bottom" })
		sound.play("chime", { at = at, volume = 0.6 })
	elseif block == OPENED then
		ui.show(player.id, "note", "That crate's empty.", { at = "bottom" })
	end
end)

-- armor goes on with Interact, gold apples heal, blink pearls take you
-- where they land
world.aims("Blink pearl")
world.on("item_used", function(player, item, aim)
	if r.phase ~= "playing" or not alive[player.id] or not item then
		return
	end
	local slot, tier = armor_of(item)
	if slot and tier then
		local mine = worn[player.id] or {}
		if (mine[slot] or 0) >= tier then
			ui.show(player.id, "note", "You've better on already.", { at = "bottom" })
			return
		end
		if world.take(player.id, item) then
			mine[slot] = tier
			worn[player.id] = mine
			world.wear(player.id, slot, item)
			guard(player.id)
			sound.play_for(player, "click")
		end
	elseif item == "Sky apple" then
		if world.take(player.id, item) then
			world.heal(player.id, 8)
			world.absorb(player.id, 4, 30)
			sound.play_for(player, "sparkle")
		end
	elseif item == "Blink pearl" and cages_open then
		if not world.take(player.id, item) then
			return
		end
		local id = player.id
		world.shoot(player, { aim = aim, look = "stone", speed = 26, drop = 0.6 }, function(at, block)
			if block and alive[id] then
				world.send(id, at + vector.create(0, 1, 0), "Blink")
				world.hurt(id, 2, { guarded = false })
				sound.play("whoosh", { at = at })
			end
		end)
	end
end)

-- ---- the round ----

local function start(ids: { number })
	alive, slot_of, members, last_hit, kills, worn, opened = {}, {}, {}, {}, {}, {}, {}
	cages_open = false
	refills = 0
	rising_at = knobs.rising
	island_loot = roll(POOL_ISLAND, 2)
	-- shuffle, then deal into as many teams as make sense
	for i = #ids, 2, -1 do
		local j = math.floor(world.random(1, i + 0.999))
		ids[i], ids[j] = ids[j], ids[i]
	end
	local n_teams = math.clamp(math.ceil(#ids / math.max(1, knobs.size)), 2, SEATS)
	local used = slots_for(n_teams)
	for i, id in ids do
		local slot = used[(i - 1) % n_teams + 1]
		local team = members[slot] or {}
		members[slot] = team
		table.insert(team, id)
		alive[id] = true
		slot_of[id] = slot
		local s = seats[slot]
		local spot = cage_spots(s)[#team]
		-- a pad in the team's color under the cage, and the cage itself
		arena.fill(spot + vector.create(-1, 0, -1), spot + vector.create(1, 0, 1), TEAM_LOOKS[slot][1] .. " concrete")
		cage(spot, TEAM_LOOKS[slot][1] .. " stained glass")
		arena.mode(id, "survival")
		world.heal(id, 20)
		world.send(id, spot + vector.create(0, 1, 0), "Your island")
		stat(id, "played", 1)
	end
	for _, slot in used do
		local s = seats[slot]
		holo.title("team " .. slot, { style = "voxel", text = TEAM_LOOKS[slot][1], at = s + vector.create(0, 8, 0), width = 8, color = TEAM_LOOKS[slot][2] })
	end
	for _, id in ids do
		local slot = slot_of[id]
		if #members[slot] > 1 then
			ui.show(id, "note", string.format("You're on %s with %s. Last team standing wins!", TEAM_LOOKS[slot][1], team_text(slot)), { at = "bottom" })
		end
	end
	world.say("Sky Wars! The cages open in 5 seconds.")
end

local function lines(): { string }
	local out = { string.format("Players left: %d", #left_alive()) }
	if knobs.size > 1 then
		table.insert(out, 1, string.format("Teams left: %d", #teams_left()))
	end
	local played = world.time() - r.started
	if refills < 2 then
		table.insert(out, "Middle refill in " .. round.clock(knobs.refill * (refills + 1) - played))
	end
	if rising_at > 0 then
		if played < rising_at then
			table.insert(out, "Void rises in " .. round.clock(rising_at - played))
		else
			table.insert(out, "The void is rising!")
		end
	end
	if knobs.limit > 0 then
		table.insert(out, "Time left " .. round.clock(knobs.limit * 60 - played))
	end
	return out
end

local function tick(_dt: number)
	local now = world.time()
	local played = now - r.started
	if not cages_open and played >= 5 then
		cages_open = true
		for slot, team in members do
			for k = 1, #team do
				cage(cage_spots(seats[slot])[k], "Air")
			end
		end
		sound.play("shatter", { volume = 0.6 })
		world.say("Go!")
	end
	if refills < 2 and played >= knobs.refill * (refills + 1) then
		refills += 1
		refill_middle()
		world.say("The middle's crates are full again!")
		sound.play("chime")
	end
	if rising_at > 0 and cages_open and #left_alive() == 2 and rising_at > played + 60 then
		rising_at = played + 60
		world.say("Two left! The void rises in a minute.")
	end
	local void = VOID
	if rising_at > 0 then
		void += math.max(0, (played - rising_at) / 4)
	end
	for id in alive do
		local p = round.player(id)
		if p and p.position.y < void then
			world.hurt(id, 20, { guarded = false })
			out(id)
		end
	end
	if (rising_at > 0 and played > rising_at + 150) or (knobs.limit > 0 and played > knobs.limit * 60) then
		round.finish(r, "Time's up: a draw.")
	end
	check_end()
end

local function reset()
	arena.reset("map")
	for _, s in seats do
		for _, spot in cage_spots(s) do
			cage(spot, "Air")
		end
	end
	for _, s in seats do
		for _, c in crates_of(s) do
			world.set_block(c, CRATE)
		end
	end
	refill_middle()
	arena.keep("map")
	for id in round.here() do
		world.guard(id, 1)
		for _, slot in { "head", "body", "legs", "feet" } do
			world.wear(id, slot, nil)
		end
	end
	alive = {}
end

r = round.new {
	name = "Sky Wars",
	min = math.min(knobs.min, knobs.max),
	max = knobs.max,
	wait = knobs.wait,
	full_wait = 10,
	ending = 10,
	lobby = LOBBY,
	room = room,
	watch = WATCH,
	build = build_map,
	start = start,
	tick = tick,
	reset = reset,
	lines = lines,
	left = function(id)
		if alive[id] then
			alive[id] = nil
			check_end()
		end
	end,
}

--!strict
-- Lantern Watch: everyone on one side. Waves of gloops walk to the lantern in
-- the middle and put it out if they're let; players bop them first.
--
-- WAVES is the night, one line a wave, and FOES is who comes: change those
-- first. round.luau runs the waiting room and the rounds, as in every mini
-- game. client.luau draws the lantern's bar.

local world = require("@potluck/world@0.54")
local game = require("@potluck/game@0.3")
local ui = require("@potluck/ui@0.8")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.3")
local sound = require("@potluck/sound@0.3")
local hud = require("@potluck/hud")
local stage = require("@potluck/stage")
local round = require("./round")

local knobs = tweak {
	min = { 1, min = 1, max = 8, label = "Players needed to start", order = 1 },
	max = { 8, min = 1, max = 12, label = "Most players in a round", order = 2 },
	wait = { 20, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	lantern = { 60, min = 10, max = 300, label = "How much the lantern takes", order = 4 },
	rest = { 8, min = 2, max = 30, label = "Seconds between waves", order = 5 },
}

-- ---- what to change first ----

-- `health` is how many points of blows it takes, `bite` what it takes off the
-- lantern (or a player in its way) each second
type Foe = { name: string, color: string, size: number, speed: number, health: number, bite: number }
local FOES: { [string]: Foe } = {
	gloop = { name = "Gloop", color = "#5a4a8a", size = 0.8, speed = 2.2, health = 6, bite = 1 },
	runner = { name = "Runner gloop", color = "#3f8f86", size = 0.6, speed = 4.2, health = 3, bite = 1 },
	big = { name = "Big gloop", color = "#8a3a5a", size = 1.6, speed = 1.4, health = 28, bite = 4 },
}

-- how many of each come for one player; more players bring more
local WAVES: { { [string]: number } } = {
	{ gloop = 4 },
	{ gloop = 6 },
	{ gloop = 5, runner = 4 },
	{ runner = 9 },
	{ gloop = 6, big = 1 },
	{ gloop = 8, runner = 6, big = 2 },
}

local SWORD = "Iron sword"
local BLOWS: { [string]: number } = { ["Iron sword"] = 4 }

-- ---- the field ----

local C = vector.create(192, 70, -560) -- the ground, under the lantern
local R = 20
local LOBBY = C + vector.create(0, 40, 0)
local WATCH = C + vector.create(0, 14, 14)
local LIGHT = C + vector.create(0, 2, 0)

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- where they come from: the four corners
local GATES = { v(-R + 2, 1, -R + 2), v(R - 2, 1, -R + 2), v(-R + 2, 1, R - 2), v(R - 2, 1, R - 2) }

local function room()
	arena.area("waiting", { min = LOBBY + v(-8, -1, -8), max = LOBBY + v(8, 7, 8), rule = "all" })
	round.waiting_room(LOBBY, round.ROOM, "Orange wool", "Glass")
	arena.keep("waiting")
end

local function build(done: () -> ())
	local lo, hi = C - v(R + 4, 8, R + 4), C + v(R + 4, 20, R + 4)
	arena.area("map", { min = lo, max = hi, rule = "all" })
	round.clear(lo, hi, LOBBY, function()
		arena.fill(C - v(R, 2, R), C + v(R, -1, R), "Slate")
		arena.fill(C - v(R, 0, R), C + v(R, 0, R), "Grass")
		-- low walls to fight round, and a bright gate in each corner
		for _, s in { -1, 1 } do
			arena.fill(C + v(s * 9, 1, -4), C + v(s * 9, 1, 4), "Mossy brick")
			arena.fill(C + v(-4, 1, s * 9), C + v(4, 1, s * 9), "Mossy brick")
		end
		for _, g in GATES do
			arena.fill(C + g - v(1, 1, 1), C + g + v(1, -1, 1), "Basalt")
		end
		-- the lantern on its stone
		arena.fill(C - v(2, 0, 2), C + v(2, 0, 2), "Stone bricks")
		world.set_block(C + v(0, 1, 0), "Stone bricks")
		world.set_block(LIGHT, "Lantern")
		arena.keep("map")
		done()
	end)
end

-- ---- the night ----

local r: round.Round
local playing = false
local fighting: { [number]: boolean } = {}
local light = 0 -- what the lantern has left
local wave = 0
local next_wave = 0 -- when it comes
local due: { string } = {} -- who's still to come out of the gates
local bopped: { [number]: number } = {}

local function set_light(n: number)
	light = math.max(0, n)
	hud.set(nil, "lantern", math.ceil(light), knobs.lantern)
end

local function here(): number
	return #world.creatures()
end

-- ---- the gloops ----

local kinds: { [string]: any } = {}
for id, foe in FOES do
	local s = foe.size
	local Kind: any = world.creature {
		name = foe.name,
		count = 0,
		speed = foe.speed,
		home = "here",
		body = {
			{ "body", size = { s, s * 0.7, s }, at = { 0, s * 0.35, 0 }, color = foe.color },
			{ "top", size = { s * 0.7, s * 0.3, s * 0.7 }, at = { 0, s * 0.85, 0 }, color = foe.color, head = true },
			{ "eye_left", size = { s * 0.16, s * 0.2, 0.05 }, at = { -s * 0.2, s * 0.5, -s * 0.51 }, color = "#ffe27a", glow = true },
			{ "eye_right", size = { s * 0.16, s * 0.2, 0.05 }, at = { s * 0.2, s * 0.5, -s * 0.51 }, color = "#ffe27a", glow = true },
		},
	}
	kinds[id] = Kind

	function Kind:spawned()
		self.health = foe.health
		self.bites = 0
	end

	function Kind:tick(dt)
		if not playing then
			self:remove()
			return
		end
		self.bites += dt
		local flat = self.position - LIGHT
		if vector.magnitude(vector.create(flat.x, 0, flat.z)) < 1.6 + s / 2 then
			self:stop()
			if self.bites >= 1 then
				self.bites = 0
				set_light(light - foe.bite)
				sound.play("crack", { at = LIGHT, volume = 0.5, caption = "The lantern cracks" })
			end
			return
		end
		-- somebody in the way gets a nip in passing
		local p = world.nearest_player(self.position, 1 + s / 2)
		if p and fighting[p.id] and self.bites >= 1 then
			self.bites = 0
			world.hurt(p, foe.bite, { from = self.position })
		end
		self:walk_to(LIGHT)
	end

	function Kind:hit(player, _shot)
		if not fighting[player.id] then
			return
		end
		self.health -= BLOWS[world.held(player) or ""] or 1
		sound.play("thud", { at = self, pitch = 1.2 })
		if self.health <= 0 then
			bopped[player.id] = (bopped[player.id] or 0) + 1
			hud.set(player, "bopped", bopped[player.id])
			sound.play("pop", { at = self })
			self:remove()
		else
			self:hop(0.4)
		end
	end
end

-- ---- waves ----

local function call_wave()
	wave += 1
	local players = 0
	for _ in fighting do
		players += 1
	end
	due = {}
	for id, n in WAVES[wave] do
		for _ = 1, math.ceil(n * (0.6 + 0.4 * players)) do
			table.insert(due, id)
		end
	end
	-- mixed up, so the big ones don't all come last
	for i = #due, 2, -1 do
		local j = math.floor(world.random(1, i + 0.999))
		due[i], due[j] = due[j], due[i]
	end
	hud.set(nil, "wave", wave, #WAVES)
	stage.title(nil, "Wave " .. wave, { line = if wave == #WAVES then "The last before morning" else nil, color = "#ffb454", seconds = 2.5 })
	sound.play("grumble")
	local parts = { "low" }
	if wave >= 2 then
		table.insert(parts, "drums")
	end
	if wave >= 4 then
		table.insert(parts, "horn")
	end
	stage.music(nil, "watch", { parts = parts })
end

local function arm(id: number)
	arena.mode(id, "survival")
	round.empty(id)
	world.heal(id, 20)
	world.give(id, SWORD, 1, { pockets = true })
	world.send(id, C + v(0, 1, 5), "Lantern Watch", { facing = LIGHT })
end

local function start(ids: { number })
	playing, fighting, wave, due, bopped = true, {}, 0, {}, {}
	next_wave = world.time() + 5
	set_light(knobs.lantern)
	hud.set(nil, "wave", 0, #WAVES)
	stage.world(nil, { sky = "#1a1638", horizon = "#4a3560", fog = "#2a2148", reach = 60, light = "#a9a4e0", time = 0.8 })
	for _, id in ids do
		fighting[id] = true
		hud.set(id, "bopped", 0)
		arm(id)
		local p = round.player(id)
		if p then
			game.add("Nights stood", p)
		end
	end
	world.say("Keep the lantern lit!")
end

local function over(won: boolean)
	playing = false
	for id in fighting do
		local p = round.player(id)
		if p then
			game.add("Gloops bopped", p, bopped[id] or 0)
			if won then
				game.add("Mornings seen", p)
			end
		end
	end
	stage.music(nil, "")
	if won then
		sound.play("fanfare")
		stage.title(nil, "Morning!", { line = "The lantern never went out", color = "#ffe27a", seconds = 5 })
		round.finish(r, "You held on until morning!")
	else
		sound.play("shatter")
		world.set_block(LIGHT, "Air")
		stage.title(nil, "The light is out", { line = "You reached wave " .. wave, color = "#a9a4e0", seconds = 5 })
		round.finish(r, string.format("The lantern went out in wave %d.", wave))
	end
end

local function tick(_dt: number)
	local now = world.time()
	if light <= 0 then
		over(false)
		return
	end
	-- a few at a time, so they come as a stream and not as a wall
	for _ = 1, 2 do
		local id = due[#due]
		if id and here() < 48 then
			table.remove(due)
			world.spawn(kinds[id], C + GATES[math.floor(world.random(1, #GATES + 0.999))])
		end
	end
	hud.set(nil, "left", #due + here())
	if #due == 0 and here() == 0 then
		if wave >= #WAVES then
			over(true)
		elseif next_wave == 0 then
			next_wave = now + knobs.rest
		elseif now >= next_wave then
			next_wave = 0
			call_wave()
		end
	end
	for id in fighting do
		local p = round.player(id)
		if p and p.position.y < C.y - 5 then
			arm(id)
		end
	end
end

world.on("player_fell", function(p)
	-- out cold: back by the lantern, which costs it a little
	if playing and fighting[p.id] then
		set_light(light - 3)
		ui.show(p.id, "note", "The lantern lends you its light.", { at = "bottom" })
		world.after(4, function()
			ui.hide(p.id, "note")
		end)
		arm(p.id)
	end
end)

local function reset()
	playing, fighting = false, {}
	stage.world(nil)
	hud.set(nil, "wave", 0, #WAVES)
	arena.reset("map")
	arena.keep("map")
end

r = round.new {
	name = "Lantern Watch",
	min = math.min(knobs.min, knobs.max),
	max = knobs.max,
	wait = knobs.wait,
	full_wait = 8,
	ending = 10,
	lobby = LOBBY,
	room = room,
	watch = WATCH,
	build = build,
	start = start,
	tick = tick,
	reset = reset,
	left = function(id)
		fighting[id] = nil
		if playing and next(fighting) == nil then
			playing = false
			round.finish(r, "Everyone left.")
		end
	end,
}

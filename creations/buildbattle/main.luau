--!strict
-- Build Battle: everyone gets a plot and the same theme, picked by a vote
-- from three. Build it in creative, with every block, against the clock.
-- Then the whole room flies round every plot in turn and rates it, without
-- knowing whose it is, from Super poor to Legendary. The most points wins,
-- and only then are the builders named.
--
-- Plots are areas only their builder can change; during judging nobody
-- can. Builds that ignore the theme or aren't fine for everyone can be
-- rated Not OK, which scores nothing and is written to the log for the
-- server's moderators.
--
-- It runs only in a world that asks for it (a server's `base = "only"`
-- with `base_only = ["buildbattle"]`), and takes that world over.

local world = require("@potluck/world@0.44")
local ui = require("@potluck/ui@0.3")
local game = require("@potluck/game@0.2")
local sound = require("@potluck/sound@0.2")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.1")
local holo = require("@potluck/holo@0.1")
local round = require("./round")

local knobs = tweak {
	min = { 2, min = 2, max = 12, label = "Players needed to start", order = 1 },
	max = { 12, min = 2, max = 12, label = "Most players in a round", order = 2 },
	wait = { 30, min = 5, max = 120, label = "Countdown, seconds", order = 3 },
	build = { 300, min = 60, max = 900, label = "Seconds to build", order = 4 },
	judge = { 18, min = 8, max = 40, label = "Seconds to judge each plot", order = 5 },
}

local THEMES = {
	"Treehouse", "Castle", "Pirate ship", "Volcano", "Robot", "Dragon", "Lighthouse", "Rocket",
	"Haunted house", "Ice cream", "Train", "Garden", "Underwater", "Space station", "Dinosaur",
	"Farm", "Hot air balloon", "Bakery", "Wizard tower", "Jungle", "Snowman", "Waterfall",
	"Island", "Music", "Racing car", "Bridge", "Windmill", "Fishing boat", "Campfire", "Market",
	"Library", "Spider", "Flower", "Mushroom house", "Giant food", "Clock tower", "Igloo",
	"Desert oasis", "Airship", "Treasure", "Fairground", "Owl", "Lantern festival", "Beach",
	"Mountain cabin", "Submarine", "Cake", "Ninja dojo", "Train station", "Aquarium",
	"Potluck dinner", "The Long Dusk", "A Mossback's home", "Sunrise", "Storm", "Toy box",
}
local RATINGS = { "Super poor", "Poor", "OK", "Good", "Epic", "Legendary" }
local NOT_OK = "Not OK (off theme or rude)"

-- ---- the map ----

local C = vector.create(192, 70, -560) -- the plots' floor, in the middle of the grid
local SIZE = 28 -- a plot's inside, a side
local HEIGHT = 30 -- how high above its floor a plot may be built
local APART = 36 -- between plots' middles
local COLS, ROWS = 4, 3
local LOBBY = C + vector.create(0, 40, 0)
local WATCH = C + vector.create(0, 30, 0)

local plots: { vector } = {} -- each plot's floor middle
for row = 0, ROWS - 1 do
	for col = 0, COLS - 1 do
		table.insert(plots, C + vector.create((col - (COLS - 1) / 2) * APART, 0, (row - (ROWS - 1) / 2) * APART))
	end
end
for i, p in plots do
	plots[i] = vector.create(math.floor(p.x), p.y, math.floor(p.z))
end

local HALF = SIZE // 2

local function corner(p: vector): (vector, vector)
	return p + vector.create(-HALF, 0, -HALF), p + vector.create(HALF - 1, HEIGHT, HALF - 1)
end

-- the waiting room, up before the map so players wait in it
local function room()
	arena.area("waiting", { min = LOBBY + vector.create(-8, -1, -8), max = LOBBY + vector.create(8, 7, 8), rule = "all" })
	round.waiting_room(LOBBY, round.ROOM, "Glass", "Glass")
	arena.keep("waiting")
	holo.title("name", { style = "graffiti", text = "Build Battle", line2 = "Build it, then judge it", at = LOBBY + vector.create(0, 9, -8), width = 18, color = "#ff8a3a" })
end

local function build_map(done: () -> ())
	local w, d = COLS * APART // 2 + 4, ROWS * APART // 2 + 4
	arena.area("map", { min = C + vector.create(-w, -6, -d), max = C + vector.create(w, 50, d), rule = "all" })
	round.clear(C + vector.create(-w, -6, -d), C + vector.create(w, 53, d), LOBBY, function()
		-- a plot a tick
		local i = 0
		local id
		id = world.every(0.1, function()
			i += 1
			local p = plots[i]
			if p then
				-- a rim of smooth stone round a grass floor, with earth under it
				arena.fill(p + vector.create(-HALF - 1, -3, -HALF - 1), p + vector.create(HALF, -1, HALF), "Dirt")
				arena.fill(p + vector.create(-HALF - 1, 0, -HALF - 1), p + vector.create(HALF, 0, HALF), "Smooth stone")
				arena.fill(p + vector.create(-HALF, 0, -HALF), p + vector.create(HALF - 1, 0, HALF - 1), "Grass")
				holo.title("plot " .. i, { style = "glyph", text = "Plot " .. i, at = p + vector.create(0, HEIGHT + 2, HALF), width = 5, color = "#ffd27a" })
				return
			end
			world.cancel(id)
			arena.keep("map")
			done()
		end)
	end)
end

-- ---- the round's state ----

type Stage = "theme" | "build" | "judge" | "results"
local stage: Stage = "theme"
local stage_ends = 0
local theme = ""
local owner: { [number]: number } = {} -- plot -> player
local plot_of: { [number]: number } = {} -- player -> plot
local order: { number } = {} -- plots to judge, in turn
local judging = 0 -- index into order
local votes: { [number]: { [number]: number } } = {} -- plot -> voter -> points
local theme_votes: { [number]: number } = {}
local choices: { string } = {}
local r: round.Round

local function stat(id: number, k: string, add: number)
	-- counts add up on the server's boards, across every copy of this world
	local p = round.player(id)
	local board = ({ wins = "Wins", points = "Points", played = "Games played" })[k]
	if p and board then
		game.add(board, p, add)
	end
end

local function set_plots(open: boolean)
	for i, p in plots do
		local lo, hi = corner(p)
		local who = owner[i]
		arena.area("plot " .. i, { min = lo, max = hi, rule = if open and who then "open" else "all", players = if who then { who } else {} })
	end
end

local function front_of(i: number): vector
	return plots[i] + vector.create(0, 14, HALF + 8)
end

local function ask_theme(id: number)
	ui.ask(id, { title = "Pick a theme", text = "The theme with the most votes is everyone's to build.", choices = choices }, function(p, choice)
		if choice and stage == "theme" then
			theme_votes[p.id] = choice
			ui.show(p.id, "note", "You voted for " .. choices[choice] .. ".", { at = "bottom" })
		end
	end)
end

local function begin_build()
	local count = {}
	for _, c in theme_votes do
		count[c] = (count[c] or 0) + 1
	end
	local best, most = math.floor(world.random(1, #choices + 0.999)), -1
	for c, n in count do
		if n > most then
			best, most = c, n
		end
	end
	theme = choices[best]
	stage = "build"
	stage_ends = world.time() + knobs.build
	set_plots(true)
	for id, i in plot_of do
		ui.close(id)
		arena.mode(id, "creative")
		world.send(id, plots[i] + vector.create(0, 1, 0), "Your plot")
	end
	world.say("Build: " .. theme .. "!")
	sound.play("fanfare", { volume = 0.6 })
end

local function judge_next()
	judging += 1
	local i = order[judging]
	if not i then
		-- the results
		stage = "results"
		local scored = {}
		for plot, who in owner do
			-- with five or more votes the highest and lowest don't count, so one spiteful or
			-- one friendly vote can't decide it
			local list = {}
			for _, v in votes[plot] or {} do
				table.insert(list, v)
			end
			table.sort(list)
			local from, to = 1, #list
			if #list >= 5 then
				from, to = 2, #list - 1
			end
			local total = 0
			for i = from, to do
				total += list[i]
			end
			table.insert(scored, { who = who, plot = plot, total = total })
		end
		table.sort(scored, function(a, b)
			return a.total > b.total
		end)
		for n, s in scored do
			stat(s.who, "points", s.total)
			if n <= 3 then
				world.say(string.format("%d. %s: %d points", n, r.names[s.who] or "?", s.total))
			end
		end
		local top = scored[1]
		if top then
			stat(top.who, "wins", 1)
			holo.title("winner", { style = "graffiti", text = r.names[top.who] or "Winner", line2 = theme, at = plots[top.plot] + vector.create(0, HEIGHT + 6, 0), width = 14, color = "#ffd24a" })
			for id in round.here() do
				world.send(id, front_of(top.plot), "The winning build")
			end
			round.finish(r, (r.names[top.who] or "Someone") .. " wins with " .. top.total .. " points!")
			sound.play("fanfare")
		else
			round.finish(r, "Nobody built anything.")
		end
		return
	end
	stage_ends = world.time() + knobs.judge
	votes[i] = votes[i] or {}
	for id in round.here() do
		world.send(id, front_of(i), "Plot " .. i)
		if owner[i] == id then
			ui.show(id, "note", "This is your build: the others are rating it.", { at = "bottom" })
		elseif r.players[id] then
			local judged = i
			local options = table.clone(RATINGS)
			table.insert(options, NOT_OK)
			ui.ask(id, { title = "Rate this build", text = "The theme was " .. theme .. ".", choices = options }, function(p, choice)
				if choice and stage == "judge" and order[judging] == judged then
					if choice > #RATINGS then
						votes[judged][p.id] = 0
						print(string.format("%s rated plot %d (%s's) Not OK, theme %s", p.name, judged, r.names[owner[judged]] or "?", theme))
					else
						votes[judged][p.id] = choice
					end
					ui.show(p.id, "note", "You rated it " .. (if choice > #RATINGS then "Not OK" else RATINGS[choice]) .. ".", { at = "bottom" })
				end
			end)
		end
	end
	sound.play("chime", { volume = 0.5 })
end

local function begin_judging()
	stage = "judge"
	set_plots(false)
	order = {}
	for i in owner do
		table.insert(order, i)
	end
	table.sort(order)
	judging = 0
	-- judges watch as spectators, who fly: in the air over a plot, anyone
	-- else would fall to the water below
	for id in r.players do
		arena.mode(id, "spectator")
	end
	world.say("Time's up! Now rate everyone's build.")
	judge_next()
end

local function start(ids: { number })
	owner, plot_of, votes, theme_votes = {}, {}, {}, {}
	-- three themes to choose from
	local pool = table.clone(THEMES)
	choices = {}
	for _ = 1, 3 do
		local j = math.floor(world.random(1, #pool + 0.999))
		table.insert(choices, pool[j])
		table.remove(pool, j)
	end
	for n, id in ids do
		owner[n] = id
		plot_of[id] = n
		stat(id, "played", 1)
	end
	stage = "theme"
	stage_ends = world.time() + 15
	set_plots(false)
	for _, id in ids do
		ask_theme(id)
	end
end

local function lines(): { string }
	local left = round.clock(stage_ends - world.time())
	if stage == "theme" then
		return { "Vote for a theme: " .. left }
	elseif stage == "build" then
		return { "Theme: " .. theme, "Build time left: " .. left }
	elseif stage == "judge" then
		return { "Theme: " .. theme, string.format("Judging plot %d of %d: %s", judging, #order, left) }
	end
	return { "Theme: " .. theme }
end

local function tick(_dt: number)
	local now = world.time()
	if stage == "build" then
		local left = stage_ends - now
		if left <= 30 and left > 29.4 then
			world.say("30 seconds left!")
		end
		-- builders stay on their plots
		for id, i in plot_of do
			local p = round.player(id)
			if p then
				local d = p.position - plots[i]
				if math.abs(d.x) > HALF + 4 or math.abs(d.z) > HALF + 4 or d.y < -4 or d.y > HEIGHT + 8 then
					world.send(id, plots[i] + vector.create(0, 1, 0), "Your plot")
				end
			end
		end
	end
	if now < stage_ends then
		return
	end
	if stage == "theme" then
		begin_build()
	elseif stage == "build" then
		begin_judging()
	elseif stage == "judge" then
		judge_next()
	end
end

local function reset()
	for i in plots do
		arena.remove("plot " .. i)
	end
	holo.remove("winner")
	arena.reset("map")
	arena.keep("map")
	owner, plot_of = {}, {}
	stage = "theme"
end

r = round.new {
	name = "Build Battle",
	min = math.min(knobs.min, knobs.max),
	max = knobs.max,
	wait = knobs.wait,
	full_wait = 10,
	ending = 12,
	lobby = LOBBY,
	room = room,
	watch = WATCH,
	build = build_map,
	start = start,
	tick = tick,
	reset = reset,
	lines = lines,
	left = function(id)
		local i = plot_of[id]
		if i then
			plot_of[id] = nil
			owner[i] = nil
		end
		local n = 0
		for _ in plot_of do
			n += 1
		end
		if n == 0 then
			round.finish(r, "Everyone left.")
		end
	end,
}

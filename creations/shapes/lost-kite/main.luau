--!strict
-- The Lost Kite: a story to walk through. People stand along a path in the
-- sky; talk to the right one and the story moves on. Everyone follows it at
-- their own pace, and `saves` keeps the page they're on.
--
-- STORY is the whole tale, a page at a time, and PEOPLE is who's in it.
-- Change those first: a new page is a few lines, with no other code.
-- client.luau draws the words.

local world = require("@potluck/world@0.54")
local game = require("@potluck/game@0.3")
local arena = require("@potluck/arena@0.3")
local input = require("@potluck/input")
local net = require("@potluck/net@0.2")
local sound = require("@potluck/sound@0.3")
local hud = require("@potluck/hud")
local stage = require("@potluck/stage")
local saves = require("@potluck/saves")

local v = vector.create

-- ---- who's in it ----

-- `at` is where they stand, in blocks from the start of the path (which runs
-- toward +x), and `faces` a spot they look at
type Somebody = { name: string, at: vector, color: string, hat: string, idle: string }
local PEOPLE: { Somebody } = {
	{ name = "Pip", at = v(4, 1, -3), color = "#e07a5f", hat = "#f2cc8f", idle = "Did you find it?" },
	{ name = "Old Marrow", at = v(30, 1, 3), color = "#81b29a", hat = "#3d405b", idle = "Mind the edge." },
	{ name = "Captain Finch", at = v(58, 1, -3), color = "#3d6b9c", hat = "#f4f1de", idle = "Fair winds!" },
}

-- ---- the story: change this first ----

-- A page is somebody to talk to (`who`) or somewhere to walk (`go`), what's
-- on the player's screen until then (`todo`), and what's said when they get
-- there (`says`, a line at a time; the first word before a colon is who's
-- speaking). `chapter` opens it with a title, `sky` changes the light.
type Page = { who: string?, go: vector?, todo: string, says: { string }, chapter: string?, sky: string? }
local STORY: { Page } = {
	{
		chapter = "The wind",
		who = "Pip",
		todo = "Talk to Pip",
		sky = "#9ad1e8",
		says = {
			"Pip: Oh! Hello. You haven't seen a kite, have you?",
			"Pip: It's red, with a long tail. The wind just took it out of my hands.",
			"Pip: Old Marrow sees everything from the next garden. Would you ask?",
		},
	},
	{
		who = "Old Marrow",
		todo = "Cross the bridge and ask Old Marrow",
		says = {
			"Old Marrow: A kite? Hm. Something red went over at breakfast.",
			"Old Marrow: It was heading for the tower. The Captain will know. The Captain always looks up.",
		},
	},
	{
		chapter = "The tower",
		who = "Captain Finch",
		todo = "Find Captain Finch by the tower",
		sky = "#f2b48a",
		says = {
			"Captain Finch: Red, you say? With a tail? It's caught at the top of my tower!",
			"Captain Finch: My knees won't do those stairs any more. Yours might.",
		},
	},
	{
		go = v(72, 12, 0),
		todo = "Climb the tower",
		says = {
			"You: There it is, wound round the lantern. It comes loose with one tug.",
			"You: You can see the whole path from up here.",
		},
	},
	{
		chapter = "Home again",
		who = "Pip",
		todo = "Take the kite back to Pip",
		sky = "#c98bb9",
		says = {
			"Pip: You found it! You went all the way up there for my kite?",
			"Pip: Let's fly it together. You hold the string first.",
		},
	},
}
local THE_END = "The end. Thank you for walking with us."

-- ---- the path ----

local START = v(192, 70, -560)

local function garden(mid: vector, r: number)
	arena.fill(START + mid - v(r, 2, r), START + mid + v(r, -1, r), "Dirt")
	arena.fill(START + mid - v(r, 0, r), START + mid + v(r, 0, r), "Grass")
	for i = 1, 8 do
		local a = i * 2.4
		local at = START + mid + v(math.floor(math.cos(a) * (r - 1)), 1, math.floor(math.sin(a) * (r - 1)))
		world.set_block(at, if i % 3 == 0 then "Blue flower" elseif i % 3 == 1 then "Red flower" else "Tall grass")
	end
end

local function bridge(from: number, to: number)
	arena.fill(START + v(from, 0, -1), START + v(to, 0, 1), "Planks")
	for x = from, to, 4 do
		world.set_block(START + v(x, 1, -1), "Lantern")
	end
end

local function build()
	arena.area("story", { min = START - v(20, 20, 24), max = START + v(100, 40, 24), rule = "all" })
	garden(v(0, 0, 0), 8)
	bridge(9, 23)
	garden(v(32, 0, 0), 8)
	bridge(41, 51)
	garden(v(62, 0, 0), 10)
	-- the tower: a stair winding up round a stone middle
	arena.fill(START + v(70, 1, -2), START + v(74, 11, 2), "Stone bricks")
	local ring = {}
	for z = -3, 3 do
		table.insert(ring, v(69, 0, z))
	end
	for x = 70, 75 do
		table.insert(ring, v(x, 0, 3))
	end
	for z = 2, -3, -1 do
		table.insert(ring, v(75, 0, z))
	end
	for x = 74, 70, -1 do
		table.insert(ring, v(x, 0, -3))
	end
	for i, at in ring do
		-- half a block up a step: a slab, then the block it leads to
		local up = (i + 1) // 2
		if up <= 11 then
			world.set_block(START + at + v(0, up, 0), if i % 2 == 1 then "Stone brick slab" else "Stone bricks")
		end
	end
	world.set_block(START + v(74, 12, 0), "Lantern")
	world.set_block(START + v(74, 13, 0), "Red wool")
end

-- ---- everyone's place in the story ----

type Reader = { page: number, line: number, talking: boolean }
local readers: { [number]: Reader } = {}

local function show_page(p: any, r: Reader)
	local page = STORY[r.page]
	hud.set(p, "todo", if page then page.todo else THE_END)
	hud.set(p, "page", r.page - 1, #STORY)
	if page and page.sky then
		stage.world(p, { sky = page.sky, horizon = "#ffe8cf", fog = "#ffeedd", reach = 140, warmth = 0.25, time = 0.4 })
	end
end

local function open_page(p: any, r: Reader)
	show_page(p, r)
	local page = STORY[r.page]
	if page and page.chapter then
		stage.title(p, page.chapter, { color = "#f2cc8f", seconds = 3 })
	end
end

local function say(p: any, r: Reader)
	local line = STORY[r.page].says[r.line]
	local who, words = string.match(line, "^([^:]+): (.+)$")
	net.send(p, "line", { who = who or "", words = words or line, last = r.line == #STORY[r.page].says })
	sound.play_for(p, "pop", { pitch = 1.2, volume = 0.4 })
end

-- the page's words begin: the camera comes round to who's speaking
local function begin(p: any, r: Reader, at: vector)
	r.talking, r.line = true, 1
	local side = p.position - at
	side = if vector.magnitude(side) > 0.5 then vector.normalize(v(side.x, 0, side.z)) else v(0, 0, 1)
	stage.camera(p, { view = "fixed", at = at + side * 4 + v(-side.z, 0, side.x) * 2 + v(0, 2.2, 0), look = at + v(0, 1.2, 0), blend = 0.8 })
	hud.open(p, "talk")
	say(p, r)
end

local function stop_talking(p: any, r: Reader)
	r.talking = false
	stage.camera(p)
	hud.close(p)
end

local function turn_page(p: any, r: Reader)
	stop_talking(p, r)
	r.page += 1
	saves.set(p, "page", r.page)
	sound.play_for(p, "chime")
	open_page(p, r)
	if r.page > #STORY then
		game.add("Stories finished", p)
		sound.play_for(p, "fanfare")
		stage.title(p, "The end", { line = "Thank you for walking with us", color = "#f2cc8f", seconds = 6 })
	end
end

net.on("next", function(p)
	local r = readers[p.id]
	if not r or not r.talking then
		return
	end
	r.line += 1
	if r.line > #STORY[r.page].says then
		turn_page(p, r)
	else
		say(p, r)
	end
end)

-- they closed the words early: the page waits for them
hud.closed(function(p)
	local r = readers[p.id]
	if r and r.talking then
		stop_talking(p, r)
	end
end)

-- ---- the people ----

for i, who in PEOPLE do
	local Kind: any = world.creature {
		name = who.name,
		count = 0,
		speed = 0,
		home = "here",
		size = { 0.6, 1.8, 0.6 },
		body = {
			{ "leg_left", size = { 0.22, 0.7, 0.24 }, at = { -0.14, 0.35, 0 }, color = "#4a4238", leg = true },
			{ "leg_right", size = { 0.22, 0.7, 0.24 }, at = { 0.14, 0.35, 0 }, color = "#4a4238", leg = true },
			{ "coat", size = { 0.56, 0.7, 0.34 }, at = { 0, 1.05, 0 }, color = who.color },
			{ "arm_left", size = { 0.18, 0.64, 0.2 }, at = { -0.38, 1.05, 0 }, color = who.color, leg = true },
			{ "arm_right", size = { 0.18, 0.64, 0.2 }, at = { 0.38, 1.05, 0 }, color = who.color, leg = true },
			{ "head", size = { 0.44, 0.42, 0.42 }, at = { 0, 1.62, 0 }, color = "#e8b894", head = true },
			{ "hat", size = { 0.52, 0.16, 0.5 }, at = { 0, 1.88, 0 }, color = who.hat, head = true },
			{ "eye_left", size = { 0.07, 0.09, 0.03 }, at = { -0.1, 1.64, -0.22 }, color = "#2a2018", head = true },
			{ "eye_right", size = { 0.07, 0.09, 0.03 }, at = { 0.1, 1.64, -0.22 }, color = "#2a2018", head = true },
		},
	}

	function Kind:tick(_dt)
		local p = world.nearest_player(self.position, 7)
		if p then
			self:face(p.position)
		end
	end

	function Kind:used(p)
		local r = readers[p.id]
		if not r or r.talking then
			return
		end
		local page = STORY[r.page]
		if page and page.who == who.name then
			begin(p, r, self.position)
		else
			self:say(who.idle)
		end
	end

	PEOPLE[i] = who
	local spawn = START + who.at
	world.after(1, function()
		world.spawn(Kind, spawn)
	end)
end

-- ---- coming, going and getting about ----

local function home(p: any)
	world.heal(p, 20)
	world.send(p, START + v(-4, 1, 0), "The Lost Kite", { facing = START + v(10, 1, 0) })
end

saves.ready(function(p, _kept)
	local page = math.clamp(saves.get(p, "page") or 1, 1, #STORY + 1)
	readers[p.id] = { page = page, line = 1, talking = false }
	arena.mode(p.id, "survival")
	input.focus(p)
	stage.music(p, "path")
	home(p)
	open_page(p, readers[p.id])
end)

world.on("player_left", function(p)
	readers[p.id] = nil
end)

input.on("again", function(p)
	local r = readers[p.id]
	-- only from the end, so nobody loses their place by a slip
	if r and r.page > #STORY then
		r.page = 1
		saves.set(p, "page", 1)
		home(p)
		open_page(p, r)
	end
end)

local built = false
world.every(0.2, function()
	if not built then
		built = true
		build()
	end
	game.round("waiting", { max = 8 })
	for _, p in world.players() do
		local r = readers[p.id]
		if r then
			local page = STORY[r.page]
			if page and page.go and not r.talking and vector.magnitude(p.position - (START + page.go)) < 3 then
				begin(p, r, START + page.go)
			end
			if p.position.y < START.y - 14 then
				home(p)
			end
		end
	end
end)

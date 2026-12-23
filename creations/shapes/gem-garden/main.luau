--!strict
-- Gem Garden: collect, sell, upgrade, come back tomorrow. The loop under a
-- great many games, small enough to read in one go.
--
-- UPGRADES is what players can buy and GEMS is what grows: change those
-- first. Everything a player has goes through `saves`, so it's still theirs
-- next time. client.luau draws the screen and the shop.

local world = require("@potluck/world@0.54")
local game = require("@potluck/game@0.3")
local tweak = require("@potluck/tweak")
local arena = require("@potluck/arena@0.3")
local input = require("@potluck/input")
local net = require("@potluck/net@0.2")
local sound = require("@potluck/sound@0.3")
local hud = require("@potluck/hud")
local stage = require("@potluck/stage")
local saves = require("@potluck/saves")

local knobs = tweak {
	gems = { 24, min = 4, max = 48, label = "Gems growing at once", order = 1 },
	prices = { 1, min = 0.2, max = 5, label = "How dear the shop is", order = 2 },
}

-- ---- what to change first ----

-- `worth` is coins for each; `odds` how often it grows beside the others
type Gem = { name: string, color: string, worth: number, odds: number }
local GEMS: { Gem } = {
	{ name = "Dew gem", color = "#7ae0c3", worth = 1, odds = 20 },
	{ name = "Sun gem", color = "#ffc94a", worth = 5, odds = 4 },
	{ name = "Star gem", color = "#ff7ad9", worth = 25, odds = 1 },
}

-- what each level costs is `price`, times `more` for each level they have
type Upgrade = { id: string, name: string, says: string, price: number, more: number, most: number }
local UPGRADES: { Upgrade } = {
	{ id = "bag", name = "Bigger bag", says = "Carry 5 more", price = 10, more = 1.6, most = 12 },
	{ id = "boots", name = "Faster boots", says = "Run a bit faster", price = 15, more = 1.9, most = 6 },
	{ id = "thumb", name = "Greener thumb", says = "Find rarer gems", price = 30, more = 2.2, most = 8 },
}

-- ---- the garden ----

local C = vector.create(192, 70, -560)
local R = 18
local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

local function build()
	arena.area("garden", { min = C - v(R + 6, 12, R + 6), max = C + v(R + 6, 20, R + 6), rule = "all" })
	arena.fill(C - v(R, 3, R), C + v(R, -1, R), "Dirt")
	arena.fill(C - v(R, 0, R), C + v(R, 0, R), "Grass")
	-- a hedge round the edge, so nobody walks off
	for _, s in { -1, 1 } do
		arena.fill(C + v(s * R, 1, -R), C + v(s * R, 2, R), "Oak leaves")
		arena.fill(C + v(-R, 1, s * R), C + v(R, 2, s * R), "Oak leaves")
	end
	-- the well in the middle, where gems are sold
	arena.fill(C - v(3, 0, 3), C + v(3, 0, 3), "Stone bricks")
	arena.fill(C - v(1, 0, 1), C + v(1, 1, 1), "Mossy brick")
	world.set_block(C + v(0, 1, 0), "Water")
	for _, x in { -3, 3 } do
		for _, z in { -3, 3 } do
			world.set_block(C + v(x, 1, z), "Lantern")
		end
	end
end

-- ---- what each player has ----

type Has = { coins: number, bag: { number }, levels: { [string]: number }, full: number }
local has: { [number]: Has } = {}

local function level(h: Has, id: string): number
	return h.levels[id] or 0
end

local function room(h: Has): number
	return 5 + 5 * level(h, "bag")
end

local function carried(h: Has): number
	local n = 0
	for _, of in h.bag do
		n += of
	end
	return n
end

local function price(h: Has, u: Upgrade): number
	return math.ceil(u.price * u.more ^ level(h, u.id) * knobs.prices)
end

-- tells their screen, and the shop if it's open
local function show(p: any, h: Has)
	hud.set(p, "coins", h.coins)
	hud.set(p, "bag", carried(h), room(h))
	local shelf = {}
	for _, u in UPGRADES do
		local l = level(h, u.id)
		local most = l >= u.most
		table.insert(shelf, {
			id = u.id,
			name = u.name,
			says = u.says,
			level = l,
			price = if most then 0 else price(h, u),
			can = not most and h.coins >= price(h, u),
		})
	end
	net.send(p, "shelf", shelf)
end

local function shoes(p: any, h: Has)
	stage.moves(p, { speed = 1 + 0.12 * level(h, "boots") })
end

local function sell(p: any, h: Has)
	local worth = 0
	for i, g in GEMS do
		worth += (h.bag[i] or 0) * g.worth
		h.bag[i] = 0
	end
	if worth == 0 then
		return
	end
	h.coins += worth
	saves.set(p, "coins", h.coins)
	saves.set(p, "bag", h.bag)
	game.add("Coins earned", p, worth)
	sound.play_for(p, "sparkle")
	stage.title(p, "+" .. worth, { color = "#ffcf4a", seconds = 1.5 })
	show(p, h)
end

local function buy(p: any, id: any)
	local h = has[p.id]
	if not h then
		return
	end
	for _, u in UPGRADES do
		-- a press is a wish: what it costs and whether they can is decided here
		if u.id == id and level(h, u.id) < u.most and h.coins >= price(h, u) then
			h.coins -= price(h, u)
			h.levels[u.id] = level(h, u.id) + 1
			saves.set(p, "coins", h.coins)
			saves.set(p, "levels", h.levels)
			sound.play_for(p, "chime")
			shoes(p, h)
			show(p, h)
			return
		end
	end
	sound.play_for(p, "buzz", { volume = 0.4 })
end

-- ---- the gems ----

local kinds: { any } = {}
for i, g in GEMS do
	local Kind: any = world.creature {
		name = g.name,
		count = 0,
		speed = 0,
		home = "here",
		size = { 0.4, 0.5, 0.4 },
		body = {
			{ "stem", size = { 0.08, 0.2, 0.08 }, at = { 0, 0.1, 0 }, color = "#4e9a4a" },
			{ "gem", size = { 0.34, 0.34, 0.34 }, at = { 0, 0.38, 0 }, color = g.color, glow = true },
			{ "tip", size = { 0.18, 0.16, 0.18 }, at = { 0, 0.62, 0 }, color = g.color, glow = true },
		},
	}
	kinds[i] = Kind
end

-- which gem grows: a greener thumb nearby makes the rarer ones likelier
local function pick(): number
	local luck = 0
	for _, h in has do
		luck = math.max(luck, level(h, "thumb"))
	end
	local total = 0
	for i, g in GEMS do
		total += g.odds * (if i == 1 then 1 else 1 + luck * 0.5)
	end
	local at = world.random() * total
	for i, g in GEMS do
		at -= g.odds * (if i == 1 then 1 else 1 + luck * 0.5)
		if at <= 0 then
			return i
		end
	end
	return 1
end

local function grow()
	if #world.creatures() >= knobs.gems then
		return
	end
	local x = math.floor(world.random(-R + 2, R - 1))
	local z = math.floor(world.random(-R + 2, R - 1))
	if math.abs(x) > 4 or math.abs(z) > 4 then
		world.spawn(kinds[pick()], C + v(x, 1, z))
	end
end

local function gather(p: any, h: Has)
	for i, Kind in kinds do
		for _, id in world.creatures(Kind) do
			local gem = world.get_creature(id)
			if gem and vector.magnitude(gem.position - p.position) < 1.5 then
				if carried(h) >= room(h) then
					if world.time() - h.full > 4 then
						h.full = world.time()
						stage.title(p, "Your bag is full", { line = "Sell at the well in the middle", color = "#ffffff", seconds = 2 })
					end
					return
				end
				gem:remove()
				h.bag[i] = (h.bag[i] or 0) + 1
				saves.set(p, "bag", h.bag)
				sound.play_for(p, "ding", { pitch = 0.9 + i * 0.25 })
				show(p, h)
			end
		end
	end
end

-- ---- coming and going ----

saves.ready(function(p, _kept)
	-- a new version meets old saves: every one of these has an `or`
	local h: Has = { coins = saves.get(p, "coins") or 0, bag = saves.get(p, "bag") or {}, levels = saves.get(p, "levels") or {}, full = -10 }
	has[p.id] = h
	arena.mode(p.id, "survival")
	input.focus(p)
	world.send(p.id, C + v(0, 1, 6), "Gem Garden", { facing = C + v(0, 1, 0) })
	stage.world(p, { sky = "#8fd3c8", horizon = "#ffe9b8", fog = "#e8f6dc", reach = 120, warmth = 0.3, time = 0.38 })
	stage.music(p, "garden")
	stage.title(p, "Gem Garden", { line = "Walk over gems, sell them at the well", color = "#7ae0c3", seconds = 3 })
	shoes(p, h)
	show(p, h)
end)

world.on("player_left", function(p)
	has[p.id] = nil
end)

input.on("shop", function(p)
	hud.open(p, "shop")
end)

net.on("buy", buy)
net.on("hello", function(p)
	-- their half started again (they've just come, or the files changed)
	if has[p.id] then
		show(p, has[p.id])
	end
end)

local built = false
world.every(0.1, function()
	if not built then
		built = true
		build()
		return
	end
	for _, p in world.players() do
		local h = has[p.id]
		if h then
			gather(p, h)
			local d = p.position - C
			if math.abs(d.x) < 3.5 and math.abs(d.z) < 3.5 then
				sell(p, h)
			end
			if d.y < -14 then
				world.heal(p.id, 20)
				world.send(p.id, C + v(0, 1, 6), "Gem Garden")
			end
		end
	end
end)

world.every(0.5, function()
	if built then
		grow()
	end
	-- come in any time: there's no round to wait for
	game.round("waiting", { max = 12 })
end)

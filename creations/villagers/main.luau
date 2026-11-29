--!strict
-- Villagers: Rowan the carpenter and Ivy the mason live on the Green, and
-- out in the world, far from it, villages grow up as players come near:
-- a street with a well, a house for each villager and their work by the
-- door, built in the style of the land (sandstone in the desert, log
-- cabins in the pines, snow on the roofs in the north, raised floors in
-- the marsh). Each villager has a job (trades.luau has thirteen), keeps
-- a day (out to the well in the morning, at work through the day, home at
-- dusk) and trades: sell them what you've gathered for beads, and spend
-- beads on what they make. The more you trade with one, the more they
-- show you. A peddler with a pack yak comes by now and then with things
-- from far off.
--
-- Villages, and how well each villager knows you, are kept with
-- @potluck/store. TRADES are in trades.luau, the looks in looks.luau and
-- how a village is laid out and built in villages.luau, so a remix can
-- change any of them.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")
local store = require("@potluck/store")
local trades = require("./trades")
local looks = require("./looks")
local villages = require("./villages")

type Trade = trades.Trade
type Village = villages.Village

local knobs = tweak {
	generous = { 1, min = 1, max = 3, label = "Gives this many times as much", order = 1 },
	villages = { true, label = "Villages out in the world", order = 2 },
	apart = { 420, min = 150, max = 1500, label = "How far apart villages are", order = 3 },
	away = { 130, min = 60, max = 400, label = "How far from the Green the nearest is", order = 4 },
	stock = { 1, min = 0.5, max = 4, label = "How much villagers have each day", order = 5 },
	peddler = { 25, min = 5, max = 120, label = "Minutes between the peddler's visits", order = 6 },
}

local BEADS = trades.BEADS
local JOBS = trades.JOBS
local exists = villages.exists

-- How many trades it takes for a villager to know you: a regular, then a friend.
local TRUST = { 6, 18 }
local TIER_NAMES = { "a new face", "a regular", "a friend" }
local FOR_TIER = { "", "regulars", "friends" }
local NEAR = 72 -- a village's folk come out when someone's this near
local GONE = 110 -- and go in when nobody's this near
local MOST = 40 -- villages a world keeps track of
local MOST_FOLK = 58 -- creatures at once, of this creation's 64

-- ---- the kinds ----

local ORDER = { "Carpenter", "Mason", "Baker", "Angler", "Weaver", "Smith", "Grower", "Chandler", "Tanner", "Herbalist", "Wayfinder", "Beekeeper", "Bowyer" }
local KINDS: { [string]: any } = {}
for _, job in ORDER do
	KINDS[job] = world.creature {
		name = job,
		speed = 1.4,
		count = 0,
		home = "here",
		-- under a tall hat they still fit through a doorway two blocks high
		size = { 0.6, 1.85, 0.6 },
		-- and open doors as they come to them
		doors = true,
		body = looks.person(looks.LOOKS[job]),
	}
end
local Peddler = world.creature { name = "Peddler", speed = 1.5, count = 0, home = "here", size = { 0.6, 1.85, 0.6 }, doors = true, body = looks.peddler() }
local Yak = world.creature { name = "Pack yak", speed = 1.7, count = 0, home = "here", body = looks.yak() }

-- ---- what's kept ----

local list: { Village } = store.get("villages") or {}
-- how many trades each village's villager of each job has done with anyone
local trust: { [string]: number } = store.get("trust") or {}

local function save()
	store.set("villages", list)
	store.set("trust", trust)
end

local by_id: { [string]: Village } = {}
local function index()
	by_id = {}
	for _, v in list do
		by_id[v.id] = v
	end
end
index()

-- The Green's own two, who were here before any village.
local GREEN_FOLK = { { job = "Carpenter", name = "Rowan" }, { job = "Mason", name = "Ivy" } }

-- ---- words ----

-- "1 bead", "3 beads", "4 Planks"
local function amount(n: number, thing: string): string
	if thing == BEADS then
		return if n == 1 then "1 bead" else n .. " beads"
	end
	return n .. " " .. thing
end

local function costs(t: Trade): string
	local parts = {}
	for thing, n in t.want do
		table.insert(parts, amount(n, thing))
	end
	table.sort(parts)
	return table.concat(parts, " and ")
end

local function makes(t: Trade): number
	return math.max(1, math.floor(t.n * knobs.generous))
end

-- what a trade gets you: "3 Bread", or a service's name
local function gets(t: Trade): string
	if t.does then
		return t.label or t.does
	end
	return amount(makes(t), t.give)
end

-- "north-east", from a step across the ground (north is -z)
local function way_name(dx: number, dz: number): string
	local a = math.deg(math.atan2(dx, -dz)) % 360
	local names = { "north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west" }
	return names[math.floor((a + 22.5) / 45) % 8 + 1]
end

local function flat(a: vector, b: vector): number
	return vector.magnitude(vector.create(a.x - b.x, 0, a.z - b.z))
end

-- one line on a player's screen for a few seconds
local shown: { [number]: number } = {}
local function tell(player, text: string, seconds: number?)
	ui.show(player, "villagers", text, { at = "left" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(seconds or 5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "villagers")
		end
	end)
end

-- Whether every thing a trade names is in this world.
local function usable(t: Trade): boolean
	if t.give ~= "" and not exists(t.give) then
		return false
	end
	for thing in t.want do
		if not exists(thing) then
			return false
		end
	end
	return true
end

-- ---- days ----

-- what each villager has sold today, by village, job and trade
local sold: { [string]: number } = {}
local last_time = world.daytime()
world.every(5, function()
	local now = world.daytime()
	if now < last_time - 0.5 then
		-- a new day: everyone's restocked
		sold = {}
	end
	last_time = now
end)

-- Where in their day a villager is: "inside", "well", "work" or "field".
local function phase(job: string, field: boolean): string
	local d = world.daytime()
	if d < 0.24 or d >= 0.76 then
		return "inside"
	elseif d < 0.31 or (d >= 0.62 and d < 0.7) then
		return "well"
	elseif d < 0.7 then
		return if job == "Grower" and field then "field" else "work"
	end
	return "inside"
end

-- ---- walking about a village ----

-- The way from one place in a village to another, through the house's step.
local TO_STEP: { [string]: { string } } = {
	inside = { "door", "porch" },
	door = { "porch" },
	porch = {},
	work = { "porch" },
	well = { "street", "porch" },
	street = { "porch" },
	field = { "row", "inner", "gate", "street", "porch" },
}
local FROM_STEP: { [string]: { string } } = {
	inside = { "door", "inside" },
	porch = {},
	work = { "work" },
	well = { "street", "well" },
	field = { "street", "gate", "inner", "row", "field" },
}

local function places(v: Village, i: number): { [string]: vector }
	local p = villages.places(v, i)
	-- into the field by its gate, then along a row
	local f = villages.FIELD
	local side = if i % 2 == 0 then 1 else -1
	p.inner = villages.spot(v, f[1], 1, 0) + vector.create(0.5, 0.05, 0.5)
	p.row = villages.spot(v, f[1], 1, side) + vector.create(0.5, 0.05, 0.5)
	p.field = villages.spot(v, f[1] + 1 + (i % 5), 1, side) + vector.create(0.5, 0.05, 0.5)
	return p
end

local function route(v: Village, i: number, from: string, to: string): { { number } }
	local p = places(v, i)
	local points = {}
	for _, name in TO_STEP[from] or { "porch" } do
		table.insert(points, name)
	end
	for _, name in FROM_STEP[to] or {} do
		table.insert(points, name)
	end
	local out = {}
	for _, name in points do
		local at = p[name]
		if at then
			table.insert(out, { at.x, at.y, at.z })
		end
	end
	return out
end

-- ---- the folk ----

-- who's out, by creature id: "<village>#<house>"
local out: { [number]: string } = {}
-- who's been sent out but hasn't arrived yet: where, and when
type Arrival = { at: vector, village: string, house: number, name: string, place: string, when: number }
local arriving: { Arrival } = {}

local function folk_kinds(): { any }
	local kinds = {}
	for _, job in ORDER do
		table.insert(kinds, KINDS[job])
	end
	return kinds
end
local ALL_KINDS = folk_kinds()

local function send_out(kind: any, at: vector, village: string, house: number, name: string, place: string): boolean
	table.insert(arriving, { at = at, village = village, house = house, name = name, place = place, when = world.time() })
	local ok = pcall(world.spawn, kind, at)
	if not ok then
		table.remove(arriving)
	end
	return ok
end

local function spawned(self)
	-- who this is: the nearest arrival sent out to about here
	local best, bi = math.huge, 0
	for i, a in arriving do
		local d = flat(self.position, a.at)
		if d < best then
			best, bi = d, i
		end
	end
	if bi > 0 and best < 3 then
		local a = arriving[bi]
		table.remove(arriving, bi)
		self.village = a.village
		self.house = a.house
		self.person = a.name
		self.at_place = a.place
		self.going = a.place
		out[self.id] = a.village .. "#" .. a.house
	end
	self.chat = world.random(4, 12)
	self.think = world.random(0, 0.5)
end

-- ---- trading ----

local function key_of(villager): string
	return villager.village .. "/" .. villager.kind
end

local function tier_of(key: string): number
	local t = trust[key] or 0
	if t >= TRUST[2] then
		return 3
	elseif t >= TRUST[1] then
		return 2
	end
	return 1
end

local function stock_of(t: Trade): number
	return math.max(1, math.floor((t.stock or 8) * knobs.stock))
end

-- "4 Planks for 1 Oak log", or just "4 Planks" when that's too long for a
-- choice (30 letters), with the price said in the question instead
local function label(t: Trade, out_of: boolean): (string, string?)
	local full = gets(t) .. " for " .. costs(t)
	if out_of then
		local short = "Sold out: " .. gets(t)
		return string.sub(short, 1, 30), nil
	end
	if #full <= 30 then
		return full, nil
	end
	return string.sub(gets(t), 1, 30), gets(t) .. " costs " .. costs(t) .. "."
end

local function say_safe(villager, text: string)
	pcall(function()
		villager:say(text)
	end)
end

-- The nearest village to a place but one, built or not.
local function nearest_village(from: vector, but: string?): (Village?, number)
	local best, bd = nil, math.huge
	for _, v in list do
		local d = flat(from, v.at)
		if v.id ~= but and d < bd and d > 40 then
			best, bd = v, d
		end
	end
	return best, bd
end

local plan_far: (from: vector) -> Village?

-- The wayfinder's service: where the nearest other village is.
local function the_way(villager, player): string
	local v, d = nearest_village(player.position, villager.village)
	if v == nil or d > knobs.apart * 2.5 then
		v = plan_far(player.position)
		if v then
			d = flat(player.position, v.at)
		end
	end
	if v == nil then
		return "I can't think of one near here, I'm afraid."
	end
	local dx, dz = v.at.x - player.position.x, v.at.z - player.position.z
	return v.name .. " lies " .. math.floor(d) .. " blocks " .. way_name(dx, dz) .. " of here."
end

local offer: (villager: any, player: any, said: string?) -> ()

local function trade(villager, player, idx: number, t: Trade): string
	local key = key_of(villager)
	local stock_key = key .. "/" .. idx
	if (sold[stock_key] or 0) >= stock_of(t) then
		return "That's all I can spare today. Come back tomorrow!"
	end
	for thing, n in t.want do
		if world.has(player, thing) < n then
			return "You'll need " .. amount(n, thing) .. " for that."
		end
	end
	local said: string
	if t.does == "way" then
		for thing, n in t.want do
			world.take(player, thing, n)
		end
		said = the_way(villager, player)
	else
		for thing, n in t.want do
			world.take(player, thing, n)
		end
		local want = makes(t)
		local given = world.give(player, t.give, want)
		if given == 0 then
			for thing, n in t.want do
				world.give(player, thing, n)
			end
			return "Your pockets are full! Make some room."
		end
		said = "There you go: " .. amount(given, t.give) .. "."
		if given < want then
			said = "That's all that would fit: " .. amount(given, t.give) .. "."
		end
	end
	sold[stock_key] = (sold[stock_key] or 0) + 1
	local before = tier_of(key)
	trust[key] = (trust[key] or 0) + 1
	save()
	world.reward(player, 1)
	sound.play("pop", { at = villager })
	local after = tier_of(key)
	if after > before then
		world.reward(player, 10)
		sound.play("chime", { at = villager, caption = villager.person .. " knows you better" })
		said ..= if after == 2 then " You're a regular now: I've more to show you." else " We're friends now, you and I."
	end
	return said
end

function offer(villager, player, said: string?)
	local def = JOBS[villager.kind]
	if def == nil then
		return
	end
	local title = villager.person .. " " .. def.title
	if world.pockets(player) == nil then
		ui.ask(player, {
			title = title,
			text = "In creative you've every block already! Turn on survival in Settings, gather what you can, and come and trade.",
			choices = { "I will" },
		}, function() end)
		return
	end
	local key = key_of(villager)
	local tier = tier_of(key)
	local shown_trades: { { any } } = {}
	local locked = 0
	for i, t in def.trades do
		if usable(t) then
			if t.tier <= tier then
				table.insert(shown_trades, { i, t })
			else
				locked += 1
			end
		end
	end
	local choices, prices = {}, {}
	for _, e in shown_trades do
		local t = e[2] :: Trade
		local short, long = label(t, (sold[key .. "/" .. e[1]] or 0) >= stock_of(t))
		table.insert(choices, short)
		if long then
			table.insert(prices, long)
		end
	end
	local text = (said or "What can I do for you?") .. "\nYou're " .. TIER_NAMES[tier] .. " here."
	if locked > 0 then
		text ..= " I'll have more for you once I know you better."
	end
	if #prices > 0 then
		text ..= "\n" .. table.concat(prices, "\n")
	end
	ui.ask(player, { title = string.sub(title, 1, 40), text = string.sub(text, 1, 300), choices = choices }, function(who, choice)
		local e = choice and shown_trades[choice]
		if e then
			offer(villager, who, trade(villager, who, e[1] :: number, e[2] :: Trade))
		else
			say_safe(villager, "Come back any time.")
		end
	end)
end

-- ---- each villager's day ----

-- whether a creature's village is here still, and which house is theirs
local function home_of(self): (Village?, number)
	local v = by_id[self.village or ""]
	return v, self.house or 0
end

local function walk(self, dt: number): boolean
	local r = self.route
	if r == nil or #r == 0 then
		return false
	end
	local p = r[1]
	local to = vector.create(p[1], p[2], p[3])
	local d = flat(self.position, to)
	if d < 0.45 then
		table.remove(r, 1)
		self.stuck = 0
		self.best = nil
		if #r == 0 then
			self:stop()
			self.at_place = self.going
			return false
		end
		p = r[1]
		self:walk_to(vector.create(p[1], p[2], p[3]), 1.4)
		return true
	end
	-- not getting any nearer: on to the next point
	if self.best == nil or d < self.best - 0.2 then
		self.best = d
		self.stuck = 0
	else
		self.stuck = (self.stuck or 0) + dt
	end
	if self.stuck > 5 then
		table.remove(r, 1)
		self.stuck = 0
		self.best = nil
		if #r == 0 then
			self.at_place = self.going
		end
		return true
	end
	self.walk_in = (self.walk_in or 0) - dt
	if self.walk_in <= 0 then
		self.walk_in = 1
		self:walk_to(to, 1.4)
	end
	return true
end

local function tick(self, dt: number)
	if self.village == nil then
		-- from before there were villages, or not ours: the Green's are sent out again
		self:remove()
		return
	end
	out[self.id] = self.village .. "#" .. self.house
	local v, i = home_of(self)
	local near = world.nearest_player(self.position, 4)
	-- someone's here to talk: stop and look at them
	if near then
		self:stop()
		self:face(near.position)
		self.walk_in = 0
		self.chat -= dt
		if self.chat <= 0 then
			self.chat = world.random(20, 40)
			local def = JOBS[self.kind]
			if def then
				local lines = def.lines
				if world.daytime() < 0.22 or world.daytime() > 0.8 then
					self:say("Yawn... still up?")
				else
					self:say(lines[math.floor(world.random(1, #lines + 0.999))])
				end
			end
		end
		return
	end
	if v == nil then
		-- the Green's own
		if self.village ~= "green" then
			self:remove()
			return
		end
		self:wander(1.2)
		return
	end
	if walk(self, dt) then
		return
	end
	self.think -= dt
	if self.think > 0 then
		return
	end
	self.think = 1
	-- nobody near the village: home they go, until someone comes
	if world.nearest_player(self.position, GONE) == nil then
		out[self.id] = nil
		self:remove()
		return
	end
	local want = phase(self.kind, v.field)
	if want ~= self.going then
		self.route = route(v, i, self.at_place or "porch", want)
		self.going = want
		self.best = nil
		self.stuck = 0
		self.walk_in = 0
		return
	end
	-- there: at work, look at it and now and then say something of it
	local p = places(v, i)
	if want == "work" then
		self:face(p.station)
		self.chat -= 1
		if self.chat <= 0 then
			self.chat = world.random(25, 50)
			local def = JOBS[self.kind]
			if def then
				self:say(def.work[math.floor(world.random(1, #def.work + 0.999))])
			end
		end
	elseif want == "well" then
		self:face(villages.spot(v, 0, 1, 0) + vector.create(0.5, 0, 0.5))
	elseif want == "field" then
		-- along the rows, a few steps at a time
		self.chat -= 1
		if self.chat <= 0 then
			self.chat = world.random(8, 16)
			local f = villages.FIELD
			local side = if i % 2 == 0 then 1 else -1
			local to = villages.spot(v, f[1] + math.floor(world.random(1, 6.999)), 1, side) + vector.create(0.5, 0.05, 0.5)
			self.route = { { to.x, to.y, to.z } }
		end
	end
end

local function used(self, player)
	if self.village == nil then
		return
	end
	self:face(player.position)
	sound.play("grumble", { at = self, pitch = 1.6, volume = 0.5, caption = (self.person or "A villager") .. " hums" })
	offer(self, player)
end

local function hit(self, player)
	self:hop(0.4)
	self:say("Oi!")
	-- that doesn't make friends
	if self.village and player then
		local key = key_of(self)
		trust[key] = math.max(0, (trust[key] or 0) - 2)
		save()
	end
end

for _, job in ORDER do
	local kind = KINDS[job]
	kind.spawned = spawned
	kind.tick = tick
	kind.used = used
	kind.hit = hit
end

-- ---- sending folk out ----

world.every(2, function()
	local alive: { [number]: boolean } = {}
	local live: { [string]: boolean } = {}
	local count = 0
	for _, kind in ALL_KINDS do
		for _, id in world.creatures(kind) do
			alive[id] = true
			count += 1
			local k = out[id]
			if k then
				live[k] = true
			end
		end
	end
	for id in out do
		if not alive[id] then
			out[id] = nil
		end
	end
	-- those sent out a moment ago count as out
	local now = world.time()
	for i = #arriving, 1, -1 do
		local a = arriving[i]
		if now - a.when > 6 then
			table.remove(arriving, i)
		else
			live[a.village .. "#" .. a.house] = true
		end
	end
	-- the Green's two, always
	local green = world.spot("green")
	if green then
		for i, f in GREEN_FOLK do
			if not live["green#" .. i] then
				send_out(KINDS[f.job], green + vector.create(i * 2 - 3, 0, 1), "green", i, f.name, "green")
			end
		end
	end
	-- each built village somebody's near
	for _, v in list do
		if v.built and count < MOST_FOLK then
			local near = false
			for _, p in world.players() do
				if flat(p.position, v.at) < NEAR then
					near = true
				end
			end
			if near then
				for i, hs in v.houses do
					if not live[v.id .. "#" .. i] and count < MOST_FOLK then
						local where = phase(hs.job, v.field)
						local start = if where == "inside" then "inside" elseif where == "work" then "work" else "porch"
						local at = places(v, i)[start]
						if send_out(KINDS[hs.job], at, v.id, i, hs.name, start) then
							count += 1
						end
					end
				end
			end
		end
	end
end)

-- ---- finding and building villages ----

local function next_id(): string
	local n = 1
	while by_id["v" .. n] do
		n += 1
	end
	return "v" .. n
end

local function far_from_villages(at: vector, apart: number): boolean
	for _, v in list do
		if flat(at, v.at) < apart then
			return false
		end
	end
	return true
end

local function far_from_green(at: vector): boolean
	for _, name in { "green", "start" } do
		local s = world.spot(name)
		if s and flat(at, s) < knobs.away then
			return false
		end
	end
	return true
end

-- Whether a village could stand at x, z: lays it out and checks the ground.
local function try_at(x: number, z: number): Village?
	x, z = math.floor(x), math.floor(z)
	local along_x = villages.hash(x, z, 3) < 0.5
	local biome = world.biome(vector.create(x, 0, z))
	local style = villages.BY_BIOME[biome]
	if style == nil then
		return nil
	end
	local plan = villages.plan_village(next_id(), x, 0, z, along_x, style, true)
	local y, real = villages.fits(x, z, along_x, plan.field)
	if y == nil then
		-- the other way round, or without its field
		plan = villages.plan_village(plan.id, x, 0, z, not along_x, style, true)
		y, real = villages.fits(x, z, not along_x, plan.field)
		if y == nil and plan.field then
			plan.field = false
			y, real = villages.fits(x, z, not along_x, false)
		end
	end
	if y == nil or real == nil then
		return nil
	end
	if real ~= style then
		local field = plan.field
		plan = villages.plan_village(plan.id, x, 0, z, plan.along_x, real, true)
		plan.field = plan.field and field
	end
	plan.at = vector.create(x, y, z)
	return plan
end

-- Somewhere for a village a long walk from `from`, judged from the seed
-- alone (the land may not be made yet), for the wayfinder to point to. It's
-- built when somebody gets there.
function plan_far(from: vector): Village?
	if #list >= MOST then
		return nil
	end
	for _ = 1, 16 do
		local a = world.random() * math.pi * 2
		local d = world.random(knobs.apart * 0.8, knobs.apart * 1.4)
		local x, z = math.floor(from.x + math.cos(a) * d), math.floor(from.z + math.sin(a) * d)
		local at = vector.create(x, 0, z)
		local style = villages.BY_BIOME[world.biome(at)]
		if style and far_from_villages(at, knobs.apart * 0.7) and far_from_green(at) then
			local lo, hi = math.huge, -math.huge
			for _, o in { { 0, 0 }, { 16, 8 }, { -16, -8 }, { 16, -8 }, { -16, 8 } } do
				local y = world.top(x + o[1], z + o[2])
				lo, hi = math.min(lo, y), math.max(hi, y)
			end
			if hi - lo <= 5 and lo > 20 then
				local v = villages.plan_village(next_id(), x, lo, z, villages.hash(x, z, 3) < 0.5, style, true)
				v.planned = true
				table.insert(list, v)
				index()
				save()
				return v
			end
		end
	end
	return nil
end

-- what's left to do on the village being built
local work: { villages.Work } = {}
local done = 0
local building: Village? = nil
local BUDGET = 260

local function start_building(v: Village)
	building = v
	work = villages.plan_build(v)
	done = 0
end

local function finish_building()
	local v = building
	work, done, building = {}, 0, nil
	if v then
		v.built = true
		v.planned = nil
		save()
	end
end

local turn = 0
world.every(0.1, function()
	if #work > 0 then
		local spent = 0
		while done < #work and spent < BUDGET do
			done += 1
			spent += villages.step(work[done])
		end
		if done >= #work then
			finish_building()
		end
		return
	end
	if not knobs.villages then
		return
	end
	-- one player a couple of times a second, to keep the looking light
	turn += 1
	if turn % 20 ~= 0 then
		return
	end
	local players = world.players()
	if #players == 0 then
		return
	end
	local p = players[(turn // 20) % #players + 1]
	-- the Long Dusk has finds of its own
	if world.place(p.position) == "dusk" then
		return
	end
	-- a village the wayfinder told of, that they've come to
	for idx, v in list do
		if v.planned and flat(p.position, v.at) < 80 then
			local here = world.block(vector.create(v.at.x, world.top(v.at.x, v.at.z), v.at.z))
			if here ~= "Air" then
				local found: Village? = nil
				for k = 0, 8 do
					local a = k * math.pi / 4
					local r = if k == 0 then 0 else 24
					found = try_at(v.at.x + math.cos(a) * r, v.at.z + math.sin(a) * r)
					if found then
						break
					end
				end
				if found then
					-- keep its name and who lives there, at the place that fits
					v.at = found.at
					v.along_x = found.along_x
					v.style = found.style
					v.field = found.field and v.field
					start_building(v)
				else
					table.remove(list, idx)
					index()
					save()
				end
				return
			end
		end
	end
	if #list >= MOST or not far_from_green(p.position) or not far_from_villages(p.position, knobs.apart) then
		return
	end
	local from = world.random() * math.pi * 2
	for k = 1, 8 do
		local a = from + k * math.pi / 4
		local d = world.random(36, 64)
		local v = try_at(p.position.x + math.cos(a) * d, p.position.z + math.sin(a) * d)
		if v and far_from_villages(v.at, knobs.apart) and far_from_green(v.at) then
			table.insert(list, v)
			index()
			save()
			start_building(v)
			return
		end
	end
end)

-- a village left half built (the world stopped mid-way) is built on
for _, v in list do
	if not v.built and not v.planned then
		start_building(v)
		break
	end
end

-- ---- welcomes ----

local welcomed: { [number]: string } = {}
world.every(1, function()
	for _, p in world.players() do
		local at: string? = nil
		for _, v in list do
			if v.built and flat(p.position, v.at) < 24 then
				at = v.id
				if welcomed[p.id] ~= v.id then
					tell(p, "Welcome to " .. v.name, 6)
				end
			end
		end
		welcomed[p.id] = at or welcomed[p.id]
		if at == nil and welcomed[p.id] then
			-- far enough off that coming back says it again
			local v = by_id[welcomed[p.id]]
			if v == nil or flat(p.position, v.at) > 60 then
				welcomed[p.id] = nil
			end
		end
	end
end)

world.on("player_left", function(p)
	welcomed[p.id] = nil
	shown[p.id] = nil
end)

-- ---- fields grow back ----

-- crops picked from a village's field, and when they're back
type Regrow = { at: vector, name: string, when: number }
local regrow: { [string]: Regrow } = {}

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

local crops_of: { [string]: { [string]: string } } = {}
local function crops(v: Village): { [string]: string }
	local c = crops_of[v.id]
	if c == nil then
		c = {}
		for _, e in villages.crops(v) do
			c[key(e[1] :: vector)] = e[2] :: string
		end
		crops_of[v.id] = c
	end
	return c
end

world.on("block_broken", function(_player, at: vector, block: string)
	if block ~= "Wheat" and block ~= "Carrots" then
		return
	end
	for _, v in list do
		if v.field and v.built and flat(at, v.at) < 40 then
			local name = crops(v)[key(at)]
			if name then
				regrow[key(at)] = { at = at, name = name, when = world.time() + 240 }
			end
		end
	end
end)

world.every(10, function()
	local now = world.time()
	for k, r in regrow do
		if now >= r.when then
			regrow[k] = nil
			local below = r.at - vector.create(0, 1, 0)
			if world.block(r.at) == "Air" and world.block(below) == "Farmland" then
				world.set_block(r.at, r.name)
			end
		end
	end
end)

-- ---- the peddler ----

type Visit = { id: number, ends: number, offers: { Trade }, sold: { number }, buys: { Trade }, bought: { number }, leaving: boolean, at: vector, to: number? }
local visit: Visit? = nil
local visits = 0
-- the first visit's a few minutes after the world starts
local since = math.max(0, knobs.peddler * 60 - 300)
local PEDDLER_NAME = "Marrowby"

local function pick_offers(): ({ Trade }, { Trade })
	local pool = {}
	for _, t in trades.PEDDLER do
		if usable(t) then
			table.insert(pool, t)
		end
	end
	local offers = {}
	for _ = 1, math.min(6, #pool) do
		local i = math.floor(world.random(1, #pool + 0.999))
		table.insert(offers, table.remove(pool, i) :: Trade)
	end
	local buys = {}
	local bpool = {}
	for _, t in trades.PEDDLER_BUYS do
		if usable(t) then
			table.insert(bpool, t)
		end
	end
	if #bpool > 0 then
		table.insert(buys, bpool[math.floor(world.random(1, #bpool + 0.999))])
	end
	return offers, buys
end

-- ground a peddler can stand on
local FIRM: { [string]: boolean } = { Grass = true, Dirt = true, Sand = true, Snow = true, Stone = true, Gravel = true, Sandstone = true, Cobblestone = true, Planks = true, Slate = true }

-- somewhere on dry ground a little way from a player
local function ground_near(p: vector): vector?
	for _ = 1, 8 do
		local a = world.random() * math.pi * 2
		local d = world.random(14, 22)
		local x, z = math.floor(p.x + math.cos(a) * d), math.floor(p.z + math.sin(a) * d)
		local y = world.top(x, z)
		local b = world.block(vector.create(x, y, z))
		if FIRM[b] and world.block(vector.create(x, y + 1, z)) == "Air" and world.block(vector.create(x, y + 2, z)) == "Air" then
			return vector.create(x + 0.5, y + 1.05, z + 0.5)
		end
	end
	return nil
end

local function arrive(p): boolean
	local at = ground_near(p.position)
	if at == nil then
		return false
	end
	visits += 1
	local offers, buys = pick_offers()
	visit = { id = visits, ends = world.time() + 480, offers = offers, sold = {}, buys = buys, bought = {}, leaving = false, at = at, to = p.id }
	local ok = pcall(world.spawn, Peddler, at)
	if not ok then
		visit = nil
		return false
	end
	pcall(world.spawn, Yak, at + vector.create(1.5, 0, 0))
	for _, q in world.players() do
		if flat(q.position, at) < 80 then
			tell(q, "A peddler's come by, " .. way_name(at.x - q.position.x, at.z - q.position.z) .. " of you", 8)
		end
	end
	sound.play("chime", { at = at, pitch = 0.8, caption = "A peddler arrives" })
	return true
end

world.every(10, function()
	local v = visit
	if v then
		local now = world.time()
		local anyone = world.nearest_player(v.at, 140) ~= nil
		if (now > v.ends or not anyone) and not v.leaving then
			v.leaving = true
			world.after(4, function()
				if visit == v then
					visit = nil
				end
			end)
		end
		return
	end
	since += 10
	if since < knobs.peddler * 60 or world.random() > 0.2 then
		return
	end
	local players = world.players()
	if #players == 0 then
		return
	end
	local p = players[math.floor(world.random(1, #players + 0.999))]
	-- the Long Dusk has finds of its own
	if world.place(p.position) == "dusk" then
		return
	end
	if arrive(p) then
		since = 0
	end
end)

function Peddler:spawned()
	self.visit = if visit then visit.id else -1
	self.chat = 2
end

function Peddler:tick(dt: number)
	local v = visit
	if v == nil or v.id ~= self.visit then
		self:remove()
		return
	end
	v.at = self.position
	if v.leaving then
		if not self.bye then
			self.bye = true
			self:stop()
			self:say("Time I was off. Safe roads!")
			sound.play("whoosh", { at = self, volume = 0.4, caption = "The peddler packs up" })
		end
		return
	end
	local p = world.nearest_player(self.position, 4)
	if p then
		self:stop()
		self:face(p.position)
		self.chat -= dt
		if self.chat <= 0 then
			self.chat = world.random(20, 40)
			local lines = { "Fine things from far off!", "Snow from the north, sand from the south.", "Beads, friend? I take beads." }
			self:say(lines[math.floor(world.random(1, 3.999))])
		end
		return
	end
	-- first to whoever he came to see, then about where he stands
	local who: any = nil
	if v.to then
		for _, q in world.players() do
			if q.id == v.to then
				who = q
			end
		end
	end
	if who and self:distance_to(who.position) > 4 and self:distance_to(who.position) < 40 then
		self.walk_in = (self.walk_in or 0) - dt
		if self.walk_in <= 0 then
			self.walk_in = 1
			self:walk_to(who.position, 1.5)
		end
	else
		v.to = nil
		self:wander(1)
	end
end

local function peddler_offer(self, player, said: string?)
	local v = visit
	if v == nil or v.id ~= self.visit then
		return
	end
	local title = PEDDLER_NAME .. " the peddler"
	if world.pockets(player) == nil then
		ui.ask(player, { title = title, text = "Just looking? In creative you've everything already!", choices = { "Just looking" } }, function() end)
		return
	end
	local all: { Trade } = {}
	for _, t in v.offers do
		table.insert(all, t)
	end
	for _, t in v.buys do
		table.insert(all, t)
	end
	local choices, prices = {}, {}
	for i, t in all do
		local n = (if i <= #v.offers then v.sold[i] else v.bought[i - #v.offers]) or 0
		local short, long = label(t, n >= stock_of(t))
		table.insert(choices, short)
		if long then
			table.insert(prices, long)
		end
	end
	local text = (said or "Things from far off! Have a look.") .. "\nI'm off again soon."
	if #prices > 0 then
		text ..= "\n" .. table.concat(prices, "\n")
	end
	ui.ask(player, { title = title, text = string.sub(text, 1, 300), choices = choices }, function(who, choice)
		local t = choice and all[choice]
		if t == nil or visit ~= v then
			return
		end
		local counts = if choice <= #v.offers then v.sold else v.bought
		local i = if choice <= #v.offers then choice else choice - #v.offers
		local result: string
		if (counts[i] or 0) >= stock_of(t) then
			result = "Sold out of that, I'm afraid."
		else
			local short = nil
			for thing, n in t.want do
				if world.has(who, thing) < n then
					short = "You'll need " .. amount(n, thing) .. " for that."
				end
			end
			if short then
				result = short
			else
				for thing, n in t.want do
					world.take(who, thing, n)
				end
				local given = world.give(who, t.give, makes(t))
				if given == 0 then
					for thing, n in t.want do
						world.give(who, thing, n)
					end
					result = "Your pockets are full, friend."
				else
					counts[i] = (counts[i] or 0) + 1
					world.reward(who, 2)
					sound.play("pop", { at = self })
					result = "A fine choice: " .. amount(given, t.give) .. "."
				end
			end
		end
		peddler_offer(self, who, result)
	end)
end

function Peddler:used(player)
	self:face(player.position)
	peddler_offer(self, player)
end

function Peddler:hit()
	self:hop(0.4)
	self:say("Mind the goods!")
end

function Yak:spawned()
	self.visit = if visit then visit.id else -1
end

function Yak:tick(dt: number)
	local v = visit
	if v == nil or v.id ~= self.visit then
		self:remove()
		return
	end
	self.walk_in = (self.walk_in or 0) - dt
	if self.walk_in > 0 then
		return
	end
	self.walk_in = 1
	if self:distance_to(v.at) > 3 then
		self:walk_to(v.at, 1.7)
	else
		self:stop()
	end
end

function Yak:used(player)
	self:face(player.position)
	sound.play("grumble", { at = self, pitch = 0.6, caption = "The yak grumbles" })
	self:say("The yak chews, and looks at you.")
end

function Yak:hit()
	self:hop(0.3)
	sound.play("grumble", { at = self, pitch = 0.5, volume = 0.8, caption = "The yak snorts" })
end

-- ---- the item guide, and a check on the prices ----

local function rows(list_of: { Trade }, note: string): { any }
	local out_rows = {}
	for _, t in list_of do
		if not t.does and usable(t) then
			table.insert(out_rows, { give = t.give, n = t.n, want = t.want, note = note })
		end
	end
	return out_rows
end

local book = {}
for _, job in ORDER do
	local def = JOBS[job]
	for _, t in def.trades do
		if not t.does and usable(t) then
			local who = string.upper(string.sub(def.title, 5, 5)) .. string.sub(def.title, 6)
			local note = if t.tier == 1 then who else who .. ", for " .. FOR_TIER[t.tier]
			if job == "Carpenter" or job == "Mason" then
				note ..= " (and on the Green)"
			end
			table.insert(book, { give = t.give, n = t.n, want = t.want, note = note })
		end
	end
end
world.recipes("Villagers", book)
local peddler_book = rows(trades.PEDDLER, "When the peddler has it")
for _, r in rows(trades.PEDDLER_BUYS, "When the peddler wants it") do
	table.insert(peddler_book, r)
end
world.recipes("Peddler", peddler_book)

-- Nothing may be bought for fewer beads than it sells for.
do
	local sells: { [string]: number } = {}
	local buys: { [string]: number } = {}
	local function look(t: Trade)
		local kinds = 0
		for _ in t.want do
			kinds += 1
		end
		local only_beads = t.want[BEADS] ~= nil and kinds == 1
		if t.give == BEADS then
			for thing, n in t.want do
				sells[thing] = math.max(sells[thing] or 0, t.n / n)
			end
		elseif only_beads and t.n > 0 then
			buys[t.give] = math.min(buys[t.give] or math.huge, t.want[BEADS] / t.n)
		end
	end
	for _, job in ORDER do
		for _, t in JOBS[job].trades do
			look(t)
		end
	end
	for _, t in trades.PEDDLER do
		look(t)
	end
	for _, t in trades.PEDDLER_BUYS do
		look(t)
	end
	local loops = {}
	for thing, worth in sells do
		if buys[thing] and buys[thing] <= worth then
			table.insert(loops, thing)
		end
	end
	if #loops > 0 then
		table.sort(loops)
		print("Beads grow on trees: these sell for as much as they cost: " .. table.concat(loops, ", "))
		store.set("loops", loops)
	elseif store.get("loops") ~= nil then
		store.set("loops", nil)
	end
end

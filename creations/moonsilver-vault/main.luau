--!strict
-- Moonsilver Vaults: far down in the slate, where the moonsilver runs, the
-- old stone people built vaults. When a player goes deep enough, a vault
-- opens in the rock near them with a passage to where they are: a pillared
-- hall floored with moonstone, lit by lanterns in its walls, with veins
-- of moonsilver ore in the slate around it. The Stone Sentinels creation
-- stands its guards by moonsilver ore near players this deep, so the
-- vault's veins are guarded too.
--
-- At the hall's far end a moon seal closes the sanctum, in moonstone no
-- pickaxe cuts. Use the seal with a sentinel core in hand (what a beaten
-- sentinel leaves) and it rolls away, for good; on a Peaceful world, where
-- no sentinels stand guard, three moonsilver ingots do instead. The coffer
-- inside holds the best gear on the island: moonsilver, a moonblade (a
-- weapon of this creation's, the hardest hitting there is), a moon crown
-- (armor for the head that guards best and keeps the cold off) and now and
-- then a star chart, a relic that the Curator on the Green collects.
--
-- Where each vault is, whether its seal is open and whether its coffer
-- still holds something are kept with @potluck/store, so each is built
-- once. Only natural stone is dug.

local world = require("@potluck/world@0.33")
local tweak = require("@potluck/tweak")
local store = require("@potluck/store")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local knobs = tweak {
	apart = { 300, min = 100, max = 1200, label = "How far apart vaults are", order = 1 },
	prizes = { 1, min = 0.5, max = 3, label = "How much is in the coffers", order = 2 },
	veins = { 0.08, min = 0, max = 0.3, label = "Moonsilver in the walls", order = 3 },
}

local STONE, SEAL, COFFER, LAMP = "Moonstone", "Moon seal", "Moonsilver coffer", "Lantern"
local CORE, INGOT = "Sentinel core", "Moonsilver ingot"
local MOST = 32 -- vaults a world keeps track of
local RX, RZ, TOP = 4, 7, 5 -- the hall's half width and length, and its top, from its middle on the floor
local BELOW = -82 -- vaults open only below this
local DEEP = 8 -- and with this much rock over the player

-- what may be dug
local NATURAL: { [string]: boolean } = {
	Stone = true, Dirt = true, Gravel = true, Sand = true, Slate = true, Sandstone = true, Cobblestone = true,
	["Coal ore"] = true, ["Copper ore"] = true, ["Iron ore"] = true, ["Gold ore"] = true, ["Crystal ore"] = true, ["Moonsilver ore"] = true,
	Glowcap = true,
}
local UP = vector.create(0, 1, 0)

-- ---- what's in the coffers ----

type Prize = { thing: string, chance: number, least: number, most: number }
local PRIZES: { Prize } = {
	{ thing = "Moonsilver ingot", chance = 0.9, least = 3, most = 6 },
	{ thing = "Raw moonsilver", chance = 0.5, least = 2, most = 4 },
	{ thing = "Moonblade", chance = 0.6, least = 1, most = 1 },
	{ thing = "Moon crown", chance = 0.45, least = 1, most = 1 },
	{ thing = "Moonsilver pickaxe", chance = 0.3, least = 1, most = 1 },
	{ thing = "Moonsilver coat", chance = 0.2, least = 1, most = 1 },
	{ thing = "Moonsilver leggings", chance = 0.2, least = 1, most = 1 },
	{ thing = "Moonsilver boots", chance = 0.2, least = 1, most = 1 },
	{ thing = "Gold ingot", chance = 0.5, least = 2, most = 4 },
	{ thing = "Crystal", chance = 0.4, least = 2, most = 5 },
	{ thing = "Star chart", chance = 0.5, least = 1, most = 1 },
	{ thing = "Moonsilver music box", chance = 0.4, least = 1, most = 1 },
}
local SEAL_XP, COFFER_XP = 15, 20
local PEACEFUL_INGOTS = 3

-- ---- what's kept ----

-- each vault: its hall's middle on the floor, whether it's built and its
-- seal open, whether its coffer still holds something, and while it's
-- being built, the way in
type Vault = { at: vector, built: boolean, open: boolean, coffer: boolean, way: { vector }? }
local vaults: { Vault } = store.get("vaults") or {}

local function save()
	store.set("vaults", vaults)
end

local function key(at: vector): string
	return string.format("%d,%d,%d", math.floor(at.x), math.floor(at.y), math.floor(at.z))
end

-- Whether a thing is in this world: old coins are the Curator's.
local here: { [string]: boolean } = {}
local function exists(name: string): boolean
	if here[name] == nil then
		here[name] = (pcall(world.kind, name))
	end
	return here[name] == true
end

-- the same number every time, for a place
local function hash(x: number, y: number, z: number): number
	local h = (math.floor(x) * 73856093 + math.floor(y) * 19349663 + math.floor(z) * 83492791) % 1000003
	return (h * 7919 % 1000003) / 1000003
end

local shown: { [number]: number } = {}
local function tell(player, text: string)
	ui.show(player, "vault", text, { at = "bottom" })
	local mine = (shown[player.id] or 0) + 1
	shown[player.id] = mine
	world.after(5, function()
		if shown[player.id] == mine then
			shown[player.id] = nil
			ui.hide(player, "vault")
		end
	end)
end

local function flat(a: vector, b: vector): number
	local dx, dz = a.x - b.x, a.z - b.z
	return math.sqrt(dx * dx + dz * dz)
end

local function v(x: number, y: number, z: number): vector
	return vector.create(x, y, z)
end

-- ---- where things are in a vault ----

-- the seal (two blocks high, in the hall's north wall), and the coffer
-- behind it
local function seal_cells(w: Vault): { vector }
	return { w.at + v(0, 0, -RZ - 1), w.at + v(0, 1, -RZ - 1) }
end
local function coffer_at(w: Vault): vector
	return w.at + v(0, 0, -RZ - 3)
end

-- inside the hall, from its middle on the floor
local function inside(x: number, y: number, z: number): boolean
	return math.abs(x) <= RX and math.abs(z) <= RZ and y >= 0 and y <= TOP
end

-- ---- finding a place ----

-- Whether a vault and its sanctum fit around `c`: deep in natural rock (a
-- cave through it is fine), with nothing built and no water.
local function fits(c: vector): boolean
	if world.top(c.x, c.z) < c.y + TOP + DEEP then
		return false
	end
	local air, n = 0, 0
	for _, dx in { -RX - 1, -2, 0, 2, RX + 1 } do
		for _, dz in { -RZ - 5, -RZ - 1, -3, 0, 3, RZ + 1 } do
			for _, dy in { -1, 2, TOP + 1 } do
				local b = world.block(c + v(dx, dy, dz))
				n += 1
				if b == "Air" then
					air += 1
				elseif not NATURAL[b] then
					return false
				end
			end
		end
	end
	return air * 3 <= n
end

-- The way from a vault's middle out to where a player is: the cells to
-- dig, up to the first open air outside it, or nil if it's built or wet in
-- between, or too far.
local function passage(c: vector, to: vector): { vector }?
	local d = to - c
	local len = vector.magnitude(d)
	if len < 1 then
		return nil
	end
	local step = d / len
	local out = {}
	for t = 0, 40 do
		local at = c + step * t
		local y = c.y + (to.y - c.y) * math.clamp((t - RZ) / math.max(len - RZ, 1), 0, 1)
		local cell = v(math.floor(at.x), math.floor(y), math.floor(at.z))
		local rel = cell - c
		if not inside(rel.x, rel.y, rel.z) then
			local b, above = world.block(cell), world.block(cell + UP)
			if b == "Air" and above == "Air" then
				return out
			end
			if (b ~= "Air" and not NATURAL[b]) or (above ~= "Air" and not NATURAL[above]) then
				return nil
			end
			table.insert(out, cell)
		end
	end
	return nil
end

-- A place for a vault near a player far down, north of them so the way in
-- comes from the south and the sanctum's behind, and the way to it.
local function look_near(p): (vector?, { vector }?)
	for _ = 1, 8 do
		local a = world.random(math.pi + 0.6, 2 * math.pi - 0.6)
		local r = world.random(16, 22)
		local c = v(
			math.floor(p.position.x + math.cos(a) * r),
			math.floor(p.position.y + world.random(-2, 1)),
			math.floor(p.position.z + math.sin(a) * r)
		)
		if c.y - 1 > -127 and fits(c) then
			local way = passage(c, p.position)
			if way then
				return c, way
			end
		end
	end
	return nil, nil
end

local function far_from_others(pos: vector, apart: number): boolean
	for _, w in vaults do
		if flat(w.at, pos) < apart then
			return false
		end
	end
	return true
end

-- ---- building it ----

-- what's left to put down: a place and a block ("" to dig)
type Work = { at: vector, name: string }
local work: { Work } = {}
local done = 0
local building: Vault? = nil
-- what it may put its own blocks over while it builds
local OURS: { [string]: boolean } = { Air = true, [STONE] = true, Column = true }

local function plan(w: Vault)
	local c = w.at
	work, done = {}, 0
	local function put(at: vector, name: string)
		table.insert(work, { at = at, name = name })
	end
	-- the hall, floored with moonstone and walled in slate veined with
	-- moonsilver
	for x = -RX - 1, RX + 1 do
		for z = -RZ - 1, RZ + 1 do
			for y = -1, TOP + 1 do
				local at = c + v(x, y, z)
				if inside(x, y, z) then
					put(at, "")
				elseif y == -1 then
					put(at, STONE)
				elseif hash(at.x, at.y, at.z) < knobs.veins then
					put(at, "Moonsilver ore")
				else
					put(at, "Slate")
				end
			end
		end
	end
	-- pillars down each side, and lamps in the walls between them
	for _, x in { -3, 3 } do
		for _, z in { -4, 0, 4 } do
			for y = 0, TOP do
				put(c + v(x, y, z), "Column")
			end
		end
	end
	for _, x in { -RX - 1, RX + 1 } do
		for _, z in { -6, -2, 2, 6 } do
			put(c + v(x, 3, z), LAMP)
		end
	end
	-- the sanctum behind the north wall, all in moonstone
	for x = -2, 2 do
		for z = -RZ - 5, -RZ - 1 do
			for y = -1, 3 do
				local hollow = math.abs(x) <= 1 and z >= -RZ - 4 and z <= -RZ - 2 and y >= 0 and y <= 2
				put(c + v(x, y, z), if hollow then "" else STONE)
			end
		end
	end
	for _, at in seal_cells(w) do
		put(at, SEAL)
	end
	put(coffer_at(w), COFFER)
	put(coffer_at(w) + v(0, 2, 0), LAMP)
	-- the way in
	for i, cell in w.way or {} do
		put(cell, "")
		put(cell + UP, "")
		if i <= 3 then
			put(cell - UP, STONE)
		end
	end
end

-- puts down a few hundred blocks a tick
local function step()
	local last = math.min(done + 250, #work)
	for i = done + 1, last do
		local w = work[i]
		local b = world.block(w.at)
		if w.name == "" then
			if NATURAL[b] or OURS[b] then
				world.set_block(w.at, "Air")
			end
		elseif NATURAL[b] or OURS[b] then
			world.set_block(w.at, w.name)
		end
	end
	done = last
	if done >= #work then
		work, done = {}, 0
		local w = building
		if w then
			w.built = true
			w.way = nil
			building = nil
			save()
		end
	end
end

-- ---- the seal ----

local function vault_at(pos: vector, reach: number): Vault?
	for _, w in vaults do
		if vector.magnitude(pos - w.at) < reach then
			return w
		end
	end
	return nil
end

local function open(w: Vault, player)
	w.open = true
	save()
	for _, at in seal_cells(w) do
		if world.block(at) == SEAL then
			world.set_block(at, "Air")
		end
	end
	sound.play("seal", { at = seal_cells(w)[1] })
	world.reward(player, SEAL_XP)
	tell(player, "The moon seal rolls away.")
end

-- nothing cuts the moonstone or the seal
world.drops(STONE, { gives = false, level = 9 })
world.drops(SEAL, { gives = false, level = 9 })
world.drops(COFFER, { gives = false })

-- ---- the coffer ----

type Find = { thing: string, n: number }
-- what's still in coffers players' pockets were too full for, by vault
local leftover: { [string]: { Find } } = {}

local function roll(): { Find }
	local out: { Find } = {}
	for _, p in PRIZES do
		if exists(p.thing) and world.random() < math.min(1, p.chance * knobs.prizes) then
			local n = math.floor(world.random(p.least, p.most + 0.999) * knobs.prizes)
			table.insert(out, { thing = p.thing, n = math.clamp(n, 1, if p.most == 1 then 1 else 64) })
		end
	end
	if #out == 0 then
		table.insert(out, { thing = INGOT, n = 3 })
	end
	return out
end

local function say(finds: { Find }): string
	local parts = {}
	for _, f in finds do
		table.insert(parts, f.n .. " " .. string.lower(f.thing))
	end
	return table.concat(parts, ", ")
end

-- Gives what's in a coffer; true when it's all given.
local function rummage(player, w: Vault): boolean
	local k = key(w.at)
	local finds = leftover[k] or roll()
	local got, still = {}, {}
	for _, f in finds do
		local n = world.give(player, f.thing, f.n)
		if n > 0 then
			table.insert(got, { thing = f.thing, n = n })
		end
		if n < f.n then
			table.insert(still, { thing = f.thing, n = f.n - n })
		end
	end
	if #got > 0 then
		ui.ask(player, { title = "The moonsilver coffer", text = "You found " .. say(got) .. "." }, function() end)
	end
	if #still > 0 then
		leftover[k] = still
		tell(player, "Your pockets are full.")
		return false
	end
	leftover[k] = nil
	w.coffer = false
	save()
	world.reward(player, COFFER_XP)
	sound.play("sparkle", { at = coffer_at(w), caption = "Treasure in the sanctum" })
	tell(player, "The old stone people's treasure is yours.")
	return true
end

world.on("block_used", function(player, at: vector, block: string)
	if block ~= SEAL and block ~= COFFER then
		return
	end
	local w = vault_at(at, 16)
	if block == SEAL then
		if not w or w.open then
			return
		end
		if world.pockets(player) == nil then
			tell(player, "A round hollow, the size of a sentinel core.")
			return
		end
		if world.held(player) == CORE and world.take(player, CORE, 1) then
			open(w, player)
		elseif world.danger() == "peaceful" and world.held(player) == INGOT and world.has(player, INGOT) >= PEACEFUL_INGOTS then
			world.take(player, INGOT, PEACEFUL_INGOTS)
			open(w, player)
		elseif world.danger() == "peaceful" then
			tell(player, "It wants three moonsilver ingots, or a sentinel core.")
		else
			tell(player, "A round hollow, the size of a sentinel core.")
		end
		return
	end
	if world.pockets(player) == nil then
		tell(player, "Moonsilver vaults hold prizes for survival.")
	elseif w and w.coffer and key(at) == key(coffer_at(w)) then
		rummage(player, w)
	else
		tell(player, "An empty coffer.")
	end
end)

world.on("block_broken", function(player, at: vector, block: string)
	if block ~= COFFER then
		return
	end
	local w = vault_at(at, 16)
	if w and w.coffer and key(at) == key(coffer_at(w)) and world.pockets(player) ~= nil then
		rummage(player, w)
		w.coffer = false
		leftover[key(w.at)] = nil
		save()
	end
end)

-- ---- watching players ----

local told: { [string]: boolean } = {}
local turn = 0
world.every(0.1, function()
	if #work > 0 then
		step()
		return
	end
	turn += 1
	if turn % 5 == 0 then
		for i, w in vaults do
			if w.built then
				for _, p in world.players() do
					local k = p.name .. "/" .. i
					if not told[k] and vector.magnitude(p.position - w.at) < RZ + 2 then
						told[k] = true
						-- not over something they've just been told
						if shown[p.id] then
							continue
						end
						tell(p, if w.open then "A moonsilver vault. Its seal stands open." else "A moonsilver vault. The seal at its end is shut.")
					end
				end
			end
		end
	end
	if turn % 20 ~= 0 then
		return
	end
	local players = world.players()
	if #players == 0 or #vaults >= MOST then
		return
	end
	local p = players[(turn // 20) % #players + 1]
	local pos = p.position
	-- the Long Dusk has finds of its own
	if world.place(pos) == "dusk" then
		return
	end
	-- only far down, under plenty of rock
	if pos.y > BELOW or world.top(pos.x, pos.z) < pos.y + DEEP then
		return
	end
	if not far_from_others(pos, knobs.apart) then
		return
	end
	local c, way = look_near(p)
	if c and way then
		local w: Vault = { at = c, built = false, open = false, coffer = true, way = way }
		table.insert(vaults, w)
		building = w
		plan(w)
		save()
	end
end)

-- a vault left half built (the world stopped mid-way) is built on
for _, w in vaults do
	if not w.built then
		building = w
		plan(w)
		break
	end
end

world.on("player_left", function(p)
	shown[p.id] = nil
end)

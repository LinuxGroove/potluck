-- Bots playing a creation in a world of their own, for the dev bridge's
-- `play` (testing::rehearse sets BOTS, SECONDS and ACTIONS before this).
-- They wander toward each other, press the creation's buttons, answer its
-- questions and hit whoever's close, as people trying a game for the first
-- time do, and what the first of them sees is written down as it changes.
local test = require("@potluck/test")
local world = require("@potluck/world")
local h = ...

local lines = 0
local function say(at, text)
	lines += 1
	if lines <= 60 then
		print(string.format("%4d s  %s", at, text))
	end
end

-- the height to stand at there, near where they were: nil past an edge
local function ground(x, y, z)
	for d = 1, -4, -1 do
		local at = vector.create(math.floor(x), math.floor(y) + d, math.floor(z))
		if world.block(at) == "Air" and world.block(at - vector.create(0, 1, 0)) ~= "Air" then
			return at.y
		end
	end
	return nil
end

test.case("bots", function()
	local bots, seen, goal, title = {}, {}, {}, nil
	for i = 1, BOTS do
		bots[i] = test.player("Bot " .. i, { survival = true })
	end
	local t = 0
	while t < SECONDS do
		local at = {}
		for _, p in world.players() do
			at[p.id] = p.position
		end
		for i, p in bots do
			local here = at[p.id]
			local panel = test.asked(p)
			if i == 1 and panel and title ~= panel.title then
				title = panel.title
				say(t, `is asked "{panel.title}": {table.concat(panel.choices or {}, ", ")}`)
			elseif i == 1 and not panel then
				title = nil
			end
			if panel and #(panel.choices or {}) > 0 then
				test.answer(p, math.random(#panel.choices))
			elseif here then
				local g = goal[i]
				if not g or vector.magnitude(g - here) < 1.5 or math.random() < 0.05 then
					local other = at[bots[math.random(#bots)].id]
					g = if other and math.random() < 0.6 then other else here + vector.create(math.random(-10, 10), 0, math.random(-10, 10))
					goal[i] = g
				end
				local way = vector.create(g.x - here.x, 0, g.z - here.z)
				local far = vector.magnitude(way)
				if far > 0.5 then
					local to = here + way / far * math.min(far, 2.2)
					local y = ground(to.x, here.y, to.z)
					if y then
						test.move(p, vector.create(to.x, y, to.z))
					else
						goal[i] = nil
					end
				end
				if #ACTIONS > 0 and math.random() < 0.3 then
					local a = ACTIONS[math.random(#ACTIONS)]
					test.press(p, a)
					test.wait(0.05)
					test.release(p, a)
				end
				local foe = bots[math.random(#bots)]
				if foe ~= p and at[foe.id] and vector.magnitude(at[foe.id] - here) < 3 then
					test.hit(p, foe)
				end
			end
		end
		test.wait(0.5)
		t += 0.5
		local shown = h.shown[bots[1].id] or {}
		for id in shown do
			seen[id] = seen[id] or ""
		end
		for id in seen do
			local now = shown[id]
			-- a clock ticking isn't news
			local plain = if now then (string.gsub(now, "%d+", "#")) else ""
			if plain ~= seen[id] then
				seen[id] = plain
				say(t, if now then `{id}: {now}` else `{id} goes away`)
			end
		end
	end
	if lines > 60 then
		print(`and {lines - 60} more changes`)
	end
	local dead = 0
	for _, p in bots do
		dead += if (test.health(p) or 20) <= 0 then 1 else 0
	end
	print(`at the end: {dead} of {BOTS} bots had no health left`)
end)

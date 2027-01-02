--!strict
-- Types for the Potluck API, for editors and AI helpers. Written by the game; don't edit.
-- @potluck/world 0.55, @potluck/tweak 0.1, @potluck/game 0.3, @potluck/store 0.1, @potluck/input 0.1, @potluck/ui 0.8, @potluck/sound 0.3, @potluck/net 0.2, @potluck/test 0.19, @potluck/sky 0.2, @potluck/power 0.1, @potluck/portals 0.3, @potluck/holo 0.2, @potluck/arena 0.3, @potluck/hud 0.1, @potluck/stage 0.1, @potluck/saves 0.2, @potluck/shop 0.1, @potluck/command 0.1

export type Position = vector | { number }

export type Player = {
	id: number,
	name: string,
	position: vector,
}

export type Part = {
	[number]: string,
	size: { number },
	at: { number },
	color: string?,
	leg: boolean?,
	head: boolean?,
	glow: boolean?,
	-- 0.27: how much it lights what's around it, 0 to 1 (1 a lantern's light); it glows too
	light: number?,
	-- 0.47: burns: drawn flickering, taller and shorter and out of step with other flames; it glows too
	flame: boolean?,
	-- 0.11: where its picture is in one of the creation's Blockbench models (world.model fills it in)
	texture: { file: string, index: number?, color: string?, stamp: number?, faces: { [string]: { number } }? }?,
}

export type CreatureDef = {
	name: string,
	-- a list of boxes, or (0.11) a Blockbench model in the creation's folder: "hedgehog.bbmodel"
	body: ({ Part } | string)?,
	size: { number }?,
	speed: number?,
	count: number?,
	-- "green", "paddock", "creek", "start", a position, or (0.21) "here":
	-- wherever each one is spawned
	home: (string | Position)?,
	rideable: boolean?,
	seat: number?,
	flies: boolean?,
	swims: boolean?,
	-- 0.35: rides the top of the water, as a boat does (swims too)
	floats: boolean?,
	paddles: boolean?,
	wades: boolean?,
	-- 0.23: false so a rider doesn't steer it
	steer: boolean?,
	-- 0.32: true so doors it walks into open for it, and shut behind it
	doors: boolean?,
	-- 0.40: a clip its body plays once whenever a creature takes this kind's
	-- body (`"slam"`, `"death"`); bodies with arms and legs 3 blocks tall or
	-- more have the big characters' clips
	clip: string?,
	behaviors: Behaviors?,
}

-- What a creature does by itself, with no code (world 0.10).
export type Behaviors = {
	wander: boolean?,
	follow_food: (string | { string })?,
	follow_when_used: (boolean | number)?,
	flee_when_hit: (boolean | number)?,
	hop_when_hit: (boolean | number)?,
	chatter: (string | { string })?,
	sound: string?,
}

export type Creature = {
	id: number,
	kind: string,
	position: vector,
	-- (0.47) a unit vector the way it faces
	facing: vector,
	rider: Player?,
	walk_to: (self: Creature, pos: Position, speed: number?) -> (),
	wander: (self: Creature, speed: number?) -> (),
	stop: (self: Creature) -> (),
	hop: (self: Creature, power: number?) -> (),
	face: (self: Creature, pos: Position) -> (),
	-- (0.48) shows an attack for `seconds` (0.8): "dive", "claw", "breathe" (fire from its mouth, at `at` if given) or "slam"
	animate: (self: Creature, name: string, seconds: number?, at: Position?) -> (),
	-- (0.49) hitches this behind `other` (a creature of this creation whose kind has a `hitch.back`; this kind needs `hitch.front`): true, or false and why. `slack` is spare line before it pulls (0.6), `rigid` holds the two points together
	hitch: (self: Creature, other: Creature | number, opts: { slack: number?, rigid: boolean? }?) -> (boolean, string?),
	unhitch: (self: Creature) -> boolean,
	-- (0.49) what pulls it and what's hitched behind it
	hitched: (self: Creature) -> (number?, number?),
	say: (self: Creature, text: string) -> (),
	distance_to: (self: Creature, pos: Position) -> number,
	throw_rider: (self: Creature, force: number?) -> boolean,
	-- 0.21: something thrown from about its eyes, which hits players
	throw: (self: Creature, opts: ThrowOptions, landed: ((at: vector, block: string?, creature: number?, player: Player?) -> ())?) -> number?,
	remove: (self: Creature) -> (),
	on_ground: (self: Creature) -> boolean,
	climb: (self: Creature, speed: number) -> boolean,
	-- 0.23: along a path of points, gently; and how far is left, how fast
	-- it's going and how many points are left
	follow: (self: Creature, points: { Position }?, speed: number?, more: boolean?) -> (),
	following: (self: Creature) -> (number, number, number),
	become: (self: Creature, kind: any) -> (),
	[string]: any,
}

export type World = {
	creature: (def: CreatureDef) -> any,
	-- 0.50: a creature of a creation under `[uses]` in potluck.toml, as a fresh table to change and give to `world.creature`
	borrow: (name: string, creature: string) -> CreatureDef,
	-- (0.49) the same as the creature's own hitch, unhitch and hitched, by id
	hitch: (follower: number, leader: number, opts: { slack: number?, rigid: boolean? }?) -> (boolean, string?),
	unhitch: (id: number) -> boolean,
	hitched: (id: number) -> (number?, number?),
	-- 0.11: a Blockbench model (.bbmodel in the creation's folder) as a body, 16 pixels to a block times scale
	model: (file: string, scale: number?) -> { Part },
	block: (pos: Position) -> string,
	set_block: (pos: Position, name: string, facing: string?) -> boolean,
	-- 0.32: whether the door or trapdoor there is open (nil for anything else)
	is_open: (pos: Position) -> boolean?,
	-- 0.32: opens or shuts a door (both halves) or trapdoor
	set_open: (pos: Position, open: boolean) -> boolean,
	facing: (pos: Position) -> string?,
	top: (x: number, z: number) -> number,
	find_block: (pos: Position, radius: number, name: string) -> vector?,
	players: () -> { Player },
	nearest_player: (pos: Position, radius: number?) -> Player?,
	spawn: (kind: any, pos: Position) -> number,
	creatures: (kind: any?) -> { number },
	get_creature: (id: number) -> any?, -- 0.54: its table, as its handlers have it
	spot: (name: string) -> vector?,
	say: (text: string) -> (),
	time: () -> number,
	sharing: () -> boolean, -- 0.51: the host is on the share screen
	carry: (player: Player | number, body: { any }?) -> (), -- 0.52: something in their hand, drawn from boxes
	random: (a: number?, b: number?) -> number,
	-- 0.2
	after: (seconds: number, fn: () -> ()) -> number,
	every: (seconds: number, fn: () -> ()) -> number,
	cancel: (id: number) -> boolean,
	on: ((event: "player_joined" | "player_left", fn: (player: Player) -> ()) -> ())
		& ((event: "block_placed" | "block_broken" | "block_used" | "item_placed", fn: (player: Player, at: vector, block: string) -> ()) -> ())
		& ((event: "item_used", fn: (player: Player, item: string?, aim: vector) -> ()) -> ())
		& ((event: "player_fell", fn: (player: Player, at: vector) -> ()) -> ())
		& ((event: "player_hit", fn: (attacker: Player, victim: Player) -> ()) -> ()) -- 0.28
		& ((event: "command", fn: (player: Player, name: string) -> ()) -> ()) -- 0.39
		& ((event: "recipe_fetch", fn: (player: Player, wants: { [string]: number }, at: vector) -> ()) -> ())
		& ((event: "recipe_craft", fn: (player: Player, station: string, index: number, used: { [string]: number }?) -> ()) -> ()), -- 0.29, `used` 0.42
	-- 0.3
	pockets: (player: Player | number) -> { [string]: number }?,
	has: (player: Player | number, block: string) -> number,
	take: (player: Player | number, block: string, n: number?) -> boolean,
	give: (player: Player | number, block: string, n: number?, options: { pockets: boolean? }?) -> number,
	-- 0.4
	daytime: () -> number,
	-- 0.33: with a position in the Long Dusk, its standing sun's light there
	daylight: (pos: Position?) -> number,
	find_light: (pos: Position, radius: number) -> vector?,
	hurt: (player: Player | number, amount: number, opts: { down_to: number?, guarded: boolean?, from: Position? }?) -> boolean,
	heal: (player: Player | number, amount: number) -> boolean,
	-- 0.6
	healing: (player: Player | number, rate: number) -> boolean,
	-- 0.38: gold hearts that take hurts before health does: at least `points`
	-- (0 to 20, two to a heart, 0 takes them away) for `seconds` (1 to 600, 120 if not said)
	absorb: (player: Player | number, points: number, seconds: number?) -> boolean,
	-- 0.38: a survival player's health as the host counts it (0 to 20), nil for none
	health: (player: Player | number) -> number?,
	-- 0.39: whether this player may travel by themselves: false where the server
	-- turned teleporting off, unless they're an op
	may_travel: (player: Player | number) -> boolean,
	-- 0.38: how much they've exerted since you last asked: sprinting, jumping and fighting
	effort: (player: Player | number) -> number,
	-- 0.41: wear a player out as work of their own would (counts toward what `effort` says); at most a few points at once
	-- 0.41: breaks a block as the player would: it turns to air and gives what `world.drops` says to a survival player's pockets; false for air, water and blocks that never break
	break_block: (player: Player | number, at: Position) -> boolean,
	exert: (player: Player | number, amount: number) -> (),
	-- 0.43: fells a tree: the logs (positions of log blocks) leave the world and fall together as one trunk the way `side` points, then lie as logs where they land; whoever it falls on is hurt `hurt` once. False if nothing fell
	fell: (at: Position, side: Position, logs: { Position }, hurt: number?) -> boolean,
	-- 0.8
	held: (player: Player | number) -> string?,
	kind: (block: string) -> "soft" | "hard" | "wood" | "plant" | "glass" | "water" | "air",
	digging: (block: string, speeds: { soft: number?, hard: number?, wood: number?, plant: number?, glass: number?, level: number? }?) -> (),
	drops: (block: string, rule: { gives: (string | false)?, count: (number | { number })?, level: number? }?) -> (),
	-- 0.18
	guard: (player: Player | number, share: number) -> boolean,
	-- 0.24: what every game draws them wearing in a slot ("head", "body",
	-- "legs", "feet" or "arm"); nil for nothing
	wear: (player: Player | number, slot: string, thing: string?) -> boolean,
	-- 0.19
	-- 0.47: a blow at a place for a player: hits every creature of another creation within `radius` as that player's own hit would, `power` read as a shot's. False if it couldn't be struck (no such player, too many blows)
	strike: (player: Player | number, at: Position, radius: number, power: number) -> boolean,
	shoot: (player: Player | number, opts: ShotOptions, landed: ((at: vector, block: string?, creature: number?, player: Player?) -> ())?) -> number?,
	aims: (item: string, on: boolean?) -> (),
	-- 0.21
	danger: () -> "peaceful" | "gentle" | "normal" | "hard",
	holiday: (name: string?) -> any, -- 0.54: with a name, whether it's that holiday's time of year; with none, the one on now, or nil
	rule: (name: "fire_spreads" | "mob_griefing" | "pvp" | "keep_inventory") -> boolean, -- 0.28: what the world allows (keep_inventory: 0.45)
	-- 0.29: for the item guide. 0.42: a recipe may have a `shape` (rows of up to 3 letters, a space for an empty square, with a `key` from letters to names), `cut` (takes exactly the named blocks, not any planks) and `hand` (fits the backpack's 2 by 2); a station's `block` makes it a crafting grid opened by using that block
	recipes: (station: string, list: { { give: string, n: number?, want: { [string]: number }?, note: string?, shape: { string }?, key: { [string]: string }?, cut: boolean?, hand: boolean? } }, options: { block: string? }?) -> (),
	-- 0.36: goals for the Goals screen: list them, then hand them out
	-- (0.44: at/spread put ground arrows on the goal, for story mode)
	goals: (list: { { id: string, title: string, text: string?, group: string?, after: string?, xp: number?, at: Position?, spread: number? } }) -> (),
	achieve: (player: Player, id: string) -> boolean,
	achieved: (player: Player, id: string) -> boolean,
	biome: (pos: Position) -> string, -- 0.30: the kind of land the seed makes there
	-- 0.33: "home" or "dusk" (the Long Dusk, past the wild)
	place: (pos: Position) -> "home" | "dusk",
	-- 0.33: sends a player there at once, through the dark, saying the place's name
	send: (player: Player | number, pos: Position, name: string?, opts: { facing: Position? }?) -> boolean, -- facing: 0.53
	-- 0.22
	reward: (player: Player | number, xp: number) -> number,
	xp: (player: Player | number) -> (number, number),
	spend_xp: (player: Player | number, xp: number) -> boolean,
	xp_for: (level: number) -> number,
	haste: (player: Player | number, share: number?) -> number,
	perk: (player: Player | number, name: string, level: number?) -> number,
	might: (player: Player | number, share: number?) -> number,
	charms: (player: Player | number, item: string) -> { string },
	charm: (player: Player | number, item: string, charms: { string }) -> boolean,
	-- 0.25: an item by name, the game's or one a creation made ([items.*]);
	-- nil for a block or nothing. And the names of every item creations made.
	item: (name: string) -> ItemInfo?,
	items: () -> { string },
}

-- world.item's table (0.25). The game's own items have only a name, a stack
-- and `by = "game"`; an item a creation made has its kind and what it wrote.
export type ItemInfo = {
	name: string,
	stack: number,
	by: string,
	kind: ("material" | "food" | "tool" | "weapon" | "armor")?,
	recipe: { [string]: number }?,
	-- 0.27: what a cooking pot cooks it from, and a card a cook carries to cook it
	cook: { [string]: number }?,
	card: string?,
	makes: number?,
	food: number?,
	says: string?,
	slot: ("head" | "body" | "legs" | "feet" | "arm")?,
	guard: number?,
	warm: boolean?,
	digs: { [string]: number }?,
	power: number?,
	-- 0.26: a relic's story
	relic: string?,
}

-- world.shoot's options (0.19), and the shot a creature's hit hears
export type ShotOptions = { aim: Position, look: ("arrow" | "stone" | "spear" | "ember" | "spores")?, speed: number?, drop: number?, power: number? }
-- self:throw's (0.21): `aim` the way to throw, or `at` a place to throw at
export type ThrowOptions = { aim: Position?, at: Position?, look: ("arrow" | "stone" | "spear" | "ember" | "spores")?, speed: number?, drop: number?, power: number? }
export type Shot = { id: number, look: string, power: number }

export type Score = { name: string, value: number }

export type Game = {
	score: (board: string, player: Player | number, value: number, opts: { lower: boolean? }?) -> (),
	-- 0.2: adds to a player's count on a board (1 when no amount is given)
	add: (board: string, player: Player | number, amount: number?) -> (),
	-- 0.2: where a mini game's round is, so a server sends players to a copy still filling one
	round: (phase: "waiting" | "starting" | "playing" | "ending" | "", opts: { max: number? }?) -> (),
	-- 0.3: a number each party of players here has (players who came together share it), or nil
	party: (player: Player | number) -> number?,
	-- 0.3: how many players of a party are still on their way, their seats kept for a short while
	coming: () -> number,
	board: (board: string, n: number?) -> { Score },
	links: () -> { string },
	send: (player: Player | number, link: string, note: string?) -> (),
}

export type Stored = nil | boolean | number | string | vector | { [any]: Stored }

export type Store = {
	get: (key: string) -> Stored,
	set: (key: string, value: Stored) -> (),
	keys: () -> { string },
	used: () -> number,
}

-- @potluck/saves 0.2: what a game keeps for each player, wherever and
-- whenever they play it, up to 64 KB each. Wait for `ready`: it's called once
-- for each player when their progress is here. `kept` is false when nothing
-- can be kept this time (they aren't signed in, or it couldn't be reached):
-- `set` still works, until they leave.
export type Saves = {
	ready: (fn: (player: Player, kept: boolean) -> ()) -> (),
	get: (player: Player | number, key: string) -> Stored,
	set: (player: Player | number, key: string, value: Stored) -> (),
	keys: (player: Player | number) -> { string },
	used: (player: Player | number) -> number,
	-- "official" with their account, "here" on the host's computer, "nowhere", or nil until it's ready
	kind: (player: Player | number) -> string?,
	-- 0.2: whole seconds since their progress was last kept, as it opened; nil for a player with nothing kept before
	away: (player: Player | number) -> number?,
}

-- @potluck/shop 0.1: what players have for good in your game, as
-- `[products.id]` in potluck.toml says: a pass that opens a part of it, or
-- a thing. You only offer: Potluck asks the player on a screen of its own.
export type Shop = {
	-- called for everything each player has: as they come in, when they get it, and again after a reload
	on: (fn: (player: Player, product: string) -> ()) -> (),
	owns: (player: Player | number, product: string) -> boolean,
	-- false when they have it, or you offered them something in the last 10 seconds
	offer: (player: Player | number, product: string) -> boolean,
	list: () -> { { id: string, name: string, kind: string, about: string } },
}

-- @potluck/command 0.1: commands from code, by your creation's own rights (as its functions have).
-- Scores and tags are a player's, or a made-up name's after a # ("#round").
export type Command = {
	-- answers [commands.name] in potluck.toml when it has no `run`. player is nil from a server's console.
	-- Return nothing, words for whoever typed it, or false and why it didn't work
	on: (name: string, fn: (player: Player, args: { [string]: any }) -> (...any)) -> (),
	-- runs a command on the next frame, then calls done; false when 64 of yours wait already
	run: (line: string, opts: { player: (Player | number)?, at: vector? }?, done: ((ok: boolean, count: number, why: string?) -> ())?) -> boolean,
	score: (who: Player | number | string, objective: string) -> number?,
	-- makes the objective if there's none; nil clears the score
	set_score: (who: Player | number | string, objective: string, n: number?) -> number?,
	add_score: (who: Player | number | string, objective: string, n: number) -> number,
	tagged: (who: Player | number | string, tag: string) -> boolean,
	tag: (who: Player | number | string, tag: string, on: boolean?) -> (),
	-- what /data storage keeps: all of it, or what's at a place in it ("doors.north", "rounds[0]")
	data: (name: string, place: string?) -> any,
	set_data: (name: string, place: string?, to: any) -> (),
}

export type Input = {
	on: (action: string, fn: (player: Player) -> ()) -> (),
	held: (action: string, player: Player | number) -> boolean,
	focus: (player: Player | number, on: boolean?) -> (),
	focused: (player: Player | number) -> boolean,
}

export type Question = {
	title: string?,
	text: string?,
	choices: { string }?,
	-- 0.5: a container: `slots` squares holding `things`, with the player's backpack beside
	-- it; `choices` are the names of what they could put in, and the answer is a number
	-- (10000 + square * 100 + n takes n out of a square, 20000 + choice * 100 + n puts n in)
	slots: number?,
	things: { { name: string, count: number, where: string? } }?,
	-- 0.6: a search: `things` are what was found with `where` ("Chest, 5 blocks east"), `choices` what they carry;
	-- answers are a container's, and 30000 puts away everything that has a home
	find: boolean?,
}

export type UI = {
	show: (player: Player | number | nil, id: string, text: string, opts: { at: ("right" | "left" | "bottom" | "center")? }?) -> (),
	hide: (player: Player | number | nil, id: string) -> (),
	-- 0.7: false takes the hotbar, health and backpack away, with what they carry in hand
	hotbar: (player: Player | number | nil, shown: boolean) -> (),
	map: (player: Player | number | nil, shown: boolean) -> (), -- 0.8: false takes the minimap and map away
	-- 0.2
	meter: (player: Player | number | nil, id: string, value: number?, opts: { color: string? }?) -> (),
	effect: (player: Player | number | nil, id: string, icon: string?, text: string?) -> (),
	-- 0.4: the hunger bar beside the hotbar: food and saturation, 0 to 20 each (two to a drumstick), nil takes it away
	food: (player: Player | number | nil, food: number?, saturation: number?) -> (),
	ask: (player: Player | number, question: Question, fn: (player: Player, choice: number?) -> ()) -> number,
	close: (player: Player | number) -> boolean,
}

export type SoundOptions = {
	at: (Position | Creature)?,
	volume: number?,
	pitch: number?,
	caption: string?,
}

-- `name` is one of the game's sounds, or one of the creation's own from
-- `[sounds.name]` in potluck.toml (0.2), which come first.
export type Sound = {
	play: (name: string, opts: SoundOptions?) -> boolean,
	play_for: (player: Player | number, name: string, opts: SoundOptions?) -> boolean,
	-- its own first, then the game's
	names: () -> { string },
}

-- In the main file, on the world's host.
export type Net = {
	send: (player: Player | number | nil, topic: string, value: Stored?) -> boolean,
	on: (topic: string, fn: (player: Player, value: Stored) -> ()) -> (),
}

-- In a client half (`client` in potluck.toml), on each player's own game.
-- 0.2: `look` is which way they look, `aim` the middle of the block they aim at.
export type Me = Player & { look: vector, aim: vector? }

export type ClientNet = {
	send: (topic: string, value: Stored?) -> boolean,
	on: (topic: string, fn: (value: Stored) -> ()) -> (),
	me: () -> Me,
}

-- In test.luau, while the creation's tests run (the dev bridge's test, potluck-server --test).
export type TestPlayerOptions = {
	at: Position?,
	survival: boolean?,
	carrying: { [string]: number }?,
	saved: ({ [string]: any } | boolean)?, -- 0.18
	away: number?, -- 0.19: seconds they've been away, for saves.away
}

export type Test = {
	case: (name: string, fn: () -> ()) -> (),
	check: (ok: any, message: string?) -> any,
	same: (got: any, want: any, message: string?) -> (),
	-- these hand over to the game: keep each on a line of its own
	wait: (seconds: number) -> (),
	player: (name: string?, opts: TestPlayerOptions?) -> Player,
	move: (player: Player, at: Position) -> Player,
	place: (player: Player, at: Position, block: string, facing: string?) -> boolean?,
	dig: (player: Player, at: Position) -> boolean,
	use_block: (player: Player, at: Position) -> (),
	use_item: (player: Player, aim: Position?) -> (),
	use: (player: Player, creature: Creature | number) -> (),
	hit: (player: Player, target: Creature | number | Player) -> (), -- 0.9: another player too
	ride: (player: Player, creature: Creature | number) -> (),
	get_off: (player: Player) -> (),
	press: (player: Player, action: string) -> (),
	release: (player: Player, action: string) -> (),
	answer: (player: Player, choice: number) -> (),
	sow: (player: Player, at: Position) -> (), -- 0.14: presses Place on a block with the seeds in hand
	hold: (player: Player, block: string?) -> (),
	from_half: (player: Player, topic: string, value: Stored?) -> (), -- 0.3
	danger: (level: "peaceful" | "gentle" | "normal" | "hard") -> (), -- 0.7: the world's, for this case
	holiday: (name: string) -> (), -- 0.18: makes it that holiday, for this case ("" for an ordinary day)
	rule: (name: "fire_spreads" | "mob_griefing" | "pvp" | "keep_inventory", on: boolean) -> (), -- 0.9: the world's, for this case
	daytime: (time: number) -> (), -- 0.8: 0 midnight, 0.25 sunrise, 0.5 noon, 0.75 sunset; it stays there
	sharing: (on: boolean) -> (), -- 0.16
	carrying: (player: Player | number) -> boolean, -- 0.17
	-- 0.11: a player types a command creations answer ("home"), heard as `command`
	command: (player: Player, name: string) -> (),
	-- 0.10: a player exerts themselves, as sprinting, jumping and fighting do
	exert: (player: Player, amount: number) -> (),
	-- 0.10: test players heal by themselves at the rate `world.healing` says (off unless a case asks)
	regen: (on: boolean) -> (),
	-- these only look
	kind: (name: string) -> any,
	-- 0.10: a player's absorption, and the hunger bar's food and saturation
	absorbed: (player: Player | number) -> number,
	food: (player: Player | number) -> (number?, number?),
	creature: (id: number | Creature) -> Creature?,
	health: (player: Player | number) -> number?,
	shown: (player: Player | number, id: string) -> string?,
	-- 0.18: what @potluck/stage has them see: camera, world, music, dress, moves and title, each nil when it's Potluck's own
	stage: (player: Player | number) -> { [string]: any },
	-- 0.18: what @potluck/saves keeps for them, by key, also once they've left
	saved: (player: Player | number) -> { [string]: any },
	-- 0.18: what @potluck/shop offered them since you last asked; saying yes to something; and what they have
	offered: (player: Player | number) -> string?,
	get: (player: Player | number, product: string) -> (),
	owns: (player: Player | number, product: string) -> boolean,
	-- 0.18: they go; test.player with the same name brings them back
	leave: (player: Player | number) -> (),
	asked: (player: Player | number) -> { title: string, text: string, choices: { string }, slots: number, things: { { name: string, count: number } } }?, -- 0.12: a container's slots and things
	-- 0.2
	heard: (name: string) -> number,
	-- 0.3: the last value sent to that player's client half on a topic, and how many times
	sent: (player: Player | number, topic: string) -> (Stored?, number),
}

-- @potluck/sky 0.1: the weather and the season, the same on every game in
-- the world. The game draws them and plays the rain and thunder.
export type WeatherKind = "clear" | "cloudy" | "rain" | "storm" | "snow" | "fog"
export type SeasonName = "spring" | "summer" | "autumn" | "winter"
export type Weather = {
	kind: WeatherKind,
	-- how heavy, 0 to 1
	strength: number,
	-- blocks a second along x and z (y is 0)
	wind: vector,
}
export type WeatherOptions = {
	-- 0 to 1: 0.6 when not said (0 for clear)
	strength: number?,
	-- blocks a second along x and z, up to 12; the wind stays as it was when not said
	wind: Position?,
	-- seconds it takes to come in, 0 to 120: 20 when not said
	over: number?,
}
export type RainbowOptions = {
	facing: number?,
	strength: number?,
}
export type Rainbow = {
	at: vector,
	facing: number,
	strength: number,
}
export type Sky = {
	weather: () -> Weather,
	-- kind is a WeatherKind
	set_weather: (kind: string, opts: WeatherOptions?) -> (),
	-- the season, and how far through it, 0 to 1
	season: () -> (SeasonName, number),
	-- name is a SeasonName
	set_season: (name: string, progress: number?) -> (),
	-- lightning there: a glow in the sky and thunder on every game, and
	-- `strike` for every creation; false when it's made too many (one a
	-- second, three at once)
	strike: (at: Position) -> boolean,
	on: (event: "strike", fn: (at: vector) -> ()) -> (),
	-- 0.2: a rainbow whose foot stands at `at`, arching along `facing` (a
	-- heading in radians) as strongly as `strength` says, 0 to 1 (1 if
	-- not said); nil takes it away
	set_rainbow: (at: Position?, opts: RainbowOptions?) -> (),
	rainbow: () -> Rainbow?,
}

export type Knob = { [number]: any, min: number?, max: number?, label: string?, order: number? }
export type Tweak = (spec: { [string]: Knob }) -> { [string]: any }


-- @potluck/power 0.1: loads other creations put on the Power creation's
-- grids. `consume` says a block at a place wants watts (class 1 lights, 2
-- farm, 3 machines, 4 heavy: the higher classes go without first), `got`
-- says how many it was given a moment ago, and `release` takes it away.
export type Power = {
	consume: (at: Position, watts: number, class: number?) -> (),
	release: (at: Position) -> (),
	got: (at: Position) -> number,
	loads: () -> { { at: vector, watts: number, class: number, by: string } },
	deliver: (at: Position, watts: number) -> (),
}

-- @potluck/portals 0.3: the worlds a server of several worlds leads to.
-- `list` is them as they stand (state is open, full, asleep, waking, down,
-- maintenance, mismatch or unknown; `here` is this world; `plaza` is a Lobby
-- the server made itself; `game` a mini game), and `send` takes a player there, checked by the
-- host as the Worlds menu is (false if there's no such player). Empty and
-- nil on a world that's alone.
export type PortalWorld = { id: string, name: string, about: string, state: string, players: number, max: number, mode: string, danger: string, all_ages: boolean, color: string, here: boolean, lobby: boolean, plaza: boolean, game: boolean }
export type Portals = {
	list: () -> { PortalWorld },
	send: (player: number, id: string) -> boolean,
	sign: (at: vector, lines: { string }) -> boolean,
	here: () -> string?,
}

-- @potluck/holo 0.1: gates and titles that hang in the world. Each has a
-- key of your own (kept under your creation's name); putting the same key
-- again changes it, `remove` takes it away. `at` is the middle of the
-- bottom of the opening or the title. A gate's `style` is "rift",
-- "glyph" or "voxel"; a title's also "graffiti".
export type HoloGate = { style: string?, at: vector, facing: string?, toward: vector?, width: number?, height: number?, color: string?, color2: string?, frame: boolean? }
export type HoloTitle = { style: string?, at: vector, text: string?, line2: string?, width: number?, color: string? }
export type Holo = {
	gate: (key: string, spec: HoloGate) -> boolean,
	title: (key: string, spec: HoloTitle) -> boolean,
	remove: (key: string) -> boolean,
	clear: () -> number,
	list: () -> { { key: string, kind: string } },
	sign: (at: vector, lines: { string }?) -> { string }?,
}

-- @potluck/arena 0.3: areas for mini games. In an area the host decides
-- what players may change: "all" nothing, "placed" (the default) only
-- what players put down since, "open" anything; `players` lets only
-- them change anything there, `breaks` names blocks anyone let in may
-- break (beds). The smallest area holding a block decides it. Every block
-- changed in an area is remembered, so `reset` puts it back; `keep`
-- forgets that after building. `mode` keeps a player in "survival",
-- "creative" or "spectator" (floating, unseen, changing nothing), nil for
-- the world's own. `confine` keeps a player inside a box (and stops them
-- pushing creatures about); nil lets them go. Players in an area hit
-- each other only for the creation that made it, unless it says
-- `pvp = true`, which lets the world's own fighting in.
export type ArenaArea = { min: Position, max: Position, rule: string?, players: { number }?, breaks: { string }?, pvp: boolean? }
export type Arena = {
	area: (key: string, spec: ArenaArea) -> boolean,
	remove: (key: string) -> boolean,
	reset: (key: string) -> number,
	keep: (key: string) -> (),
	placed: (at: Position) -> boolean,
	fill: (a: Position, b: Position, block: string) -> number,
	mode: (player: Player | number, mode: string?) -> boolean,
	confine: (player: Player | number, min: Position?, max: Position?) -> boolean,
}

-- @potluck/stage 0.1: what else a game makes its own. For every call,
-- player nil is everyone here now, and no table gives the thing back.
export type StageCamera = {
	view: "first" | "behind" | "shoulder" | "top" | "side" | "fixed",
	-- blocks from the player, 2 to 40
	distance: number?,
	-- how far over their feet it looks
	height: number?,
	-- the way a top or side view looks, in radians, as a creature's facing (0 is north)
	facing: number?,
	-- how steeply a top view looks down, 0.3 to 1.55
	tilt: number?,
	-- where a fixed camera stands, and what it looks at (the player when left out)
	at: Position?,
	look: Position?,
	-- a side view where players walk only along the picture
	lane: boolean?,
	-- seconds a change of view takes, 0.4 to 5
	blend: number?,
}
export type StageWorld = {
	sky: string?,
	horizon: string?,
	fog: string?,
	-- how far the fog lets anyone see, 16 to 520 blocks
	reach: number?,
	light: string?,
	-- cooler (-1) to warmer (1)
	warmth: number?,
	-- how rich the colors are, 0 to 2
	color: number?,
	-- darker (-1) to brighter (1)
	bright: number?,
	-- the time of day the sky shows, 0 to 1
	time: number?,
}
export type StageDress = { look: string?, top: string?, trim: string?, pants: string?, shoes: string?, hair: string? }
export type StageMoves = { speed: number?, jump: number?, gravity: number?, jumps: number?, fly: boolean? }
export type Stage = {
	camera: (player: Player | number | nil, camera: StageCamera?) -> (),
	world: (player: Player | number | nil, look: StageWorld?) -> (),
	dress: (player: Player | number | nil, clothes: StageDress?) -> (),
	moves: (player: Player | number | nil, moves: StageMoves?) -> (),
	-- one of its own [tunes]; "" is quiet, nil gives Potluck's music back
	music: (player: Player | number | nil, tune: string?, options: { parts: { string }?, volume: number? }?) -> (),
	title: (player: Player | number | nil, title: string, options: { line: string?, color: string?, seconds: number? }?) -> (),
	push: (player: Player | number, speed: Position) -> (),
}

-- @potluck/hud 0.1: a player's screen made the game's own. In the main file
-- `set` gives a value the pieces show (player nil is everyone), `part`
-- changes one of Potluck's own parts as [hud] does, and `open` shows a
-- screen the client half made; `closed` hears when a player closes it.
export type Hud = {
	set: (player: Player | number | nil, name: string, value: any, max: number?) -> (),
	part: (player: Player | number | nil, name: string, change: any) -> (),
	open: (player: Player | number, screen: string) -> (),
	close: (player: Player | number | nil) -> (),
	closed: (fn: (player: Player) -> ()) -> (),
}

-- In a client half: the pieces themselves. Sizes are for a screen 720 lines
-- tall and scale with it. A value is a number, words, or hud.bind("name").
export type HudBind = { bind: string, words: string? }
export type HudPiece = { kind: string, [string]: any }
export type HudMaker = (spec: any) -> HudPiece
export type ClientHud = {
	bind: (name: string, words: string?) -> HudBind,
	add: (name: string, piece: HudPiece) -> (),
	remove: (name: string) -> (),
	set: (name: string, value: any, max: number?) -> (),
	get: (name: string) -> any,
	part: (name: string, change: any) -> (),
	screen: (name: string, piece: any) -> (),
	open: (name: string) -> (),
	refresh: () -> (),
	close: () -> (),
	opened: () -> string?,
	closed: (fn: (name: string) -> ()) -> (),
	box: HudMaker,
	row: HudMaker,
	column: HudMaker,
	grid: HudMaker,
	text: HudMaker,
	picture: HudMaker,
	item: HudMaker,
	creature: HudMaker,
	bar: HudMaker,
	ring: HudMaker,
	orb: HudMaker,
	segments: HudMaker,
	timer: HudMaker,
	slots: HudMaker,
	map: HudMaker,
	button: HudMaker,
	space: HudMaker,
}

return {}

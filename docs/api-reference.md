# API quick reference

Every module of the creation API and every function in it, with its signature. A `?` marks what you may leave out. For what each does and examples, see [The creation API](../creations/AGENTS.md); for what stays working across versions, [the API's promise](api.md).

This page is made from `creations/types/potluck.d.luau` by `tools/api-reference.py`.

## The smallest creation

`potluck.toml`:

```toml
name = "Hello"
by = "You"
kind = "thing"
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.2"
```

`main.luau`:

```luau
local world = require("@potluck/world@0.2")
world.on("player_joined", function(player)
	world.say("Hello, " .. player.name)
end)
```

## Modules

| Module | Version | Functions |
|---|---|---|
| [`@potluck/world`](#world) | 0.54 | 75 |
| [`@potluck/tweak`](#tweak) | 0.1 | 1 |
| [`@potluck/game`](#game) | 0.3 | 8 |
| [`@potluck/store`](#store) | 0.1 | 4 |
| [`@potluck/input`](#input) | 0.1 | 4 |
| [`@potluck/ui`](#ui) | 0.8 | 9 |
| [`@potluck/sound`](#sound) | 0.3 | 3 |
| [`@potluck/net`](#net) | 0.2 | 2 |
| [`@potluck/test`](#test) | 0.18 | 44 |
| [`@potluck/sky`](#sky) | 0.2 | 8 |
| [`@potluck/power`](#power) | 0.1 | 5 |
| [`@potluck/portals`](#portals) | 0.3 | 4 |
| [`@potluck/holo`](#holo) | 0.2 | 6 |
| [`@potluck/arena`](#arena) | 0.3 | 8 |
| [`@potluck/hud`](#hud) | 0.1 | 5 |
| [`@potluck/stage`](#stage) | 0.1 | 7 |
| [`@potluck/saves`](#saves) | 0.1 | 6 |
| [`@potluck/shop`](#shop) | 0.1 | 4 |

## world

`local world = require("@potluck/world@0.54")`

```luau
world.creature: (def: CreatureDef) -> any
-- 0.50: a creature of a creation under `[uses]` in potluck.toml, as a fresh table to change and give to `world.creature`
world.borrow: (name: string, creature: string) -> CreatureDef
-- (0.49) the same as the creature's own hitch, unhitch and hitched, by id
world.hitch: (follower: number, leader: number, opts: { slack: number?, rigid: boolean? }?) -> (boolean, string?)
world.unhitch: (id: number) -> boolean
world.hitched: (id: number) -> (number?, number?)
-- 0.11: a Blockbench model (.bbmodel in the creation's folder) as a body, 16 pixels to a block times scale
world.model: (file: string, scale: number?) -> { Part }
world.block: (pos: Position) -> string
world.set_block: (pos: Position, name: string, facing: string?) -> boolean
-- 0.32: whether the door or trapdoor there is open (nil for anything else)
world.is_open: (pos: Position) -> boolean?
-- 0.32: opens or shuts a door (both halves) or trapdoor
world.set_open: (pos: Position, open: boolean) -> boolean
world.facing: (pos: Position) -> string?
world.top: (x: number, z: number) -> number
world.find_block: (pos: Position, radius: number, name: string) -> vector?
world.players: () -> { Player }
world.nearest_player: (pos: Position, radius: number?) -> Player?
world.spawn: (kind: any, pos: Position) -> number
world.creatures: (kind: any?) -> { number }
-- 0.54: its table, as its handlers have it
world.get_creature: (id: number) -> any?
world.spot: (name: string) -> vector?
world.say: (text: string) -> ()
world.time: () -> number
-- 0.51: the host is on the share screen
world.sharing: () -> boolean
-- 0.52: something in their hand, drawn from boxes
world.carry: (player: Player | number, body: { any }?) -> ()
world.random: (a: number?, b: number?) -> number
-- 0.2
world.after: (seconds: number, fn: () -> ()) -> number
world.every: (seconds: number, fn: () -> ()) -> number
world.cancel: (id: number) -> boolean
world.on: ((event: "player_joined" | "player_left", fn: (player: Player) -> ()) -> ())
-- 0.3
world.pockets: (player: Player | number) -> { [string]: number }?
world.has: (player: Player | number, block: string) -> number
world.take: (player: Player | number, block: string, n: number?) -> boolean
world.give: (player: Player | number, block: string, n: number?, options: { pockets: boolean? }?) -> number
-- 0.4
world.daytime: () -> number
-- 0.33: with a position in the Long Dusk, its standing sun's light there
world.daylight: (pos: Position?) -> number
world.find_light: (pos: Position, radius: number) -> vector?
world.hurt: (player: Player | number, amount: number, opts: { down_to: number?, guarded: boolean?, from: Position? }?) -> boolean
world.heal: (player: Player | number, amount: number) -> boolean
-- 0.6
world.healing: (player: Player | number, rate: number) -> boolean
-- 0.38: gold hearts that take hurts before health does: at least `points` (0 to 20, two to a heart, 0 takes them away) for `seconds` (1 to 600, 120 if not said)
world.absorb: (player: Player | number, points: number, seconds: number?) -> boolean
-- 0.38: a survival player's health as the host counts it (0 to 20), nil for none
world.health: (player: Player | number) -> number?
-- 0.39: whether this player may travel by themselves: false where the server turned teleporting off, unless they're an op
world.may_travel: (player: Player | number) -> boolean
-- 0.38: how much they've exerted since you last asked: sprinting, jumping and fighting
world.effort: (player: Player | number) -> number
-- 0.41: wear a player out as work of their own would (counts toward what `effort` says); at most a few points at once 0.41: breaks a block as the player would: it turns to air and gives what `world.drops` says to a survival player's pockets; false for air, water and blocks that never break
world.break_block: (player: Player | number, at: Position) -> boolean
world.exert: (player: Player | number, amount: number) -> ()
-- 0.43: fells a tree: the logs (positions of log blocks) leave the world and fall together as one trunk the way `side` points, then lie as logs where they land; whoever it falls on is hurt `hurt` once. False if nothing fell
world.fell: (at: Position, side: Position, logs: { Position }, hurt: number?) -> boolean
-- 0.8
world.held: (player: Player | number) -> string?
world.kind: (block: string) -> "soft" | "hard" | "wood" | "plant" | "glass" | "water" | "air"
world.digging: (block: string, speeds: { soft: number?, hard: number?, wood: number?, plant: number?, glass: number?, level: number? }?) -> ()
world.drops: (block: string, rule: { gives: (string | false)?, count: (number | { number })?, level: number? }?) -> ()
-- 0.18
world.guard: (player: Player | number, share: number) -> boolean
-- 0.24: what every game draws them wearing in a slot ("head", "body", "legs", "feet" or "arm"); nil for nothing
world.wear: (player: Player | number, slot: string, thing: string?) -> boolean
-- 0.19 0.47: a blow at a place for a player: hits every creature of another creation within `radius` as that player's own hit would, `power` read as a shot's. False if it couldn't be struck (no such player, too many blows)
world.strike: (player: Player | number, at: Position, radius: number, power: number) -> boolean
world.shoot: (player: Player | number, opts: ShotOptions, landed: ((at: vector, block: string?, creature: number?, player: Player?) -> ())?) -> number?
world.aims: (item: string, on: boolean?) -> ()
-- 0.21
world.danger: () -> "peaceful" | "gentle" | "normal" | "hard"
-- 0.54: with a name, whether it's that holiday's time of year; with none, the one on now, or nil
world.holiday: (name: string?) -> any
-- 0.28: what the world allows (keep_inventory: 0.45)
world.rule: (name: "fire_spreads" | "mob_griefing" | "pvp" | "keep_inventory") -> boolean
-- 0.29: for the item guide. 0.42: a recipe may have a `shape` (rows of up to 3 letters, a space for an empty square, with a `key` from letters to names), `cut` (takes exactly the named blocks, not any planks) and `hand` (fits the backpack's 2 by 2); a station's `block` makes it a crafting grid opened by using that block
world.recipes: (station: string, list: { { give: string, n: number?, want: { [string]: number }?, note: string?, shape: { string }?, key: { [string]: string }?, cut: boolean?, hand: boolean? } }, options: { block: string? }?) -> ()
-- 0.36: goals for the Goals screen: list them, then hand them out
world.goals: (list: { { id: string, title: string, text: string?, group: string?, after: string?, xp: number? } }) -> ()
world.achieve: (player: Player, id: string) -> boolean
world.achieved: (player: Player, id: string) -> boolean
-- 0.30: the kind of land the seed makes there
world.biome: (pos: Position) -> string
-- 0.33: "home" or "dusk" (the Long Dusk, past the wild)
world.place: (pos: Position) -> "home" | "dusk"
-- 0.33: sends a player there at once, through the dark, saying the place's name facing: 0.53
world.send: (player: Player | number, pos: Position, name: string?, opts: { facing: Position? }?) -> boolean
-- 0.22
world.reward: (player: Player | number, xp: number) -> number
world.xp: (player: Player | number) -> (number, number)
world.spend_xp: (player: Player | number, xp: number) -> boolean
world.xp_for: (level: number) -> number
world.haste: (player: Player | number, share: number?) -> number
world.perk: (player: Player | number, name: string, level: number?) -> number
world.might: (player: Player | number, share: number?) -> number
world.charms: (player: Player | number, item: string) -> { string }
world.charm: (player: Player | number, item: string, charms: { string }) -> boolean
-- 0.25: an item by name, the game's or one a creation made ([items.*]); nil for a block or nothing. And the names of every item creations made.
world.item: (name: string) -> ItemInfo?
world.items: () -> { string }
```

## tweak

`local tweak = require("@potluck/tweak@0.1")`

```luau
-- The module is itself the function.
tweak: (spec: { [string]: Knob }) -> { [string]: any }
```

## game

`local game = require("@potluck/game@0.3")`

```luau
game.score: (board: string, player: Player | number, value: number, opts: { lower: boolean? }?) -> ()
-- 0.2: adds to a player's count on a board (1 when no amount is given)
game.add: (board: string, player: Player | number, amount: number?) -> ()
-- 0.2: where a mini game's round is, so a server sends players to a copy still filling one
game.round: (phase: "waiting" | "starting" | "playing" | "ending" | "", opts: { max: number? }?) -> ()
-- 0.3: a number each party of players here has (players who came together share it), or nil
game.party: (player: Player | number) -> number?
-- 0.3: how many players of a party are still on their way, their seats kept for a short while
game.coming: () -> number
game.board: (board: string, n: number?) -> { Score }
game.links: () -> { string }
game.send: (player: Player | number, link: string, note: string?) -> ()
```

## store

`local store = require("@potluck/store@0.1")`

```luau
store.get: (key: string) -> Stored
store.set: (key: string, value: Stored) -> ()
store.keys: () -> { string }
store.used: () -> number
```

## input

`local input = require("@potluck/input@0.1")`

```luau
input.on: (action: string, fn: (player: Player) -> ()) -> ()
input.held: (action: string, player: Player | number) -> boolean
input.focus: (player: Player | number, on: boolean?) -> ()
input.focused: (player: Player | number) -> boolean
```

## ui

`local ui = require("@potluck/ui@0.8")`

```luau
ui.show: (player: Player | number | nil, id: string, text: string, opts: { at: ("right" | "left" | "bottom" | "center")? }?) -> ()
ui.hide: (player: Player | number | nil, id: string) -> ()
-- 0.7: false takes the hotbar, health and backpack away, with what they carry in hand
ui.hotbar: (player: Player | number | nil, shown: boolean) -> ()
-- 0.8: false takes the minimap and map away
ui.map: (player: Player | number | nil, shown: boolean) -> ()
-- 0.2
ui.meter: (player: Player | number | nil, id: string, value: number?, opts: { color: string? }?) -> ()
ui.effect: (player: Player | number | nil, id: string, icon: string?, text: string?) -> ()
-- 0.4: the hunger bar beside the hotbar: food and saturation, 0 to 20 each (two to a drumstick), nil takes it away
ui.food: (player: Player | number | nil, food: number?, saturation: number?) -> ()
ui.ask: (player: Player | number, question: Question, fn: (player: Player, choice: number?) -> ()) -> number
ui.close: (player: Player | number) -> boolean
```

## sound

`local sound = require("@potluck/sound@0.3")`

```luau
sound.play: (name: string, opts: SoundOptions?) -> boolean
sound.play_for: (player: Player | number, name: string, opts: SoundOptions?) -> boolean
-- its own first, then the game's
sound.names: () -> { string }
```

## net

`local net = require("@potluck/net@0.2")`

```luau
net.send: (player: Player | number | nil, topic: string, value: Stored?) -> boolean
net.on: (topic: string, fn: (player: Player, value: Stored) -> ()) -> ()
```

## test

`local test = require("@potluck/test@0.18")`

```luau
test.case: (name: string, fn: () -> ()) -> ()
test.check: (ok: any, message: string?) -> any
test.same: (got: any, want: any, message: string?) -> ()
-- these hand over to the game: keep each on a line of its own
test.wait: (seconds: number) -> ()
test.player: (name: string?, opts: TestPlayerOptions?) -> Player
test.move: (player: Player, at: Position) -> Player
test.place: (player: Player, at: Position, block: string, facing: string?) -> boolean?
test.dig: (player: Player, at: Position) -> boolean
test.use_block: (player: Player, at: Position) -> ()
test.use_item: (player: Player, aim: Position?) -> ()
test.use: (player: Player, creature: Creature | number) -> ()
-- 0.9: another player too
test.hit: (player: Player, target: Creature | number | Player) -> ()
test.ride: (player: Player, creature: Creature | number) -> ()
test.get_off: (player: Player) -> ()
test.press: (player: Player, action: string) -> ()
test.release: (player: Player, action: string) -> ()
test.answer: (player: Player, choice: number) -> ()
-- 0.14: presses Place on a block with the seeds in hand
test.sow: (player: Player, at: Position) -> ()
test.hold: (player: Player, block: string?) -> ()
-- 0.3
test.from_half: (player: Player, topic: string, value: Stored?) -> ()
-- 0.7: the world's, for this case
test.danger: (level: "peaceful" | "gentle" | "normal" | "hard") -> ()
-- 0.18: makes it that holiday, for this case ("" for an ordinary day)
test.holiday: (name: string) -> ()
-- 0.9: the world's, for this case
test.rule: (name: "fire_spreads" | "mob_griefing" | "pvp" | "keep_inventory", on: boolean) -> ()
-- 0.8: 0 midnight, 0.25 sunrise, 0.5 noon, 0.75 sunset; it stays there
test.daytime: (time: number) -> ()
-- 0.16
test.sharing: (on: boolean) -> ()
-- 0.17
test.carrying: (player: Player | number) -> boolean
-- 0.11: a player types a command creations answer ("home"), heard as `command`
test.command: (player: Player, name: string) -> ()
-- 0.10: a player exerts themselves, as sprinting, jumping and fighting do
test.exert: (player: Player, amount: number) -> ()
-- 0.10: test players heal by themselves at the rate `world.healing` says (off unless a case asks)
test.regen: (on: boolean) -> ()
-- these only look
test.kind: (name: string) -> any
-- 0.10: a player's absorption, and the hunger bar's food and saturation
test.absorbed: (player: Player | number) -> number
test.food: (player: Player | number) -> (number?, number?)
test.creature: (id: number | Creature) -> Creature?
test.health: (player: Player | number) -> number?
test.shown: (player: Player | number, id: string) -> string?
-- 0.18: what @potluck/stage has them see: camera, world, music, dress, moves and title, each nil when it's Potluck's own
test.stage: (player: Player | number) -> { [string]: any }
-- 0.18: what @potluck/saves keeps for them, by key, also once they've left
test.saved: (player: Player | number) -> { [string]: any }
-- 0.18: what @potluck/shop offered them since you last asked; saying yes to something; and what they have
test.offered: (player: Player | number) -> string?
test.get: (player: Player | number, product: string) -> ()
test.owns: (player: Player | number, product: string) -> boolean
-- 0.18: they go; test.player with the same name brings them back
test.leave: (player: Player | number) -> ()
-- 0.12: a container's slots and things
test.asked: (player: Player | number) -> { title: string, text: string, choices: { string }, slots: number, things: { { name: string, count: number } } }?
-- 0.2
test.heard: (name: string) -> number
-- 0.3: the last value sent to that player's client half on a topic, and how many times
test.sent: (player: Player | number, topic: string) -> (Stored?, number)
```

## sky

`local sky = require("@potluck/sky@0.2")`

```luau
sky.weather: () -> Weather
-- kind is a WeatherKind
sky.set_weather: (kind: string, opts: WeatherOptions?) -> ()
-- the season, and how far through it, 0 to 1
sky.season: () -> (SeasonName, number)
-- name is a SeasonName
sky.set_season: (name: string, progress: number?) -> ()
-- lightning there: a glow in the sky and thunder on every game, and `strike` for every creation; false when it's made too many (one a second, three at once)
sky.strike: (at: Position) -> boolean
sky.on: (event: "strike", fn: (at: vector) -> ()) -> ()
-- 0.2: a rainbow whose foot stands at `at`, arching along `facing` (a heading in radians) as strongly as `strength` says, 0 to 1 (1 if not said); nil takes it away
sky.set_rainbow: (at: Position?, opts: RainbowOptions?) -> ()
sky.rainbow: () -> Rainbow?
```

## power

`local power = require("@potluck/power@0.1")`

```luau
power.consume: (at: Position, watts: number, class: number?) -> ()
power.release: (at: Position) -> ()
power.got: (at: Position) -> number
power.loads: () -> { { at: vector, watts: number, class: number, by: string } }
power.deliver: (at: Position, watts: number) -> ()
```

## portals

`local portals = require("@potluck/portals@0.3")`

```luau
portals.list: () -> { PortalWorld }
portals.send: (player: number, id: string) -> boolean
portals.sign: (at: vector, lines: { string }) -> boolean
portals.here: () -> string?
```

## holo

`local holo = require("@potluck/holo@0.2")`

```luau
holo.gate: (key: string, spec: HoloGate) -> boolean
holo.title: (key: string, spec: HoloTitle) -> boolean
holo.remove: (key: string) -> boolean
holo.clear: () -> number
holo.list: () -> { { key: string, kind: string } }
holo.sign: (at: vector, lines: { string }?) -> { string }?
```

## arena

`local arena = require("@potluck/arena@0.3")`

```luau
arena.area: (key: string, spec: ArenaArea) -> boolean
arena.remove: (key: string) -> boolean
arena.reset: (key: string) -> number
arena.keep: (key: string) -> ()
arena.placed: (at: Position) -> boolean
arena.fill: (a: Position, b: Position, block: string) -> number
arena.mode: (player: Player | number, mode: string?) -> boolean
arena.confine: (player: Player | number, min: Position?, max: Position?) -> boolean
```

## hud

`local hud = require("@potluck/hud@0.1")`

```luau
hud.set: (player: Player | number | nil, name: string, value: any, max: number?) -> ()
hud.part: (player: Player | number | nil, name: string, change: any) -> ()
hud.open: (player: Player | number, screen: string) -> ()
hud.close: (player: Player | number | nil) -> ()
hud.closed: (fn: (player: Player) -> ()) -> ()
```

## stage

`local stage = require("@potluck/stage@0.1")`

```luau
stage.camera: (player: Player | number | nil, camera: StageCamera?) -> ()
stage.world: (player: Player | number | nil, look: StageWorld?) -> ()
stage.dress: (player: Player | number | nil, clothes: StageDress?) -> ()
stage.moves: (player: Player | number | nil, moves: StageMoves?) -> ()
-- one of its own [tunes]; "" is quiet, nil gives Potluck's music back
stage.music: (player: Player | number | nil, tune: string?, options: { parts: { string }?, volume: number? }?) -> ()
stage.title: (player: Player | number | nil, title: string, options: { line: string?, color: string?, seconds: number? }?) -> ()
stage.push: (player: Player | number, speed: Position) -> ()
```

## saves

`local saves = require("@potluck/saves@0.1")`

```luau
saves.ready: (fn: (player: Player, kept: boolean) -> ()) -> ()
saves.get: (player: Player | number, key: string) -> Stored
saves.set: (player: Player | number, key: string, value: Stored) -> ()
saves.keys: (player: Player | number) -> { string }
saves.used: (player: Player | number) -> number
-- "official" with their account, "here" on the host's computer, "nowhere", or nil until it's ready
saves.kind: (player: Player | number) -> string?
```

## shop

`local shop = require("@potluck/shop@0.1")`

```luau
-- called for everything each player has: as they come in, when they get it, and again after a reload
shop.on: (fn: (player: Player, product: string) -> ()) -> ()
shop.owns: (player: Player | number, product: string) -> boolean
-- false when they have it, or you offered them something in the last 10 seconds
shop.offer: (player: Player | number, product: string) -> boolean
shop.list: () -> { { id: string, name: string, kind: string, about: string } }
```

## A creature

What a creature's handlers get as `self`, and what `test.creature` returns. Call the methods with a colon: `self:say("Hi")`.

```luau
creature.id: number
creature.kind: string
creature.position: vector
-- (0.47) a unit vector the way it faces
creature.facing: vector
creature.rider: Player?
creature.walk_to: (self: Creature, pos: Position, speed: number?) -> ()
creature.wander: (self: Creature, speed: number?) -> ()
creature.stop: (self: Creature) -> ()
creature.hop: (self: Creature, power: number?) -> ()
creature.face: (self: Creature, pos: Position) -> ()
-- (0.48) shows an attack for `seconds` (0.8): "dive", "claw", "breathe" (fire from its mouth, at `at` if given) or "slam"
creature.animate: (self: Creature, name: string, seconds: number?, at: Position?) -> ()
-- (0.49) hitches this behind `other` (a creature of this creation whose kind has a `hitch.back`; this kind needs `hitch.front`): true, or false and why. `slack` is spare line before it pulls (0.6), `rigid` holds the two points together
creature.hitch: (self: Creature, other: Creature | number, opts: { slack: number?, rigid: boolean? }?) -> (boolean, string?)
creature.unhitch: (self: Creature) -> boolean
-- (0.49) what pulls it and what's hitched behind it
creature.hitched: (self: Creature) -> (number?, number?)
creature.say: (self: Creature, text: string) -> ()
creature.distance_to: (self: Creature, pos: Position) -> number
creature.throw_rider: (self: Creature, force: number?) -> boolean
-- 0.21: something thrown from about its eyes, which hits players
creature.throw: (self: Creature, opts: ThrowOptions, landed: ((at: vector, block: string?, creature: number?, player: Player?) -> ())?) -> number?
creature.remove: (self: Creature) -> ()
creature.on_ground: (self: Creature) -> boolean
creature.climb: (self: Creature, speed: number) -> boolean
-- 0.23: along a path of points, gently; and how far is left, how fast it's going and how many points are left
creature.follow: (self: Creature, points: { Position }?, speed: number?, more: boolean?) -> ()
creature.following: (self: Creature) -> (number, number, number)
creature.become: (self: Creature, kind: any) -> ()
```

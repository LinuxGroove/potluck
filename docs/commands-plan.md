# Commands: a plan

**Status:** plan for review, nothing built (2026-12-24). Ken's first review is worked in, and his answers are in section 14. Kaden's ask, for Drew (Andrew) and Ken to review. Section 14 has the decisions we need from you.

Potluck already has about 25 slash commands. This plan turns them into a full command system in Minecraft's style: one command tree that parses, completes and hides what you may not run; selectors such as `@a[distance=..10]`; `/execute`; scoreboards, tags and stored data; functions, tick hooks and events; four tiers of permission; and a record of every command, which staff can search and undo from.

## 1. The short version

| # | Question | Proposal |
|---|---|---|
| 1 | How is a command read? | One **command tree**. Parsing, errors, Tab, `/help` and permissions all come from it |
| 2 | Who may run what? | Four tiers: **player, world operator, creation developer, Potluck developer**. Operator and creation developer are side by side, each held to a scope, not steps on one ladder |
| 3 | Who checks? | The **host** only. A player's game is never trusted to say who it is or what it may do |
| 4 | What does a command act on? | **Selectors**, narrowed to the runner's scope before any filter |
| 5 | Where is it recorded? | A **command log** kept with each world, written before the command runs, with a copy on the market for our servers |
| 6 | Can it be put back? | `/undo` for anything that changes blocks, items, creatures, scores, tags, data, rules or modes. **No command that can destroy something ships before its undo works** |
| 7 | How do makers use it? | Function files, **commands of their own** for a creation, game or world (no code needed), and a new `@potluck/command` module. Luau stays the scripting layer |

## 2. What we have today

Commands live in `commands.rs` (what they are) and `chat.rs` (carrying them out).

- `parse` splits off the first word and hands the rest to each command as plain text. A mistake gets the command's whole usage line, not the word that was wrong.
- The commands are listed in several places kept in step by hand: `parse`, `HELP`, `OPS`, `COMMANDS`, `OP_COMMANDS` and `candidates`. They've already drifted: `/send` works for ops but Tab doesn't offer it, and `/ai` works but isn't in an op's `/help`.
- Some commands run on the player's own game (`local`: `/help`, `/fly`, `/gamemode`, `/tp X Y Z`), the rest on the host (`host`). The host never hears about the first kind.
- There is one permission, **op**: the host's own player, a server's `ops` by market handle, anyone an op makes one until they leave, and the fleet console. Any op can make another.
- **Ops' commands aren't recorded.** `chat/` on a server keeps chat lines, private ones included, but not `/give`, `/op`, `/time` and the rest.
- Creations hear a few commands (`home`, `find`, `heal`, `feed`) through `world.on("command")`, and can't add their own.

Things worth reusing: the host already decides every block and pocket change; `Voxels::place` already returns what each block was; mini game areas already keep a journal that puts a map back (`arena.rs`); market passes already prove who a player is; and hot reload already saves a creature's Luau fields as JSON.

## 3. How a command runs

```text
chat, console, function, event, Luau
        |
  1  parse against the tree        -> error at a node
  2  check permission and scope    -> error: hidden or refused
  3  write the log entry (started)
  4  build the context, find the targets
  5  run once for each target, noting what each change replaced
  6  finish the log entry (result, count, undo data)
  7  answer whoever ran it
```

Everything goes through this one path on the host, including a player alone (their game is the host) and commands that run on the player's own game today. Those become a request to the host, which answers with what to do (as `Msg::Found` does for `/tp NAME`).

The tree, the parser and the selector grammar go in a new crate, `crates/commands` (`potluck-commands`), with no Bevy in it. The market can then check creations' function files with the same code, as it does with `potluck-hud`.

## 4. Parsing

### The tree

Each node is a **literal** (`set`) or a **typed argument** (`<count: whole number 1..999>`). A node may carry a permission, a handler that runs when the line ends there, and a redirect to another node (`/tell` to `/msg`, and `/execute ... run` back to the root).

```rust
literal("give").needs(Gate::World).undoable()
    .then(arg("targets", Players)
        .then(arg("item", Item)
            .runs(give)
            .then(arg("count", Whole(1..=999)).runs(give))))
```

| Type | Examples | Notes |
|---|---|---|
| `Whole`, `Number`, `Bool`, `Word`, `Text` | `5`, `0.5`, `true`, `red`, `the rest` | With ranges. `Text` takes the rest of the line |
| `Range` | `5`, `..10`, `3..` | For distance and scores |
| `Player`, `Players`, `Entity`, `Entities` | `Kaden`, `@p`, `@e[type=woolly]` | The type says whether many are allowed |
| `Position`, `Rotation` | `10 64 -3`, `~ ~1 ~`, `^ ^ ^5` | `~` from where the command runs, `^` along the way it faces |
| `Block`, `Item`, `Creature` | `oak_planks`, `bedwars:bed` | Ours by name, a creation's as `creation:name` |
| `Time`, `Mode`, `Rule`, `Creation`, `World` | `5s`, `survival`, `pvp` | Offered from what's really there |
| `Objective`, `Tag`, `Path`, `Data`, `Function` | `kills`, `boss.health`, `{level: 3}` | Section 7 |

Names with spaces keep working. Player names match the longest name here, as `named` does now, or can be put in quotes. Items accept `iron_pickaxe`, `"Iron pickaxe"`, and the unquoted `Iron pickaxe` people type today.

### Errors

A failed line says where it stopped, what it expected and what it got:

```text
/give Kaden iron_pickaxe lots
                         ^^^^ count: expected a whole number from 1 to 999, got "lots"
```

Behind that is a structure, so the chat box, the console and Luau can each show it their own way:

```rust
struct Failure { node: Vec<String>, at: Range<usize>, expected: Vec<Expected>, got: String, why: Why }
```

If a line fails on several branches, the one that got furthest wins. When two got equally far, both expectations are listed.

### Tab and suggestions

The same tree says what can come next. The host sends each player **only the part of the tree they may run** when they join and whenever their permissions change, so literals and simple values complete at once on their own game. Changing lists (players, objectives, tags, functions) are asked of the host. Suggestions show in the list the chat box already has, which works on a controller and with the on-screen keyboard. The host parses the line again when it arrives.

The tree also changes while people play: a creation starts, stops or reloads with different commands. So **each version of the tree has a number**. When it changes, the host sends each player the branches that are different for them, with the new number, and `Msg::Command` says which number the line was typed against. The host always parses against the tree it has now. If a line from an older tree fails, the answer is `The commands here just changed. Try again.` and the new branches come with it. These messages are part of the same `PROTOCOL` bump as `Msg::Command` below.

### Hidden commands

A command you may not run isn't suggested, isn't in `/help`, and gives the same error as a word that doesn't exist. The log still records the attempt with its real reason.

### Length and flooding

Chat lines are cut at 160 letters, too short for `/execute`. Commands get their own message (`Msg::Command`, a `PROTOCOL` bump) with room for 1,024 letters, and their own rate limit. Today's chat limit stays for `/msg` and `/r`.

## 5. Permissions

### Four tiers

| Tier | Who | Scope | How the host knows |
|---|---|---|---|
| **Player** | Everyone | Themselves | Nothing to prove |
| **World operator** | A world's host, a server's `ops`, a world's own `ops` | That world | It's their world, or their market handle is on the list |
| **Creation developer** | Whoever owns a creation, game or world on the market | What belongs to that creation | The market's signed word (below) |
| **Potluck developer** | The LinuxGroove team | Everything, everywhere | The market's signed word |

A grant is a tier and a scope together. Being an operator in one world means nothing in the next, and owning one creation gives nothing over another. Someone can hold several grants, and a command runs under the narrowest one that allows it, which the log records.

```rust
enum Grant { World(WorldId), Creation(Code), Staff }
```

### Regular players

They keep what they have now and get nothing gated: `/help`, `/msg`, `/r`, `/p`, `/home`, `/find`, `/lobby`, `/worlds`, `/world`, and their own `/fly`, `/gamemode` and `/tp` only where the menus already allow the same thing. Selectors are gated too: a player names people by name, because `@e` or `@a[distance=..20]` would tell them who is hiding nearby.

### World operators

Everything that acts on their world, and nothing that reaches out of it. `cheats = false` keeps its meaning: operators' game-changing commands are off, though `/log`, `/undo`, `/kick` and `/ban` still work.

**Commands don't see more than the runner would.** A listed server hides its ores even from ops (`hide_ores`), and a command that reads blocks would undo that: `/execute if block`, `/data get block`, `/clone` and `/fill ... replace` could all be used to scan for ore. So for everyone but staff, a hidden ore reads as the rock it's shown as, by the same rule as a guest's own view (`Voxels::seen_ores`). That covers conditions, counts, filters, copies, error messages, `/log` and what `/undo` previews, and functions too. The undo data keeps the real block, so an undo still puts the ore back.

Today any op can make another. We suggest that only the world's **owner** (its host, or whoever runs the server) and Potluck developers can use `/op` and `/deop`, so one bad op can't make more. That changes how it works now, so it's question 1.

### Creation developers

They act on **what belongs to their creation**, wherever it runs:

- creatures, blocks, items and functions the creation makes, and its knobs
- blocks inside its own areas (`@potluck/arena`)
- players **while they're in its areas or its game**, and only to give or take the creation's own items, move them within the area, or set the creation's own scores and tags
- the creation's own scoreboards, tags and stored data

The scope is applied to a selector's candidates **before** its filters. For a creation developer `@e` means "every entity of my creation", so no filter can widen it.

In a world the developer hosts themselves they're also its operator, so they have everything there. Where someone else runs the world, its owner can switch this tier off (`creation_developers = false`). A creation's code can already do all of this in that world, so the tier adds no new power over it, only a way to use it by hand.

**Built so far:** `/summon`, `/kill` for creatures, `/give`, `/clear` of a thing, `/setblock`, `/fill`, `/clone`, `/undo` (never with `force`), `/tellraw`, `/title`, `/playsound`, `/scoreboard`, `/tag`, `/team` and `/data`. The market is asked as someone joins (`/api/pass/owns`), about every creation the world has with a code, so one added while they're there counts from their next visit. Someone who came through a portal on a ticket alone has no pass to ask with, so they get this only where they joined straight. A younger player gets it only in worlds of their own. `/undo` reaches only their own commands, and only while all of what one did is still their creation's. A creation's own things can be given without limit, in survival too, so a world where that would spoil the balance can turn it off (`creation_developers`); all of it is logged and can be undone. Whoever runs the world is told once a visit when someone has commands there this way. What they do is in the log as "the maker of a creation here". Still to come: `/tp`, `/execute`, `/log` and `/say` within their creation, and its knobs.

**Fair play:** once a gated command from any tier touches a round or a player in it, that round no longer counts for market boards, and the log says why. (Built, in `commands/fair.rs`: it goes by what a command changed, its undo too. That's what a player in the game's area has, can do or where they are, the blocks and creatures in the area, the creation's own scores and data, its functions and commands, and the world's rules. Someone watching doesn't count. What's changed while a round waits counts for the one that comes of it. The boards take nothing more from that round, in the world and on the market alike, everyone in it is told once, and the next round counts again.) No command reads or changes `@potluck/saves` or `@potluck/shop`.

### Potluck developers

All commands in every domain, including worlds with cheats off. Because this is the most powerful tier, three safeguards:

1. **It's off until asked for.** `/staff on REASON` turns it on for 30 minutes in this world. Until then a developer plays as whoever else they are there. The reason goes in the log.
2. **It comes only from the market.** Never from a name, a config file, `/op` or another player.
3. **It's always logged**, and in someone else's world its owner sees those entries too.

**What it takes to work:** a world the market can name on a pass, which is any with an `address` in `server.toml` and any shared from home. A world with neither can't tell a pass meant for it from one a stranger's server was given and passed on, so it takes none. Staff entries are kept 90 days like the rest in the world itself, and a year in the market's copy of the worlds on LinuxGroove's servers.

One limit we can't remove: a server or a game somebody has changed can ignore us. The tier is a promise about unmodified Potluck, and on LinuxGroove's own servers it always holds.

### Proving who someone is

`by` in `potluck.toml` is only text the maker typed, and a player's name proves nothing, so neither can grant anything. The market's **pass** already carries a signed handle, tied to one server and good for 300 seconds. We'd add two things:

| What | Meaning |
|---|---|
| `staff`, a field in a pass asked for with `staff: true` | This account is a Potluck developer. Ordinary passes leave it out, so the servers they join don't hear it |
| A call the host makes to the market with a player's pass | Which of the creations running here this account owns. Asked once as they join, and again for a creation that starts later |

Asking keeps the pass the same size however many creations a world runs. **A pass without `staff`, or a market that doesn't know the call, means no grants**, so older builds and a newer market (or the other way round) keep working together.

Passes are checked on joining only, so a long session would outlive a removed grant. A developer's game therefore sends the host a fresh pass with `/staff on`, and another every 15 minutes while it's on. The host ends their powers when a pass no longer says `staff`, or when none has come for 20 minutes. **If the market can't be reached, those grants lapse and world operators carry on as normal.**

The pass is one of the shared promises in `docs/market-api.md`. The field and the call are written there in the same pull request that changes the game, with a matching change in the private market repository.

On a home world with no market, `name:Ken` entries still work for operators, with the warning they have today.

### Younger players

These rules hold for every tier, because they protect people rather than gate powers. They send and get private messages only with their friends, whoever's op, owner or staff: their own game knows its friends from the market and tells the host which of the players here those are (`pals.rs`). Anyone else chooses who may `/msg` them: anyone, friends or their party. Phone numbers and addresses are starred out of everyone's words. Teleporting has no rule of its own for them (Kaden, 2026-12-30). They chat in their own words, but a line of theirs that the filter flags isn't sent, by `/msg` too (Kaden, 2026-12-31), from the start and not once a parent says so (Kaden, 2027-01-02), and they can't use `/say` (which speaks as the server), `/title` or `/tellraw`, or give a reason. Text sent by `/say`, `/title` or `/tellraw` goes through the chat filter, and only the world's host may send a younger player a `/title`, a `/tellraw` or a reason for a `/kick` or `/ban`. `/staff on` doesn't lift this in the game.

## 6. Selectors and context

### Selectors

A selector is a question, not a list of names. A base picks the candidates, filters narrow them, and the command runs once for each result. So `/give @a bread` and `/give @p bread` are one command with different queries.

| Base | Means |
|---|---|
| `@s` | Whoever is running it |
| `@p`, `@n` | Nearest player, nearest entity |
| `@a` | Every player |
| `@r` | A random player |
| `@e` | Every entity: players and creatures |

| Filter | Example |
|---|---|
| `distance`, `x`, `y`, `z`, `dx`, `dy`, `dz` | `distance=..10` |
| `type` | `type=woolly`, `type=!player` |
| `name` | `name="Ken V"` |
| `tag` | `tag=boss`, `tag=!done` |
| `scores` | `scores={kills=5..}` |
| `team` | `team=red` |
| `gamemode`, `level` | `gamemode=survival`, `level=10..` |
| `data` (Minecraft's `nbt`, also accepted) | `data={sheared:true}` |
| `creation` (ours) | `creation=bedwars` |
| `sort`, `limit` | `sort=nearest,limit=3` |

Order: scope, base, cheap filters, scores and tags, `data` last (the slowest), then sort and limit. A selector sees only what's loaded. Finding nobody is a failure with a count of 0, and whoever typed it hears "That finds nobody here."; a function carries on past it as past any other failure. Hidden watchers (`Remote.watch`) and incognito players are left out for everyone but operators and staff.

### Context

```rust
struct Context {
    executor: Option<Entity>,      // who it runs as: @s
    grant: Grant,                  // whose permission: never changed by /execute
    at: Vec3, facing: (f32, f32),  // where, and which way
    place: Place,                  // home or the Long Dusk
    anchor: Anchor,                // feet or eyes
    root: LogId,                   // the log entry it belongs to
    budget: Budget,                // what's left of this trigger's limit
}
```

`/execute` takes a context and a command, and rebuilds the context a step at a time:

```text
/execute as @a at @s if block ~ ~-1 ~ gold_block run give @s bread
/execute in dusk positioned 20600 70 0 run summon woolly
/execute store result score @s wealth run clear @s coin 0
```

| Part | Does |
|---|---|
| `as`, `at` | Changes who it runs as; where and which way it runs |
| `positioned`, `rotated`, `facing`, `anchored`, `align` | Changes one part of the place |
| `if`, `unless` | `block`, `blocks`, `entity`, `score`, `data`, `function` |
| `store result`, `store success` | Keeps the answer in a score or in data |
| `run` | The command |

**`as` changes who a command acts as, never whose permission it uses.** `/execute as @a run op @s` checks the person who typed it.

The host knows which way a player is turned but not how far they look up or down, so `Msg::Command` also carries that, for whoever typed it. Everyone else counts as looking level.

**What came out of building it:**

- There's no `in`. Home and the Long Dusk share one set of coordinates, so `positioned 20600 70 0` is there already. Other worlds on a server are other programs, so `/execute` can't reach them.
- `^` works next to `~`: blocks left, up and ahead of the way you're turned. Without it `rotated`, `facing` and `anchored` would change nothing yet.
- `/msg`, `/r` and `/p` can't go inside another command, so nobody writes in someone else's name and no private words end up in the log.
- `@e`, `@n`, `type` and running as a creature came with `/summon` and `/kill`. Creatures have no name, mode or level, so those filters leave them out. Commands about players (`/give`, `/tp`) take only a selector that can't find a creature. The creature someone incognito rides hides its place as they do. `if blocks` with `/clone`, and `if score`, `if data`, `if function` and `store` with what they read in phases 4 and 5.
- Nothing is tested or looked for from where someone incognito is, or by the way they look, but by the world's host: `if` would say where they are as surely as `/tp`.
- One line comes to 1,000 commands at most, until functions bring budgets.

## 7. State

Four kinds, kept apart because each costs something different.

| Kind | For | Looks like | Kept | Cost |
|---|---|---|---|---|
| **Scoreboards** | Numbers | A whole number per holder per objective | With the world | Very cheap, can be read every tick |
| **Tags** | Flags | Short labels on an entity | With the entity | Very cheap |
| **Data** | Anything richer | A typed tree: whole numbers, decimals, booleans, text, lists, maps | With the world | Slower: size limits, and saved whole |
| **World state** | Blocks, creatures, rules, time | What the game already has | As now | The world itself |

**Scoreboards.** `/scoreboard objectives add|remove|list|setdisplay` and `/scoreboard players set|add|remove|get|reset|operation`. A holder is an entity or a made-up name starting with `#`. Operations are `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `<` (min), `>` (max) and `><` (swap); `execute if score` compares. Objectives can count by themselves: `deaths`, `player_kills`, `level`, `trigger`. These are separate from `game.score` boards, which hold players' bests and go to the market. A scoreboard never does.

**Teams.** `/team add|join|leave|list`, with a color. Potluck has no shared idea of teams yet (mini games keep their own), so the `team=` filter needs this.

**Data.** `/data get|merge|modify|remove` on `entity`, `block` or `storage creation:name`. The engine's own fields (position, health, kind) can be read. Only a listed few can be written, and pockets are changed only through `/give` and `/clear`, so the host's checks on what survival players carry still hold. Limits to start: 64 KB for each storage name, 4 KB for each entity or block, 16 levels deep.

**Two things here work differently from Minecraft:**

- **Creatures aren't saved.** A world's creatures come back from their creations each time, with new ids, so a tag on a wild creature goes when it does. Creatures made with `/summon` are kept by the command system. A creation that keeps its own (ponies, boats) can name each one through the new module so its tags and scores return with it.
- **Some block contents belong to creations.** What's in a chest is kept by the Storage creation in Luau, not by the engine. `/data get block` reads signs, pots, frames and shelves at first, and a creation can offer its own blocks' data through the module.

Players are kept by market account where they have one, else by name, as pockets are today.

Everything is saved in `commands.json` beside `store.json`, and goes into kept worlds, server saves and fleet backups. Shared worlds carry objectives, data and functions, but no players' scores and no log.

**What came out of building scores, tags, teams and data:**

- They're kept with the world in its store, by a player's name, so they outlast a visit. So whoever comes by that name next has them: fine while only ops read them, but nothing may let someone in, or give them rights, by a score, tag or team until they're kept by market account. A summoned creature keeps its own for as long as it's there, and what's kept for creatures that are gone is let go within half a minute, so it never fills the world's limit. Any other creature is a new one when the world starts again, so its own go then. A world shared on the market leaves out what's about players.
- `if score` compares two scores or takes `matches` and a range. A score nobody set is in no range, so `unless` passes.
- An undo brings back an objective or a team with everything that was in it. What's changed since stays, as with blocks.
- A name chat's filter would hide can't be made, since other ops read these in lists.
- A world keeps 64 objectives, 64 teams and 10,000 scores, tags and members in all.
- `/data` is `get`, `merge`, `modify` (`set`, `append`, `prepend`, `merge`, by a `value` or `from` elsewhere), `remove` and `list`, with values as JSON, and `if data` in `/execute`. What's kept on a player or a creature is under `data`; their name, kind, place, mode, level, tags, team and scores, and a sign's lines or a shelf's things, can only be read. Health and a creation's own fields can't be yet.
- A world keeps 256 KB of data in all. A shared world carries what's stored under names, not what's on players.
- Where someone incognito is isn't in what `/data get` says of them, or of what they ride, but for the world's host. Words go through chat's filter on the way in, and a younger player can keep single words but no sentences, since other ops read this.
- An undo of `/data` puts back only the place that command changed, so what others changed beside it stays.
- Objectives count `deaths` (falls in survival), `player_kills` (a fall within 10 seconds of another player's hit, where they can hurt each other; in a mini game's area only that game's objectives count it) and `level`. They start at nothing and count from when they're made. Nothing else may set a `level` one. `trigger` needs no kind of its own: `enable` works on any.
- `/execute store result|success score HOLDER OBJECTIVE` goes before `if` or `run`. A command that finds nobody, isn't allowed or doesn't work stores 0. A line that comes to several commands adds them up. What `/fill`, `/clone`, `/undo` and functions come to is known only later, so `store result` refuses them. It stores in scores only, not in `/data`.
- Tab offers the objectives, teams, tags, stored names, made-up holders and functions there are, to ops in a world this game hosts. In someone else's world an op types them whole, since only the host's game knows them.
- `/scoreboard objectives setdisplay sidebar OBJECTIVE` shows the ten highest scores at the side of everyone's screen, of players who are here and of made-up names (without the `#`, and with spaces for `_`); leaving the objective out takes them off. Creatures' scores aren't shown. What a creation shows, only the players in its areas see, and only the scores of players there. Streamer mode covers the names.
- A team can have a color (`/team add reds red`, `/team color reds blue`): mint, gold, red, violet, blue, pink, green or white, the waypoints' colors, which read well on the dark behind a name. It's the color of the name over each player in it, while names show. A creation's team colors count only in its areas.
- A creation's makers have these by hand too, for what their creation keeps: `points` typed by someone with one creation there is that creation's, and with more than one it's written `bedwars:points`. Nothing the world or another creation keeps is read, by a selector or `/data get` either, and only players in their areas and their own creatures can be given any.

## 8. Functions and triggers

A **function** is a text file with one command a line and `#` for notes. `/function bedwars:start` runs it, and so can another function.

```text
# creations/bedwars/functions/start.txt
scoreboard players set #round state 1
execute as @a[team=red] run tp @s -20 5 0
title @a title "Go!"
```

They live in a creation's `functions/` folder, or in the world's own `functions/` folder for operators. The game already loads `.txt` files from a folder inside a creation, so nothing about sharing files changes, though each one counts toward a creation's 64 files. They reload as the file is saved, like code.

| Trigger | How | Version |
|---|---|---|
| **Manual** | Someone types it | First |
| **Function** | Another function calls it | First |
| **Load** | `load = ["setup"]` under `[functions]` in `potluck.toml` | First |
| **Tick** | `tick = ["loop"]`, 20 times a second as `/time` counts ticks, whatever rate the server runs at | First |
| **Events** | `[functions.on]`, `player_fell = "respawn"`: the events Luau already hears (joined, left, fell, hit, block placed, broken, used) | First |
| **Timer** | `/schedule function NAME 5s` | First |
| **Block** | A command block that runs when powered: once, repeating or in a chain | Later release |

**Whose permission?** A function runs with its owner's: a creation's file with that creation's scope, a world's file as a world operator. If a person calls it, it gets the *smaller* of theirs and the file's, so calling a function never lends anyone power. Commands a maker declares are the one exception (below). Functions can't use `/op`, `/deop`, `/staff`, `/kick`, `/ban`, `/pardon`, `/allow`, `/log`, `/undo`, `/msg`, `/r`, `/p`, `/help`, `/find`, `/home`, `/worlds`, `/spectate`, `/ai` or `/trigger`. A scheduled function is remembered with who scheduled it (by name): when it's due and they're here, they must still be let run it, or it's dropped and they're told; if they're away it runs by its own rights, a world's as an operator. Anyone who may schedule can also clear.

**Command blocks** wait for a later release, as asked. Circuits already gives on and off signals, and Power gives watts. A command block would read the signal beside it the way powered rails do. Nothing here has to change for them: they're one more trigger, with their position as the context. Only operators could place or edit one.

### Limits

| Limit | To start | Minecraft's default |
|---|---|---|
| Commands one trigger may run in a tick | 1,000 | 65,536 |
| Time all commands may take in a tick | 5 ms, **out of** the 25 ms creations share (`ALL_TICK_BUDGET`) | none |
| Functions inside functions | 32 deep | counted in the total |
| Blocks one command may change | 32,768, spread over ticks | 32,768 |
| Targets of one command | 1,000 | none |

Each run of `/execute as @a run ...` counts once per target. At a limit the trigger stops, says which function and line it reached, and doesn't pick up again next tick. A tick function that hits the limit 20 times in a row is switched off until someone reloads it. Our numbers are starting guesses: phase 1c measures them before we fix them.

**The time isn't extra.** An idle survival world already averages 5.5 ms a tick (`docs/market-discovery.md`), so commands draw on the same budget as creations' code. When a server falls behind, tick functions **skip** the runs they missed instead of catching up, so a slow moment never becomes a pile of work. The log's entry for that minute says how many were skipped.

**What came out of building `/function` and `/schedule`:**

- A file's name is the function's: letters, digits, `_` and `-`. A bare name is the world's own, and in a creation's function that creation's.
- The world's files run as an op's lines would, but never as the world's owner: `/op`, `/deop`, `/staff`, `/kick`, `/ban`, `/pardon`, `/allow`, `/log`, `/undo` and private messages aren't for functions. A creation's run only its own functions; the world's can run any.
- Whoever runs one is looked at before every line, so one goes no further once they leave or stop being an op.
- A run that uses its 5 ms goes on the next frame, and one with a big `/fill` waits for it, so each line finds what the ones before it did. A run may change 262,144 blocks in all.
- A test that doesn't pass and a selector that finds nobody aren't failures. What else goes wrong is told with its file and line: the first in full, the rest counted.
- `/schedule` replaces a time that's waiting, is kept with the world, stands still while cheats are off, and goes by the function's own rights. 64 can wait at once. A world shared on the market takes its functions along, and not what was waiting to run.
- A creation's functions reach what its maker's commands do, and its own scores, tags, teams and data.
- `/reload` is for the world's own: it reads `[functions]` and `[commands]` in a kept world's `world.toml` again, runs its load functions, and turns back on any tick function that stopped at its limit. Files are read again within a second without it. A creation's load functions run again when its files change, as its code does. A server reads `server.toml` only as it starts.
- There's no `if function`: a function goes on over several frames, and a line can't wait for one. A function sets a score, and the next line asks `if score`.

**What came out of load, tick and event functions, and creations' own names:**

- `[functions.on]` takes the names `world.on` does: `player_joined`, `player_left`, `player_fell`, `player_hit`, `block_placed`, `block_broken`, `block_used`, `item_placed` and `item_used`. The function runs as that player, where the block was or where they fell; for `player_hit`, as whoever hit, at whoever was hit. Inside a mini game's area only that game's functions hear a hit, as with its code.
- What its functions keep is its own: `points` in a creation's function is that creation's, and others write `bedwars:points`, in selectors too. Another creation can't read or change it, and ops and the world's functions can. Each creation has limits of its own, with 64 KB of data. A stored name with a `:` whose first part is no creation that keeps anything is the world's, as before.
- **They need no cheats**, unlike the world's own functions: they can do no more than the creation's code already does there. A mini game's world has cheats off, and would have had no functions.
- A mistake in `[functions]` (an event there isn't, a file that's missing) stops the creation from starting, with the reason. What goes wrong as one runs is in the creation's log.
- One function runs at a time under its name. Events for one that's still running wait their turn, 64 at most; ticks and timers are skipped, and the log's entry counts them.
- A tick function runs at most once a frame, so a world that draws fewer than 20 frames a second skips some.
- Commands' time comes out of the 25 ms creations share in a tick, up to half of it.
- A score changed many times in a run is one change to undo.

### Creators' own commands

A maker can give their creation, game or world commands of its own, with or without Luau. Without it, `potluck.toml` declares them, and a function does the work. A world or game declares them in its `world.toml`, in the same way:

```toml
[commands.start]
about = "Starts a round"
args = ["count: whole 1..8"]
run = "start"            # functions/start.txt
who = "operator"         # player, operator or developer
alias = true             # also /start, if nothing else wants it

[commands.team]
about = "Joins a team"
args = ["color: word red|blue"]
run = "join"
who = "player"
```

The arguments use the types in section 4, so errors and Tab come for free. The function reads them as `$count` and `$color`. **An argument is put in as one finished value and never read as part of a command**, so nobody can type a selector or a second command into one. Because all this is declared, the market can check it, and the game can offer it, before any code runs, as with `[actions]`.

**Who may run it.** The maker picks:

| `who` | Can run it |
|---|---|
| `player` | Everyone in the world, or in the game's area if it has one: `/zone-rush ready` |
| `operator` | Whoever runs the world, and the creation's developer. This is how a game ships admin tools to its hosts. It's what you get if `who` is left out |
| `developer` | Only the creation's developer, and staff |

**What it can do.** A declared command runs with the creation's scope, whoever typed it, and `@s` is that person. This is the one exception to "the smaller of the two" above, and it has to be: a player alone couldn't even set a score. It's safe because the maker opened that one command on purpose, and it can never do more than the creation already can. `/function` keeps the smaller-of-two rule, so a maker's other functions stay closed.

- A **`player` command is part of the game**, so using one doesn't stop a round counting for boards. An `operator` or `developer` one does.
- When a player types an argument that takes a player, it's a name, not a selector, as everywhere else.

**Names.** The full form is always the creation's name first: `/bedwars start 4`.

- **Ours can't be shadowed.** Our command names are reserved, and if we add one later, ours wins. A creation whose own name is taken, by us or by another running creation, gets its market code added (`/bedwars-abcd2345`).
- **Aliases are a bonus.** `/start` works only while one running creation asks for it. If two do, neither gets it, and typing it lists both full forms. It comes back when one of them stops.

**Worlds and games.** A package's commands exist while that world or game is being played and go when it's left. Its functions reach the blocks, creatures, scores and rules of that world, but not the people running it: they can't kick, ban, change ops or send players to other worlds, because whoever shared the package is a stranger to the person hosting it. That also holds for a shared world's own `functions/`. A player's own kept world can have commands too. `worldcfg.rs` refuses tables it doesn't know and writes the file again when a setting changes, so it has to learn to read and keep them.

**What came out of building a world's own:**

- `[functions]` and `[commands.NAME]` in a kept world's `world.toml`, or a server's `server.toml` (a `[[world]]` can have its own), say the same as in `potluck.toml`. The files are in the world's `functions/` folder. There's no code to answer one, so each needs `run`.
- They're typed after `here`: `/here start 4`, since `/world` is ours already. Aliases work as a creation's do.
- **They need cheats**, as the world's other functions do: they run as an op's lines would. With cheats off they wait, and nothing that happened meanwhile is made up.
- `who = "developer"` is whoever's world it is: its host, or a server's console.
- A shared world or game has them in its `potluck.toml`, with the files in `functions/` (40 at most), so the market reads them exactly as it does a creation's. Loading it puts them in the new world's `world.toml` and folder. A server that runs it takes them too, unless it has some of its own.
- A shared one's functions can't send players to another world. Kicking, banning and making ops were never for functions.
- The market's check for all ages isn't known of a world that's being played, so a younger guest has none of its commands. Younger hosts have their own world's.
- A function of the world's that goes wrong by itself tells its host, or is in the server's log.
- Friends' games don't know the world's commands, so Tab doesn't offer them there. `/help` and `/help here` list them, as the host answers those.

**Seen and safe.** `/help` lists them under the creation's name with the maker's `about` line, and `/help bedwars` shows only those. Look inside shows each command, who may run it and its function. Names and `about` lines go through the market's word checks. Younger players see and run only commands from creations checked for all ages, even where a parent has let them into other worlds. All of them use the same log, limits and undo as ours. A `player` one keeps the shorter log entry of section 10, plus its undo data if it changed anything.

**What came out of building it:**

- `[commands.start]` is as above. Arguments are `whole 1..8`, `word red|blue`, `player`, `item`, `block` and `text` (last, and never for younger players, who write in chat only). ` = 4` after one says what it is when it's left out.
- `$count` is read by itself as the kind of argument it stands in for. Inside a longer word (`#$color`, `@a[team=$color]`) it's put in only when it's letters, digits, `_` and `-`. In words it's put in as it is, and in JSON as a string or a whole number. One that starts with `@` is never read as someone's name.
- They work with cheats off, as a creation's other functions do. An `operator` one goes by being an op or the creation's maker. A maker's powers need cheats on (section 5), so with them off a guest who made the creation has only the `player` ones.
- The function also reaches whoever typed it, outside the creation's areas too, so it can answer them.
- An `operator` or `developer` one is in the log whole. A `player` one is there by its name, with what it changed, and never what was typed. `/log command=bedwars` finds all of one creation's.
- A creation whose id is one of our commands has its market code after it (`/weather-abcd2345`), or `-creation` while it isn't shared.
- Look inside lists them, and a mistake in one stops the creation from starting, with the reason.
- `/trigger OBJECTIVE`, with `add N` or `set N`, works once after `/scoreboard players enable NAME OBJECTIVE`. An answer isn't undone; being let to answer is.
- `/execute ... run bedwars ready` runs one for each player it finds, as them. Nobody did that themselves, so there it isn't part of playing: it stops a round counting for boards.

### With Luau

A new module, `@potluck/command` 0.1, lets a creation:

- answer a declared command with Luau instead of a function, or add one while it runs, by the same rules
- run a command within its own scope and get the result back
- read and write its own scores, tags and data
- name the creatures it keeps, and offer its blocks' data

**What came out of building it:** the first two and the third are in 0.1. A command still has to be declared, so the market and `/help` know it before any code runs: one with no `run` is answered by the code. One the code runs goes by way of the function runner on the next frame, so it has a function's limits, undo and log (one entry a minute for all of a creation's, with each different line it ran), and its result comes back to a function the code gives. Naming creatures and offering blocks' data wait for a use.

It can't replace or hide one of ours. `world.on("command")` keeps working. Per `docs/api.md`, this needs the types, AGENTS.md, the version tables and the market's checks updated together.

## 9. What comes back

```rust
struct Outcome { ok: bool, count: u32, value: i64, message: String, failure: Option<Failure>, log: LogId }
```

- **A success flag and a count** of what was affected. `value` is what `store result` keeps, usually the count.
- **A message** in plain words: `Gave 5 Bread to 3 players.` If only part of it worked, it says which part and why.
- **A failure** pointing at the node, or a reason from the game: `Nobody matches @a[team=red].`
- **Its log number**, so `/undo 4127` is right there for operators.

As in Minecraft, other operators see a small gray line when one of them changes something (`Ken: gave Kaden 5 Bread`). The rule `command_feedback` turns that line off. **Nothing turns the log off.**

## 10. The command log

### What is recorded

**Every command that anyone types or sends**, public or gated, from chat, the console or Luau, whether it worked, failed or was refused. How much is kept depends on the command:

| Command | Kept |
|---|---|
| **Gated**, including attempts that were refused | Everything below: the full line, where they stood, the targets, the undo data |
| **Public** (`/home`, `/msg`, your own `/tp`, a creation's `player` commands) | Who, when, which command, the result, and the other player if it names one. No position, and not the line. If it changed the world, its undo data too |
| Not a command at all (a typo) | That there was one, without the words |

So the log can always answer "who did this", without keeping a record of where every player, younger ones included, has been. A gated entry looks like this:

```json
{"id":4127,"at":1798147375,"world":"riverbend","session":88,"save":1412,
 "by":{"account":1207,"player":3},"grant":"world","via":"chat",
 "pos":[12.5,64,-3.1],"place":"home",
 "line":"/fill ~ ~ ~ ~5 ~3 ~5 stone","state":"done","ok":true,"count":144,
 "targets":[],"undo":"4127.bin","undone_by":null}
```

- **Written before it runs**, then finished with the result. If the server stops halfway, the entry shows `started`, so nothing slips through.
- **If the log can't be written, gated commands are refused** until it can, and tick, event and scheduled functions **pause**. They start again by themselves when it can be written, without running what they missed. Load functions wait for it. Public commands still work.
- `save` ties an entry to the world's save. After a crash, commands newer than the last save are marked `lost`, because the world went back without them.
- **Private messages:** the log says who wrote to whom, not the words, which `chat/` already keeps on servers. `/p` goes through the market and not this world, so only its use is noted.

### Functions

A 50-line tick function runs about 86 million commands a day, several gigabytes of log that nobody could read. So:

- A function a **person** starts gets one entry, with the number of commands it ran and all its changes joined to it.
- **Tick, load, event and scheduled** functions get one entry a minute for each function: how often it ran, commands, failures and changes.
- Each entry carries the SHA-256 of the function's exact text, and that text is kept. What ran can always be read, even after the file changes.
- Everything they change still goes in the undo data.

This is the one place where a command doesn't get a line of its own (question 3).

### Where it's kept

| World | Kept | Can its operators change it? |
|---|---|---|
| Alone, or shared from home | The world's folder, `commands/`, a file a day | Yes: it's their computer. Each entry carries the hash of the one before, so a careless edit shows |
| Someone's own server | The same, in the server's data folder | The same |
| LinuxGroove's servers | The same, **and copied to the market every 15 seconds** with the heartbeat | No: the market only ever adds to its copy |

On a computer somebody else controls, the hashes make changes visible, not impossible: the whole chain could be written again. `/help log` says so in plain words, so nobody treats a home world's log as proof.

Older days are compressed. As an estimate, 100 players each running a command a minute make about 60 MB a day before that. We suggest keeping entries 90 days and undo data 30, with staff entries kept a year (question 4). Staff entries include what we did in other people's worlds, and the owner of that world can see those for the whole year. Nothing is dropped early for size. If a disk fills, operators are told and the rule above applies.

### Who can look

| Tier | Sees |
|---|---|
| Player | Nothing |
| World operator | Everything in their world |
| Creation developer | What was done under their creation's scope |
| Potluck developer | Everything |

- **In the game:** `/log`, with filters `by`, `command`, `since`, `near` (gated commands only), `failed` and `id`, and a **Command log** page in the pause menu: a list, an entry's details and an Undo button, all of it usable with a controller.
- **On the web:** a page in the fleet console for LinuxGroove's servers, across every world. It joins the audit log and roles planned in `docs/multi-world-plan.md`, section 12.
- **In a terminal:** `potluck-server --log [--by=NAME] [--since=2h]`, which also checks that the chain of hashes is unbroken.

**What came out of building the market's copy:** a node sends the lines as they are, and the market checks that each follows the one before and marks one that doesn't. A world that moves to another node starts a new log there, with numbers of its own, so the copy has a log for each time and only the newest's commands can be undone. An entry says `undo` when what it changed was kept. Functions' texts go along. The console's page is for its operators and admins, and its audit log says who looked. Undoing from the page is the console's own `/undo ID`: the world says what it would put back, which takes up to half a minute, and a second yes does it. The console has ten minutes for that second yes where a player has one.

`/log` and `/undo` are commands, so looking is logged too. Some entries belong to younger players, so none ever go to public pages. An entry holds an account's number, and names and handles are kept beside the log, so they can be removed when an account is deleted without breaking the chain of hashes. The market does the same with its own copy: it removes the name and handle, and what's left is a number that leads to nobody.

## 11. Undo

`/undo ID`, `/undo last`, or `/undo by NAME since 1h`. It shows what it would do first (`Puts back 144 blocks and takes 5 Bread from Kaden. 12 blocks have changed since and stay.`) and does it on `/undo confirm`. An undo is itself logged, so it can be undone.

| Changed | Put back? |
|---|---|
| Blocks, with signs, frames and pots | Yes, where the block is still what the command left. `force` overrides |
| Items given | What the player still has. Used or traded items are listed, not chased |
| Items cleared | Yes, or kept for the player until they return |
| Creatures removed or changed | Yes, from a snapshot of the body and its Luau fields |
| Scores, tags, data, teams, rules, modes, time, weather, ops, bans | Yes, but not a player's own `/trigger` answer |
| Where a player stood | They're offered the trip back |
| Messages, sounds, a trip to another world, health lost in a fight | No. The log marks these commands `can't be undone` before anyone relies on it |

Several commands undone at once go newest first.

**What came out of building it:** blocks first (`/setblock`, `/fill`), since those do the most harm. The other rows of the table come with their commands.

- All of someone's is `/undo by=NAME since=1h`, written as `/log`'s filters are, at most 50 commands at once.
- A command's blocks change over several frames, 3 ms of each at most, and its log entry ends when they're done.
- What was there is kept in the world's `commands/undo/`, a file a command, for 30 days. When the world goes back to its last save, the files of the commands it lost go too.
- Undoing an undo makes the first command stand again, and it can be undone again.
- `/clone` has `masked` and `move`, and copies what signs say and shelves hold. An op without a developer's powers copies a hidden ore as the rock it looks like.
- `/gamerule` and `/difficulty` are undone too, by the same `/undo`. A kept world keeps them as its Change page does, at once, so a crash that loses the blocks since the last save doesn't lose these, nor can `/undo` reach them after it. A server's last until it starts again, since `server.toml` is its owner's to write. Collaborative mode isn't a rule here: it decides who may bring code in, so it stays on the Change page. `command_feedback` waits for functions, which are what would need it.
- What `/give`, `/kit`, `/clear` and `/xp` moved is kept as so many of a thing in or out of someone's pockets, by their number. An undo moves as many the other way, as far as they still have them, and says what's gone. Someone who's away has it put right in what a server keeps for them; a creative player has nothing counted, so nothing's moved. `/clear` takes what's carried, not armor being worn, which is the Armor creation's to keep.
- `/effect` gives what creations' perks, haste, might, healing and guard give, beside theirs, for a time; it shows on the player's screen and goes when they leave. `/effect clear` ends only those a command gave: a drink's are its creation's to end. `/spawnpoint` is kept with the world by the player's name and comes before their bed until they lie in one. An undo puts either back only while it's still what the command left, or with `force`; an effect comes back with the time it had left when the command ended it, however long ago that was.
- An undo of `/time` turns the day back by as much as the command moved it, since it has run on meanwhile. `/weather` and `/season` go back to what was held before, or to the world's own.
- `/summon` keeps what it brings in the world's store, with its Luau fields, under a number of its own above any the herd gives, so it comes back when the world does and an undo finds it. It counts toward its creation's 64 creatures, and never for the ones its creation keeps up itself. A creature that can't do without what its creation gives it as it's spawned goes again, with word of why, and doesn't stop the others. It skips what a creation does when it brings one itself: a summoned Phoenix isn't the one its creation counts, keeps and brings back.
- `/kill` takes a creature away as its creation's own `remove` does, so nothing drops. An undo puts it back as it stood; if its creation has brought another in its place meanwhile, that one goes. Which is a guess: the newest of that kind that nobody rides, where there are as many as its creation keeps up. Whoever was riding it gets off, and an undo doesn't put them back on. A player's fall is like any other, survival only, and isn't undone.
- `/gamemode NAME`, `/fly NAME`, `/op` and `/deop` hold until someone leaves, so an undo reaches them only on that same visit, even with `force`: whoever comes later by that name is maybe someone else. Only the world's owner can undo who's an op. `/fly NAME` and an op's own `/gamemode` are in the log whole now, as they change what someone may do; before, only that they were used was.
- `/ban`, `/pardon` and `/allow` go back to how someone stood before, reason and all, also when a ban took them off the list. Undoing a pardon bans them again and sends them off if they're here, but only where `/ban` would: never whoever undoes it, and an op only for the world's owner. Handles are kept as numbers, like names.
- XP, pockets and spawn points are kept by the name a player shows, so they don't follow a rename, and two players with one name share them. The log's own numbers do follow one.
- An undo that finds everything changed since puts nothing back, and leaves the command standing, so `force` can still undo it.
- A hidden ore that a `/fill` took is kept and put back, but never counted in what's said.

**How it's noted.** While a command runs, the world holds its log number. `Voxels::set` already notes changes for mini game areas, and would note them here in the same way, as do pockets, scores, tags, data and creatures. A large `/fill` is packed by column. Changes a creation makes later *because* of a command (water flowing, fire spreading from `/setblock fire`) aren't linked to it.

For anything too tangled to undo, LinuxGroove's servers can go back to a fleet backup, which loses everyone's work since then. The log shows which backup is the last good one.

**Not covered:** ordinary building and breaking by hand. This records commands, so somebody wrecking a house with a pickaxe isn't in it. A block history for that could use the same notes and viewer later.

## 12. The commands

**Tiers:** P player, W world operator, C creation developer (within their scope), S Potluck developer. S can run all of them.

| Command | Tiers | Undo | Phase |
|---|---|---|---|
| `/help [COMMAND]`, `/msg`, `/r`, `/p`, `/home`, `/find`, `/lobby`, `/worlds`, `/world` | P W C | no | 1 |
| `/fly`, `/gamemode`, `/tp` for yourself, where the menus allow it | P W C | no | 1 |
| `/give`, `/kit`, `/gamemode` and `/fly` for others, `/time`, `/weather`, `/season` | W | yes | 1, undo 3 |
| `/heal`, `/feed`, `/send`, `/ai` | W | no | 1 |
| `/op`, `/deop` | W (owner) | yes | 1 |
| `/log` | W C | no | 1 |
| `/staff on REASON`, `/staff off` | S | no | 2 |
| `/tp` with selectors | W C | offered | 2 |
| `/execute` | W C | by what it runs | 2 |
| `/kick`, `/ban`, `/pardon`, `/allow` | W | bans | 2 |
| `/say`, `/tellraw`, `/title`, `/playsound` | W C | no | 2 |
| `/undo` | W C | yes | 3 |
| `/setblock`, `/fill`, `/clone` | W C | yes | 3 |
| `/summon`, `/kill`, `/clear` | W C | yes, but not a player's fall | 3 |
| `/gamerule`, `/difficulty`, `/spawnpoint`, `/xp`, `/effect` | W | yes | 3 |
| `/scoreboard`, `/tag`, `/team`, `/data` | W C | yes | 4 |
| `/function`, `/schedule`, `/reload` | W C | by what it runs | 5 |
| `/trigger OBJECTIVE`: a player answers a creation, only for objectives opened to them | P | no | 5 |
| `/creation enable`, `disable`, `knob` | W C | yes | 5 |
| A creation's own, `/bedwars start` | as its maker says | by what it runs | 5 |

`/gamerule` covers `fire_spreads`, `mob_griefing`, `pvp`, `keep_inventory` and the new `command_feedback`. A creation developer's `/give` is `/give` with their creation's own items only, from phase 2. Stopping, moving and backing up worlds stays in the fleet console, which asks for confirmation.

## 13. Building it

Each phase is a pull request or two that works by itself. Every one also updates `CLAUDE.md`: its `chat.rs` and `commands.rs` rows and its Commands notes.

**One change players could feel:** for guests, 1b turns `/fly`, `/gamemode` and `/tp X Y Z` from instant into a round trip to the host. The Fly control and the Survival switch in Settings stay as they are.

| Phase | What | Size | Done when |
|---|---|---|---|
| **1a. Tree** | `crates/commands`: tree, types, errors, suggestions, `Outcome`. Today's commands move onto it and behave the same | M | Every existing command test passes, and `HELP`, `OPS`, `COMMANDS` and `OP_COMMANDS` are gone |
| **1b. Through the host** | `Msg::Command`, the numbered tree, and `/fly`, `/gamemode` and `/tp X Y Z` decided by the host | M | No command is carried out before the host has heard it |
| **1c. Log** | The log and its hashes, `/log`, `--log`. Measure the limits | M | Every command in the tests has an entry |
| **2. Who and what** | Selectors, context, `/execute`. Grants and scopes. The market's `staff` field and ownership call, and `/staff`. Operators' moderation commands | L | A test for every command at every tier, including refused ones |
| **3. Undo** | Undo data, `/undo`, the Command log page, then the commands that change a lot of the world | L | `/fill` then `/undo` gives back the same world, byte for byte |
| **4. State** | Scoreboards, tags, teams, data, and saving them | M | They survive a save, a restart and a move between fleet nodes |
| **5. Functions** | Files, load, tick, events, schedule, limits, creators' own commands, `@potluck/command` | L | A small game made with functions and its own commands alone, and a runaway loop that leaves the tick within budget |
| **6. The market's side** | The market's copy of the log, the console page, checks on function files and declared commands. In the private repository | M | Staff find and undo a command from the web |
| **Later** | Command blocks, function macros, block history | | Their own plans |

The market's changes in phase 2 have to be live before a game that needs it is released. Until they are, phase 2 works with players and world operators only.

**Tests that matter most**

- **Permissions:** a table of every command against every tier and scope, so a new command with no row fails the build. A creation developer reaching for another creation's creatures, a player outside their area, or a wider `@e`. `/execute as` and functions not lending power. A changed game sending gated commands. Expired, copied and tampered passes, and ones without `staff`. **Creators' commands:** each `who` against each tier, a selector or a second command typed into an argument, two creations wanting one alias, a creation named after one of ours, and a younger player with an unchecked creation. **Hidden ores:** every command that reads blocks, run by an op beside a buried ore, answers as if it were rock.
- **Parsing:** a line typed against an old tree, random lines never crash it or run long, and every suggestion it offers parses.
- **The log:** no position or line in a public command's entry, stopping the server between `started` and `done`, a full disk, an edited line.
- **Undo:** blocks changed since, players who left, doors and beds, a command half done.
- **Limits:** a function that calls itself, `/execute as @e` inside itself, and a 50 bot soak with tick functions running.

**Risks**

- **Commands are the most powerful thing in the game.** Permission mistakes would hurt most, which is why the table test and the log come before any new power.
- **Changes that bypass the note-taking.** Anything that changes the world without going through the noted calls can't be undone. Creatures and creations' own stores are the likeliest gaps. Phase 3 lists each command's changes and tests them.
- **Undo data has a cost.** Many large fills in a row could write a lot to disk, so the limits count that too.

## 14. Questions for Drew and Ken

Each has a suggestion we'd go with if you agree. **Ken agreed with all eight on 2026-12-24**, number 4 as long as public commands keep less (section 10 now does) and number 7 with the note on older passes (section 5). Drew approved the plan too.

1. **Who can make operators?** Today any op can. *Suggested: only the world's owner and Potluck developers.*
2. **Potluck developers in worlds with cheats off?** Kaden's rule is every command everywhere, but `docs/multi-world-plan.md` says the console obeys `cheats = false`. *Suggested: staff may, with `/staff on` and a reason, and the console follows the same rule.*
3. **Are automatic functions logged by the minute?** Each still has its exact text, counts and undo data. *Suggested: yes. A line for every command inside a tick function would be gigabytes a day.*
4. **How long is the log kept?** *Suggested: entries 90 days, undo data 30, staff entries a year.*
5. **Creation developers in other people's worlds?** *Suggested: on, held to their creation, and the world's owner can turn it off.*
6. **Should staff be able to teleport to or move a younger player?** *Suggested: not from the game. Use the console's Kick and Broadcast.* **Kaden, 2026-12-30:** no teleport block on younger players, for staff or anyone else.
7. **Adding `staff` to the market's pass, and a call that says which creations an account owns?** The pass is a shared promise, and both need work in the private repository. *Suggested: yes, both together in phase 2.*
8. **Who is a Potluck developer?** Someone has to keep the list. *Suggested: a role on market accounts that only an owner can give, separate from moderators.* **Kaden, 2026-12-29:** only Kaden's, Drew's and Ken's accounts, with every command in every world. Built as `potluck-share developer NAME on|off`, which works only on the market's own machine.

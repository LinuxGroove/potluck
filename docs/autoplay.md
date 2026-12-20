# Instructable players (`--autoplay`)

`potluck --autoplay=GAME` is a real game window that plays one of the six
mini games by itself, by feeding the same controls a person would. Use it to
test a game with a full lobby, to film trailers, and to try an idea with
players you can tell what to do.

Games: `bedwars`, `skywars`, `buildbattle`, `zonerush`, `wrangle`, `trapsmith`.

```sh
potluck --autoplay=bedwars --name=Ada --join=ws://127.0.0.1:47128 --control=/tmp/say
echo '{"to":"Ada","goal":"hunt","player":"Bo"}' >> /tmp/say
```

## Options

| Option | What |
|---|---|
| `--name=` | The player's name (also how an instruction finds them) |
| `--join=ws://host:port` | The server, as for any client |
| `--world=ID` | The world to ask for when it isn't named for the game (Zone Rush from a market code, say) |
| `--goals=JSON` | A list of goals to do first, instead of the game's own plan |
| `--control=FILE` | Read instructions added to this file while it plays |
| `--groups=a,b` | Groups this player is in, for instructions sent to a group |
| `--fps=N` | Draw N frames a second (or `POTLUCK_FPS=N`): about a dozen clients fit on one machine at 12 |
| `--clean` | Hide the HUD, minimap, toasts, chat and held item, so a film is the world and nothing else |
| `--size=WxH` | Window size (film from one big window, not the small tiled ones) |
| `--record=FILE.mp4` | Film the window |

On a machine shared with other things, start each client under
`systemd-run --user --scope -p MemoryMax=2600M`: one uses about 1.8 GB.

## What a player does

With no goals it plays the game's own plan (`autoplay/games.rs`), which reads
everything from the map: its bed from the bed block nearest where it was put,
the shopkeeper from the creature, crates, the zone's yellow floor, the pen's
wool floor and the lane's goal plate from the blocks by name. Nothing is a
map constant, so a map that changes (eight teams of two, a bigger meadow)
needs no change here.

Told goals replace the plan. Say `{"goal":"auto"}` to hand it back.

## Goals

One line of JSON each. `to` is a name, a group, a list of them, `all` or
absent (everyone); a trailing `*` matches a name's start. `mode` is `now`
(drop what it was doing, the default) or `queue` (after it).

| Goal | Fields | What |
|---|---|---|
| `auto` | | Play the game's own plan |
| `wait` | `seconds` | Stand still |
| `idle` | | Look round |
| `go_to` | `at:[x,y,z]`, `within` | Walk there by a route over the blocks, bridging gaps with hotbar blocks |
| `bridge_to` | `at`, `within` | Bridge there |
| `follow` | `player` | Stay near a player |
| `hunt` | `player` (nearest if absent) | Chase and hit |
| `break_bed` | `team` (nearest other bed if absent) | Bed Wars: go to a bed and dig it |
| `collect` | `item`, `count` | Bed Wars: stand on the forge until the pockets hold this many |
| `buy` | `items:["wool","sword"]` | Bed Wars: shop; each word is one buy, by words of the offer's name |
| `loot` | | Sky Wars: open the crates in reach and wear what comes out |
| `hold_zone` | | Zone Rush: stand in the yellow zone (the two teams take turns, so both score) |
| `wrangle` | `count` | Wrangle Wars: rope animals, lead them to the own pen, throw them in |
| `build` | `plan`: `house`, `wall`, `tower`, `course` | Build where standing; `course` is a Trapsmith lane |
| `race` | | Trapsmith: run to the lane's goal plate |

A goal that can't be done fails loudly in the log
(`autoplay[Ada]: couldn't ...: why`) and the player moves on to the plan's
next goal (or waits for new orders if it was told).

## Getting unstuck

A move that tries to go somewhere and hasn't moved for three seconds is
stuck. It jumps and shuffles, then digs what is ahead, then plans the route
again, then gives the goal up, saying so each time.

## Logs

Every goal start and finish, every unsticking and a status line every ten
seconds go to the log with the player's name in front, so a dozen clients'
logs can be read together.

## Not done

- Teams aren't known to a client, so `hunt` and `break_bed` pick by name or
  bed color, not by team.
- Quartermaster upgrades (Bed Wars) aren't bought.
- A spectator camera for filming is a separate thing.

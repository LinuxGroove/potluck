# Filming trailer footage

How the 2026-12-02 trailer clips were made on amd-halo (AMD Strix Halo, Radeon 8060S) and how to redo them.

## Build

```sh
CARGO_TARGET_DIR=~/potluck-trailer/target cargo build --release --bins --features raytracing   # game with Ultra (Solari), server, bots
```

Copying an existing release `target/` first saves most of a 10-minute build. Long builds and servers: start them with `systemd-run --user` (the desktop app's cgroup kills plain children).

## One clip

```sh
POTLUCK_HOME=$HOME/potluck-trailer/home USER=Robin \
  potluck --play --demo=OUTDIR --film=NAME.mp4:PLAN.json --size=2560x1440 --fps=60 --lighting=ultra \
  [--weather=rain:0.8:3,1] [--season=winter:0.6] [--hand] [--hud] [--join=ws://host:port]
```

* Offscreen at a fixed frame step, so it renders at any speed (about 1 minute for 25 s at 1440p60); a real GPU is needed (not lavapipe).
* `home/settings.toml` needs `age_asked = true` (else "Who's playing?" covers a `--join`). The film turns waypoint names off.
* Hold `/tmp/potluck-capture.lock` (`flock`) so two captures don't share the GPU.
* The film waits (quiet, not recorded) until chunks around the first camera key have meshed; plan key `"warm": N` is the minimum real seconds (30 for underground).

## Plan JSON

```json
{ "secs": 22, "warm": 12, "origin": [x, z], "god": false, "scan": ["Block name"],
  "orbit": {"radius": 5, "height": 1.4, "deg_per_s": 8, "start": 20},
  "clock": [{"t":0,"v":0.69},{"t":22,"v":0.76}],
  "cam": [{"t":0,"at":[x,-6,z],"yaw":-8,"pitch":-6}, ...],
  "events": [{"t":-1,"cmd":"/gamemode spectator"}, {"t":2,"fill":[x0,y0,z0,x1,y1,z1,"Planks"]},
             {"t":3,"put":[x,y,z,"Lantern"]}, {"t":4,"hold":"Torch"}, {"t":5,"press":"interact"},
             {"t":6,"screen":"inside:mossback"}] }
```

* `cam.at` y of 0 or less is that far above ground (like `--shot --at`); `"abs": true` makes it a world y (underground). With `origin`, every x/y/z in cam and events is an offset from the ground at that x,z (taken at the first frame), so builds don't chase their own height.
* Yaw 0 looks north (-z), 90 west. Pitch in degrees. Camera is a Hermite path through the keys (no stops at keys). `clock`: 0 midnight, 0.25 sunrise, 0.5 noon, 0.75 sunset.
* Events at `t < 0` run once during the warm-up (use for `/gamemode`). `press`: place, attack, interact, inside. `screen`: map, settings, creations, blocks, backpack, goals, maker, market, pause, worlds, friends, `inside:ID`, `tweak:ID`. `scan` logs where named blocks are within 48 blocks (to find vault seals).
* `orbit` circles the Person body nearest the Green (a bot or villager) and replaces `cam`.
* Creation blocks (Lever, Copper wire, Copper lamp) placed with `put` work; pulling a placed lever with `press interact`, aimed at it, lights the wire and lamps.

## Underground

Use `"/gamemode spectator"` for a camera that floats through rock. Vaults open near a player below y -82 under 8+ blocks of rock, at random places, so run `scan` for "Moon seal" and "Moonsilver coffer" to find them in that run. The seal and coffer positions of one run (seal 178,-93,267) were not the same in other runs. Known fixed caves from tools/site-shots.sh: torch (181.5,-95,282.5), moonsilver (181.3,-100.3,328.1), gold (193.5,-73,261.5).

## Places (seed 26)

Green (186,293). Blossom grove about (600,320); pine and snow (-240,1060); savanna/desert (-660,430); rainforest (-1100,200); reef sea (980,270); Long Dusk is east of the wild in its own band. A biome map is printed by a tiny example calling `potluck::world::biome(26, x, z)` over a grid.

## Multiplayer

```sh
potluck-server --port=47300                       # data under POTLUCK_HOME / cwd
potluck-bots --address=ws://127.0.0.1:47300 --bots=6 --minutes=0 --build \
  --names=Nova,Ember,Moss,Frost,Plum,Sunny --looks=CODE,CODE,...
cargo run --release -p potluck --example looks    # prints skin codes (m2-...: custom colors)
potluck --play --demo=... --film=... --join=ws://127.0.0.1:47300 --lighting=ultra
```

Server weather and time can't be set from a non-op client.

## Web clips

Chrome plus `playwright-core` (`npm i playwright-core`, `executablePath: /usr/bin/google-chrome`) with `recordVideo`; Playwright's ffmpeg path can be a symlink to `/usr/bin/ffmpeg`. Slow `mouse.wheel` steps for smooth scrolling; convert webm with `ffmpeg -c:v libx264 -crf 18`. Public pages only, nobody signed in.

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

## The trailer edit (2026-12-03)

Everything is in `tools/trailer/` (copy it into `~/potluck-trailer/` to run; paths assume that folder). `make-all.sh` lists the order. Pieces:

1. **Game clips**: `plans/gen.py` writes every plan; `final.sh` renders them (use High; Ultra's ray traced noise reads as grain). Special scenes are plans too: `40-power-generator-street` (Pity generator, chimney, power cable, street lamps; hold Coal and press interact on the generator), `41-boss-gloam`. Trim the unsettled first seconds of a clip with `ffmpeg -ss`. Make 1080p60 copies for editing (`-crf 18 -maxrate 30M -g 60`).
2. **Gloam boss**: start in `/gamemode spectator` at (186,-90,293) (a vault builds there, seal at 178,-93,267), switch to survival and stand in the sanctum (eye 178.5,-91.4,266.5) with `"god": true`; the hollow opens (altar at 178,-101,242, about 30 s); go spectator to fly down, survival again at the altar, `hold` "Moon bell", `press interact` aimed at the altar. The Gloam wakes. Camera on screen from about 37 s on.
3. **Social screens**: the `--shot --screen=share|friends|chat --lines` stills (sample data: friends Drew, Kaden, Cy; the share screen's name is Robin) become slow zooms in `build.py`. Multiplayer: server + `potluck-bots --names --looks` with `POTLUCK_BOT_RADIUS=6` and a still camera plan joined with `--join`, at High; trim the first 4 s.
4. **Music**: Lemonade (`localhost:13305`) `POST /v1/audio/generations` with model `ACE-Step-Music`, `"lyrics":"[Instrumental]"`, `duration` 110, a seed; about a minute each. `music-gen.sh` makes three; pick by listening. `build.py` snaps cuts to the strong onsets it finds in the track.
5. **Cards**: `trailer/cards.js` renders the title, end and caption PNGs in Chrome from `site/static` (logo-800.webp, Bungee, the six letter colors, the rainbow stripe), so a brand change in `theme.css` carries over.
6. **Assembly**: `build.py TRACK` plans shots per section (the `P` list at the top: clip, in-point, length), cuts each to 1080p60, concatenates, overlays captions (qtrle .mov per caption with `-itsoffset`; looped PNG inputs stalled ffmpeg), adds the track with fades and loudnorm. Edit `P` to change the story.

Gotchas: don't use `pkill -f` with a pattern that appears in your own command line (it kills the shell); long runs go in `systemd-run --user`; a stuck game window holds `/tmp/potluck-capture.lock` (kill it by pid).

### Update (music and characters)

* **Music**: the final trailer uses the CC0 loop "Sketchbook 2024-07-04" (electronic) from the Tallbeard/Abstraction Music Loop Bundle (https://tallbeard.itch.io/music-loop-bundle, free; downloads work by POSTing `download_url` then `file/UPLOAD_ID` with the page's csrf token). `song-browser.zip` holds `js/csv_data.js` with each track's tags, energy, brightness and speed, for picking by data. `python3 trailer/build.py LABEL path/to/loop.ogg` loops a file to length; `build.py track3` still uses the ACE-Step track. `trailer/multi.sh` builds several music versions.
* **Characters**: plan key `"cast"` (`look` code, `lane`, `start`, `walk`, `run`, `hold`) with `"run_at"` seconds and an `"orbit"` camera makes players walk, then run, along a boardwalk south of the Green (see plans `50-players-walk-run.json`, `52-players-closeup.json`; look codes from `looks.txt`). Clip 52 (close-up) and 50 open the trailer under a "Your style, your way" caption.
* **Short and vertical cuts**: `python3 trailer/build.py electro "path/to/loop.ogg" --short [--vertical]` (45 s; the shot list is `P_SHORT`) and `VERT=1 node trailer/cards.js` first for 1080x1920 title, end and caption cards (`v-*.png`). Vertical crops game footage to the center and fits UI, web and still shots over a blurred copy of themselves. `trailer/cuts.sh` runs both.

### Update (2026-12-06: new finals, all three bosses)

* **Where the finals live**: `site/static/video/potluck-trailer.mp4` (full), `-45s.mp4` and `-45s-vertical.mp4`, re-encoded with `-crf 24 -maxrate 6M` (about 46, 19 and 17 MB; GitHub refuses files over 100 MB). The site build copies `site/static` whole, so they are served at `/static/video/`.
* **Render at High on amd-halo**: `./final.sh 2` renders every plan from the current build (about 1 minute each, the boss clip about 8). Then 1080p60 copies into `clips/1080p60/NAME-take1.mp4` (build.py reads those), `mp.sh` re-films the three multiplayer clips against a local server and six bots, `node web/rec.js` the market, and `python3 trailer/build.py electro-sketchbook LOOP.ogg [--short [--vertical]]` the cuts. The game needs a real display session (a virtual X display falls back to software rendering at 0.7 s a frame).
* **Boss keepers** (`41-boss-keepers`, wide: each keeper wakes while the camera backs away 4 blocks so the whole body shows, then closes in to fight; captions in build.py name each keeper; , made by `boss_keepers.py NAME RING_TIMES TOTAL`, e.g. `44,95,170 290`): same open-the-hollow start as the Gloam plan, then for each keeper a Moon bell at the altar (camera held on the altar), a Moonsilver sword, an attack every 0.5 s, and Moon lamps `put` back on the eight pillars every 3 s (an unlit hollow makes the keeper take a quarter of every blow). The new film event `{"t": N, "answer": 0}` dismisses the "is beaten" panel. The Warden falls at about 80 s, the Sovereign at about 125 s, the Bellwright at about 200 s; the red tint is the god-mode player being hit.

### Update (2026-12-06: real boss models, belfry)

After #98 the keepers have real models and the Bellwright fights in the belfry, 46 blocks south of the hollow. `boss_keepers.py NAME 44,112,215 340` makes `41-boss-keepers`: the Warden and Sovereign wake while the camera backs away (full body), then the player closes in and strikes; for the Bellwright the camera stays at the altar for the bell (interact several times, the belfry may still be building), then jumps to the belfry's south end (178.5, -98.4, 295.5) because the bell takes everyone close down there; stay near z 296 so the boss can't get behind the camera (it ends up unseen if it does). Moon lamps on the belfry's ring (altar z + 46) are `put` back each 3 s. A frame at the jump shows the surface for one frame: cut it (the build.py shots start at 227 s).

### Update (2026-12-15: flyers, crafting, new menus)

* `gen.py` also writes `60-fly-phoenix` and `61-fly-griffin` (the film spawns the creature with a `spawn` event, `"above": H` blocks over the ground, and `drive {"watch": 140, "of": "phoenix"}` keeps the camera's eyes on it while the camera path rides above the trees) and `64-craft-backpack-table` (survival; `screen: "bag"` opens the backpack's 2x2 grid, `screen: "table"` the Table's 3x3; `sel` picks a square, `press accept` lifts a stack or lays it down, `press interact` lays one; menu squares run: the grid's cells, the result, the backpack's rows, the hotbar; wait about 1.8 s after taking a result for it to arrive on the cursor). Songbirds and the hybrids were tried as clips and left out (the birds drop out of frame, the night is too dark at High); they are in the site shots.
* `refresh-run.sh SIZE FPS TAKE plans...` renders plans at High into `clips/NAME-takeTAKE.mp4`. Menu clips 19 to 25 were rendered again so they show the current screens.
* `tools/site-shots.sh` has `--stage=creation:Kind@x,z,yaw[,lift];...` (flyers that don't turn up by themselves), `--rise` (the Phoenix rises at once) and the screens `find`, `workbench` (3x3), `look`, `maker`, `birthday`; `--dist=N` stands a `--person` that far off. The new shots are creature-phoenix, -griffin, -songbirds, -hybrids and screen-workbench, -find, -look, -maker, -birthday.

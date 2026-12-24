# Chase camera: record your game play like a film crew followed you

Plan, 2026-12-23, built on the filming work in PR 212 (`film.rs`: hide everything but the world, free camera, slow fly-through; `streamer.rs`; `stage/view.rs`: game cameras).

**What's built** (`crew.rs`, `record.rs`, the Stream and film and Camera crew pages): the crew with every shot of the plan and the director's rules, live recording to MP4 through ffmpeg at four sizes with the handheld limit, stepping every frame (Cinematic), the music credits file, ffmpeg carried in the snap and the Windows and macOS builds, and the tests. The game's sound is recorded in live mode through a small local change to Bevy's audio (`vendor/bevy_audio`, see its `LINUXGROOVE.md`): everything the game plays is copied while recording and laid over the picture when it stops. Stepped (Cinematic) videos have no sound, since the game isn't in real time. **What isn't:** sound in Cinematic mode, the lens (field of view stays the player's), and the parent's switch for younger players (they can watch with the crew but can't record). Where the plan and the code differ, the code is right.

## The idea

A player turns on **Record with a camera crew**, plays normally, and gets a video of themselves as a good camera operator would have shot it: a camera that follows a little behind and beside, keeps the action in frame, moves to the best angle when something happens, never goes through walls, and never swings about. They keep playing from their own view, or watch the film cut as it goes.

Two things are separate and both are wanted:
1. **The Crew** (a director plus camera operators) decides where the camera is.
2. **The Recorder** writes the picture and sound to a file.

They can be built and used apart: the crew alone is a spectator view and a live "film view"; the recorder alone records whatever the player sees.

## What already exists (read in PR 212's branch)

| Piece | Where | Use |
|---|---|---|
| Hide all UI, free camera, A-to-B flight | `film.rs` (`Film`, `Eye`, `Me.film`) | The recording view reuses `Me.film` as "the camera is placed by something else" and `Film.hidden` for a clean frame |
| Camera placement every frame | `player::place_camera` | One new branch: if the crew has a shot, use it |
| Game cameras (Behind, Shoulder, Side, Fixed...), collision-safe `clear()`, eased `shoot()` blend | `stage/view.rs` | Operators are built on `place()` and `clear()`; cuts use `Blend` rules (cut past 48 blocks, ease otherwise, horizon level) |
| Offscreen, fixed-step recording to MP4 through ffmpeg | `demo.rs` `Recorder` (`--demo`, `--film`) | The same writer, fed by a live session instead of a script |
| Streamer mode | `streamer.rs` | Recording defaults it on when others are present |
| Filming only where allowed (own world, watching a round, `film = true` games) | `film::may` | Same rule: the crew's camera sees round corners only where free camera is allowed; elsewhere it stays on the player's own side of walls |

The existing `--film=NAME.mp4:PLAN.json` recorder is a hand-written camera plan (orbits, keys). The chase camera is the same idea made automatic and live.

## The camera crew

A `Crew` resource picks a **shot** each frame: a camera position, a point to look at, a lens (field of view) and how long to hold it. Everything is level (no roll), smoothed, and capped in speed, in the spirit of the comfort rules (no shake; the camera never moves faster than a player could comfortably watch). Footage that makes a viewer sick isn't professional footage, and Ken gets motion sick.

### Shot types

1. **Chase** (default while moving): behind and above the player, a spring-damper follows with lag so turns feel filmed, not stuck to the player. Distance grows with speed. Pulls in against walls using `clear()`.
2. **Lead** (player stands still or walks slowly): in front and off to one side, looking back at the player's face and where they look: the "reaction" shot.
3. **Over the shoulder** (aiming, using a tool, fighting): close, shows the target in frame.
4. **Wide establishing** (entering a new place: village, cave mouth, Long Dusk, boss arena): high and far, slow drift in, then settles to Chase.
5. **Low and fast** (sprint, fall, riding, boat, balloon): low angle that follows, wider lens, never roll.
6. **Orbit** (building, crafting at a bench, idle more than a few seconds): a slow circle at a safe radius, like the orbit in `--film` plans.
7. **Event cut** (see next): a quick cut to a better angle for a moment, then back.

### The director

A small rules engine, no AI model, deterministic given the same inputs:

* Reads events the game already produces: creature hit and killed, player hurt or fell, boss woke, block broken or placed in bulk, goal reached, level up, enter place or biome (`world.place`), mount or dismount, trip started (`world.send`), mini game round start and end.
* Each event has a score (a boss waking beats a block placed). The director keeps a **mood** (calm, exploring, action, build) that sets which shots are allowed and how long each is held.
* **Cut rules** a human editor would use: hold a shot at least 2 s and at most 12 s; no cut within 1 s of the last; don't cut to nearly the same angle (at least 30 degrees or a clearly different size); keep the player on the same side of the screen across a cut (the 180-degree rule) in a conversation or fight; prefer easing to cutting while the player is walking calmly.
* **Action keeps the subject in frame**: in a fight the framing includes the player and the nearest hostile creature; the camera pulls out to hold both.
* **Occlusion**: a ray from the lens to the player (and to the subject); if blocked, move closer or switch operator instead of looking through a wall. Never place the camera inside solid blocks or water unless the player is swimming (then under water is allowed, with the murk the game already draws).
* **Land that isn't made yet**: stay within the streamed area (the free camera's `REACH` of 64 blocks is the model), and tell the streamer to stay put near the edge of loaded land.

### Operators

Each shot type is a small function `fn frame(&Ctx) -> Shot` (testable with no window, like `stage::view::place`). A game can **ask for a look** with `stage.camera` (already in PR 212): if a game's stage camera is set, the crew treats it as the chase shot's base angle and keeps to the game's view (for example a platformer's Side view), only adding easing and the occasional event cut that suits it. A maker can switch the crew's shots off for a game with `film = false`.

## The recorder

* **Live capture** at a fixed rate (30 or 60) through the offscreen path used by `--film`, written by the existing `Recorder` (ffmpeg, H.264, `yuv420p`, `+faststart`). It records at the video's own size (720p, 1080p, 1440p), independent of the window, so the player can keep playing in a small window.
* **Frame pacing**: the live game can't be slowed. If a frame is late the recorder duplicates the previous frame to hold the video's clock, never drops sync with audio; a "recording is slow" light shows on the player's screen and in the report. A **Cinematic** option instead steps the game at a fixed 1/60 s and renders at any speed, as `--film` does, which only works for offline runs and the autopilot, so it's a later step.
* **Sound**: record the game's mixed output and the microphone separately (mic off by default, with a clear red light). Needs a capture tap on the audio mix; ffmpeg muxes the tracks. Credits for the music are written to a text file next to the video (the soundtrack's licenses ask for credit; the program page already promises this).
* **Where files go**: `Videos/Potluck/` (the platform's videos folder), named with the world, date and time. The player can open the folder from the pause menu. No upload from the game: it stays on their machine.
* **ffmpeg**: the snap and Windows/macOS builds need to ship one (LGPL build with libx264 under GPL concerns: check the license; fall back to a patent-free VP9/AV1 encoder, or to PNG sequences, if x264 can't be shipped in an AGPL snap). This is the main open question below.
* **Disk**: show the estimated size, a hard stop at free-space or file-size limits, and finish the file cleanly if the game quits (the recorder's `finish()`).

## Controls and screens (controller first)

* Pause menu, **Stream and film**: add **Record with a camera crew** (start, stop), **Camera style** (Calm, Cinematic, Action), **Quality** (720p30, 1080p30, 1080p60, 1440p60), and **Show the crew's view** (live preview: the player's screen shows what's being filmed, or their own view with the film running behind).
* A quick toggle (a button chord on the pad, a key on the keyboard) starts and stops recording without opening a menu. A small, unobtrusive red dot and timer that is **not in the recording** (drawn on a layer the recorder skips).
* While recording, streamer mode covers other players' names and codes on the recorded picture, as it does on screen. The recording view hides the player's HUD by default, with **Keep the HUD** as an option for a tutorial video, and the player's own name tag is hidden.
* Never record a menu, the chat, a private message or the keyboard on screen: the recorder reads the 3D camera's render target only, so UI and text never reach it unless the player chooses Keep the HUD.
* After stopping: a card with **Open folder**, **Delete**, and (after V2's program) **Share to a game's page**.

## Safety and fairness

* **Other players' privacy**: recording others with the free camera on a shared server is gated by `film::may` already (own worlds, watching a round, games that allow it). The chase camera follows only the player, so it fits any world; it is limited to what the player's own camera could see through walls, and the director never frames other players' faces closer than a set distance on shared servers unless streamer mode names them "Player N".
* **Children**: no recording starts for a younger player without the parent setting that allows it (a `Settings` flag, off by default for the youngest), and the "microphone" never turns on for them.
* **Competitive games**: in a mini game that runs hidden information (Bed Wars, Sky Wars, Trapsmith), the chase camera is **player-bound** and keeps to the player's own sight. It must not be a wall-hack. Event cuts there use only what the player has seen.
* **No cheats through the camera**: the camera never reveals ores for listed servers with `hide_ores` (it reads the same client-side blocks the player has).
* **Comfort**: no shake, no roll, no fast whip. A **Reduce camera motion** option, defaulted to the player's Reduce flashing setting, replaces cuts' motion with fades and limits the pace of easing.

## Testing

* `Crew` and the operators need no window: unit tests on `place`-style functions (never inside solid, always level, speed cap, min and max hold, 180-degree rule, no cut loops) over generated worlds and scripted events.
* A **director replay**: feed a recorded stream of game events (from the autopilot, `tools/autopilot`-style runs or the existing demo scripts) and check the shot list: lengths, cut counts, subject in frame, no frame inside blocks.
* Golden stills from the shot list at fixed times (lavapipe, as the tests for `ui/fits.rs` do); recordings themselves judged on a real GPU (p16g3) under the capture lock, as for other filming.
* A soak: record 30 minutes in survival with bots nearby and check memory (the recorder's frame queue is bounded), disk, and that dropped frames stay under a small share.

## Build order

| Step | What | Size |
|---|---|---|
| **C0** | Spike bundling ffmpeg in the snap and desktop builds (license, size, encoder choice) | small |
| **C1** | `Crew` with Chase and Lead only, in the live game, no recording: **Film view** you can watch (reuses `Me.film`, `place_camera`, `shoot`); tests for placement | medium |
| **C2** | The recorder: live capture to MP4 with sound, start and stop, quality choices, pause menu entries, recording light, disk limits | medium |
| **C3** | The director: moods, event cuts, over the shoulder, wide, orbit, low; replay tests | large |
| **C4** | Game integration: stage cameras as bases, `film` flags per game, mini game rules, maker settings (`film = false`) | small |
| **C5** | Polish: Cinematic mode (fixed-step, any speed), 4K and 60, HDR tone map check, music credits file, Share to the video creator page | medium |
| Later | AI-written edits (cuts after the fact from the event log), vertical video for shorts, a two-camera "split" for party play | |

C1 is useful on its own and low risk; C2 is the part that carries the risk (audio capture, ffmpeg, frame pacing).

## Decisions (Ken, 2026-12-23)

1. **Live recording first.** Offline rendering from a saved event log stays a possible later mode.
2. **Bundle ffmpeg** in the game builds (snap, Windows, macOS), so recording works with nothing installed. Still to check in C0: build it with a license that suits the AGPL snap (an LGPL build; if x264 is a problem, use a different encoder such as VP9 or AV1), and note the credit in About and the licenses.
3. **Game sound only** for the first version. No microphone.
4. **Everyone gets it**, not only the video creator program. The program can still add perks later (4K, sharing to a game's page). Younger players' parent setting still applies.
5. **Handhelds are limited in size**: on the Steam Deck and other Low-tier or handheld devices, recording is capped at 720p30 (and the quality list shows only what's allowed), with a note saying why. Judged by the lighting tier and device, with a way to measure that it holds.

## Risks

* **Frame cost.** The offscreen render plus ffmpeg encoding costs CPU on top of an already CPU-bound render world (see the frame budget notes: Medium and High sit near 60 on the p16g3). Cap the recorder's threads, use a hardware encoder where there is one, and measure on the p16g3 and the deck before promising 1440p60.
* **Audio capture** isn't something the game does today; a tap on the mixer is new work and differs on Windows, macOS and Linux.
* **A director that's boring or wrong** is worse than a plain chase. Starting with Chase and Lead (C1) and adding shots only when they cut well in replay tests keeps us honest.
* **Streaming world edge.** The camera must not look at land that isn't made; keep it within the streamed columns and let the player see the limit.

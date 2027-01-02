# Potluck

A block sandbox where everything is made by someone you know. Build, explore and survive on an island that goes on past the sea, and look inside anything in it: every creature, block and mini game is a small Luau creation you can read, tweak, remix and share with a code.

The concept is idea 26 in [game-ideas](https://github.com/LinuxGroove/game-ideas/blob/main/ideas/26-potluck.md). The game is written in Rust on [Bevy](https://bevy.org/), and creations run in [Luau](https://luau.org/) sandboxes through [mlua](https://github.com/mlua-rs/mlua). The website, [potluck.linuxgroove.com](https://potluck.linuxgroove.com), has the full guide to playing and a field guide to everything in the game.

## Getting it

- **Linux:** `sudo snap install potluck` (add `--candidate` for the newest test release), and `sudo snap connect potluck:joystick` for a controller.
- **Windows and macOS:** the zips on the [releases page](https://github.com/LinuxGroove/potluck/releases). They aren't signed yet: on Windows choose More info, then Run anyway; on macOS, System Settings, Privacy & Security, Open Anyway.
- **Android:** the `.apk` on the [releases page](https://github.com/LinuxGroove/potluck/releases), an early build to install by hand: [how to](mobile/android/README.md).
- **From source:** see [Building from source](#building-from-source).

## Playing

The first time, the game asks your birthday (it sets what you can do online and isn't kept), a name and a look. **My worlds** makes a world: choose **Survival** to gather, craft, eat and get through the night, or **Creative** to build with every block and fly. **Play** has every game and world, and the way to the official server's Lobby, where arches lead to always-on worlds and mini games. The Gnome Gardeners on the Green tell you the island's story (its old greens went cold long ago; light them again) and answer questions, the next goal shows at the top left in survival, and **Goals** (J, or the pause menu) lists them all.

| | Keyboard and mouse | Controller |
|---|---|---|
| Move, look | W A S D, mouse | Left stick, right stick |
| Jump (twice quickly to fly, in creative) | Space | A |
| Crouch, get off | Shift | B |
| Sprint | Left Ctrl | Left stick click |
| Break, place | Left and right mouse buttons | Right and left triggers |
| Choose what's in hand | 1 to 9, mouse wheel | Bumpers |
| Backpack (survival), every block (creative) | E or I | Y |
| Interact (ride, open, talk, trade) | F | X |
| Look inside what you aim at | L or Tab | D-pad left |
| Goals | J | Pause, then Goals |
| Map | M | View |
| Chat (start a line with / for a command) | T or Enter | D-pad up |
| Mark a waypoint | B | D-pad down |
| Minimap nearer, further or off | N | D-pad right |
| First or third person | F5 | Right stick click |
| Pause | Esc | Start |

Every key and pad button can be moved in **Settings, Controls**. `/help` in chat lists the commands; ops (whoever hosts a world, and a server's `ops`) also have `/tp NAME OTHER`, `/gamemode MODE NAME` and `/op`.

If the game closes by itself, it leaves a crash report and its log in the `logs` folder of its data folder (`~/snap/potluck/common/logs` for the snap; **About** says where). Please send them with your report.

### Playing with friends

- **On the same network:** one player hosts a world from My worlds (X, or F); the others choose Join a world, where the world shows up by itself.
- **Over the internet:** run `potluck-server` somewhere friends can reach (below), and everyone joins by its address: `192.168.1.20`, `potluck.example.org:47126` or `https://potluck.example.org`. Servers listed on the market show under **Servers on the market** in Join a world.

Creations the host or anyone else brings into a world are sent to everyone who joins, and Tweak changes show for everyone at once.

## The market

Share something you made from Look inside: **Share to Everyone** puts it on the market at [market.potluck.linuxgroove.com](https://market.potluck.linuxgroove.com) once a moderator has looked at it, and **Share by code only** gives it a code for the people you tell. Each creation keeps one code, and sharing it again makes its next version. **Test with friends** makes a draft first: a code of its own that only your friends can load, for a week. If a new version turns out broken, **Go back a version** puts the one before it out again. On the web anyone can read its code, its versions and what changed in each, and its family tree of remixes.

Remix something from the market and change it, and **Suggest my change to the original** sends your change to its maker. They see it under **Changes others suggested**, can try your remix in their world, and merge it into theirs from the game, with your name on the change.

There are no passwords and no emails. The game signs in to the LinuxGroove game server with a random id for your device, and **The market** (in the pause menu and on the title screen) or **Your profile on the market** (in Settings) opens the market signed in as you, or shows a QR code to carry on on your phone: handy on a controller. The profile is a name, a line about you and a block head picked from a few colors, eyes and hats. While the market is new, sharing to Everyone needs an invite code, entered on your page there.

One account works on several devices. In **Settings**, **Link a device** shows a code on a device that's already yours; type it on the new one, on the same screen, and it plays as you, with your name, block head and what you've shared (servers go by it too). The market's **Your devices** page lists them, unlinks them, makes link codes and makes a **recovery code**: write it down, and if you lose every device it brings your account to a new one, as often as you need until you make another. A device that already shared things of its own can't be swallowed by another account; link the other way.

### Jams

Each week a moderator sets a theme ("Things that float") on the market's **Jams** page. While it runs, make something for it, share it to Everyone and choose **Enter it in this week's jam** under Share (or on its page on the market); a maker can enter three. When it ends, the four entries that got the most stars while it ran are its favorites, and they go on the arches of every new world's Green for a month. The jam running now shows on Explore, in the pause menu and in Creations.

### Younger players and parents

The first time the game starts it asks the player's birthday (month and year, not kept), which sets whether they play as a younger player (under 13). Younger players share by code only, for friends; they can't send suggestions to other makers; their market profile has no line about them; and the server list shows only servers that say they're for all ages, while listed servers that don't turn them away (a friend's world always lets them in). **Settings, Family** changes the age and can turn sharing or servers from the market's list off, behind a PIN of 4 to 8 numbers, kept only as a hash. A forgotten PIN can be cleared by deleting the `parent_pin` line from `settings.toml` in Potluck's folder.

On the market, a moderator can mark a creation **Checked for all ages** (when they list it, or later on its page), and Explore has a filter for those. The base game's creations are checked for all ages, and a new version starts without the mark until someone looks again.

The market's service is `potluck-share` (in the private `LinuxGroove/potluck-market` repository): it keeps every creation as a git repository in [Forgejo](https://forgejo.org/) and its files by hash in a folder or S3, checks every version (size, the API it needs, that the code compiles, words), signs what it serves so the game knows a code brought what the market checked, and serves the web pages. It's deployed as the `potluck-market` snap (the private `LinuxGroove/potluck-market` repository), with Forgejo, Caddy and the relay for worlds shared from home; `deploy/market/test.sh` runs its tests against a Forgejo of its own. `potluck-share check FOLDER` runs the market's checks on a creation before sharing it.

## potluck-server

A world that runs with nobody at the keyboard. It keeps the world and the creations players bring between restarts, and a web browser pointed at its address shows who's playing.

```sh
sudo snap install potluck-server
sudo potluck-server.info                                      # the addresses friends type
sudo snap set potluck-server domain=potluck.example.org       # HTTPS with a Let's Encrypt certificate (ports 80 and 443)
sudo snap set potluck-server tls.cert=fullchain.pem tls.key=privkey.pem   # or your own, kept in /var/snap/potluck-server/common
sudo snap set potluck-server name="Riverbend" port=47126 seed=26 beacon=false
```

With `domain` set, the snap runs Caddy in front of the world for automatic certificates. With a certificate of your own, the server speaks TLS itself on `tls.port` (443 unless set). Either way the plain port keeps working for players on the local network.

The rest of its settings are in `server.toml` in its data folder (`/var/snap/potluck-server/common/world/server.toml` in the snap), written on the first start with every setting explained ([packaging/server.toml](packaging/server.toml) is the same file):

- **Who may join**: `join = "anyone"` who knows the address, `"signed-in"` players the market vouches for (the game asks the market for a pass naming this server's address, good for five minutes), or `"list"` for only the handles in `allow`; `ban` keeps handles out; `max_players` (50). A listed server is for players 13 and older unless `all_ages = true`.
- **What players may do**: `build` (place and break blocks), `bring` (their own creations: `"anyone"`, `"signed-in"` or `"nobody"`), `teleport` (go to waypoints and friends from the map) and `chat`.
- **Chat**: every line, private messages too, is kept for 90 days in `chat/` in the data folder, a file a day, for you to read (days before today's are packed: `zcat chat/2027-01-01.jsonl.gz`); put a `chat_words.txt` there (one word or phrase a line, `word*` for words starting with it, like [assets/chat_words.txt](assets/chat_words.txt)) to hide your own list of words instead of the game's. Players who aren't younger can turn the filter off for themselves, so the log keeps both what was shown and, where they differ, what was typed (`plain`). Phone numbers and addresses are starred out in both, whatever the list or the setting. The game's own list stays on over yours for younger players and whoever keeps the filter on.
- **Creations it always runs**, by market code: `creations = ["ABCD2345", "WXYZ6789@3"]` (the newest version each start, or the one after `@`).
- **The server list**: make a token on the market's **Your servers** page, then set `list = true`, `address` (what players type) and `market_token`. The server sends a heartbeat every minute; the market lists it once it has reached the server's status page at that address, and shows its creations' boards on their pages.
- **Links to other servers**: `[links] rodeo = "wss://rodeo.example.org"`, which creations send players to with `game.send(player, "rodeo")`.

Outside the snap: `potluck-server --help`, and `potluck-server --check` to read the settings and say what's wrong. Every command line option can also come from the environment (`POTLUCK_CONFIG`, `POTLUCK_NAME`, `POTLUCK_PORT`, `POTLUCK_TLS_PORT`, `POTLUCK_CERT`, `POTLUCK_KEY`, `POTLUCK_SEED`, `POTLUCK_MAX_PLAYERS`, `POTLUCK_HOME`), and wins over `server.toml`.

The status page's `/status.json` has what a soak test needs: players, creatures, the average and slowest tick of the last ten seconds, bytes sent a second and time up. `potluck-bots --address=ws://HOST:47126 --bots=50 --minutes=600 --build --report=soak.jsonl --pid=SERVER_PID` joins that many bot players, who walk about, build, and pat, bop and ride creatures, and writes a line of numbers a minute: with `--pid`, the server's memory, CPU and threads too, and what the bots received by message.

[docs/portals.md](docs/portals.md) is the glowing gates and titles: the Lobby's, the ones players build, and how a creation places its own.

[docs/tags.md](docs/tags.md) is how the LinuxGroove tag turns up on walls (and how players' own tags will, one each), and the splash.

[docs/hosting.md](docs/hosting.md) is the guide to running Potluck for more people: what a world, a player and a creation cost (measured), the minimum machines, a cheap start, deploying worlds and the market, hosted worlds that scale, and the code changes on the way to hundreds of thousands of players.

## Making creations

Remix anything from Look inside, or put a folder in `creations/` of your Potluck folder (`~/snap/potluck/common` for the snap, `~/.local/share/potluck` from source). A creation is a `potluck.toml` and Luau files (a creature can be just a body and `behaviors` from a library: wander, follow food, follow whoever pats it, run off, chatter); [creations/AGENTS.md](creations/AGENTS.md) describes the API, and every remix gets a copy of it and of the API's types, so editors and AI helpers know what's there. A coding helper on the same computer can also work with the running game through the dev bridge (**Settings, Dev bridge for coding helpers on this computer**, or `--bridge`): an MCP server (Streamable HTTP, no sign-in) at `http://127.0.0.1:47130/mcp`, which Lumo Code (Proton's), Claude Code, OpenCode, Pi, Antigravity, Codex or any helper with HTTP MCP can use (the website's Make page has each one's setup lines), that lists creations, reloads them, reads their logs, runs a line inside one, turns knobs, looks around the player, takes screenshots, type checks a creation and runs its own tests: a `test.luau` whose cases play in a world of their own (`potluck-server --test=FOLDER` runs them too). As you save, Look inside also lists what Luau's type checker is sure is wrong in your own creations, with the line: a misspelled name, a call given the wrong number of values, text where a number goes. [creations/mossback](creations/mossback) is the worked example, and [creations/rodeo-ram](creations/rodeo-ram) and [creations/balloon](creations/balloon) have client halves: a second file that runs on each player's own game, for what only they see (the balloon's reads the world under you to show how high you are).

The API comes in modules, each with its own version (`@potluck/world` 0.12, `tweak` 0.1, `game` 0.1, `store` 0.1, `input` 0.1, `ui` 0.2, `sound` 0.2, `net` 0.2, `test` 0.3), never tied to the game's version. [docs/api.md](docs/api.md) is the promise that goes with them: what stays working as the API grows, and the sandbox's limits.

## The website

[site/](site) is Potluck's website: why to play it, how to play it, a field guide to every block, item, creature, recipe and base creation (made from the game's own data, so it stays true), and how to make and share creations with a coding helper. [site/README.md](site/README.md) says how it's built.

## Building from source

Rust 1.97 or newer, and on Linux Bevy's usual dependencies:

```sh
sudo apt install pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
cargo run --bin potluck -- --play          # straight into the world
cargo run --bin potluck-server             # an always-on world on port 47126
cargo test                                 # the world, creations, the sandbox, joining, TLS
```

`POTLUCK_HOME` sets where the game keeps its world, settings and creations. Builds from source share codes only on a local game server (the public server's key is added by CI) and send no launch ping.

### Seeing it without a GPU

`potluck --demo=DIR --size=1280x720` plays through the game on its own (walk to the Green, ride a Mossback, Look inside, Remix, change the code, Tweak, build, nightfall) at a fixed 30 frames a second however slowly the machine draws, and records `DIR/potluck-test-run.mp4` (with ffmpeg) and stills. With Mesa's software Vulkan:

```sh
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json xvfb-run -a -s "-screen 0 1280x720x24" \
  target/debug/potluck --demo=/tmp/demo --size=1280x720
```

`potluck --shot=out.png --after=8 --at=x,y,z,yaw,pitch --time=0.5 --screen=inside` takes one screenshot, and `--lighting=high` tries a lighting tier without changing your setting. Built with `--features raytracing`, Ultra is ray traced on graphics cards that can (NVIDIA RTX, recent AMD and Intel Arc).

## Releases

Pushing to `main` builds the snaps (`potluck`, `potluck-server` and `potluck-players`, for amd64 and arm64; the market's snap is built in a private repository), the Windows and macOS zips and the Android APK; releases get the zips and the APK attached; each push to `main` is published to the snaps' edge channel, and each GitHub release (tagged `vYYYY.WW.MINOR`: Releases, Draft a new release, choose a new tag, Publish) to candidate. Moving a revision on to stable is by hand, and pull requests never publish. Versions are `vYYYY.WW.MINOR` tags, derived by `tools/version.sh` as in the other LinuxGroove games.

## License

The code (the game, the world server and the market) is free software under the GNU Affero General Public License, version 3 or later; see [LICENSE](LICENSE). Commits made before 2026-11-30 were published under the MIT license, and copies of them stay under it. The fonts (Bungee and Barlow) are under the SIL Open Font License ([assets/fonts/OFL.txt](assets/fonts/OFL.txt)). Creations carry their own license in their `potluck.toml`; the base game's are CC-BY-4.0. The music's authors and licenses are in [assets/music/CREDITS.md](assets/music/CREDITS.md).

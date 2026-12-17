# Many worlds, one front door: a plan

Status: plan only, nothing built (2026-12-14). Ken's ask: `potluck-server` should be able to host several worlds, with a **lobby** as the common entry point whose **portals** lead to the other worlds, whether those run in the same server or on another server by address (a bit like Bungee). Public servers should be able to scale by moving worlds onto dedicated VPSs. Admins can design their own lobby, or have one made for them from the worlds they configured.

Standing rules this plan keeps: snaps only, never Docker; every feature works on a controller; a server with one world and no lobby behaves exactly as today.

## What we have today (so the plan reuses it)

- One `potluck-server` process is one world: one `sim()` (a Bevy app), one data folder, one `server.toml` (`hosting::ServerConfig`), one port (plus TLS). `docs/hosting.md` already runs several worlds on a machine as **parallel snap installs** (`potluck-server_w1`, ...) with Caddy naming each; there is no lobby and nothing joins them.
- **`Msg::Go { address, note }`** already moves a player to another server: the client drops its connection and joins the address as a fresh `Hello`. Creations trigger it with `game.send(player, link)` for names listed in `server.toml`'s `[links]`. The Green's four arches (`world::portal_xs()`, `PORTAL_Z`) are the existing portal look.
- **Passes**: the market signs `{handle, name, aud, exp, young, peer}` (Ed25519, 300 s); `Rules::admit` checks it with the market key and `aud` against the address the player typed (`same_address`).
- **Per-world settings already exist as a file**: a kept world's `world.toml` (`worldcfg::WorldConfig`: seed, mode, difficulty, cheats, keep_inventory, the four rules, time, start biome, creations enable/disable) and `worlds/<id>/` folders (`worlds.rs`). A multi-world server can use the same folders and the same file.
- Guests' pockets, health and place are kept **by name per world** by the host (`Store.carried`, `Msg::Carry`), so a world already owns its players' state; nothing is shared between worlds.
- The market's server list takes a heartbeat with a count every minute; `status_url` refuses addresses with a path.
- Process-global state: made blocks and items (`blocks::MADE`, `items::MADE`: ids leaked into process-wide arrays), thread-local noise caches, one `PROTOCOL`. This is why two worlds can't safely be two Bevy apps in one process (see "Decision 1").
- Measured costs to plan with (`docs/hosting.md`): an empty world is 75 MB and 3% of a core and starts in 0.25 s; a player costs about 0.9 MB and, today, 27 to 71 KB/s in a crowd.

## Decisions at a glance

| # | Question | Recommendation |
|---|---|---|
| 1 | How do several worlds run? | **One supervisor process starts one worker process per world**, all from the same `potluck-server` binary and snap. Not several apps in one process. |
| 2 | Lobby | **One lobby to start, run by its own `potluck-server` snap instance (on the market's VPS, but not in the market process).** A lobby is **a world like any other** with a small role: "lobby" worlds can't be built in, run peaceful, and know the portal list. Off by default; on when a server has two or more worlds. |
| 3 | Moving a player | **Redirect with a signed ticket** (an extension of `Msg::Go`), not a full proxy. Optional front-door proxy later for one-port or IP-hiding setups. |
| 4 | Remote worlds | A portal's destination is `local:<id>`, `remote:<address>`, or `group:<name>` (several worlds of one kind, placed by the registry). Remote needs a pass from the market, or a ticket from a trusted peer for servers with no market. |
| 5 | Player state | **Separate by default** (inventory per world). Worlds may opt into an **inventory group** on one supervisor; carrying things across servers is a later, signed, opt-in step. |
| 6 | Scaling | The same supervisor runs on each VPS and **registers with the market's fleet registry**; lobbies and `group:` portals ask the registry for a world with room. Worlds sleep when empty. |
| 7 | Lobby design | Three levels: **generated** (default), **a creation with a portal API** (admin writes Luau), **a built world** (admin builds a plaza with portal blocks). All use one portal definition. |

## 1. Shape of the server

### Decision 1: a supervisor and workers

Three ways to host several worlds were weighed:

| Option | For | Against |
|---|---|---|
| A. **Supervisor + one worker process per world** (recommended) | Worlds can't hurt each other: a crash, a leak or a slow creation stays inside one process. No shared statics (made blocks are per process, so each world's made blocks and ids stay its own). Per-world memory, CPU priority and affinity are ordinary process settings. Same binary and snap, no parallel-install flag. Workers can be moved to another machine later without code changes: that *is* the remote case. | About 75 MB of memory per running world (but sleeping worlds cost nothing), and a hop through the supervisor for control messages. |
| B. Several `sim()` apps in one process | One memory footprint, no processes. | Process-global made blocks and caches would have to become per world (large refactor); one stalled tick stalls every world; hard to limit one world's creations. |
| C. Parallel snap installs (today) | Works now. | Each is set up by hand, snapd marks parallel installs experimental, nothing connects them, no lobby. |

**Recommendation: A.** The supervisor is `potluck-server` run with a `[[world]]` list (or `--supervise`): it owns the public port and TLS, the status page, the registry heartbeat and the lobby's portal list, and starts workers (`potluck-server --worker --world=<id> --port=<loopback port>`) on demand. A worker is exactly today's server for one world, plus a control channel to the supervisor (a Unix socket in `$SNAP_COMMON`, line-delimited JSON): it reports player count, tick time, memory, and asks for ticket checks and group state. With one `[[world]]` (or none) the supervisor isn't started and the server runs as it does now.

### Config shape

`server.toml` keeps every setting it has now as the **defaults for all worlds**. New tables add worlds and the lobby. Nothing breaks for existing files: with no `[[world]]` the file means one world, as today.

```toml
name = "Riverbend"
port = 47126
join = "anyone"
mode = "survival"              # defaults for every world below
max_players = 200              # the whole server

[lobby]
mode = "auto"                  # off | auto | world | creation   (see section 3)
# world = "plaza"              # mode = "world": the id of a [[world]]
# creation = "ABCD2345"        # mode = "creation": a market code or folder
return = true                  # players can always go back (menu button and /lobby)
default = true                 # new arrivals land in the lobby

[[world]]
id = "meadow"
name = "Meadow"
about = "Gentle survival with the base creations."
folder = "worlds/meadow"       # its world.toml (the kept-world file) and save live here
max_players = 60
danger = "gentle"
sleep_after = "10m"            # stops when empty, wakes on demand
inventory_group = "main"       # worlds sharing a group share pockets (section 5)

[[world]]
id = "arena"
name = "Arena"
mode = "creative"
pvp = true
cheats = false
all_ages = false
max_players = 24
memory = "1G"                  # per-world limits, section 8
tick_budget_ms = 12

[[world]]
id = "far-isles"
remote = "wss://isles.example.org"   # on another server: a portal only, no worker
name = "Far Isles"
trust = "market"               # market | peer:<key> (section 4)
```

Per-world values override the server defaults; each world's own `world.toml` (seed, rules, time, creations) is the same file a kept world already has, so a world made by hand in the game can be dropped in as a folder. `--check` validates the whole file: unique ids, a lobby that names a real world, remote addresses that parse, `inventory_group` members that agree on creations that change items, and limits that fit the machine.

## 2. The lobby

A lobby is a small world with three properties: nobody can build or break (`build = false`), it is peaceful and keeps everyone in the same mode, and the supervisor gives its creations one extra API, the portal list (section 3). It is a real world with a real save, so admins can build in it from the console as an op, and it sleeps like any other when empty (but is the last one to, and starts first).

- **Where players land**: with `lobby.default = true` a join with no world named goes to the lobby; otherwise to the first `[[world]]`. A player can still ask for a world by address (`wss://host/?world=arena` or a world's own subdomain), so friends can share a link straight into a world.
- **Getting back**: **Back to lobby** is a line in the pause menu (pad friendly, one press) and `/lobby` (not a cheat command). Players are never stuck in a world with no way out.
- **Worlds list without walking**: the pause menu also gets **Worlds**, a list screen of the same destinations as the portals (names, players, mode, age mark, full or asleep). Portals are the place; the list is the controller-and-accessibility path, and what a kid on a tablet will use. Both end in the same transfer.
- **Chat and boards**: lobby chat is on by default (younger players get quick lines as everywhere); each world keeps its own boards and `store.json`; a world's `/msg` reaches only its own players, with `/msg` across the server a later step (needs the supervisor to relay).

## 3. Portals and lobby design

### One portal definition

A **portal** is a destination plus how to show it:

```
id, name, about, icon/color, to = "local:<id>" | "remote:<address>" | "group:<name>",
carry = "none" | "group",  note = "text players see on leaving"
```

The supervisor turns each `[[world]]` into a portal automatically; admins can add more in `[[portal]]` tables (for remote servers, groups, or renamed/hidden ones) and can hide a world from the lobby (`portal = false`). A remote destination can name a world or pool on that server after a `#` (`remote:wss://games.example.org#bedwars`): the world there sends the player on to it. `game = true` marks a portal as a mini game (a pool always is one), which a Lobby stands apart from the worlds; a pool on another node of the fleet shows as one gate without any `[[portal]]`. It keeps live facts for each: asleep or running, players and max, mode, age mark, game version and `PROTOCOL` match, last seen. That data, not the config, is what the lobby shows.

### Level 1: generated lobby (default)

When `lobby.mode = "auto"` the supervisor builds a plaza from the server's seed the first time and keeps it: the Green's arches (reusing `portal_xs()`), one arch per portal in a ring, with its name in a banner (`holders`' sign drawing), a counter of players over the arch, and a color for the state (open, full, asleep, locked, version mismatch). More than eight portals make a second ring or hall (portals sorted by `order`, then name). A noticeboard shows the server's name and `about`. Walking into an arch, or Interact on it, asks "Go to Arena? 12 playing, creative, 13 and up" with Go and Stay (A and B on a pad). It is deterministic from the config, so changing `[[world]]` and restarting redraws it; admins who build on top mark their own regions `keep_out`.

### Level 2: an admin's lobby as a creation

For admins who want their own design without building by hand, a lobby can be a **creation**: Luau with a new API module, `@potluck/portals@0.1`:

- `portals.list()` returns the portals above with live state; `portals.watch(fn)` calls back when counts change (once a few seconds, not every tick).
- `portals.send(player, id)` begins a transfer (a creation can't send a player where the portal list doesn't allow, and can't send players the rules forbid, section 7).
- `portals.can(player, id)` tells why a player can't go (full, asleep and waking, version, age, not on the allow list), so a creation can show it.

With a made block, `[blocks.gate]` plus `portals.send` on `block_used` and step events, a creation can make arches, doors, teleport pads, buttons, a hall of paintings or a ship that sails to the next world. Existing `game.send` and `[links]` keep working unchanged and become shorthand for `portals` entries. The API follows `docs/api.md`'s promise (versioned; minors only add) and the market's `checks.rs` knows the module.

The base game ships **two example lobby creations** (a plaza with arches that is the auto lobby written in Luau, and a "world map" board), so admins fork and remix them from the Creations screen like any other creation. They have `test.luau` tests like base creations do.

### Level 3: a built world as the lobby

An admin who prefers to build can make the lobby in the game as a kept world (any mode, any tools), and place **Portal blocks**: a base block (made by a base creation) with a `destination` setting chosen from the portal list in a controller-friendly picker (the Tweak screen's choice row). The block is a frame that glows by state. The server runs that world with `lobby.mode = "world"` and `world = "<id>"`. Because a portal block only stores a portal id, a lobby built once keeps working as worlds are added, renamed or moved to other VPSs.

### What stays out of scope

No cross-world creatures, no shared block edits between worlds, no seamless "walk through, no loading screen" for remote worlds (a transfer is always a short loading screen, as a reconnect is). Those belong to the big-world plan in `docs/hosting.md` stage 2.

## 4. Moving a player: transfer

### Decision 3: redirect, not proxy

Bungee-style proxies pass all game traffic through the gateway. For Potluck that is the wrong default: traffic is the expensive part (27 to 71 KB/s a player today, `docs/hosting.md`), and a proxy would double it on the gateway and cost a thread per connection, the thing the hosting plan is trying to remove. A **redirect** costs the gateway nothing after the hop and works the same for local and remote worlds, because `Msg::Go` already exists. So:

- **Default: redirect.** The player's game disconnects and joins the destination with a ticket. The player sees one loading screen with the destination's name; the transfer takes about a second for a running world (join today is 1.2 MB, 0.3 MB after the network work) plus 0.25 s if the world was asleep.
- **Optional front door** (`expose = "proxy"`, later milestone): the supervisor accepts the connection and relays bytes to a worker on loopback, so a one-port VPS needs no other open ports and worker ports aren't public (and a DDoS can't aim at one world). Same ticket, same protocol; the supervisor just carries the bytes. Cost: gateway bandwidth and a connection thread each, which is why it is optional.

For local worlds the supervisor answers `Go` with a path on its own address (`?world=arena`, or the world's subdomain; the market's server list takes addresses without paths today, so listing a world on the market uses its name, not its path).

### The ticket

A **transfer ticket** is a short signed token the supervisor (or any server with a key) gives a player to enter a world:

```
{ from, to_world, to_address, handle, name, young, skin, group, carry_hash,
  protocol, version, iat, exp (60 s), nonce }   signed Ed25519 by the sender
```

- **Same supervisor**: tickets are signed with the supervisor's own key; workers trust it through the control socket, so no market is needed at all. A one-use nonce stops replay (the worker asks the supervisor "has this been used?").
- **Remote, listed or signed in**: the player's game fetches a market **pass** for the destination, exactly as joining any listed server does today (`aud` = the destination's address), so nothing new is trusted and the destination keeps its `join` rules (`admit`). The ticket then only says "this player is coming from there, with this much carry".
- **Remote, home or unlisted servers with no market**: a server can list **trusted peers** by public key (`trust = "peer:<key>"` per remote portal, with the peer's key in `peers`), then accepts tickets signed by them. The ticket's `young` flag is signed by the sender, so a remote can't be lied to about age in the other direction either (the destination also applies its own `all_ages` rule; a younger player is never sent to a world that isn't all ages, section 7).

### The handshake

1. Player enters a portal or presses a list line. Their game sends `Action::Portal(id)` to the host (a world that isn't a lobby can have portals too, e.g. an exit).
2. The host checks the portal: allowed for this player (age, allow list, mode), destination known. It replies `Msg::Go { address, world, note, ticket, expect: { protocol, version } }` (new fields; PROTOCOL bump).
3. The game checks **before leaving**: fetch the destination's `/status.json` (it carries `protocol`, `version`, `players`, `max`, `all_ages`, `asleep`); if the `PROTOCOL` differs it stays and shows "Far Isles runs a different version of the game", no disconnect. Portals that can't be entered are shown disabled with the reason, so most mismatches are caught in the lobby before a press.
4. The game saves local state (waypoints, settings, the look), disconnects, and sends `Hello { world, ticket, pass, ... }` to the destination.
5. The destination (supervisor for local worlds, then worker) verifies the ticket and pass, makes or finds the player's per-world state (section 5), starts the world if it was asleep (holding the connection with "waking..." for up to 10 s) and answers `Welcome`.
6. On any failure the player is returned to where they were with a plain reason, or to the lobby if their origin world is gone. A transfer never leaves a player at a black screen: the game keeps the origin address and offers Try again, Back, Quit.

## 5. What a player carries between worlds

Today a world keeps what each guest carries by name (`Store.carried`) and the player's own game keeps waypoints, settings and look. Items are things (`Thing` ids) that mean different things in different worlds (made blocks and items get ids per world), and survival worlds are balanced around their own economy. So:

- **Default `carry = "none"`: each world has its own pockets, health, XP, bed and home.** A first visit starts as a new arrival in that world's own rules (creative worlds give creative pockets). Coming back resumes the player's last state there. No duplication is possible because nothing moves.
- **Identity travels**: name, handle, the look and worn pieces, `young`, the market account (for boards), and the player's own waypoints (per device, per world already).
- **Inventory groups** (`inventory_group = "main"` on worlds of one supervisor): the group's pockets are kept by the supervisor, by player name, and the *single active world* owns them: entering a world of the group takes the pockets from the supervisor (the previous world's final report has been handed in when the player left), leaving gives them back. A world's creations must agree on item names; items a world doesn't know (made items from a creation it doesn't run) are kept aside by name and returned, never deleted (this follows `world.give`/`Msg::Carry`'s by-name handling and the "creations make their items again before pockets come back" rule). Health, XP and charms are per world unless a group says `share = ["xp"]`.
- **Across servers**: `carry = "group"` on a remote portal sends the pocket list, by name, inside the signed ticket (capped at 36 slots, the pockets' size), and the destination accepts only things it knows and only if it lists the sender in `carry_from`. This is the dupe-prone part (a server that doesn't deduct on leaving can print items), so it is **the last milestone and off unless both ends opt in**, with the sender removing items before the ticket is signed and the destination accepting each ticket once.
- Kids: nothing from a world that isn't all ages comes into one that is, and `carry` never applies across an age boundary.

## 6. Scaling: splitting worlds across VPSs

Principle: the same supervisor binary runs everywhere; a "fleet" is supervisors that tell the market what they run. `docs/hosting.md`'s stage 1 ("worlds we host", `/api/play`) and this plan converge: a lobby portal of type `group` *is* the placement call.

### Static split (first, no registry)

Move a world to a new VPS by changing one line: on the first server turn `[[world]]` into `remote = "wss://w2.example.org"`, on the new VPS run the same snap with that world. Lobby, tickets and carry rules are unchanged. This is a manual but complete answer for a handful of worlds, and needs only the remote portal work.

### Registry (second)

A new market service, **`/api/fleet`** (beside the server list, with the same owner tokens):

- **Register**: each supervisor sends a heartbeat every 10 to 30 s with `{node_id, address, region, protocol, version, capacity {cpu, memory, max_players}, worlds [{id, kind/group, players, max, state, tick_ms, all_ages, mode}]}`. Existing `market_token` lets one owner register a fleet; `MAX_SERVERS` (five per account today) gets an official/fleet kind with a higher limit.
- **Health**: a node is up if its heartbeat is recent and its status page answers; the market probes `status.json` as it does for the server list. A node with a stale heartbeat is drained from placement for 60 s, removed from portals after 5 minutes, and its worlds shown as "unavailable" (not deleted).
- **Placement**: `group:<name>` portals ask the registry (through the supervisor, with the player's age and friends) for a world of that group: friends first, else the fullest world that still has room below a soft cap (80% of `max_players`), else a node with spare capacity starts a new instance of the group's template (or wakes a sleeping one). The reply is the address plus a ticket, so a lobby can have one "Survival" portal that sends players to Survival-1, Survival-2, ... as they fill up.
- **A node agent is the supervisor**: it starts, stops and sleeps workers on its own machine on the registry's request (`/api/fleet/start`, authenticated, long-polled or over a persistent connection from the node, so VPSs need no inbound control port). No separate agent snap and no Kubernetes needed until the hosting plan's stage 3.

### Deployment (snaps only)

One snap, `potluck-server`, on every VPS: `snap set potluck-server fleet.token=... fleet.region=us-east worlds="..."` or edit the `server.toml` in `$SNAP_COMMON`. Splitting a busy server is: install the snap on a new VPS, add its token, move a world's folder (a save is a folder; `rsync` or the market's object storage), flip the portal. Caddy (already in the snap) takes the node's wildcard name for the workers it exposes. Parallel installs stay available for operators who prefer separate service limits via systemd drop-ins.

### Capacity guide

Rule of thumb from the measurements in `docs/hosting.md`: a 6 vCPU, 12 GB VPS with 2 Gbit/s unmetered (OVH's VPS-3) carries about 1,500 to 2,000 players online today, in 30 to 40 worlds of 50: memory (about 1 MB a player, 75 MB a world) and CPU (10 to 20% of a core for a full world) leave room, and bandwidth (11 to 21 Mbit/s for a full world) is what fills first. The network work in `docs/hosting.md` raises that several times. Disk is not a limit: a world's save is under a megabyte to tens of megabytes. The supervisor reports memory and tick time so the registry can stop placing on a node near 70% CPU or 80% memory.

## 7. Rules per world, kids, ops

- **Rules** (mode, danger, pvp, fire, mob_griefing, keep_inventory, cheats, build, teleport, chat, screens, bring, join, allow, ban, creations) are per world, with server-wide defaults, because the same settings already exist as one set in `ServerConfig` and `WorldConfig`.
- **Kids**: `all_ages` is per world. A younger player sees, in the lobby and the list, only worlds that are all-ages (others are hidden, not grayed, so the lobby doesn't advertise them), and the supervisor refuses `Action::Portal` into one (and tickets carry `young`, signed). A lobby creation is checked for all ages like any creation a younger player's game runs; if it isn't, younger players are held to the generated lobby. Remote destinations count as all ages only if the registry or the market's list says so, or the operator marks the peer (`all_ages = true` on its `[[portal]]`). Chat across worlds stays closed for younger players. The parental settings (sharing, friends) don't change.
- **Ops**: `ops` is server-wide by handle, with `[[world]] ops = [...]` extra ops for one world (a world's own builder or moderator). Ops stay ops across local worlds (the supervisor passes the handle), and get `/world NAME` (go anywhere), `/send NAME WORLD`, `/worlds` and `/lobby`; ordinary players get `/lobby` and `/worlds`. A world's `cheats = false` takes ops' commands away *in that world* (as `Net.cheats` does now) but not their ability to leave it. Ops on a remote server aren't ops here unless that server's own file says so (trust is not transitive).
- **Bans and allow lists** apply server-wide first, then per world; a ban on a world only keeps the player out of it, a server ban removes them from every world and the lobby.
- **Limits and fairness**: `max_players` is per world with a server-wide cap; when a world is full the portal says so and offers the next world of its group, if any. A player can be in one world at a time on a server (the supervisor closes the older connection).

## 8. Per-world resource limits

The worker is a process, so ordinary tools apply, within what a strict snap allows:

- **Players**: `max_players` per world; the supervisor's total is the server's.
- **Creations**: today each creation has 32 MB and 15 ms a tick, but nothing limits how many run or how much they cost together. Add per-world `creations_max` (how many may run), `tick_budget_ms` (a total per tick across all creations; over it the slowest are paused for a few seconds and the log says which), and `bring_max_per_player`. Applies to the lobby too.
- **Process**: the supervisor sets `RLIMIT_AS`, a `nice` value and (where the snap allows it) CPU affinity on each worker, and watches RSS and tick time. A worker over its memory limit is saved and restarted, with the lobby notified, and a repeated offender is marked unavailable until an op clears it. cgroups need `systemd` drop-ins (documented in `hosting.md` for parallel installs) and aren't available to a strict snap's child processes, so true per-world cgroup limits remain an operator's choice for the parallel-install setup.
- **Sleep**: a world with nobody for `sleep_after` (default 10 minutes) saves and stops; a portal press wakes it (0.25 s measured, plus its creations' start). Running a hundred worlds costs memory only for the awake ones.
- **Backups and saves**: each world autosaves into its folder as now; the supervisor saves all workers on stop and on `snap stop`'s SIGTERM within the 30 s stop timeout (the snap's `stop-timeout`), with worlds saved in parallel.

## 9. Controller friendliness

- Every portal is reachable by pad: walking into an arch isn't required, Interact (A) on it opens the card; **Worlds** in the pause menu lists the same destinations, with the cursor on the player's current world and a tooltip row for details.
- The portal card, Worlds list, the "Go to..." confirmation, the failure screen (Try again, Back) and the admin-facing portal picker (the Portal block's Tweak row) are normal menu screens: focus order, A/B, on-screen keyboard for typing a remote address, and a case each in `ui/fits.rs` at the thirteen sizes.
- Nothing needs reading small text: counts and states are also colors and words, not color alone (for the age and version states).
- The lobby's own camera and comfort are as everywhere: no shake, the transfer is a fade (like the trip fade, `waypoints`), never a cut with motion.

## 10. Tests

- **Unit** (`tests.rs`, `hosting.rs`): the config parses, defaults flow into worlds, `--check` rejects bad files (duplicate ids, lobby naming nothing, two worlds on one folder, remote addresses with paths when listed, a group with mixed `all_ages`); ticket sign/verify, expiry, audience, replay (nonce used twice), tampering with `young`, trusted-peer keys; portal visibility per age; group placement picks friends then fullest then wakes.
- **Supervisor integration**: a supervisor with a lobby and two worlds in a temp folder, bots join the lobby, hop through every portal and back (`potluck-bots --hop` walks to a portal block and presses Interact), assert Welcome per world, pockets unchanged on return, a world that crashes is restarted and the lobby shows it, sleeping worlds wake. PROTOCOL mismatch across a remote portal fails before disconnecting.
- **Remote**: two supervisors on loopback with different keys, a trusted-peer ticket and a market-pass path (the existing Forgejo-free market test harness in `share-service/tests.rs` serves passes), including a young player refused, and a destination that is down (the player stays and sees why).
- **Lobby creations**: `@potluck/test` cases for the example lobby creations (`test.portals` faking the list and `send`), `base_creations_pass_their_own_tests` covers them, and the type checker's API types get `portals`.
- **Soak**: `potluck-bots` with `--worlds=N --hop-every=...` against a supervisor, with `--pid` reports per worker, compared to `docs/hosting.md`'s baseline (an empty world 75 MB, tick 2.1 ms at 50).
- **Snaps**: `snap.yml` installs the server snap, sets two worlds and a lobby, and checks the status page, `info` and a bot hop; the market's CI checks the registry endpoints.
- **Screens**: `--screen=worlds` and `--screen=portal` shots (lavapipe) in the menus pass and the gallery.

## 11. World data in the market's object store

The market already keeps files by SHA-256 in a folder or S3 (`store.rs`), so worlds can use it for **backup and migration**. The world still runs from local disk (the tick can't wait on S3); the store is where a copy lives so a world can move or come back.

- **What is stored.** A world's folder: blocks (`world.potluck`), `store.json`, `boards.json`, `creations.json`, `player.json` and `world.toml`. Files go in by hash, so an unchanged file costs nothing. A **manifest** (world id, a version counter, file hashes, node, time, protocol and `GEN`) names one consistent save.
- **Sync, not rsync.** The supervisor uploads changed files after each autosave (default every 5 minutes) and on stop, then publishes the manifest last, so a reader never sees half a save. Large files go straight to S3 on a signed URL; the market only signs, records manifests and checks the lease.
- **A lease decides who runs a world.** The market records which node holds each world and renews it with the node's heartbeat. A node starts a world only if it holds the lease, and a lease lapses 2 minutes after heartbeats stop. This prevents two copies of one world running, which is the one way this design loses player progress.
- **Migration.** Pick a world and a target node: the source saves, uploads and releases the lease, the target takes it, downloads the manifest's files, starts the worker, and the registry flips the portal. Players are sent through the lobby's portals as usual, or held on a "moving" screen of a few seconds. Sleeping worlds can wake on any node; a dead node's worlds restart elsewhere from the last manifest (losing at most the sync interval).
- **Automatic sync back.** A node joining the fleet, or a restored one, pulls the worlds it is given from their manifests and keeps them up to date as a warm standby only if told to (`standby = true`; it never starts one without the lease).
- **Downsides.** The data-loss window is the sync interval; saves hold player names, pockets and chat logs, so they need per-world access tokens, encryption at rest and the age rules above; the first version copies whole changed files, so a big world re-uploads its changed `world.potluck` (chunked saves, from the hosting plan, fix that later); the market becomes a dependency of **moving and recovering**, not of playing (running worlds keep going if it's down); S3 requests cost a little at fleet scale.
- **Who may use it.** Official fleets by default. Other operators opt in with a market token and a quota per account (worlds, GB), and nothing is public: a backup is only readable with its world's token.

## 12. The admin console

A web console on the market (behind the moderator and owner login the market already has) for people who run a fleet. It reads the registry and the manifests; it adds no new data of its own.

- **Fleet view**: every node (region, version, protocol, CPU and memory, heartbeat age), its worlds (players, max, tick time, state, mode, age mark), the market and Forgejo, with health colors and the reason (stale heartbeat, version mismatch, over capacity).
- **Add a node**: the page makes a one-time token and shows two commands: `sudo snap install potluck-server` and `sudo snap set potluck-server fleet.token=<token> fleet.region=<region>`. The node appears when its first heartbeat arrives and becomes a resource others can be placed on; revoking the token removes it.
- **Move a world**: choose a world, choose a node, and watch the steps (save, upload, lease handed over, download, start, portals flipped) with a Cancel until the lease changes hands. Several worlds can be queued. It refuses a node with no room or a different `PROTOCOL`.
- **Other actions**: start, stop, sleep or wake a world; drain a node (no new worlds, finish moving the old); change a world's limits; roll a node's key; read recent logs and the backup history with a restore point.
- **The diagram**: an interactive SVG made from the registry and the portal lists: nodes as boxes containing their worlds, the lobby as a hub, and arrows for portals (local, remote, `group:`) with live counts. Clicking a world opens its actions; dragging a world onto a node starts a migration (with the same confirmation). Color is never the only signal (state words and icons too).
- **A matching in-game page** for home operators: the same worlds, counts and health in a menu screen, controller friendly, so the web console isn't the only way to see a fleet.
- **Safety**: every action is an authenticated API call, written to an audit log (who, what, when), and anything that could lose data (delete, force-take a lease) asks twice and needs an owner, not just a moderator.

### Metrics and trends

- **What is collected.** Each supervisor sends a sample per world every 30 s with its heartbeat: players, max, tick time (average and worst), memory, CPU, bytes in and out, joins and leaves, portal transfers in and out (so the lobby's funnel is visible), and creatures and creations running. The market writes them to PostgreSQL and rolls them up: **per-minute samples kept 14 days, hourly 2 years, daily forever** (proposed).
- **Views.** Per world, per node, per group and for the whole fleet: players now, today, peak today and this week; a line graph over a chosen range (hour, day, week, month, all time); **busy times** as an hour-by-weekday heatmap in the staff's time zone; trend arrows against last week; tick time and memory over time with the limits drawn in; the lobby's flow (how many players go through each portal and how many come back). An **all-time players** view shows unique players per day, week and month, new versus returning.
- **Privacy.** Uniques use a salted hash of the market account, never names or handles in the metrics tables, and younger players count in totals only (no per-player rows).
- **Alerts.** A world over its tick budget, a node with a late heartbeat, a full world with a waiting group, or a sudden drop in players shows as a banner in the console; no alert ever acts on its own.
- **Charts** are plain SVG with the numbers in a table beside them, for people who can't read the colors.
- **`/metrics`**: the same series are exported for Prometheus or Grafana if staff prefer them.

### Broadcasts and maintenance

- **Broadcast message.** Staff pick a scope (one world, a node, a group or everything), type the text, and send it now or at a set time. Players see it as a banner and in chat (a server line; younger players see it as a quick line, so it needs no chat access), repeated at chosen intervals. The text goes through the chat word filter.
- **Maintenance notices.** "Server will be down for maintenance from X to Y" is a scheduled notice with countdown announcements (30, 10, 5 and 1 minutes before, editable) that the game shows as a banner and the lobby shows on the portal ("maintenance at 21:00"). **Maintenance mode** stops new joins and portals into a world and lets players in it finish. At the start time the console can, if chosen, save and stop or move the worlds. Times are shown in the viewer's time zone and stored in UTC.
- **Staff can cancel or edit** a scheduled notice until it starts; every change is logged.

### Sending commands into a world

- **A console identity**, not a pretend player: the console sends a command to a world's worker through the supervisor as `console` with op rights for that world. It uses the same command set as ops in the game (`/time`, `/weather`, `/give`, `/tp NAME OTHER`, `/gamemode`, `/op`, `/ai` and so on) with an autocomplete list, and shows the world's reply. Every command is logged with the staff member, the world, the command and the result.
- **Rules still apply.** A world with `cheats = false` refuses cheat commands from the console as it does from ops; the console's admin actions (stop, save, kick, broadcast, maintenance) aren't cheats and still work.
- **Roles.** *Viewer* (graphs, read only), *moderator* (broadcasts, kicks, logs), *operator* (commands, stop, sleep, restart, maintenance), *owner* (migrate, drain, delete, nodes, roles), mapped to the market's moderator and owner accounts.

### Confirmations for anything that can interrupt play

- **Which actions.** Stop, restart or sleep a world with players in it, migrate a world, drain or remove a node, force a lease, delete or restore a world, kick everyone, start maintenance mode, and any console command that affects every player (`/stop`, mass `/gamemode`, mass `/tp`, `/kill`, `/clear`).
- **The prompt.** A dialog naming the exact world and node, how many players are in it right now, what happens to them, and whether there is a way back. For stop, migrate, delete and remove, **the world's name is typed to confirm**. The confirm button is never the first focus, and B on a pad cancels. Players get a countdown notice first unless the action is an emergency stop, which asks again.
- **Enforced by the API, not only the page.** Each such request has two steps: a *preview* that returns the impact and a short-lived confirmation id, then the action with that id. A direct API call, a script or a double click can't skip it, and an id works once, for that action and target only.
- **Rails.** One disruptive action per world at a time, a cool-down between them, a visible **Cancel** while a stop is counting down or a migration is running (until the lease changes hands), and everything in the audit log. Deleting data and taking over a lease need an owner, not only an operator.
- **Quiet otherwise.** Viewing, graphs, broadcasts and commands that affect one player never ask, so the prompt keeps its meaning.


## 13. Databases

The data splits cleanly, and the answer isn't one database for all of it:

| Data | Shape | Where it should live |
|---|---|---|
| World saves, creation files, pictures | Large blobs, written whole, read by hash | **Object store** (S3), as now |
| Creation repositories (history, remixes, suggestions) | Git | **Forgejo** with its own database and a volume |
| Market index (accounts, creations, versions, plays, stars, boards, friends, world codes, servers) | Relational, many small rows, joins and sorts, some counters | **SQLite now, PostgreSQL when a second market copy is needed** |
| Fleet registry, leases, heartbeats | Tiny rows rewritten every 10 to 30 s, short lived, needs atomic "take if free" | **PostgreSQL, not SQLite**; or kept in memory with a periodic snapshot while there's one market process |
| Audit log, plays history, metrics | Append only, big, mostly read as totals | Postgres tables with pruning; metrics through `/metrics` into Prometheus (or any scraper) rather than the database |
| Sessions, tickets, caches, nonces | Short lived, hot | In memory with a short expiry (a shared cache like Valkey only when there are several market processes) |
| Per-world game state (store.json, boards) | Small JSON, owned by one world | The world's own files, backed up as above |

Recommendation: **PostgreSQL for the market from the start of fleet work (M6), not later.** The registry adds write-heavy rows with leases (`INSERT ... ON CONFLICT`, `SELECT ... FOR UPDATE SKIP LOCKED`), which SQLite handles poorly through one mutex-guarded connection, and the hosting plan already needs Postgres for two market copies. Postgres on a snap works: the market snap would take a connection string (`db.url`) and, for a one-VPS start, SQLite stays the default so a small market needs nothing extra. Do the move behind a trait in `db.rs` with both backends and run the tests on both (the existing market tests, plus a lease-contention test), then start PostgreSQL empty (Ken, 2026-12-14: no production data to migrate). Nothing needs a document, time-series or key-value database: the one that fits "fleet state over time" is Prometheus-style scraping of `/metrics` plus the Postgres tables; I wouldn't add a third system.

Deployment (snaps only): a VPS can run PostgreSQL as an apt package or a snap-delivered service (the market's own snap can bundle it as a service as it does Forgejo) for the small case, and a managed Postgres or CloudNativePG later; the hosting guide's Kubernetes section already assumes this.

## 14. Milestones

| # | What | Size | Notes |
|---|---|---|---|
| M0 | **Config and `--check`**: `[[world]]`, `[lobby]`, per-world overrides, validation, docs; no behavior change for one-world files. | S | Cheap, de-risks the shape. |
| M1 | **Supervisor and workers** on one machine: spawn, control socket, one public port, status page lists worlds, sleep and wake, save on stop. Players join a named world (`?world=`). No lobby yet. | L | The core; risk is process management inside a snap (children of one binary: allowed). |
| M2 | **Transfer**: `Msg::Go` with `world` and `ticket`, `Action::Portal`, `/lobby`, `/worlds`, **Back to lobby** and **Worlds** menu screens, per-world pockets and state, failure screen. PROTOCOL bump. | M | Local only; first thing players feel. |
| M3 | **Auto lobby**: the generated plaza with arches and live counts; kids filter; example world setup in `packaging/server.toml`. | M | Makes the whole thing demo-able. |
| M4 | **Remote portals**: `remote:` destinations, status check before leaving, market-pass path, trusted-peer tickets, version/protocol check, age rules. | M | Static split to a second VPS works here. |
| M5 | **Portal API for creations** (`@potluck/portals@0.1`) and the Portal block; the two example lobby creations; `lobby.mode = "creation"` and `"world"`; docs/api.md and checks.rs updates. | M | Admin-designed lobbies. |
| M6a | **Fleet registry**: `/api/fleet`, node heartbeat, health, `group:` placement, start/stop on request, official fleet kind, metrics. Market moves to PostgreSQL behind a `db.rs` trait first (section 13). | L | Scales public servers; builds on `docs/hosting.md`'s `/api/play`. |
| M6b | **World backup and migration**: manifests, hash sync to the object store, leases, restore, warm standby (section 11). | L | The lease is the risky part. |
| M6c | **Admin console, part 1**: fleet view, add a node, move a world, other actions, roles, audit log, and the **confirmation flow** (preview, then confirm, typed names). | L | Confirmation is built with the first action, not added later. |
| M6d | **Console metrics and messages**: sample collection and rollups in PostgreSQL, graphs, busy-times heatmap, all-time players, alerts, `/metrics`; broadcasts, scheduled maintenance notices and maintenance mode; commands into a world. | L | Collection can start in M6a so history exists when the graphs do. |
| M6e | **The diagram**: nodes, worlds, lobby and portals, live; drag a world onto a node to start a (confirmed) migration. | M | Last, so it can't block the rest. |
| M7 | **Per-world limits and inventory groups**: creation caps, tick budget, RLIMIT/nice, memory restarts; shared pockets inside a supervisor. | M | Can interleave earlier. |
| M8 | **Carry across servers** (signed, opt-in on both ends). The proxy front door is dropped (decision 4) unless a need appears. | M | Last; it is the risky one. |

M0 to M3 is a usable multi-world server with an automatic lobby; M4 and M5 give the full ask; M6a to M6e are the scaling story (registry, backup and migration, console, metrics, diagram).

## 15. Risks

- **Worker processes in a strict snap.** A snap daemon may spawn children of its own binary, but sockets, `setrlimit`, affinity and cgroups need a quick spike before M1 (a day). Fallback: workers as parallel installs started by the supervisor's `snapctl`, which keeps the plan and costs an experimental flag.
- **Memory per world.** 75 MB each awake; a server with 20 busy worlds needs 1.5 GB just to idle. Sleep and group placement keep that bounded; a leaner empty world (shared read-only base creations) is a later saving.
- **Ticket and pass trust.** The ticket design adds a signing key per supervisor and a peer-trust list. Keep the key in `$SNAP_COMMON`, rotate with `info --rotate-key`, and never trust an `all_ages` or `young` claim from an unknown server; the safe default for anything unknown is "not for younger players".
- **Duplicated or lost items** across servers: why carry across servers is last, opt-in on both sides, and by name with nothing created for unknown items.
- **Version skew** between servers on a fleet during an upgrade: the registry reports `protocol` per node; portals to a mismatched node are disabled with a clear reason, and `snap refresh` is staggered by region.
- **Lobby as a single point of entry:** if the lobby world fails, players can't pick a world. The supervisor keeps a built-in minimal lobby list (the Worlds menu works from the supervisor's portal data, with no lobby world needed), and `lobby.default = false` lets a server skip the lobby.
- **Moderation across worlds** (a ban, a report) must follow a player across local worlds (done by the supervisor) and be shared between servers only through the market.
- **Moving the market's list**: `status_url` refuses paths, so listed worlds need their own names, or the list must learn a `world` field; M4 touches `servers.rs`.

## 16. Our first deployment: two VPSs

Two OVH VPS-3s (6 vCores, 12 GB, 100 GB NVMe, 2 Gbit/s unmetered each), bought 2026-12-14. **pot1** runs the market, the Lobby and one world; **pot2** runs more worlds. Together they hold about 3,000 to 4,000 players online, roughly 100,000 players a month.

### Hostnames (linuxgroove.com)

`play.linuxgroove.com` is already the shared game server (Nakama), so Potluck lives under `potluck.linuxgroove.com`. Each world gets its own name, so it can move to another machine with a DNS change and a console move, and players never type a port.

| Name | Points at | What | Ports |
|---|---|---|---|
| `pot1.linuxgroove.com` | pot1 | The machine itself (SSH, the console's node name) | 22 |
| `pot2.linuxgroove.com` | pot2 | The machine itself | 22 |
| `market.potluck.linuxgroove.com` | pot1 | The market: website, API, console at `/fleet`, sign-in links | 443 (80 for certificates) |
| `market.potluck.linuxgroove.com:8443` | pot1 | The relay for worlds shared from home (iroh-relay, Caddy's certificate) | TCP 8443, UDP 7842 |
| `lobby.potluck.linuxgroove.com` | pot1 | **The official address**: the Lobby. The market hands it out at `/api/official`, so it's what "Play on the official server" joins | 443 |
| `meadow.potluck.linuxgroove.com` | pot1 | World 1 (an example name: survival, all ages) | 443 |
| `creative.potluck.linuxgroove.com` | pot2 | A creative world | 443 |
| `wilds.potluck.linuxgroove.com` | pot2 | A survival world on Hard, 13 and up | 443 |
| `<name>.potluck.linuxgroove.com` | pot2 | More worlds as they're added | 443 |

The world names are placeholders: pick your own, one DNS name each. Use A records (and AAAA if the VPSs have IPv6) with a 300 second TTL, so a moved world's name follows it quickly. The relay gets a name of its own (`relay.potluck.linuxgroove.com`) only when it moves to its own machine.

### pot1: the market, the Lobby and one world

- **`potluck-market` snap**: the market, Forgejo, PostgreSQL (a service in the snap, its cluster in `/var/snap/potluck-market/common/postgres`, reached only by a Unix socket there, no TCP port), Caddy and the relay. Caddy is the only thing on 443 and serves every name on this machine: the market's own and the worlds' (its `proxy.worlds` setting).
- **`potluck-server` snap** as a supervisor of two worlds: the Lobby (auto-made, port 47126) and Meadow (47127). Its own Caddy stays off, because the market's already has 443.
- About 3 GB of the 12 GB in use at first: Forgejo and PostgreSQL about 2 GB, the Lobby 0.2 GB, a full world under 0.5 GB.

```sh
sudo snap install potluck-market
sudo snap set potluck-market domain=market.potluck.linuxgroove.com email=<you> \
  relay.mode=here \
  proxy.worlds="lobby.potluck.linuxgroove.com=47126 meadow.potluck.linuxgroove.com=47127" \
  official.address=wss://lobby.potluck.linuxgroove.com official.name=Lobby \
  store=s3 s3.endpoint=<bucket endpoint> s3.bucket=potluck-store s3.key=<key> s3.secret=<secret>
sudo snap install potluck-server
```

`/var/snap/potluck-server/common/world/server.toml` on pot1:

```toml
name = "Potluck"
address = "wss://lobby.potluck.linuxgroove.com"
port = 47126
list = true
all_ages = true          # the Lobby: everyone may come in

[lobby]
mode = "auto"            # with one world here, the [fleet] block is what makes the Lobby
name = "Lobby"

[[world]]
id = "meadow"
name = "Meadow"
address = "wss://meadow.potluck.linuxgroove.com"
port = 47127             # Caddy's proxy.worlds sends meadow here
sleep_after = 0          # always on, so its address always answers
mode = "survival"
all_ages = true
max_players = 50

[fleet]
market = "https://market.potluck.linuxgroove.com"
token = "<from the console: Add a node>"
node = "pot1"
region = "ca-east"       # wherever OVH put it
```

### pot2: more worlds

- **`potluck-server` snap** as a supervisor of several worlds, with **its own Caddy** on 443 (`domain` set to its first world, `proxy.worlds` for the rest).
- Room for 15 to 20 busy worlds; worlds nobody's in sleep after 10 minutes, so it can list more than that.
- No Lobby of its own: its worlds' "Back to the Lobby" goes to pot1's Lobby, and the fleet puts pot2's worlds on the Lobby's portals.

```sh
sudo snap install potluck-server
sudo snap set potluck-server domain=creative.potluck.linuxgroove.com email=<you> \
  proxy.worlds="wilds.potluck.linuxgroove.com=47127"
```

`/var/snap/potluck-server/common/world/server.toml` on pot2:

```toml
name = "Potluck"
address = "wss://creative.potluck.linuxgroove.com"
port = 47126
list = true

[lobby]
mode = "remote"          # back to pot1's Lobby
address = "wss://lobby.potluck.linuxgroove.com"

[[world]]
id = "creative"
name = "Creative"
sleep_after = 0
mode = "creative"
all_ages = true

[[world]]
id = "wilds"
name = "The Wilds"
address = "wss://wilds.potluck.linuxgroove.com"
port = 47127             # proxy.worlds' wilds entry
sleep_after = 0
mode = "survival"
danger = "hard"
all_ages = false

[fleet]
market = "https://market.potluck.linuxgroove.com"
token = "<from the console: Add a node>"
node = "pot2"
region = "ca-east"
```

### Adding worlds later

An admin makes one in the console (**New world** on the fleet page): pick the node, give it an id and a name, and set its rules. Nothing else is needed. With no address of its own the world is reached at the node's name and a port, `wss://lobby.potluck.linuxgroove.com/w/47130`, which the node's proxy passes on, so there's no DNS record to add and no `proxy.worlds` entry. Players get there through the Lobby's portals.

This needs `world_paths = true` at the top of each node's `server.toml`. The node gives the world a free port from 47130 to 47179 and keeps it in `fleet-worlds.toml` beside `server.toml`. A world on a node without the Lobby is always on, as nothing on the other node can wake it.

A world can have a DNS name of its own instead (optional, on New world and on Settings). Point the name at the node's machine and type it in; that's all. The server of worlds keeps the list of names (on 127.0.0.1:47125), the node's Caddy asks it before fetching a certificate for a name it doesn't otherwise serve, and passes the name's connections to it. Clearing the field puts the world back on the node's name. A world with its own name is always on, unless its settings say when it sleeps.

Each world's **Settings** page changes its name, mode, danger, who may join and the rest. For those settings the console's word goes over `server.toml`'s; one left at "Server's own" follows `server.toml`. Saving restarts the world if it's running, after a confirmation that says how many players are there. The Lobby the server makes has no settings of its own.

### The fleet's console, on your tailnet only

The console isn't on the public market at all. It listens on 127.0.0.1 on pot1, and `tailscale serve` gives it HTTPS on pot1's tailnet name, so only devices on your tailnet reach it. You sign in with GitHub, and only GitHub accounts on its staff list get in (kept by GitHub's numeric id, so a renamed or re-registered login doesn't). Turn on two-factor for every GitHub account you add.

1. Make a **GitHub OAuth app** (GitHub, Settings, Developer settings, OAuth Apps, New): homepage `https://pot1.<tailnet>.ts.net`, callback `https://pot1.<tailnet>.ts.net/fleet/github/callback`. Keep its Client ID and a new client secret.
2. On pot1:

```sh
sudo snap set potluck-market console.listen=127.0.0.1:47184 \
  console.url=https://pot1.<tailnet>.ts.net \
  github.client-id=<Client ID> github.client-secret=<secret>
sudo tailscale serve --bg 47184
sudo potluck-market.admin console-allow kenvandine admin
```

3. Open `https://pot1.<tailnet>.ts.net` and press Sign in with GitHub. Add other staff from the console's Staff box as `github:<login>` with Viewer, Operator or Admin.

If GitHub is ever down, `sudo potluck-market.admin console-link <market handle>` prints a one-time link (10 minutes) for a market account on the staff list (`fleet-staff <handle> admin`). The node API (`/api/fleet/...`, heartbeats and backups from pot2) stays on the public market, with each node's own token. `metrics.token` turns on `/metrics` for Prometheus.

`tailscale serve` takes port 443 on the machine's Tailscale address, and the market's proxy asks for 443 on every address, so whichever starts second fails. On pot1, tell the proxy to use only the public addresses:

```sh
sudo snap set potluck-market proxy.bind="203.0.113.5 2001:db8::5"
```

### Firewall

| | Open to the internet | Kept local |
|---|---|---|
| pot1 | TCP 22, 80, 443, 8443; UDP 7842 | 47126 to 47199 (worlds, reached by Caddy), 47180 to 47184 (market, Forgejo, relay's captive port, metrics, the console on 127.0.0.1); PostgreSQL has no port, only a socket |
| pot2 | TCP 22, 80, 443 | 47126 to 47199 |

pot2 talks to the market over HTTPS (heartbeats every 15 s, backups every 5 minutes), so no private network between the two is needed.

### Storage and backups

- The 100 GB disks are not a limit: saves are under a megabyte to tens of megabytes a world, and a few GB in all with the OS and snaps.
- World backups (every 5 minutes and on stop) and the market's files go to **S3-style object storage**, not pot1's disk: OVH Object Storage in another region, or Backblaze B2. A few dollars a month at this size.
- Retention: keep every snapshot from the last day, then hourly for a week, then daily for 30 days. Files are kept by hash, so an unchanged world costs nothing to back up again.
- PostgreSQL dumps nightly: a root cron line `sudo potluck-market.admin db-dump` writes one to `/var/snap/potluck-market/common/dumps/` and keeps the newest 30; copy that folder to the bucket with the same cron (rclone or restic).
- OVH's own VPS snapshot or backup option as a last resort for the whole machine.

### What to prepare now

1. Install **Ubuntu 24.04 LTS** on both. Set the hostnames to `pot1` and `pot2`, add SSH keys, turn off password logins and turn on `unattended-upgrades`.
2. Add a **2 GB swap file** to each. It's a cushion, not for regular use.
3. Set up **ufw** with the table above.
4. Create the **DNS records**: pot1, pot2, market, lobby and one name per world you want at launch.
5. Create an **object storage bucket** (`potluck-store`) in a region away from the VPSs, with a key that can only reach that bucket.
6. Choose an **email** for Let's Encrypt.
7. Check that the **`potluck-market` and `potluck-server` snap names** are registered in the Snap Store under LinuxGroove.
8. Pick the **launch worlds**: a name, mode, danger, and whether each is for all ages.

Once M0 to M7 are merged, I'll give you the exact `snap set` lines and both server.toml files with your names filled in, and walk through adding each node in the console. Nothing gets deployed without your go-ahead.

## 17. Decisions and open questions

### Decided (Ken, 2026-12-14)

1. **Worker processes**: a supervisor and one process per world.
2. **Inventory is separate per world** by default; shared groups are an opt-in.
3. **One lobby to start.** It runs on the same VPS as the market but is **its own `potluck-server` snap instance, not part of the market process** and not tied to the market's availability. Nothing in the market runs a lobby.
4. **Redirect only.** The proxy front door is dropped from the plan unless a need appears later.
5. **Only we list fleet nodes** (an official fleet). Operator-run fleets, and backups of other operators' worlds to our store, are out of scope for now.
6. **Younger players only go to worlds marked all ages**, by us or the market's list; an operator can't vouch for their own.
7. **Naming: "Lobby"** (and "portal") in the game's words.
8. **Backups**: a sync every 5 minutes plus on stop.
9. **The whole market moves to PostgreSQL** in this build, not only the fleet's tables; SQLite is gone. PostgreSQL runs as a service of the market's snap, its cluster in `$SNAP_COMMON` (Ken: data in `$SNAP_COMMON` wherever it can be, `$SNAP_DATA` only for what must be versioned).
10. **Console requirements** (section 12): trend metrics with history, broadcast messages and scheduled maintenance notices, ops commands sent into a world, and a confirmation for anything that could interrupt play.

11. **Order of work**: M0 through M7 in one go.
12. **Metrics retention**: per-minute samples 14 days, hourly 2 years, daily forever.
13. **Unique players** are counted by a salted hash of the market account.
14. **Clean slate**: nothing is in production, so existing market and server data is not migrated to the new stack (no SQLite-to-PostgreSQL copy, no old world saves carried over).
15. **The console is on the tailnet**: its own listener on 127.0.0.1 behind `tailscale serve`, signing in with GitHub for accounts on its staff list (section 16), a one-time link as the fallback.
16. **The console fits phones and desktops.**

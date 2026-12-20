# Mini game schedule

The fleet can't run every mini game at once, so staff plan which ones are
open and when. They do it in the console (`/fleet/schedule`), and the same
plan feeds a public schedule that players and the website can read.

## What staff can plan

A **game** is a mini game the fleet already knows: a pool's `group` (Bed Wars
is `bedwars`, its copies `bedwars-1` to `-3`) or a world whose table says
`game = true`. A game is **scheduled** or **always on**. Games start out
always on, so nothing changes until staff plan something. Naming a game in
any entry makes it scheduled; the console's "Always on" button gives it back.
A scheduled game is open only while the plan says so, and closed otherwise.

There are two kinds of entry, both in UTC seconds:

* **Slot**: one game open from `starts` until `ends` (no end: until staff
  stop it). This is for new games going live, and events.
* **Rotation**: a list of games and a step length (`every`, in hours). From
  `starts` (until `ends`, if any) it opens `live` of them at a time and moves
  on by `live` at every step, so with Bed Wars, Sky Wars, Build Battle and
  `live = 2`, steps go Bed Wars + Sky Wars, Build Battle + Bed Wars, and so
  on. The picks are worked out from the step number, so any step, however
  far ahead, is known without storing it.

An entry can be **mystery**: the public schedule shows its time, a hint staff
wrote (optional) and "???", and shows the game once it opens.

The fleet has a **cap** (`max_live`, 3 unless set on the page): when more
games are planned at once than it, slots win over rotations, then the older
entry wins. The console says so ahead of time, with the entries in question.

## How the market makes it happen

`Fleet::run_schedule` runs with the other chores every 30 seconds. It works
out which scheduled games are open now (`schedule::live_at`, no database, so
it is easy to test) and compares that with what it last asked each game's
copies to do (`fleet_games.applied`):

* To **close** a game it queues `drain` for every copy. A draining copy
  tells the Lobby it is closed to newcomers, never starts a new round, and
  stops (saved, asleep, held) when nobody is in a round: at once when no
  human is there, after a 90 second grace when people are only waiting in the
  room, and never in the middle of a round, up to an upper limit of 45
  minutes. Everyone still in it hears "This game is leaving the rotation".
* To **open** one it queues `open`: the copies are no longer held, and the
  warm ones start. Others wake as players arrive, as they do now.
* Ten minutes before a game leaves the plan, its copies and the Lobby get a
  broadcast naming the time; when one opens, the Lobby is told.
* A node that restarts forgets it was draining, so every pass the market also
  checks the copies' reports (`status.draining`, and whether they're open)
  against the plan and asks again when they differ, at most every ten minutes.
* While a game is closed the market leaves its copies off `portals` and the
  Servers page, so there is no gate for it in the Lobby.

Nothing is sent to the nodes until an entry's time comes; adding an entry
that changes something *right now* goes through the console's usual preview
and confirm, with the games that would close and the people in them.

## The game catalog and deploying a game

A game is defined once in the console (`/fleet/games`, Define a game), like a
world but with only the settings a game has:

* what it plays: a base game's id (`bedwars`, `skywars`, `buildbattle`,
  `wrangle`, `trapsmith`, `zone-rush`) or a creation's market code (`CODE`, or
  `CODE@3` to hold a version);
* copies (rounds at once) and warm copies (kept awake), and how many players a
  copy takes;
* fewest and most players in a round (the base game's `min` and `max` knobs),
  and any other knob as `creation.knob = value`;
* the world it plays in (land, the time held), whether it's for all ages, and
  its place and color in the Lobby.

Each save is a new version of the definition, kept like a template's. A game's
id is its pool's id (`bedwars` makes `bedwars-1` to `bedwars-3`), so the
schedule, the Lobby and the market already know it by that name. Defining a
game changes nothing that runs, and the schedule can name a defined game
before any copy exists.

**Deploying is a separate step.** Pick a game and a node: the node makes the
pool as it does for a `[[world]]` with `copies` in its `server.toml` (each
copy a world of its own on a port of its own, one gate in the Lobby), keeps it
in `fleet-worlds.toml`, and starts the warm copies. A deployed game follows the
plan from the start (or keeps whatever mode it had), so it stays closed, with
no gate and no row on the Servers page, until an entry opens it or staff switch
it to always on. A mystery stays one. A game can run on one node at a time; to
change nodes, take its copies off the list first.

**Deploys can be planned.** Give a time and the market asks the node at that
time (`Fleet::run_deploys_at`, every pass of the schedule chores). A planned
deploy shows under Deploys on the schedule page and on the Mini games page,
where it can be removed until it happens. A node that isn't answering gets ten
minutes before the deploy is given up and marked as failed with the reason.
Planned deploys never show on the public schedule, so a launch can be prepared
ahead of a mystery slot without giving it away; the public schedule lists a
game as live only once a copy of it runs.

## Time zones

Everything stored and sent is UTC seconds. The console form takes a local
date and time (the browser adds its offset, and the form also posts it as
`tz` minutes so a browser with no scripts still works), shows times in the
viewer's zone through the same `time.lt` element as the rest of the console,
with UTC as the text, and rotation steps are lengths of time, not clock
times, so daylight saving never shifts a rotation.

## Public API

`GET /api/public/schedule` (anonymous, cached a minute, any origin):

```json
{
  "now": 1766200000,
  "live": [{ "game": "bedwars", "name": "Bed Wars", "since": 1766190000, "until": 1766233200 }],
  "upcoming": [
    { "starts": 1766233200, "ends": 1766276400, "kind": "rotation", "mystery": false,
      "game": "skywars", "name": "Sky Wars", "title": "Weekend rotation" },
    { "starts": 1766300000, "ends": null, "kind": "slot", "mystery": true,
      "name": "???", "hint": "Something is coming to the sky." }
  ]
}
```

`upcoming` runs a week ahead (`?days=` up to 30), at most 60 items, sorted by
start. For a mystery entry the answer has **no `game`, no `title`, no real
name and no game-specific ids**, only the time, `name: "???"` and the hint.
Once the entry is open the game is shown in `live`, like any other. A game
that's scheduled but has no entry yet isn't listed anywhere. `live` leaves
out always-on games, since nothing is scheduled for them.

What mystery doesn't hide: the base creation is in the game's own files, so a
determined player can read its name from a release build before it goes
live. Mystery is for the market, the website, the Lobby and the console's
public view, not secrecy against datamining. Staff see the real name in the
console, and the audit log names it.

## Where players see it

* The website's mini games page reads the API in the browser (so it is never
  twelve hours behind) and lists what is open and what is coming, with times
  in the reader's own zone; mystery rows read "???".
* The Lobby's schedule board is a follow-up: the portals the market sends
  could carry the next opening. The API is the contract for it.

## Tests

`schedule.rs` has unit tests for the picks (rotation arithmetic, caps, ends,
time-zone parsing, daylight saving not mattering), for what the public API
leaves out of mystery entries, and a PostgreSQL test (like the fleet's) that
runs a schedule through a day of heartbeats: it closes and opens at the right
moments, queues no second drain, and re-asks after a node forgets. The
supervisor has tests for the drain rules.

## Deploying

Nodes first, then the market: the market's new actions (`drain`, `open`) are
unknown to older nodes, which would drop the whole heartbeat's actions.

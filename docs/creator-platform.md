# A creator's dream: games with their own signature

Status: built (December 2026, pull request 212), except the last stage: the two games Kaden and Drew make (section 10). Written as the plan, and kept as the reasons why. Ken's goal: people make entirely new games and worlds inside Potluck, each with its own creative signature, and creators can replace the map, hotbar, health, XP and the rest. This page is also the review of [market-discovery.md](market-discovery.md) and [menu-system.md](menu-system.md) against that goal.

![Four games in the same engine, each with its own screen](market-discovery/c-four-games.jpg)

## 1. The verdict

**A Roblox-style front door is right.** Rows of things to play, a picture, how many are in, friends, one Play button. It suits a catalog that strangers make, it works on a pad, and players already know it.

**It's the wrong thing to spend most of the effort on.** The plan so far was about *finding* games and hardly touched *making* them. Roblox isn't loved for its home page. It's loved because the games behind it don't look like each other. In Potluck today every game shares one screen, one camera, one set of menus and one soundtrack, so a wall of tiles would open onto the same game with different rules.

So three rules for the whole plan:

1. **Outside a game, Potluck looks like Potluck.** One consistent front door.
2. **Inside a game, the game looks like itself.** Its maker owns the screen.
3. **Being readable is the edge.** Look inside, Remix and suggestions apply to screens, HUDs and music as well as code. Someone who loves a game's health orb can open it, see how it's made and use it, with credit.

## 2. What a creator can and can't change today

Read from the code and `docs/api.md` on 22 December.

| Part | Today | What's missing |
|---|---|---|
| Hotbar, health, hunger, XP, next goal, backpack | `ui.hotbar(player, false)` hides them **all together** | Hide, move or restyle one; draw your own |
| Minimap, map, waypoints | `ui.map(player, false)` hides them | A map of your own, your own markers |
| Text on screen | `ui.show`: 8 lines of 60 letters in 4 fixed places | Size, color, font, pictures, layout |
| Bars | `ui.meter`: 3 on a screen, shared by every creation | Shape, place, more than 3 |
| Menus | `ui.ask`: one question, 8 choices of 30 letters, in Potluck's look; or a chest's squares | Shops, inventories, skill trees, results |
| Camera | The player's own first or third person | Top-down, side-on, over the shoulder, fixed |
| Music | 16 sounds of up to 3 seconds; the soundtrack is the game's | Music of its own |
| Controls | 8 actions, player can move them | Enough for most games |
| Saved progress | `store`: 64 KB for each creation **in each world** | Progress that follows a player to the next round or copy |
| Size | 384 KB a creation, 1.5 MB a packed world | Room for a big game |
| Pictures | Letters in `potluck.toml` up to 64 pixels, and textures inside Blockbench files | Pictures for screens |
| Looks | `world.wear` puts armor on players | Team uniforms and costumes |

The good news: the hard half exists. A **client half** already runs on each player's own game with its own time limit, messages already go between it and the host, and the player's health, pockets and XP are already kept apart from how they're drawn.

## 3. Replace anything on the screen

A new module, **`@potluck/hud`**, in the client half. Three levels, so a beginner gets something in a minute and an expert is never boxed in.

### Level 1: change what's there (no code)

```toml
[hud]
hotbar = "off"
xp = "off"
health = { style = "orb", color = "#b3261e", at = "bottom left" }
minimap = { style = "square", at = "top right" }
font = "Old book"
accent = "#ffd98a"
```

Every part has a name and can be on, off, moved or restyled **on its own**: hotbar, health, hunger, armor, XP, effects, minimap, coordinates, waypoints, crosshair, the name of what's held, prompts, next goal, name tags, player list, chat's place, pop-up messages, the backpack, the full map, the waiting room, the round's results, and the falling-and-waking screen.

### Level 2: draw your own

```luau
local hud = require("@potluck/hud")

hud.add("health", hud.ring {
	at = "bottom left", size = 118, color = "#b3261e",
	value = hud.bind("health"),        -- the game's own number, kept current for you
	label = hud.bind("health"),
})
hud.add("mana", hud.ring { at = "bottom right", size = 118, color = "#2b5bd0", value = hud.bind("mana") })
hud.add("map", hud.map { at = "top right", size = 200, style = "parchment", marks = hud.bind("marks") })
```

```luau
-- on the host: a number of the game's own
hud.set(player, "mana", 40, 100)
```

* **Pieces:** box, row, column, grid, text, picture, item, bar, ring, segments, timer, list, button, map, and a small turning 3D model of a creature, block or item.
* **Bindings, not frames.** A piece is tied to a value and the game redraws it only when the value changes. Nothing is sent every frame, and Luau doesn't run every frame.
* **The game's values** are there to use: health, food, XP and level, pockets, what's held, effects, position, facing, the players near, the round's clock. A maker can also ignore them all and keep their own: a game with three lives and no health bar is fine.
* **Maps** can show the land, a picture the maker drew, or rooms revealed as they're found. The host decides which players and marks each person sees, so a hide and seek map can't give anyone away.

### Level 3: your own screens

![A shop screen a game made for itself](market-discovery/c-own-screen.jpg)

Shops, inventories, skill trees, character pickers, conversations, a title card, results. Same pieces, opened with `hud.open(player, "shop")`. The pad works without the maker doing anything: any button can be reached with the stick, A presses, B leaves, and prompts show the player's own buttons.

### Arrange it in the game

![Arranging a HUD with a pad, in the running game](market-discovery/c-hud-editor.jpg)

**Arrange the HUD** in the Workshop: pick a part up, move it, change its style, add one, and see it in the running game. It writes the same file a coder would edit, so the two never fight. One button shows it on a handheld and at 4K.

### Potluck's own HUD becomes a creation

The survival HUD should be rebuilt on this module and shipped as a base creation anyone can Look inside and Remix. That proves the module can carry a real game, and it means the first thing a maker can take apart is the one they know best. **HUD packs** then become a kind of thing on the market: a world's host picks one, the way they pick creatures. The drawing underneath stays native, so it costs what it costs now; that has to be measured before the switch.

## 4. The rest of a signature

| What | Plan | Kept in check by |
|---|---|---|
| **Camera** | First person, behind, over the shoulder, top-down, side-on, or fixed on a spot; blends are slow | Never shakes, rolls or zooms on its own. The player's comfort settings always win. |
| **Music** | Tunes written as notes in the creation, layered and switched by the game (calm, chase, win), like its sounds are now. Or pick from Potluck's soundtrack. | No uploaded audio at first: nobody can check who owns a recording. |
| **How the world looks** | Sky, fog and light colors, a color mood, and block looks changed for this game only | Works at every lighting tier; Reduce flashing still wins |
| **Look of players** | Uniforms and costumes over the player's own look, for that game only | From checked pieces; the player's own look returns when they leave |
| **How it moves** | Speed, jump, gravity, double jump, dash, for each player | The host still checks moves |
| **Title and results** | A title card as you arrive, results at the end | Skippable; never delays Leave |
| **Several places** | A game made of a hub and levels, moving players between them together | Built on the portals and pools there are |
| **Fonts** | A set of about ten, picked for different moods, all readable small | No font uploads |

### Progress that follows the player

A new module, **`@potluck/saves`**: up to 64 KB for each player in each game, kept with their market account, the same in every copy and after every update. Without it, on-demand hosting can't carry anything but short rounds: a player's sword would vanish whenever they landed in a different copy.

One trap to design around: **a world hosted at home can lie.** Whoever hosts can edit their own game and write themselves a million coins. So saves made on LinuxGroove's machines are the game's real saves, and a home or community host keeps its own separate ones. The player sees which they're on.

## 5. What a maker can never replace

Giving away the whole screen needs a few things that are always Potluck's, drawn on top and impossible to cover or copy:

* **The Menu button** always opens Potluck's pause menu, with Leave, Report and Settings.
* **A thin Potluck strip** shows whose game it is whenever one of its screens is open.
* **Anything to do with an account, a code, a PIN or money** is only ever asked by Potluck. A game's screens have no free typing at first, so none can ask for a password.
* **Captions and comfort:** text size, high contrast, Reduce flashing and captions apply to makers' screens too.
* **"Use Potluck's HUD"** in the player's settings, for anyone who can't read or use a game's own.
* **Words:** text a game puts together while it runs never passed review, so it goes through the word filter as chat does.

## 6. The checks do the hard part

* **It fits.** The game already lays out every menu at 13 screen sizes in its tests. Run a creation's HUD through the same check and tell the maker "the shop runs off the side on a handheld", in the Workshop and when sharing.
* **It works on a pad.** Refuse to mark a game pad friendly if a button can't be reached.
* **It's cheap.** A budget on pieces and changes a second, shown in Look inside beside the tick time.
* **It clashes with nothing.** One game or HUD pack owns the screen. Other creations in the world may only add small widgets to a shared column, so two creatures can't fight over the health bar.
* **It lasts.** Parts and pieces are named and versioned under the promise in `docs/api.md`. Later versions of Potluck may add parts; they never appear uninvited in a game that has replaced its HUD.

## 7. The road from idea to a full room

Freedom is no use if the first hour is hard. Today a maker starts by remixing something, editing text files, or using a coding helper.

1. **New game** in the Workshop: pick a starting shape (team arena, obstacle run, collect and upgrade, co-op defense, hide and seek, story walk) and play it a minute later. Zone Rush is the pattern; each is a small, readable game with its own HUD.
2. **Change it without code:** knobs, Arrange the HUD, place spawns and zones by standing on them.
3. **Test with friends:** a draft code that works for friends only and runs out after a week. No review, no listing.
4. **Share it,** with a checklist: picture, genres, fits every screen, works on a pad, tests pass.
5. **Update without breaking a round.** Rounds under way finish on the version they started; new rounds get the new one. One button goes back to the last good version.
6. **See how it's doing:** where people leave in the first minute, whether they come back, errors by version.

### Making with an AI helper

Most people with a great idea for a game can't write one. An AI helper closes that gap, so it should be a front door to making, not a switch for experts. It stays a choice: everything can still be made by hand.

**What's there today.** The game has its own MCP server, the dev bridge (`bridge.rs`). Any helper on the same computer that speaks MCP can use it: Claude Code, Codex, OpenCode, Lumo Code and others. It has 11 tools: list creations, read the API guide, reload, read the log, run a few lines, run tests, check types, turn knobs, look around, take a screenshot and publish. It answers only programs on that computer, and by default the game asks the player before anything is published.

**What's missing.**

* It's hard to find: two switches at the bottom of Settings, Online, then a command to paste in a terminal.
* A helper can look, but not play. It can't press a button, finish a round or see the screen at a handheld's size, so it can't tell whether a game works.
* It knows none of what this plan adds: HUDs, saves, cameras, starting shapes.
* A helper can't share a younger player's work with Everyone, but nothing asks a parent before the bridge is turned on.

**The plan.**

1. **A way in from the Workshop: Make with an AI helper.** One page turns the bridge on, shows the line to copy for each helper, says when one connects, and offers first things to ask ("Make a Zone Rush where the floor melts"). New game offers it beside the starting shapes. The page works on a pad; the typing happens in the helper.
2. **Tools for each new part of the platform:**

| Tool (working name) | What the helper can do | Arrives with |
|---|---|---|
| `new_game` | Start from a shape, in its own folder | C4, first with Zone Rush in C0 |
| `hud_preview` | See its HUD at handheld, desktop and 4K sizes, with what runs off the screen | C1 |
| `play` | Press the game's buttons, or run a round with bots, and get pictures and a report back | C1 |
| `saves` | Look at and reset a test player's progress, never a real player's | C3 |
| `find_parts` | Search the market for creatures, items and HUD packs to use, with licenses and credit filled in | D1 |
| `numbers` | Read how the maker's own game is doing and suggest a fix | D5 |

3. **Ready-made requests.** MCP servers can offer prompts as well as tools. Offer a few: make a mini game, give my game its own look, find out why it's slow, get it ready to share.
4. **A guide helpers can use well.** `creations/AGENTS.md` is one long file. Split it into a short start and a page for each subject, so a helper reads only what it needs, and keep small, complete example games beside it.

**The rule for every step from here:** a new part of the platform isn't finished until a helper can use it, test it and see the result through the bridge.

**What keeps it safe and fair.**

* **Bring your own.** Makers use whichever helper they like, on their own account or a model on their own computer. Potluck favors none and pays for none. Help built into the game would cost LinuxGroove for every request, so that waits.
* **The person publishes.** Keep the game's question on by default. Work made with a helper goes through the same checks and review as any other.
* **Other people's creations are not instructions.** A downloaded creation could hide text meant to steer a helper that can also change files on the maker's computer. The bridge should label names, code and logs from others as untrusted, and `find_parts` should return plain facts.
* **Younger players** need a parent to turn the bridge on, in Parent settings.
* **More games, not more noise.** Helpers will bring many quick copies. Limit new listings a day for each maker, flag near copies in review, and let ranking go by whether people play and come back.

## 8. Holes found in the plan, and the fixes

| Hole | Evidence | Fix |
|---|---|---|
| **Updating a game hides it.** A person marks each version all-ages. A new version starts unmarked, so the game drops off the website and out of younger players' lists until someone looks. | `market.rs` (`publish_with`, `decide`), `PUBLIC` in `public.rs` | Keep serving the last approved version until the new one is looked at. **Fix before discovery;** it punishes exactly the makers who keep improving. |
| **Covers aren't game-taken only.** Ken chose game-taken photos, but a `cover.png` in a creation's folder is used first. | `creations.rs` (`cover_path`), `market.rs` (`set_cover`) | Take the file out, or have the game sign its own photos, in D0. |
| **Play time can be faked.** Votes were to need real play time, but the count comes from the player's own game. | `/api/played`, `worlds.rs` | Only time measured on LinuxGroove's machines counts toward the public percent. |
| **Too many rows for the catalog.** Eleven rows need dozens of good games. There are six mini games built in, and a few more on the way. | `creations/*/potluck.toml` | Under 30 games: Continue, Friends, one big grid. A row appears once it has four things not already shown. |
| **Review is a person's job.** A new maker's first listing waits for a moderator, and so does every version's all-ages mark. | review queue | Look first at what changed; let trusted makers' small updates through; measure the wait and show it to makers. |
| **Arcade came before saves.** | section 4 | Saves first. |
| **Ranking could reward the wrong thing.** Roblox [says](https://create.roblox.com/docs/discovery) its home page weighs money spent as well as play. | their docs | Copy the good half: how many who see it play it, who leaves in the first minute, who comes back, who plays with friends. Never money. Cap daily time so long sessions don't win. |
| **Younger makers have no audience.** Under 13, sharing is by code with friends. That's the safe choice, but many of the keenest makers are that age. | `market.rs` (`share`) | Keep it. Later, a family-approved showcase with no name shown, after legal advice. |
| **Remix credit stops at the parent.** Fine for credit; not enough once money is shared. | `creations.parent` | Keep the whole chain from now on, HUDs and music included, so a later split is possible. |
| **Anyone can see who's in a world.** Each world's public status page lists its players' names, younger players included. | `net.rs`, `transport.rs` | Show a count only. Small, and worth doing first. |

Two things stand up well: friends-only presence, and free products before any money.

## 9. The new order

| Step | What | Why here |
|---|---|---|
| **C0** | Every HUD part on, off, moved and restyled on its own (level 1). The all-ages update fix, the cover fix, and taking players' names off worlds' public status pages. The Make with an AI helper page. | Small, and makers feel it at once |
| **S1** | Friend requests by username, with limits and cool-offs for everything that can be abused ([market-discovery.md](market-discovery.md), section 6) | Depends on nothing else, and the limits should exist before crowds do |
| **D0** | Genres, live counts, votes, `/api/discover` | As planned |
| **C1** | `@potluck/hud` levels 2 and 3, the checks, and two official games rebuilt with looks of their own. `hud_preview` and `play` for helpers | So the first tiles open onto games that differ |
| **D1** | Discover in the game, small-catalog layout first | Now there's something worth showing |
| **S2** | Parties that stay together ([market-discovery.md](market-discovery.md), section 7) | Works with today's official games, and brings groups before there are crowds |
| **C2** | Camera, music, world look, uniforms, title card | Completes the signature |
| **C3** | `@potluck/saves`, friends-only drafts, safe updates and going back | Needed by Arcade |
| **D2, D3** | Friends and follows, then Arcade hosting | As planned, now that progress can follow a player |
| **C4** | New game shapes, ready-made requests for helpers, Arrange the HUD, Potluck's own HUD as a creation | Opens making to people who don't code |
| **D4, D5, M0** | Better ranking, makers' numbers, then the money groundwork | As planned |
| **G1** | **The proof:** two new games, by Kaden and Drew, made and published as ordinary makers (section 10) | Shows the whole road works, by walking it |

The menu work (U1 to U4) runs alongside, with streamer mode (V1). The video creator program (V2) follows D1, and its videos and suggestions (V3) come with D5 ([video-creators.md](video-creators.md)). C1 is the biggest single piece of work here.

**How we'll know it worked:** show someone four screenshots of four Potluck games and they think they're four different games. And a new maker has something of their own running, with a friend in it, the same evening, whether they wrote it or described it to a helper.

## 10. The final stage: two games that prove it

Build two new games that couldn't be mistaken for Potluck, or for each other, and publish them on the market the way anyone would: one by Kaden, one by Drew. LinuxGroove's own games can't prove the platform, because we can always reach behind the curtain.

### The rules

* **An ordinary account, an ordinary install.** The released game, its tools and the public guide. No change to Potluck's code for either game, no place among the built-in creations, no raised limits.
* **Same queue as everyone.** The usual checks and review, by someone who didn't work on it. No featured spot until it earns one.
* **Stuck means a platform bug.** Anything that needs one of us to step in is written down and fixed for every maker, or the guide is.
* **Made the way we tell people to make things:** from a starting shape, with an AI helper if the maker likes, tested with friends on a draft code, then listed.

### The games: Kaden and Drew each choose

Ken decided on 2026-12-22 that Kaden and Drew each choose a game of their own. Any idea counts if it:

* replaces at least three HUD parts, such as the hotbar, health and map;
* uses at least two camera views;
* has at least one screen of its own;
* saves progress that follows the player;
* works fully on a pad.

The two should differ in camera and kind of play, so that together they cover more of the tools. It would also teach us most if one leaned on an AI helper and the other was made mostly by hand. The ideas below are only there to start from.

### One idea: a pocket Starship Shift

[Starship Shift](https://github.com/LinuxGroove/game-ideas/blob/main/ideas/13-starship-shift.md) is already on the ideas list with Kaden down to make it: one ship, a station each, and nobody can win alone. It suits this job because **every player has a different screen and camera at the same moment.** The Potluck version is a small one, not a replacement for the full idea.

Two to four players crew a ship built of blocks. The ship stays put and space comes to it, so nothing needs a moving world. A round is about ten minutes: three encounters, then a boss.

| Station | Camera | Its screen |
|---|---|---|
| **Helm** | Behind the ship | Speed, heading and a ring of warnings; dodge to one of a few lanes |
| **Tactical** | First person, in the turret | Crosshair, heat bar, and a color dial that must match the enemy's shield |
| **Engineering** | Top-down on the ship, roof off | A plan of the ship for a map, with power to share out and fires to run to |
| **Science** | Fixed on the scanner | A scope and a small puzzle that gives the shield color, to call out to Tactical |

Between stations, players walk the ship over the shoulder. With two players, each covers two stations. Alone, the ship's computer runs the ones nobody is at, simply and a little slowly.

| New feature | Where the game uses it |
|---|---|
| Replace the hotbar, health, XP and map | All off. One hull bar for the crew, and the map is the ship's plan |
| Own widgets, different for each player | A console for each station |
| Own screens | Route chart between encounters, upgrades, results |
| Camera | Five views, changing as you take a station, always a slow blend |
| Music in layers | Calm, danger, boss |
| World look, uniforms, title card | Dark sky, red alert light, crew colors by station |
| `@potluck/saves` | Ship upgrades and a crew rank that follow the player |
| Pad, sizes, comfort | Every station on a pad, readable on a Steam Deck, no flashing in red alert with Reduce flashing on |
| Play and Host for friends | Strangers on our servers, or your own crew at home |
| Market parts with credit | At least one creature or item by another maker |

**What it doesn't cover:** side-on view, and pop-up shops in an open world. The two official games rebuilt in C1 should take those.

### Two more ideas

* **Dollhouse** (new). One player is a giant looking down into a dollhouse with the lid off, moving furniture and dropping toys. Up to four others are an inch tall inside it, in first person, trying to get from the attic to the front door. Two games in one, seen from both ends, and easy to explain in one picture.
* **Last Light** (new). Side-on, at night, on a mountain railway. The only thing on the screen is your lantern: its flame is your health, and the map is whatever it has lit. Up to four carry one light between them.

### When

They ship last, but they should start sooner. A rough version as soon as C2 lands, on a draft code or a private copy, will find what's missing while it's still cheap to change. The published games wait for saves (C3) and hosting (D3).

### How we'll know it worked

* Each went from an empty folder to the market with nobody touching Potluck's code for it, and the list of times the maker got stuck is short and fixed.
* Someone shown a screenshot doesn't guess it's the same game as survival, or that the two are related.
* Strangers can press Play and finish a round of either.
* Each maker writes up how it was made, and those become the next tutorials. Anyone can Look inside and Remix them.

## 11. Still open

* Whether a game made with an AI helper should say so on its page. The plan leaves it to the maker for code, and asks for the source and license of pictures and music however they were made.
* Whether pictures for screens can be small image files, or only pixel art drawn in letters as blocks are. Files look better and need reviewing. The plan assumes small files, looked at in review.
* Limits (size of a game, pieces on a screen, saves for each player) are starting guesses until measured on a Steam Deck and on the p16g3.
* How far Potluck's own HUD can move onto the module without costing frames.

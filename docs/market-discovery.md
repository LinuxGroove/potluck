# Discovery: finding games and worlds in Potluck

Status: built (December 2026, pull request 212), apart from anything that costs money and private rooms on our servers. Written as the plan, and kept as the reasons why. The review, the creator side (own HUD, map, menus, camera, music, saves) and the **current build order** are in [creator-platform.md](creator-platform.md); where the two differ, that page wins. Ken's framing: play inside a world stays Minecraft-like, but **finding** something to play should feel like Roblox: open the game, see rows of things worth playing, press Play, and be in a round with friends in seconds. Aim for at least as compelling, and more interesting, so people want to make games for it.

Mockups (1280 x 720, controller layout shown): [docs/market-discovery/](market-discovery/). The menu review, rules and all other screens are in [menu-system.md](menu-system.md).

## 1. What a player does today

| Where | What it gives | Gap |
|---|---|---|
| **Lobby** (3D plaza) | Gates on an arc: worlds ahead left, mini games ahead right, live player counts, signed ticket to the node | Only what staff put there. No search, no sorting, no market games, no reason to pick one. |
| **Games screen** (`games.rs`: All, Official now, On this computer, From the market) | The official pools, games on disk, `/api/public/games` market list | A flat list. No picture, no player count for market games, no rating, no filter. |
| **Servers page** (`servers.rs`) | Community servers (heartbeat, probed, `all_ages`), official worlds | Servers, not experiences. Nothing says why to join. |
| **Explore** on the web (`web.rs::explore`) | Trending / new / remixed, kind filter, text search (tsvector), all ages filter | One grid. Trending is stars, plays and remixes over age. Same page for a mini game, a creature and a block. |
| **Boards** (`boards.rs`) | Plays this week, stars, remixes, "worlds that run it", "days hosted" | Ranks creations; not shown as a way to find something to play. |
| **The Green** (`jams.rs`, `green.rs`) | Four arches: players' own, jam winners, this week's entries, trending | Only reachable by walking to it. |
| **Friends** (`friends.rs`) | Codes, requests, block; friends' creations | No presence, no "join a friend". |
| **Safety** | `young` accounts, `versions.all_ages`, review queue and AI review, reports, tombstones, `/api/public/removed`, parent PIN | Good base. Needs to cover new surfaces (covers, tags, votes, presence). |
| **Schedule** (`schedule.rs`) | Slots, rotations, mystery entries, public `/api/public/schedule` | Staff-only; not shown as "coming up" tiles in game. |

What already makes Potluck different from Roblox and should be shown in discovery: every game is readable (**Look inside**), can be **remixed** with its lineage kept, takes **suggestions** the maker merges, is **signed** and **checked** (types, tests, all-ages review), and plays on a pad as well as a keyboard.

### What makes Roblox's discovery work

1. **Instant play.** The platform hosts the round; pressing Play is the whole job.
2. **People.** Friends' presence, "join", and player counts on every tile tell you where the fun is right now.
3. **Rows, not lists.** Home is a stack of short rows (continue, friends, trending, genres, for you), each a different reason to click.
4. **Signals.** Thumbs-up percent, players now, favorites and a visit count are on every tile.
5. **Creators are paid,** so a steady stream of new things arrives.

Roblox also shows what to avoid: ranking that rewards engagement bait and pay-to-win, brigaded votes, clickbait covers, scams, and spending by children. Potluck can be more interesting by ranking on honest play (people who stay and come back), showing the maker and the remix lineage, and keeping the catalog reviewed.

## 2. The model: three kinds of thing to play

Discovery shows **experiences**, each one of:

* **Game**: rounds with a start and end, min and max players, a pool of copies that fills (Bed Wars, Zone Rush, anything a maker marks `minigame = true`).
* **World**: a persistent place (official worlds, community servers, worlds and games shared from the market, worlds a friend shares from home).
* **Tool or toy** (creatures, blocks, items, pieces): these stay in Creations and the market's Make section. They appear in discovery only as "made with" and in maker pages, so the front door is about things to play.

Every tile says its kind with a small chip, so a player knows if Play means "join a round" or "walk into a place".

## 3. Where players find things

One catalog, one API, four surfaces, all driven by the same rows:

1. **Discover screen in the game** (`Screen::Discover`, new): reached from the title ("Play"), the pause menu and the Lobby's **kiosk** (a holo panel in the plaza: press Interact). Rows of tiles; this is the main door.
2. **Lobby gates** keep working, but become the 3D view of the same data: the arc shows the top official and the friends' picks, and the kiosk opens Discover. Gates remain for official worlds, so a world feels like a place you walk into.
3. **Web market** (`/`): `explore` becomes a Discover home with the same rows, plus a game page per creation; a visitor can read everything and press **Open in Potluck** (`potluck://c/CODE`, already in `deep_links`). Public pages show only what a moderator checked for all ages (existing `PUBLIC` rule).
4. **Website** (`site/`): the 12-hourly snapshot already builds a page per creation; add the rows and tags to it.

### Rows (home)

For a signed-in player, in this order. A row appears once it has at least four things not already shown above it. **While there are fewer than about 30 games,** Home is Continue, Friends are playing and one big grid of everything to play with genre chips; the full set of rows comes as the catalog grows.

| Row | Source | Notes |
|---|---|---|
| Continue | last played, from the device | Needs no server. Works offline. |
| Friends are playing | presence (section 6) | Shows who, with Join. Friends only. |
| Official now | fleet heartbeats, schedule | Players now, "Starting soon", mystery tiles for the schedule. |
| Trending | new ranking (section 5) | Per kind chip. |
| New and rising | exploration quota | New games that got fair impressions and are retaining. |
| Staff picks and jam winners | `shelves` table, jams | Curated, with a one-line reason. |
| Because you played X | co-play (section 5) | Starts simple, no ML. |
| Genres | tags | One row per genre the player has shown interest in, then a Browse all tile. |
| From makers you follow | follows | |
| Top rated | votes | |
| Worlds to join | servers and shared worlds | Community servers with players now, all-ages first for kids. |

A **kid profile** (`young`) sees only all-ages tiles, with no community servers that aren't all-ages, no presence from non-friends, and no free text anywhere.

### Tile and game page

A tile: cover picture, name, kind chip, thumbs-up percent, players now, one badge (Official, Hosted, New, Updated, Staff pick), a tiny pad icon if it supports a controller. Focus lifts the tile 2 px (no motion) and shows two lines of about.

The **game page**: big **Play**, **Join friend** (when any are in), **Favorite**, thumbs up and down, genres, players now, copies with counts (join the fullest by default), what's new in this version, screenshots, maker with Follow, **Look inside**, **Remix**, "made with" ingredients, remix lineage ("remixed from"), boards, report. No free-text comments (kid safety, moderation cost); players react with a thumb and with a short list of chips ("Fun with friends", "Good for kids", "Great maps") that makers see in aggregate.

### Controller first

Everything is a focus grid. Left stick or D-pad moves in a row and between rows (a row remembers where you were); **LB/RB** switch top tabs (Home, Games, Worlds, Friends, Search); **A** plays the focused tile (or opens the page if the game has choices); **X** Favorite; **Y** Search (on-screen keyboard, already built); **B** back. Row scrolling never snaps the camera of the 3D world, the Discover screen sits on a near-solid sheet like Creations (no motion, no blur on Low). `ui/fits.rs` gets a case for Discover and the game page at its thirteen sizes.

## 3b. Everything else on the market (creatures, blocks, items, vehicles, food, pieces)

Same shell, same rows, a different **Play** button. Discover has two top tabs for two jobs:

* **Play** (Home, Games, Worlds, Friends): things you join. The rows above.
* **Make and collect** (Creatures, Blocks, Items, Vehicles, Food, Pieces and looks, Tools): things you **add to your world or a world you host**. Same tiles, same cover, thumbs percent, Favorite, maker, Look inside, Remix, Report, genres replaced by a small fixed set of themes (Farm, Cozy, Spooky, Tools, Transport, Food, Fantasy, Building).

What changes is the primary button and the "players now" number:

| Kind | Primary button | Tile shows instead of players now |
|---|---|---|
| Game, world | Play | players now |
| Creature, vehicle (a creature you ride), food, item, block, tool | **Add to my worlds** (or **Try**: spawns it in a throwaway world with a picture taken by the game) | worlds using it this week (`includes` and `hosted` already count this) |
| Pieces and looks | **Wear** (try on in the mirror) | wearing it |
| Remix of any of these | **Remix** | remixes |

How it fits:

* **Try before you add.** Every tile can open a one-minute test room (the creation alone in a void world, the harness the creation tests already use), so a player sees a horse run before adding it. On Arcade this is a tiny on-demand pool; on a pad it is the same A button.
* **Vehicles** are creatures with a rider, so they are "Creatures" with a Ride badge, and a vehicle that needs a track (rails, boats) lists what it needs.
* **Collections.** Makers bundle things into a **pack** (a creation that only lists others in `[uses]`, which exists): "Farm pack: hens, goats, crops, food". A pack is one tile with Add all. Staff shelves ("Cozy farm") mix packs, games and worlds, so a farm world, its animals and its food sit in one row.
* **Ingredients flow both ways.** A game page shows "made with" things (tap to open each); an item page shows "used by" games and worlds (`includes`). That cross-linking is what Roblox lacks and makes Potluck's catalog feel connected.
* **Hosts and kids.** In a hosted world, only the host adds things (the existing who-changes-a-world rule), so for a guest the button reads **Ask the host** or **Suggest to host**. Younger players see only all-ages-checked things, as today.
* **Ranking** uses the same score, with "worlds using it" standing in for unique players, so useful building blocks rise too.
* **API** is the same `/api/discover` and `/api/search` with `kind=` and `type=play|make`; `/api/g/{code}` is renamed in practice to `/api/c/{code}/page` and serves every kind. One game-side `Screen::Discover` and page, two tabs.

Roadmap: D1 ships the Play tab; the Make and collect tab arrives with D1 as a read-only version of today's creations browser inside the same layout, and its "Try" and packs follow in D4.

## 3c. The main menu

Today's title menu is ten lines: Play alone, Play online, Games, Host a world, Join a world, Enter a code, Creations, The market, Settings, Quit (`ui.rs`, `Screen::Title`). The new one is eight, in the same open-air style, with a live strip along the bottom (`title-menu.png`, `friends-screen.png`, `workshop-screen.png`).

| New line | Replaces | Opens |
|---|---|---|
| **Continue** (top of the list, and where the menu starts; right side: last world and when) | part of Play alone | The last world or game, straight in. Hidden until there is something to go back to, and then Play is on top. |
| **Play** (right side says "3 friends playing") | Play online, Games, Join a world, The market's play side | Discover, Play tab. Enter a code and Join by address sit on the Search tab and under Social. |
| **Make and collect** | The market's creations side | Discover, Make and collect tab. |
| **My worlds** | Play alone, Host a world | The worlds list, with Host and Share as today. |
| **Social** | Friends, today under Pause and Settings | Party, friends and who's playing, Join, requests, adding friends, makers you follow, privacy. |
| **Workshop** | Creations | Your own creations: Look inside, Tweak, Remix, Share, suggestions, My creations on any device. |
| Settings, Quit | same | |

* **Right now strip:** five tiles from the same `/api/discover` call: the top Official or Trending game, a friend you can join, a staff pick, and the current holiday's tiles. Left and right move along it, A plays. When a holiday window is open, a banner card sits top right (`Christmas, until Jan 5`) and opens its shelf. Offline, the strip shows Continue and tiles on this computer; the lines still work.
* **Kid profile:** friends line and strip show only all-ages tiles and friends approved by a parent; no holiday or community items beyond what the Family settings allow.
* **First run** keeps the existing order (birthday, link, name, look) and then lands on this menu with Play focused.
* **Controller:** up and down on the list, right moves into the strip, B returns; Y searches from anywhere, LB and RB don't apply here.
* `ui/fits.rs` gets the new Title at its thirteen sizes; on small screens the strip drops to three tiles before anything scrolls.

### Social screen (`friends-screen.png`)

One place for everything about people. Tabs: **Party** (section 7), **Friends**, **Requests** (with a count), **Add friend** (by username or code, and people you just played with, section 6), **Following** (makers), **Privacy** (who can see and join you, with Blocked inside, section 6). It opens on Friends, or on Party while you're in one. The menu line says what's new, such as "2 requests" or "Party of 5". Discover keeps a tab called Friends, because it shows what friends are playing. On Friends, the list groups **Playing now** (with Join and Invite), **Online** (Invite) and **Offline** (last seen and what they played, if they allow it). The right side shows the focused friend: Join, Invite to my world, Mara's games (opens their maker page), and what they like (their favorites, a row of tiles). Your **friend code** sits at the bottom. Everything uses the existing friend codes, requests and blocks; new are asking by username, presence and the likes row. Under 13: each new friend needs the parent PIN (`Screen::ParentOk`), presence is off by default, and only friends approved that way appear.

### Workshop screen (`workshop-screen.png`)

Tabs: My Creations, On the market, Suggestions (count), Remixed, Drafts, plus New creation. The list is the player's own creations of every kind with a type filter (All, Games, Worlds, Creatures, Items, Blocks, Food, Looks, Packs), each row with its cover, state (draft, on this computer, waiting for review, listed with its version) and a line of results (players this week, worlds using it, suggestions). The right side is a menu for the focused row in the open-air style: Play it in a test world, Tweak, Look inside, Run its tests, Share a new version, **Cover and details** (take the cover photo, pick genres and themes), Suggestions, Make a remix, Take it off the market. A **listing checklist** shows what's missing before a game can be listed and when it becomes eligible for Arcade hosting, and a small "this week" strip leads to the full dashboard on the web. This is today's Creations screen, grown by the market states, the cover and genres step, and the numbers.

## 4. Search and genres

* **Search** keeps the existing tsvector `search` table, adds tags and the maker's handle, and filters by kind, genre, ages, players (solo, 2 to 4, party 5+), controller supported, and "friends are in".
* **Genres** are a fixed list a maker picks up to three from (no free-form tags): Party, Survival, Co-op, Versus, Racing and parkour, Building and contests, Puzzle, Roleplay and social, Minigame collection, Creative and showcase. New genres are added by staff. This keeps kid-safe names, avoids tag spam and lets rows be designed.
* **Declared play facts** live in the manifest as a checked `[game]` table: `genres`, `players = [min, max]`, `session_minutes` (a hint), `pad = true|false`, `teams`. The market's `checks.rs` verifies it, and the game already reads min and max for pools. Facts a maker can't fake (real session length, real player counts) come from telemetry.

## 4b. Themes: seasons, holidays and styles

Genres say how a game plays. **Themes** say what it feels like or when it fits, and a game can have both. **Themes are optional** (Ken, 2026-12-22): a maker picks none, or up to three, from a fixed list (same safety reasoning as genres: no free-typed tags).

| Kind of theme | Examples | How it shows up |
|---|---|---|
| **Seasonal** | Winter, Spring, Summer, Autumn | Rows rotate with the calendar by default. |
| **Holiday** | Christmas (elves, candy canes, Elf Bowling), Halloween, Lunar New Year, Easter, Thanksgiving, Valentine's, 4th of July, Diwali, and others staff add | Each holiday has a **date window** (`shelves.from` and `to`, already planned) with a lead time, so Christmas starts in mid November and ends in early January. Inside the window a Discover **banner row** goes to the top, the Lobby kiosk and web home show it, and a small badge appears on matching tiles. Outside it the themed games are still findable by search and the theme chip, just not promoted. |
| **Style** | Cozy, Spooky, Cute, Retro, Sci-fi, Fantasy, Western, Underwater, Space, Farm | Permanent rows and chips, like genres. |

Details:

* **Holiday mixes everything.** A Christmas shelf holds games (Elf Bowling), worlds (a snowy village), creatures (elves, reindeer), food (candy canes), pieces and looks (elf hats) and packs ("Christmas pack"). That is the main reason themes sit on every kind, not only on games.
* **Declared in the manifest** next to genres (`[game] themes = ["christmas", "cozy"]`, and a `[themes]` list on other kinds), checked against the fixed list in `checks.rs`. Staff can add a theme without a release, and a holiday's dates live on the market (`holidays` table), not in the game, so dates can change.
* **Seasonal events are the biggest reason for people to come back.** Staff schedule an event with the existing schedule tools (Arcade pools for themed games open for the window, mystery tiles beforehand: "Something is coming in December"). A game that fits the holiday gets a visible **Holiday jam** invitation (the jams system): a theme and dates, with winners promoted in the Green and the banner row.
* **Hemisphere and taste.** The player's own clock picks the season; a toggle "Hide holiday rows" and "Only holidays I choose" in Settings so that a holiday the family doesn't celebrate is not pushed (some players don't want Christmas or Halloween). Defaults show the main US holidays, and staff choose which holidays get banners.
* **Kid safety.** All themes are plain words; moderation checks that a game labeled Christmas is about it (the AI review includes the theme labels), so a theme can't be used as a hook for bait.
* **Optional visual theme.** The Discover screen can wear the season (snow along the edge, a different header glyph) as pure decoration that never moves the camera and turns off with Reduce flashing; art is a later nicety, not in D1.
* **Ranking.** A matching theme in its window gives a modest boost inside the banner row only; it does not change the global trending score.

### Making holiday games worth it

*(Ken, 2026-12-22)* A holiday game has a few weeks a year when people want it, so making one has to pay off differently.

**From the start, with no money involved**

* **A guaranteed showing.** Every holiday game that passes review gets a fair number of showings in its holiday's row during the window, so a small maker's work is seen before the holiday is over.
* **Time to be ready.** The dates and the Holiday jam are announced eight weeks ahead, and games sent in by two weeks before are reviewed first. A late review can cost a holiday game its whole year.
* **It comes back every year.** The game keeps its rating, favorites and link, returns to the row by itself, and people who favorited it hear it's back. An update for the new year gets the new-game bonus again, during the window only.
* **A head start.** A free holiday kit for each big holiday (blocks, creatures, music, a sample game to remix), so one can be made in a weekend.
* **Dress up a game you already have.** A maker can add a holiday look to an existing game that turns on and off with the dates. It earns the holiday row without being thrown away in January.
* **Something to keep.** A yearly badge for makers in the holiday row, and a small keepsake for players from each game they finish.

**When makers can earn (after M1)**

* **Makers keep more during the window.** LinuxGroove takes a smaller share of what a holiday game earns while its holiday is on. Halving our share is the starting idea, to be set once the real costs are known. Players pay the same price.
* **A holiday fund**, if there's ever a shared pool: a set part goes to that holiday's games, by how many people played and liked them, and not by hours played.

**Keeping it fair:** the bonus is the same for every holiday on the list, a game earns it for one holiday at a time, and a person checks that the game is really about it and not only relabeled. No countdown pressure on children to buy, as everywhere else.

Roadmap: themes ship with genres in D0 (the list and the manifest field), the date-window banner, guaranteed showings and yearly return in D1, holiday looks with C2, event scheduling, kits and jam tie-in in D4 and D5, and the bigger share with M1.

## 5. Ranking, ratings and recommendations

Today's trending is `(stars * 3 + plays + remixes * 5 + 1) / (age_days + 2)`. It counts everything since the first day, sinks good games as they age, and ignores whether anyone enjoyed them.

**Rating.** Add a thumb (up or down) alongside stars, which stay as **Favorite**. The shown number is the thumbs-up percent. Only a player who has played at least N minutes of that version can vote, and one vote per account per game (changeable). Ranking uses the Wilson lower bound so 3 of 3 doesn't beat 900 of 1,000. Play time told by the player's own game (`/api/played`) can be faked, so only time measured on LinuxGroove's machines counts toward the public percent.

**Trending score** (computed every 10 minutes by a fleet chore, cached per ages filter):

```
score = wilson(up, up + down)             // do players like it
      * log(1 + unique_players_7d)        // is it busy now
      * (0.5 + 0.5 * d1_return_rate)      // did they come back the next day
      * love                              // share of its players who made it a Favorite: 0.75 to 1.25
      * remixed                           // 1 + 0.1 * log2(1 + remixes), at most 1.4
      * age                               // 1 + 0.8 * exp(-days / 21): 1.8 new, 1.3 at three weeks, 1 for good after about three months
      * freshness(last_update)            // mild bonus for an update in the last 14 days

love = 0.75 + 0.5 * min(1, ((favorites + 2) / (players + 20)) / 0.25)
```

**Tried and true games can trend, and new ones keep an edge** (Ken, 2026-12-22). Today's formula divides by age, so an old game sinks however good it is. Here age only ever helps: a new game starts with a bonus that fades, and an old one is never marked down. What lifts an old game is what it has earned: the share of its players who favorite it, and how often it's remixed. It still has to be busy this week, so nothing trends on its past alone.

| Example, 300 players this week unless noted | Score |
|---|---|
| Classic, 400 days old, much loved, 120 remixes, 900 players this week | 6.5 |
| New, 5 days old, well liked, 2 remixes | 6.1 |
| The same classic with 300 players this week | 5.5 |
| Old and only fairly liked, 3 remixes | 2.1 |
| New and not much liked | 1.7 |

(Made-up games, with no update bonus, to show how the parts balance.)

* **Favorite share, not a count,** so a big old game doesn't win by size. The two added numbers stop a game with four players and three favorites from topping the list.
* **A remix counts** when it's by another maker, really changed, shared, and played by at least five people. One maker counts once for each game. Each extra remix adds less than the last.
* **Age runs from the first listing.** A new version doesn't make a game new, and neither does taking it down and listing it again. A remix starts its own age.

Also measured, and better signals than clicks: how many who see a tile play it, how many leave within the first minute, on how many days people come back, and how often they come back with a friend. Money spent never counts, and time played is capped a day so long sessions don't win.

Hard rules: a game under review or older than its checks never ranks; hosted-and-stable beats unreachable; a game with a report spike is held for a person to look at before it moves. The exact weights are tuned from boards on pot1 after launch, not guessed now.

**Fair start.** New games get an **exploration quota**: a small number of guaranteed impressions in New and rising, spread over time, so a good first game can be found without a following. Impressions and clicks are kept as **counters per game per row per day**, not per person.

**Recommendations.** Phase 1: "players who played this also played" from co-occurrence in `plays` (who is already a hashed id per day), computed nightly, kids' and all-ages tables separate. Phase 2: per-player genre affinity from what they played for more than a few minutes. No model, no tracking beyond what `plays` already holds.

**Anti-gaming.** Votes need real play time; votes and favorites from accounts created that day weigh less; devices linked to one account count once; a burst from one server's players is flagged by the console; vote counts are public only as a percent and a rounded count; moderators can freeze a game's votes.

## 6. Social: presence, friends, follows

* **Presence** (new, for friends only, and each player decides who sees it: see Privacy below): while playing, the game sends `POST /api/presence {code, world}` every 60 seconds; the market keeps it in memory with a 3 minute expiry (not in PostgreSQL). `GET /api/friends/presence` returns only mutual, unblocked friends. **Join friend** uses the existing `worlds/join` pass (aud and peer), so it goes through the same age and Friends/Anyone rules as sharing a world from home.
* **Kid rules.** Presence is off for `young` accounts unless a parent turns it on; a younger player is never shown to non-friends; a younger player's new friends already need the parent PIN. "Join friend" only into worlds the market lists as all-ages.
* **Follow** a maker (no counts shown publicly for under 13 profiles). A follow feeds the "From makers you follow" row and a small "new from" mark. No messages.
* **Invites.** "Invite friend" on the game page uses the existing `worlds/invite`.

### Privacy: being friends without being watched

*(Ken, 2026-12-22)* Someone can want a friend and still not want them to know what they're doing.

![The Privacy tab: who can see and join you, with a preview of what each person sees](market-discovery/social-privacy.png)

| Setting | Choices | Starts as |
|---|---|---|
| **Appear offline** | On or off, one press, stays until turned off | Off |
| Who sees that I'm online | Friends, Close friends, Nobody | Friends |
| Who sees what I'm playing | Friends, Close friends, Nobody | Asked the first time, in plain words |
| Who sees when I was last on | Friends, Close friends, Nobody | Nobody |
| Who can join me | Friends, Close friends, Ask me first, Nobody | Ask me first |
| Who can invite me | Friends, Close friends, Nobody | Friends |
| Who can ask to be friends | Anyone, People I've played with, Only with my code | Anyone |

* **Close friends** is a private list; nobody learns whether they're on it. **Hide from** covers one person without unfriending them: they see you as offline, always.
* **"Others"**, meaning people who aren't friends, never see what you're in. That isn't a setting.
* **Joining needs both.** Nobody can join a game they aren't allowed to see. "Ask me first" shows a small question in your game, and ignoring it looks the same as being busy.
* **A preview** beside the settings shows exactly what a close friend, another friend and someone hidden would see.
* **Under 13:** everything starts at Nobody, and only a parent can open it up.

**Hiding has to be complete, or it's worse than none.** The server decides and sends nothing about a hidden player, rather than sending "hidden" for the game to respect. So:

* Hidden and offline look exactly the same, including the last-on time, which stops where it was.
* Friends are playing, "3 friends are in" on a game's page, the Right now strip and Join friend all leave you out.
* An invite to someone hidden says "Sent", as it would for someone offline.
* A refused join says "Can't join right now", whatever the reason.
* Favorites and "likes" on your profile follow who sees what you're playing.

**What it can't hide, said plainly on the page:** people in the same game see you there, your party sees where the party goes, and your name shows on a leaderboard if you set a score (with a choice to stay off boards).

**A leak to fix now.** Every world's status page (`/status.json` and the page beside it) lists the shown names of everyone in it, younger players included, to anyone who opens the address (`net.rs`, `transport.rs`). It should give only a count. The game's own tools read this page only to count players, so a number is enough for them.

### Asking to be friends by username

**Today** (`friends.rs`) a friend code is the only way in. You can have 50 requests waiting, and 20 wrong codes in an hour stops you for a while. Two gaps matter once anyone can be asked by name: saying no deletes the request, so the same person can ask again at once, and nothing limits how many you send in a day.

**The plan.** Add friend takes a username (`@name`) or a code. It shows the person's picture and name first, then Ask. The player list in a world, and a "Played with" list afterward, offer the same button, so on a pad there's often nothing to type. A request carries no message, so there is nothing to abuse in the words.

* **Who can ask me** (under Privacy): Anyone, People I've played with, or Only with my code. Anyone is the default for players 13 and up.
* **Under 13: codes only, both ways.** A younger player can't be asked by username and can't ask by username. Their new friends still need the parent PIN. Today the game alone checks that PIN; the market should hold a younger account's request until the parent has answered.
* **Nothing leaks.** If someone is under 13, has blocked you or doesn't take requests, the answer looks the same as for anyone: "Asked". The request sits in your list and runs out quietly. Otherwise the button would tell people who is a child, or who blocked them.
* **Not a pile-up.** After 10 new requests in a day the rest wait behind one line, "More requests", with No to all. A popular player isn't buried, and a group can't swamp one person.

### Limits that grow with trust

Starting numbers, to tune once there are real ones:

| Standing | How you get it | Requests a day by username | Waiting at once |
|---|---|---|---|
| **New** | First 7 days, or under 3 hours played on servers we measure | 5 | 10 |
| **Regular** | Everyone after that | 20 | 30 |
| **Trusted** | Earned: time played, requests that get accepted, creations people keep, no upheld reports | 40 | 50 |
| **Bought rank** (later) | A purchase or membership | 10 more on top of the standing you earned | 10 more |

No one may send more than 5 in 10 minutes. A request made with someone's code doesn't use up the day's allowance, because they gave you the code.

**Money buys a little more room, never a way around the rules.** A bought rank can't shorten a cool-off, reach someone who said no, or reach a younger player, and it stops counting while an account is in trouble. If it did more, spammers would simply pay.

**Limits shrink too.** If fewer than 1 in 5 of your last 20 requests were accepted, the day's allowance halves until that recovers.

### Cool-offs

| What happened | What follows |
|---|---|
| They said no | You can't ask them again for 30 days. After a second no, never, unless they ask you |
| No answer | The request runs out after 30 days, then 30 days before another |
| You took a request back | 1 day before asking the same person again |
| They removed you as a friend | 30 days before you can ask. They can ask you at any time |
| They blocked you | Never, while it lasts, and 7 days after it's lifted |
| Three people block or report you within a week of your asking them | No requests for 1 day, then 3 days, then 7, then a moderator looks. Each step is forgotten after 90 days without trouble |

The other person asking you always clears the wait. A code doesn't, or an old code would undo a no. The game says plainly what's happening and when it ends ("You can ask more people tomorrow"), except where that would reveal a block.

### One limiter for everything that can be abused

Limits today are written separately in each place, some are kept only in memory and forgotten on a restart, and invites to a world have none. Build one (`limits.rs` in the market) that every action goes through: an allowance by standing, a short burst limit, a wait for the same person, and the growing pauses above. It keeps its counts in PostgreSQL.

| Action | Limit to start with (Regular) |
|---|---|
| World and party invites | 30 a day; the same friend once in 10 minutes; two ignored, then wait a day |
| Follows and unfollows | 60 a day; the same maker once a day |
| Votes and favorites | Change your mind once a day for each game |
| Reports | 10 a day; many wrong ones lower how much yours count, and never stop you reporting harm |
| Suggestions to other makers | 10 a day; 3 open with one maker |
| New listings | 3 a day (New: 1) |
| Changing your shown name or picture | 3 a day |
| New friend code | 3 a day |
| Starting an on-demand game copy | 1 at a time; leaving three straight away means a 5 minute wait |

* **Many accounts, one person.** An account costs nothing to make, so New is deliberately tight. A higher shared ceiling for each device and home network catches the rest, set loosely because families and schools share one. Network addresses are kept only as hashes, for a day.
* **Blocking, reporting someone in danger, and leaving are never limited** in a way that stops them working.
* **The console** shows who is paused and why. A moderator can lift or lengthen a pause, and every change is logged.
* **Standing is worked out on the server** from what it measured, never from what the game says.

## 7. Play now: who runs a market game

Pressing Play must start a round. Today only staff-chosen pools run on the fleet; a market game is loaded on the player's own computer (`Act::HostGame`) or hosted by whoever runs a server. That is the biggest gap against Roblox, and the one that decides cost and safety.

Four tiers, all shown as a badge on the tile:

| Tier | Who runs it | Play button | Cost | Exists |
|---|---|---|---|---|
| **Official** | LinuxGroove fleet, always warm or scheduled | Play | LinuxGroove | Yes |
| **Arcade** (new) | LinuxGroove fleet, **on demand**: a pool with zero warm copies starts the first copy when the first player presses Play, sleeps when empty | Play ("Starting, about N seconds") | LinuxGroove, capped | Pieces exist (pools, `warm = 0`, wake on join, `drain`, schedule, `fleet.rs`, `games.rs` catalog) |
| **Community** | Anyone's listed server | Join | the host | Yes |
| **Host with friends** | The player, from home or LAN | Host (share code, QR) | none | Yes (`share_world`, p2p) |

**Arcade admission.** A market game earns an Arcade pool when: its version passed checks and all-ages review; its own tests pass (`potluck-server --test`); it stays under tick and memory budgets in a measured trial on a staging node; it has N unique players over 7 days through the other tiers (so we host what people already want); and the maker agrees to the Arcade terms. A game can lose it (report spike, budget breach, pulled by maker). Capacity is capped by the fleet (`max_live` style): when full, the least played Arcade games queue ("Waiting for a seat"), official games never queue. The first cost estimate has to be **measured** on pot2 with the bots (`potluck-bots`) before any promise: docs/hosting.md has the per-world and per-player costs to start from.

**Built in PR 212** as this says, with the trial run by the node itself (`potluck-server --trial`) and staff's limits at `/fleet/arcade`; docs/hosting.md, "The Arcade", has how it runs.

**Needs saves first.** What a creation keeps today belongs to one world, so a player's progress would be lost between copies of an Arcade game. `@potluck/saves` (creator-platform.md, section 4) comes before Arcade.

**Fast start.** For the first player, a copy from a warm template starts in seconds (the game creation set and a void world are small). The game page shows "Starting" with the same loading card the Lobby gates use. If it fails, the page says so and offers Host with friends.

**Matchmaking.** `travel::pick` already sends a player to the fullest copy still waiting. Discovery adds **Parties** (below: the whole group goes to the same copy) and **Quick play** (fullest waiting copy, else start one).

### Parties

*(Ken, 2026-12-22)* A party is a group for this evening: make one, invite friends, and wherever the leader goes, everyone goes together.

![The Party tab: five friends, and a fresh room with five seats held for them](market-discovery/party.jpg)

**Today** each player is sent on alone. `travel::pick` chooses the fullest copy still waiting that isn't full, with no idea who belongs together, so five friends pressing Play at the same moment can land in different copies.

**The promise: a party is never split.** Seats are found for everyone before anyone moves.

1. The leader presses Play. The market asks for a copy with enough room for the whole party.
2. It takes the fullest copy still waiting that has that many free seats. Ken's example: 8 seats, 4 taken, a party of 5 doesn't fit, so it isn't used. With 3 taken, it fits exactly.
3. If none has room, it wakes a sleeping copy or starts a new one.
4. All the seats are held in one step, so two parties can't be promised the same ones. Each member's ticket carries the hold.
5. Seats left over stay open to anyone, up to the game's limit. Solo players fill the fullest copies first, so half-empty ones don't linger.
6. A held seat is let go after 45 seconds if its player hasn't arrived. The countdown waits that long too, so nobody turns up late and has to watch.

| Case | What happens |
|---|---|
| The party is bigger than the game allows | Said on the game's page before anyone moves: "Up to 4 players, your party is 5". Filters can hide such games |
| No server has room for another copy | The whole party waits in line as one, or picks Host just for us |
| A world, not a game (one shared place, no copies) | Seats are held if they all fit; otherwise it says how many do, and nobody moves |
| A community server | The same if it runs a version that can hold seats. If not, the party is told that staying together isn't certain |
| Teams | The game is told who came together and puts them on one side when teams allow. A party of 5 in 4 against 4 has to split, and the page says so first |
| Someone can't come (age, version) | Named only to that player; the leader sees "One of your party can't play this" and can pick again |
| A crash or lost connection | The seat and the place in the party are kept for 2 minutes |

**Going along.** When the leader picks a game, everyone sees "Kestrel is taking the party to Sky Wars" for 10 seconds, with **Go now** and **Stay here**. No answer means going, since they joined the party to do that; where they were is saved first. A setting makes it always ask. Staying doesn't remove you, and **Join the party** brings you along later if there's a seat.

**Private: Host just for us.** One member runs the game on their own computer and the rest come straight in, with no code to type. Anyone in the party can offer, so it can be whoever has the best computer. Only the party gets in. Sharing a world from home needs one new choice for this, **My party**, beside Friends and Anyone with the code, since party members may not all be friends with the host. It ends when the host leaves, and the party stays together to pick what's next.

**The rules of a party**

* Up to 8, which also fits a game hosted at home (`HOME_PLAYERS`, 9).
* You invite friends. The leader can let members invite their own friends.
* The leader can hand over the lead or remove someone. If the leader leaves, the longest-standing member takes over.
* One party at a time. It ends when one person is left, or 10 minutes after everyone has gone offline. Nothing about it is kept.
* **Between games it stays together:** after a round, Play again keeps the party's seats, and a small party list shows in the corner. Games can move that list but not remove it.
* **Party chat** goes only to the party, through the same filter as other chat.
* **Under 13:** in a party only when every member is a friend their parent approved, and only into all-ages games. Its chat is typed freely since 2027-01-02 (Kaden), looked at by the word list, and with no phone number or address in it. An invite that would break this isn't offered.
* **Blocks:** you're told before joining if someone you blocked is in it.
* **Invites** go through the shared limiter (section 6).
* **On a pad:** Party is the first tab of Social, one press from Pause, and Invite is on every friend's line.

**What has to be built.** The party itself in the market, kept in memory like presence. A steady connection from each game to the market, since an invite can't wait for a check once a minute. Holding seats in the server that runs the copies (`supervisor.rs`, `travel::pick`) and a party mark on tickets, which changes the protocol. A way for a game to ask who came together (`game.party(player)`). It works with today's official games first, so it needn't wait for Arcade.

### Three ways to play any game

Every game page offers the same three, and hosting it yourself never goes away, whatever happens to our servers:

| Button | Who's in it | Who runs it | State |
|---|---|---|---|
| **Play** | Anyone: matched into a round that's filling | LinuxGroove | Works for official games. Any other game needs Arcade (C3, then D3) |
| **Host for friends** | People you invite, by code or QR | Your computer, free | Built: you and up to 8 friends (`HOME_PLAYERS`), or your own server for more |
| **Private room** | People you invite, no strangers | LinuxGroove | New, after Arcade: for when nobody can stay on as host, or the group is over nine |

Hosting at home ends when the host leaves, and its saves stay with that host (creator-platform.md, section 4). Younger players get Play only in games checked for all ages, and may join friends' worlds only when they're set to Friends, as today.

### What it means for hosting

**What exists.** Staff can already define any game, a market one included, and deploy it to one machine with a fixed number of copies. Empty copies sleep and wake in about a quarter of a second. **What's missing** is doing that by itself: starting a copy of any approved game on whichever machine has room, and stopping when the machines are full.

**What one machine holds** (6 cores, 12 GB, the VPS-3 pot1 and pot2 are). Working from docs/hosting.md: a world with 10 players measured 87 MB, 5% of a core and 2 Mbit/s in November. Keeping 30% of the CPU spare:

| Kind of game | A round of 10 costs | Rounds on a machine | Players |
|---|---|---|---|
| Light (as measured) | 5% of a core | about 80 | about 800 |
| Heavy (one creation using its whole 15 ms, ten times a second) | about 20% of a core | about 20 | about 200 |

These are **estimates** from bot runs on other hardware. Plan on 200 to 300 players a machine until real games are measured on pot2. CPU runs out first, not memory or bandwidth. Full survival worlds have grown much heavier since November (an idle one now averages 5.5 ms a tick, from 1.0), so the older figure of 1,500 to 2,000 players a machine shouldn't be used for them until it's measured again.

**Cost.** A machine like these lists at about $15 a month with traffic included (December 2026; check before buying). So money is small at first and grows in steps of one machine. Home hosting costs nothing but the relay, for the few connections that can't go direct.

**Changes to the hosting plan:**

1. **Players' games get machines of their own.** pot1 holds the market, its signing key and the Lobby, so games strangers wrote should never run there. Start Arcade on pot2, and add a third machine before opening it widely, so a bad game can't touch official ones.
2. **Copies on demand, on any machine.** Today a game lives on one machine with a set number of copies. The market has to pick a machine with room, start a copy, and hand the player a pass.
3. **Hard limits for each round** on CPU and memory. Today a round has a memory cap and a slightly lower priority, not a CPU cap.
4. **A ceiling Ken sets:** so many rounds at once, so many for each game and each player. When it's full, people wait or host it themselves; it never buys machines by itself.
5. **One region at first** (North America), Europe when players there show up.
6. **Strangers together** need what friends don't: reporting and removing someone from a round, chat rules, and a person to act on it. That is running work, not only code, and it grows with players.

**The harder problem is empty rooms.** With few players spread over many games, nobody meets anybody. So Play joins a round that's filling, says how many are waiting, and after about 30 seconds offers bots where the game has them, a busier game, or Host for friends. Open few games to strangers at once (the schedule already does this) and widen as numbers grow.

## 8. Data and API changes

All additive (a minor-version promise like `docs/api.md`); new market columns go in `db::ADDED`.

| Change | Where |
|---|---|
| `[game]` table in `potluck.toml` (genres, players, pad, teams, session_minutes), checked | `checks.rs`, `creations.rs`, `docs/api.md` |
| `creations.genres TEXT`, `players_min`, `players_max`, `pad` columns, filled from the latest ok version | `db.rs` ADDED |
| **Cover**: a picture the game takes of the maker's own world (see section 9). Covers exist already, one for each creation, but a `cover.png` in the creation's folder is used first, so "game-taken only" has to be made true | `photos.rs`, `market.rs`, `web.rs` |
| `votes(user_id, creation, value, version, at)` | new table |
| `play_sessions(creation, who, day, seconds, rounds)` (extends `plays`; one row a player a day) | new table, fed by `/api/played` |
| `live(creation, node, copy, players, at)`: in memory, from heartbeats (servers and fleet nodes already say which creation codes they run) | `servers.rs`, `fleet.rs` |
| `presence(user, creation, world, at)` in memory | new, `api.rs` |
| `follows(user, maker)` | new |
| `shelves(slug, title, items, from, to, ages)` staff-curated rows, sits beside jams and the Green | `jams.rs`, console |
| `row_stats(creation, row, day, shown, opened, played)` counters | new |
| `co_play(a, b, score)` nightly | fleet chore |
| `GET /api/discover?young=` returns `rows[]` of `{id, title, items[]}` (anonymous parts cached 60 s; Continue, friends and follows are asked separately with the session) | `api.rs` |
| `GET /api/search`, `GET /api/g/{code}` (page data: copies, friends in, rating, what's new), `POST /api/g/{code}/vote`, `POST /api/follow`, `POST /api/presence`, `GET /api/friends/presence` | `api.rs` |
| `/api/public/discover` for the website: anonymous, all-ages only, one request at a time in the snapshot | `public.rs`, `tools/market_snapshot.py` |
| `/api/games/hosted` stays for older games | |
| `PROTOCOL` bump only if a world message changes; Discover uses the market API, not the world protocol | |
| Game: `Screen::Discover`, `Screen::GamePage` reuse, Lobby kiosk (`holo` panel), Continue list in `Settings` or `worlds` | `ui.rs`, `games.rs`, `creations/lobby` |

Offline stays quiet: Continue and On this computer work; the rest shows "needs internet" like My creations does.

## 9. Moderation and kid safety

New surfaces and how each is kept safe:

* **Covers and names.** No uploads at launch: the cover is a picture the game itself takes in the maker's world (photo mode, `photos.rs` already makes pictures of creatures), signed in the version manifest. It is checked by the same AI review and queue as a first listing, and a moderator can swap it. Names and about lines pass the word list (`Words`) and the all-ages check; reserved names (Official, LinuxGroove, Potluck) are refused.
* **Genres and chips** are fixed lists. No tags typed by makers, no comments, no usernames in public rows for under-13 viewers.
* **Votes** only from players who played, throttled, public as percent. A report spike holds a game before it can trend.
* **Presence** friends-only, off for younger players by default, never sent to non-friends, expiring in 3 minutes, not stored.
* **Arcade games run our hardware.** They need the strongest bar: reviewed code, budgets (tick time, memory, network), the sandbox that already refuses files and network, no `world.send` abuse, and a kill switch in the console (drain, remove, ban the file hash via `banned_files`).
* **Kid profile** sees all-ages only; discovery filters happen on the server (the `PUBLIC` rule) not just in the game. A game's all-ages mark can't be set by the maker alone.
* **Takedowns** reuse tombstones and `/api/public/removed`; the Discover caches honor them within a minute.
* **COPPA and similar**: the amended US rule's compliance date has passed (April 2026), and presence, votes, follows and later purchases all touch what it covers; a lawyer reviews this plan before P2 ships. Data kept stays as small as today: hashed ids, day counters, no emails.

## 10. Roadmap

**The order changed in the review:** C0, S1, D0, C1, D1, S2, C2, C3, D2, D3, C4, D4, D5, M0 (see [creator-platform.md](creator-platform.md), section 9, for the C steps). The table below still says what each D and M phase holds.

Each phase ships on its own and is gated by Potluck's full `cargo test` and `deploy/market/test.sh`, plus a kid-safety checklist. Thread-weeks are rough, from earlier plans of this size.

| Phase | What ships | Weeks |
|---|---|---|
| **D0 Foundations** | `[game]` table, genres, covers via photo mode, `live` counts for every pool and server, `play_sessions`, votes, `/api/discover` v0 (Continue, Official now, Trending, New, Staff picks, genres) built from existing data. Web home shows the rows. | 2 to 3 |
| **S1 Asking friends by username** | Username requests, who can ask me, the shared limiter with standings and cool-offs, console page for pauses. Bought standing is only a slot until M0. | 1 to 2 |
| **D1 Discover in game** | `Screen::Discover` and the game page, Lobby kiosk, search with filters, controller pass, `fits.rs` cases, screenshots in `docs/screenshots/discover`. Host with friends and Community tiers on the page. | 3 |
| **S2 Parties** | The party, invites, going along together, seats held for the whole group, Host just for us, party chat, the live connection to the market that D2's presence also uses. | 2 to 3 |
| **D2 Social** | Presence with the Privacy settings (never one without the other), Friends are playing, Join friend, follows, favorites row, row counters. COPPA and parent settings review first. | 2 |
| **D3 Arcade** | On-demand pools for market games, admission checks and trial, queue UI, console page for Arcade (capacity, drain, remove), schedule "Coming up" tiles. | 4 |
| **D4 Better ranking** | Wilson plus retention score, exploration quota, co-play recommendations, anti-gaming flags in the console, Because you played. | 2 |
| **D5 Makers' tools** | Maker dashboard (players, retention, funnel by row, rating, reports), update notes, scheduled feature requests, jam integration. | 2 to 3 |
| **M0 Money groundwork** | Entitlements model, `@potluck/shop` API with free products only, creator terms, license rules (section 11). Build before any payment. | 2 |
| **M1+** | Pilots in section 11, only after the legal and processor decisions. | later |

C0, D0, C1 and D1 together are the minimum that already changes how Potluck feels.

## 11. Future: creators earning through Potluck

Not for now, but several early choices decide whether it can ever be done cleanly.

### Options, safest first

| Option | What it is | Fit |
|---|---|---|
| **Tips and Supporter** | A player gives a maker a one-time amount or a monthly one, for nothing or for a badge and a name in credits | Simplest. No goods, no refund of in-game items. Good first pilot. |
| **Cosmetic items** | Pieces (hair, hats, back), tags, skins the maker sells; the pieces and tag-pass systems already exist | Safe category (no gameplay advantage). Pieces already have a market and checks. |
| **Game passes** | One-time unlock inside one game (an extra map, a private room), recorded as an entitlement | Fits Roblox's most used model. Needs the shop API and entitlement checks on the host. |
| **Consumables (developer products)** | Buy a thing again and again | Highest risk with children. Allow only for adults or with parent approval and caps, or not at all. |
| **Paid games** | A price to play | Conflicts with Look inside and Remix: the files are served to anyone with the code. Either license-open games sold as hosted access, or a closed kind. A decision for Ken (card). |
| **Revenue share pool** | A share of what a subscription or the platform earns paid by engagement | Needs a subscription product first. Far off. |
| **Commissions** | A player pays a maker to build or fix something; the suggestion flow merges it | Interesting and unique to Potluck. Payment and dispute handling make it later. |
| **Ads** | Never. Not for kids, and not Potluck's feel. | Rejected. |

### Who pays whom

* Players pay in **real money through a payment processor**, not a Potluck coin, at first. A platform currency (Robux-style) brings money-transmitter, unclaimed-property, gift-card and EU e-money questions, and refund and fraud handling for a very young audience. If a currency is ever added, it comes after those are understood.
* Creators are paid out to a **verified adult** (18 or older, or the processor's age for their country) through the processor's onboarding (identity, tax forms, bank). LinuxGroove never stores identity documents or bank details.
* The processor choices (a marketplace product such as Stripe Connect with tax handling, or a merchant-of-record such as Paddle or FastSpring where the seller handles tax but creator payouts are separate) differ on who owns sales tax, VAT, chargebacks and 1099 reporting. This is the biggest early decision and needs the legal entity that will take payments.
* The share to creators should be public and high (Roblox's published payout is a minority share of spend, see [its creator docs](https://create.roblox.com/docs/production/monetization/economics) for the current rate), because makers choosing a platform compare that number. Start with a flat, simple split and publish it; set it from the processor fees and costs measured in D3, not from a guess today.

### Rules that keep it kid-safe

* Under 13: **no purchases**, unless a parent approves each product or sets a monthly cap with the existing PIN, and the parent's own checkout is the consent step. Seen prices are real prices, no confusing currency.
* No randomized paid items (no loot boxes), no pay-to-win in official games and in Arcade games (a policy the review checks), no countdown pressure, no real-money talk in free text (the word filter and the all-ages review).
* Refunds: a clear window, handled by us, not the maker.
* Everything a purchase unlocks is stored as an entitlement so a lost device gets it back.

### Build early so it stays possible (M0, and some earlier)

1. **Identity**: keep accounts keyed by device with no email, and add an optional **creator link** later that points at the processor's account. Nothing about payout identity enters our database. Don't add emails or birthdays now.
2. **Entitlements table** `entitlements(user_id, creation, product, source, at)` and a read-only API `shop.owns(player, product)` in a new `@potluck/shop` module that creations can already code against. Ship it with **free products only** (a free pass is a real entitlement), so the code path is tested before any money exists.
3. **Product declarations** in `potluck.toml` (`[products.id]`: name, kind pass/item/tip, picture). Price is **not** in the manifest; it is set on the market page and can change without a new version.
4. **License field** (already on creations): define which licenses may sell what (a CC-BY creation can't be sold without credit and remains remixable; a closed kind needs a decision).
5. **Append-only event log** for plays, sessions and votes (the tables in section 8 are the start). Revenue share, fraud checks and disputes all need history.
6. **Creator terms and a clear rights statement** (who owns a game, what a remix may do with an item, takedowns).
7. **Age gates and parent approvals** reuse `Settings::young` and the PIN, with a purchase approval screen built and tested with free items.
8. **Sandbox mode** with test keys so the whole flow runs in tests and on pot1 with no real money.
9. **Governance**: a console page for refunds, freezes and payout holds, and the audit log that exists.

### Phases

| Step | What | Gate |
|---|---|---|
| M0 | Entitlements, shop API with free products, terms draft | Section 11 build-early list |
| M1 | **Tips and Supporter** for adults, payout to verified makers, who keep more on holiday games during the holiday (section 4b) | Legal entity, processor, tax review |
| M2 | Cosmetic items and game passes, parent approval for kids | Counsel on kids and payments |
| M3 | Revenue share, only if a subscription exists | Business decision |
| Later | Commissions, closed kind | Decisions |

## 12. Risks

* **Hosting cost and abuse** of Arcade: caps, admission, kill switch, and measured numbers first.
* **Updates hide a game** (true today): each version's all-ages mark is set by a person, so a new version drops its game from the website and younger players' lists until it's looked at. Keep serving the last approved version. Fix in C0.
* **Cold catalog**: few games means thin rows. Seed with the five base games, Zone Rush remixes, jam entries and staff picks; make the first rows about quality, not volume.
* **Gaming the rating**: section 5; plan to tune after real data.
* **Kids and presence or votes**: defaults off, lawyer review before D2.
* **Paid reach**: a bought standing must never become a way to pay to bother people. It adds a little allowance and skips no cool-off (section 6).
* **Complexity**: ship D0 and D1 first; most of the rest is optional until players are there.
* **Fragmentation across worlds and games**: the kind chip, one page layout, one set of rows.

## 13. Decisions (Ken, 2026-12-22)

1. Market games are run by **both** Arcade on our fleet and community hosts.
2. Covers are **game-taken photos only**.
3. Ratings are a **thumbs-up percent plus Favorite**.
4. Closed-source paid games: **decide when money is closer**.
5. First money step: **tips and cosmetics, adults only**.
6. Creators can **replace the map, hotbar, health, XP and the rest** in their own games and worlds ([creator-platform.md](creator-platform.md)).
7. Friends can be asked **by username**, with limits that grow with an earned or bought standing, and cool-offs for anything that can be abused (section 6).
8. **Parties** that always stay together, with a new copy started when no copy has room for all of them, and private games hosted by a member (section 7).
9. **Privacy settings** for who can see, join and invite you, including hiding from one friend (section 6).
10. A **program for video creators** (YouTubers, streamers), with an application, and playing under a made-up name when a staff member allows it ([video-creators.md](video-creators.md)).
11. **Holiday games earn more**: guaranteed showings and a yearly return first, a bigger share for the maker when there's money (section 4b). Themes are **optional**.
12. **Continue** is the top line of the main menu.

## 14. Success measures

* Time from title to being in a round: under 30 seconds with a friend, under 60 alone.
* Share of rounds started from Discover (rather than walking to a gate).
* Games with 10 or more unique players a week, and how many were made by someone new that month.
* Day-1 and day-7 return of players who started from Discover.
* Reports per 1,000 plays and median time to a decision.

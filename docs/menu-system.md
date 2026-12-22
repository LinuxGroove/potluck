# One menu system for all of Potluck

Status: plan only (2026-12-22), except U0, which is built in pull request 211 and waiting for review. These rules are for Potluck's own menus. Inside a game its maker owns the screen: see [creator-platform.md](creator-platform.md). Companion to [market-discovery.md](market-discovery.md). Ken's ask: the feel and usability must be the same on every screen, so review all the menus, refresh them where it helps, and mock everything including the flows.

Pictures are in [market-discovery/](market-discovery/): `m-*.png` (screens), `m-parts.png` (the parts every screen is built from), `f-*.png` (flows). They use the game's real fonts (Bungee and Barlow) and its open air and sheet styles from `docs/` and `ui/draw.rs`.

## 1. What I reviewed, and what I couldn't

I read parts of the menu code (`ui.rs`: the list of about 55 `Screen` variants, the title and pause item lists, the `Back` rules, the page lists), not every screen's contents, and the earlier built shots and notes on the open air restyle and `fits.rs`. I did **not** run a build for a fresh set of screenshots; a build takes about 35 minutes here and has no real GPU. Before any of this is built, one pass on the p16g3 with `--screen=` for each screen (`docs/screenshots` has none for menus yet) should confirm the findings that are about looks.

## 2. What is already good, and stays

* **Two shapes already work:** open air lists (words on a left shade, chosen line in mint) for short menus, and near-solid sheets for things you browse. Keep both.
* **Pages with LB and RB** (Settings, Creations, New world) and glyph prompts at the bottom.
* **Controller first,** everything scales with window height, `fits.rs` lays every menu out at 13 sizes.
* **Plain words in the game's voice.**

## 3. Findings

1. **Pause is too long.** Up to 15 lines (Back, Map, Worlds, Chat, Share, Goals, Friends, Creations in this world, Enter a code, Friends' creations, jam or feedback, Settings, Leave). The code even says a tester's feedback "takes the jam's line, so the menu still fits": the list is squeezed to fit, not designed.
2. **One thing, several doors.** Enter a code is on the title and in Pause; Friends is in Pause and Settings but not on the title; "Creations" is the title's own library, Pause's "Creations in this world" and the Blocks sheet's "From creations"; "Friends' creations" is separate from Creations.
3. **The market is a web page.** The title's "The market" opens a link and QR (`Act::Market`), so browsing, the thing the market is for, is not in the game. That is what the discovery plan fixes.
4. **Words mean two things.** "Worlds" is the player's kept worlds on the title and the server's worlds in Pause. "Games", "mini game" and "game" are mixed. "Play online", "Join a world" and "Enter a code" overlap. "Look", "Your look" and "Maker".
5. **Back is a special case per screen.** The back rule is a long `match` of about 25 screens saying where B goes; some go to a parent, some to Settings, some to Resume. That is where "B went somewhere odd" bugs come from.
6. **Dialogs are screens.** Report, Unpublish, Forget (delete a world), ParentOk, Age, AgentShare and Panel each draw their own way, with different default focus.
7. **Two panels don't scale.** The map list and chat panels are drawn at fixed size (the notes say scale 1), so they look different from the rest on 4K and small screens.
8. **Family and Friends are buried.** Parent settings are a page of Settings, and Friends is only in Pause and Settings.
9. **Titles of screens say what they are, not where you are.** Deep screens (a game's page, a suggestion) don't say how you got there.

## 4. The rules (these are the consistency)

1. **Three shapes only.** *Open air list* (at most 9 lines, never scrolls), *sheet* (tabs, a list or tiles, a detail pane), *dialog* (one question). In the world, overlays are the HUD, toasts, chat and the map. A new screen picks one of the three.
2. **One header and one footer.** Header: the title in Bungee on the left, tabs in the middle with LB and RB marks, one primary action or search on the right. Footer: prompts in a fixed order, **A** do, **X** second, **Y** search or third, **B** back. A prompt that does nothing is not shown.
3. **B goes up one level, always.** Replace the per-screen back `match` with a back stack: opening a screen pushes the one you came from, B pops it. Start (pad) or Esc closes everything back to the world. Screens that can't be skipped (first run) say so by not showing a B prompt.
4. **A trail on deep screens.** Anything two levels down shows a small mint line above its title (`Pause › This world`), so you always know where B goes.
5. **Focus is remembered.** A list returns to the line you left, and a row of tiles remembers its place.
6. **Destructive means red and last,** never focused first. Dialogs focus the safe choice (Stay) and B always means the safe choice.
7. **Hide, don't gray.** For a younger player or a missing option, the line isn't there (the exception: a line that needs the internet says "needs internet").
8. **Notes on the right of a line say state, not instructions** ("Mara is here", "3 new", "Meadow · 2 days ago"). Errors and confirmations that need no answer are **toasts**, not screens.
9. **Pages** are at most five per sheet, the first one opens first, LB and RB move between them, and a page title is a noun ("Rules", not "Change the rules").
10. **No motion** except the 2 px focus lift on tiles; no blur on Low; Reduce flashing drops every glow animation. Never camera movement.
11. **Size.** Everything is for a 720 line window and scales with height; touch and mouse targets are at least 40 px; text is never under 12 px at 720.
12. **Words** are from one glossary (below), and US English.

### Glossary

| Say | Means | Don't say |
|---|---|---|
| **Play** | the front door to find and start something | Play online, Games, Join a world |
| **My worlds** | worlds kept on this computer (alone or hosted) | Worlds (for server worlds), Play alone, Host a world |
| **Worlds** (Discover tab, Lobby) | places others run | servers |
| **Games** | rounds with a start and an end | mini games (only in the Lobby's own signs) |
| **Workshop** | the player's own creations | Creations (as a menu name) |
| **Creations** | the things themselves (a creature, a block, a game) | |
| **This world** | what's in the world you're in (share, rules, creations here) | Creations in this world |
| **Make and collect** | the market's things to add | The market |
| **Social** | Everything about people: party, friends, requests, following, privacy and blocked (Ken, 2026-12-22) | Friends (as a menu line; it's now a tab inside) |
| **Family** | parent settings | Parents |

## 5. The screens

| Picture | Screen | Shape |
|---|---|---|
| `title-menu.png` | Title: Play, Continue, Make and collect, My worlds, Social, Workshop, Settings, Quit, and the Right now strip | open air list plus strip |
| `m-my-worlds.png` | My worlds (replaces Worlds(false), Worlds(true), Join): list, with a preview, Host and Change | open air list plus preview |
| `m-new-world.png` | New world and Change: pages World, Rules, Day and start, Creations, Settings file | sheet |
| `m-share-world.png` | Share this world: code, QR, who may join, Invite, Stop sharing | open air list plus card |
| `m-pause.png` | Pause: 8 lines | open air list |
| `m-this-world.png` | This world: share, creations here, friends' creations, enter a code, rules, Lobby | open air list |
| `m-confirm.png` | Leave this world, as the one dialog pattern | dialog |
| `m-settings.png` | Settings, You page (Controls, Picture and sound, Online, Family follow the same row types) | sheet |
| `m-family.png` | Family: what they can do, the PIN | sheet |
| `m-first-run.png` | First run: who's playing (then PIN, link, name, look) | open air list plus note |
| `m-code.png` | Discover › Search: Enter a code, Join by address, recent codes | sheet |
| `m-look.png` | Your look, in the mirror | open air list |
| `friends-screen.png`, `workshop-screen.png` | Social (Friends tab), Workshop | sheet |
| `discover-home.png`, `game-page.png`, `make-and-collect.png`, `thing-page.png` | Discover | sheet |
| `m-parts.png` | The parts: row types, tabs, tile, buttons, chips, dialog, toast, prompts | reference |

### Where every current screen goes

| Today's screens | Goes to |
|---|---|
| Title, FirstName, FirstLink, Age, Look and Maker when first | Title and the first run flow (`f-first-run.png`) |
| Worlds(false/true), NewWorld, Forget, PublishWorld | My worlds, New world, Change (pages), Share on the market |
| Join, Code, Servers, Portals, Games, GamePage | Discover: Search (codes, addresses), Worlds tab (servers and Lobby), Games tab, game page |
| Pause, Map, Waypoint, Shared, Chat, Goals | Pause and its lines; Map and Chat and Goals stay overlays in the world |
| ShareWorld, Invite, Friends, Friend, FriendsMade, FriendMade, ParentOk | Share this world, Social (Friends tab and one friend), Friends' creations (under This world and on a friend's page), parent dialog |
| Library, Inside, Tweak, Share, Suggest, Suggestions, Report, Unpublish, MyMade, AgentShare, Feedback | Workshop (rows and the focused row's menu), Report and Unpublish and AgentShare as the one dialog, Feedback under Settings › You when testing |
| Settings, Controls, Keys, Parents, About, Devices, Link | Settings pages (You, Controls, Picture and sound, Online, Family), About under You, Devices and market sign-in under You |
| Backpack, Chest, Find, Guide, Blocks, Sign, Panel | The in-world sheets: same sheet style and prompts, B closes to the world |
| Look, Maker | Your look (one line under You and in the first run) |

## 6. Flows

`f-first-run.png`, `f-play.png`, `f-worlds.png`, `f-pause.png`, `f-make.png`, `f-family.png`. Boxes are colored by shape (list, sheet, dialog, in the world, web).

## 7. How to build it

| Step | What | Notes |
|---|---|---|
| **U0 Foundations** | The back stack, one dialog component, the glossary applied to every string, the two unscaled panels scaled, `fits.rs` cases for each new screen | No look changes yet; makes everything else cheaper. |
| **U1 Title and Pause** | New title lines and Continue, My worlds, Social and Workshop entries, Pause cut to 8 lines with This world, the Right now strip (empty until the market data exists) | Small and visible. |
| **U2 Discover** | The Play tab and the game page from the discovery plan D1, and the Make and collect tab | Shares the tile and row parts. |
| **U3 Sheets** | Social and Workshop in the new layout, New world and Change check against the rules, Settings pages renamed and tidied | |
| **U4 Screenshot pass** | `tools/screenshot` gets a group for menus; a README of every screen, as the other games have | Also makes regressions visible. |

U0 and U1 can start before the market work. A visual review on a real GPU happens at the end of U1 and U3.

## 8. Decisions (Ken approved both, 2026-12-22)

1. Approve the glossary and the new title lines (Play, Continue, Make and collect, My worlds, Social, Workshop).
2. Approve one back stack and one dialog component as the first build step (U0).

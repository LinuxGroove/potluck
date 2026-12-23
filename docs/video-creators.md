# Video creators: helping people film and share Potluck

**Status: built (Ken's ask, December 2026, pull request 212).** Known limits: a ban on one server goes by the name it saw, blocked players aren't kept apart from someone incognito, and early access is given by hand. Ken asked for a way to encourage YouTubers and streamers to play and promote Potluck and the games people make in it, with an application that a staff member approves, and with approved creators able to play under a different name so nobody recognizes them.

"Video creators" here means people who film or stream. People who make games in Potluck are "makers".

## 1. Two parts

| Part | Who gets it | What it does |
|---|---|---|
| **Streamer mode** | Everyone, no asking | Hides private things on *your own* screen while you record |
| **Video creator program** | People a staff member approves | Incognito, links that count, early access, and a place to be seen |

They answer different problems. Streamer mode protects everyone from what a video shows. Incognito stops other players from knowing who they're playing with, so it needs trust.

## 2. Streamer mode

One switch in Settings, and in the pause menu for a quick change. While it's on:

* Other players show as "Player 1", "Player 2" and so on, on your screen only.
* Chat is hidden, or shows only your party's lines.
* World codes, friend codes, server addresses and pop-ups about friends and invites are covered.
* Sounds and music are still yours to set. **Copy music credits** gives the text to paste under a video, since some of the soundtrack's licenses ask for credit.

This matters most for children: a video made in a public game can show a child's name to thousands of strangers. The program requires streamer mode on published videos made with strangers.

## 3. Incognito

![Creator tools: play incognito, with the name others see and a check of what could give you away](market-discovery/creator-tools.png)

An approved creator turns on **Play incognito** and appears to everyone else as an ordinary player.

* **The name is made for them** from Potluck's own name list, already checked, never one that looks like a real player's, a maker's or staff. They can ask for a new one between games, up to three a day. A name is never given to someone else afterwards.
* **The look changes too.** A known look gives someone away faster than a name, so incognito starts with a different one, without their own tag or pieces they're known for.
* **Their real account goes quiet.** They appear offline to friends (the same rules as Privacy in [market-discovery.md](market-discovery.md), section 6). Followers and "Played with" see nothing linking the two.
* **Scores and progress stay apart.** Incognito scores don't go on public boards, and progress belongs to the made-up name. Otherwise a familiar score would tell.
* **A check before they join** lists what could still give them away. Their voice, a live stream and their way of playing are theirs to manage, and the page says so.

### What keeps other players safe

A hidden adult in a game with children is exactly what we should be careful about. So:

* **Hidden from players, never from staff.** The market records which account used which name and when. A report against the made-up name reaches staff with the real account attached, and each time staff look one up it's logged.
* **No private contact.** While incognito they can't send or receive private messages, ask anyone to be friends, or invite strangers to a party. Ordinary chat works, with the usual word list.
* **Blocks and bans still hold.** Someone who blocked the real account isn't matched with them, and a ban on our servers covers both names.
* **No pretending.** They can't claim to be staff or another real person, or use the name to break rules, dodge a ban or push a vote. Votes don't count while incognito.
* **It can be stopped at once.** Any staff member can turn it off, which returns them to the lobby under their own name.

### Where it works

**On LinuxGroove's own servers and in the Arcade only, to begin with.** Someone running their own server has a right to know who is on it, and their bans go by account name. Joining one asks first: "This server will see your own name." Later, a server's owner could choose to welcome approved creators who are incognito.

## 4. Applying

1. **Apply** on the website or from Settings: channel links, what they like to make, their age group, and whether they want incognito and why.
2. **Prove the channel is theirs.** The market gives a short code to put in the channel's description. Pretending to own a well-known channel is the likeliest trick.
3. **A staff member decides** in the console, seeing the channel, the account's age and any reports. Being in the program and having incognito are **two separate yeses**.
4. **An answer within a week**, with a reason if it's no. They can apply again after 30 days.
5. **It lasts 90 days at first**, then a year. Incognito ends by itself if it isn't used for 90 days.

![The staff page: one application, with program and incognito decided apart](market-discovery/creator-review.png)

**Who can apply**

* **Small channels are welcome.** Roblox's program asks for 100,000 followers, or 10,000 for streamers. Potluck is new, and someone with 300 viewers who loves it is worth more to us. We look for a few recent videos, a channel that suits all ages, and no recent trouble in the game. Bought followers are a no.
* **13 and older.** Anyone under 18 needs a parent to agree, and we write to the parent. For a child under 13, a parent applies and holds the account.

**What we ask in return**

* Say in the video that they get perks from Potluck. The US FTC expects this for free things as well as money: in the video itself, and repeated during a live stream.
* Honest opinions are fine. Nobody has to be positive, and we never ask to approve a video first.
* Don't show other players' names, and don't make a video that picks on someone.

## 5. What makes it worth their while

* **Early access** to new games and updates, on a test server.
* **Their own link**, such as `potluck.linuxgroove.com/v/NAME`, that opens Potluck or one game's page. They see how many people came and played, as totals and never as names.
* **Room to film:** a private copy of a game for them and their viewers, and camera tools (hide the HUD, a free camera, a slow fly-through) where the game allows it.
* **Being seen:** approved videos on a game's web page. Links to video sites aren't shown to players under 13.
* **A badge and a look** on their real account, if they want them.
* **A person to write to.**

**Promoting other people's games.** This is where makers gain most. Each week the program page suggests a few games worth filming, leaning toward new and overlooked ones. A maker can mark a game **Happy to be filmed**, with a few pictures and a line about it, and sees when a video brought players.

**Players from a creator's link count as players, but not extra toward Trending.** A burst from one link is held to a share of the score, so a big channel can introduce a game without buying it the top spot.

**Money comes later.** Perks only for now. A share of what their link brings in could follow with creator earnings, adults only, after the same legal review.

## 6. How it would be built

Read in the code on 2026-12-22 (main 73eb8e8), not changed:

* **Names come from the market's signed pass** (`servers.rs`, `Pass`), and the server shows the name in it. So incognito can be a pass signed with the made-up name and handle. The game server never learns the real one, and no message changes. Moving between our worlds carries the same name on, since tickets copy the name and handle.
* **Approval fits the groups and rights the market has** (`groups.rs`): two new rights, `video_creator` and `incognito`, with end dates, which rights don't have today.
* **New in the market:** applications, made-up names with who used them and when, link counts, and a console page. Record of who used a name is kept for a year for reports, then deleted.
* **Traps to handle:** the game also sends the player's own name when it says hello, so it must send the made-up one there too. A player's own tag is backed by a pass with their real handle, so the game must not send it while incognito. XP is kept by player name, so it starts apart by itself. Our servers' own ban lists go by handle, so bans must be checked in the market before it signs a pass.
* **Every page works with a controller.** Applying needs typing, so the game shows a code to finish it on a phone.

## 7. Order

| Step | What | When |
|---|---|---|
| **V1** | Streamer mode, for everyone | With the menu work. Small, and useful from day one |
| **V2** | Applications, the staff page, incognito, creator links | After D1, when there's a Discover page worth sending people to |
| **V3** | Videos on game pages, Happy to be filmed, weekly suggestions, camera tools | With D5, makers' numbers |
| Later | Earnings from links | With the money steps |

Until V2, staff can still welcome creators by hand, with a second account under another name, with a staff note of whose it is. That needs no code, and it would show what creators really ask for.

## 8. How we'll know it worked

* Videos made in a month, and how many players came from them and were still playing a week later.
* How many different makers' games were filmed, not only the official ones.
* No incognito creator recognized because of something the game showed, and every report against one answered within a day.

## Sources

* [Hypixel: nicknames](https://support.hypixel.net/hc/en-us/articles/360019603340-Nicknames): made-up names, logged, known to staff and to reports.
* [Epic: stream snipers](https://www.epicgames.com/help/c-34254770/c-33726977/a20559518): hiding your own name and others' names are separate settings.
* [Roblox: Video Stars](https://en.help.roblox.com/hc/articles/360026092011): entry numbers, perks, disclosure.
* [The Hive: partner questions](https://support.playhive.com/partner-program-faq/): case by case, with a check of past punishments.
* [FTC: Disclosures 101](https://ftc.gov/business-guidance/resources/disclosures-101-social-media-influencers/).

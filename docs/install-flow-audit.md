# Getting a game and joining a server (from the Luanti review)

Luanti's pitch is that games download inside the client and servers send what a player needs. This checks Potluck against that, from the code on `main` on 2026-12-27. Nothing was played; the game was only read.

## What already works

- **A game's page has the buttons.** Play (on LinuxGroove's servers, the Arcade, or a players' server), Host for friends, and Play alone (`discover.rs`, the `"round"` page). For a market game with a code, Host and Play alone are `Act::GetGame`: it loads the newest version from the market and then plays, with no restart.
- **Joining a server fetches what it runs.** Creations a server pins are fetched into the data folder (`Ctx::load`, `fetch_uses`), and worlds shared from the market fetch their creations when played (see "Worlds and games on the market" in `CLAUDE.md`).
- **Nothing is run before the player picks it**, and every file is checked by signature and hash.
- **Other ways to get the game** are on the Get page: the Snap Store when published, the Windows and macOS builds from each release or the newest workflow run, and building from source.

## Gaps

1. **Progress while getting something.** `Act::GetGame` sets the status line to "Getting it..." and nothing else. A large world or a game with many creations looks stuck. A count or bar ("3 of 8 creations") would match what Luanti shows when a server sends its resources. This is a game change (UI only, no `PROTOCOL` bump) and needs a play test on a slow connection.
2. **One word for the button.** Games say Play, Play alone and Host for friends; the market's web page says "Open in Potluck" once `deep_links` is on. They agree today, but keep them so when either changes.
3. **Where non-store downloads live.** Once releases exist, link the zips and the APK from the Get page next to the Snap Store, so a store problem (Luanti's Android app was pulled from Google Play for a month in 2026) never leaves a player with no way in. The page does this for zips already, and the APK is not linked yet.

## Not changed

No code. Gap 1 is the only one worth a game change, and it is small.

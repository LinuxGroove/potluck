# Tutorial 6: Your own world

**You'll end up with:** **Hearth Hollow**, a world of your own. It starts in a snowy land, it's always evening, your Honey sandwich and Pocket cat run in it, and friends can join it from your computer, or load a copy of it from the market.
**Time:** about 30 minutes.
**You need:** [Tutorial 2](02-first-creation.md) and [Tutorial 3](03-first-creature.md) done, so you have something of your own to put in a world. To share it you need to be online.

A world isn't code. It's a set of choices (the land, the rules, the time of day, which creations run) that the game keeps in a text file. You can make the choices on screens, or in the file with your editor. This tutorial does both.

## Step 1: Make the world

1. On the title screen choose **Play alone**, then **A new world** (if this is your very first world, choose **Choose everything about a new world** instead).
2. **You should see** the new-world screen with pages along the top: **World**, **Rules**, **Day and start**, **Creations**, **Settings file**. (Switch pages with Tab, the pad's LB and RB, or a click.)
3. On **World**, type the name `Hearth Hollow`. Leave the seed empty for a land of its own, or type any words: the same words always make the same land. Set **Game mode** to **Creative** and **Danger** to **Peaceful**.
4. On **Rules**, turn **Collaborative mode** **Off**. (On means friends who join can bring their own creations. Off, only you decide what runs.)
5. On **Day and start**, set **The day goes by** to **Off**, **Start at** to **Sunset**, and **Begin in** to **Snowfields**.
6. On **Creations**, turn **Honey Sandwich** and **Pocket cat** **On**.

Don't make it yet. First, the same thing in a file.

## Step 2: The settings file

Every setting is written in one file, with a comment on each line saying what it does. On the last page, **Settings file**, choose **Write it and open it**. **You should see** your editor open a file named `world.toml`.

It looks like this, once you've made those choices (the comments are in your copy, left out here):

```toml
name = "Hearth Hollow"
seed = "hearth"

[game]
mode = "creative"
locked = false
difficulty = "peaceful"
cheats = false
keep_inventory = false
starting_kit = []

[rules]
fire_spreads = true
mob_griefing = true
pvp = false
guests_bring = false

[time]
cycle = false
start = "sunset"

[start]
biome = "snowfield"

[creations]
enable = ["honey-sandwich", "pocket-cat"]
disable = []
```

Change something in the file, say `seed = "hearth"` to `seed = "fireside"`, save it, go back to the game and choose **Read it again**. **You should see** the world's page show the new seed. If a line is wrong, the game says which line and what's wrong, and doesn't make the world until it's fixed.

> **Why a file?** It's easy to copy, keep in git, or share. And a coding helper can read it and change it for you.

## Step 3: Make it, and look around

Choose **Make the world**. **You should see**: you stand in snow at sunset, and it stays sunset. Open **Blocks** (E, or the pad's Y), **From creations**, and your Honey sandwich is there. A few Pocket cats wander near.

> **On a pad:** open Blocks with Y, move through pages with LB and RB.

Hearth Hollow is saved as you play, and shows in **Your worlds** with how long ago you played it.

## Step 4: Play it with friends, from your computer

1. Press Esc, then choose **Share this world**.
2. Choose **Share it**. **You should see** a big code like `K7F-Q2M` and a square code to scan with a phone.
3. **Who can join** is **Your friends** or **Anyone with the code**. Pick one.
4. Your friend chooses **Join a world** and types the code, or you choose **Invite a friend** and pick their name.

The world is played on your computer. When you quit the game, it stops being shared. **Stop sharing** ends it sooner, and **New code** makes a new code and the old one stops working.

## Step 5: Put it on the market

Whoever loads a world gets it as it is now, with the creations running in it. Those have to be on the market first, so each one has a code that loads it.

1. Share **Honey Sandwich** and **Pocket cat** if you haven't (Tutorial 2, last step).
2. On the title screen choose **Play alone**, then **Change or delete a world**, then **Hearth Hollow**.
3. On the **World** page choose **Share it on the market**.
4. **You should see** a **Share Hearth Hollow** page. **Who finds it** is **Everyone on the market** or **Only who has its code**.
5. Choose **Share it as a world** (it keeps what players change) or **Share it as a game** (it starts fresh every time, and only its boards are kept).
6. **You should see** a code like `N8GT-3WFA`, and the line "Shared as ..." under it. Sharing again makes a new version of the same code.

A friend loads it with **Enter a code**, or finds it on **The market**. They get their own copy as a new world, and the game fetches your creations for it.

## You did it!

You made a world with its own land, rules, time of day and creations, kept its settings in a file, shared it live with friends, and put it on the market. Things to try next: start in a different land, turn on **Collaborative mode** and let a friend bring a creation, or make a game out of your world with **Share it as a game**.

## Troubleshooting

> **"Share it on the market" isn't there.** A parent can turn market sharing off under **Settings**, **Family**.
>
> **It says the creations have to be shared first.** Share each creation the world runs, then try again.
>
> **My changes to the file didn't stick.** The game reads the file again when you play the world or choose **Read it again**. A world that already has blocks keeps its seed.
>
> **Only "Your friends" is offered.** Younger players share worlds with friends only, and so do worlds hosted by younger players.
>
> **My friend can't join.** The world is played on your computer: it has to be running, and you need to be online. Check the code and **Who can join**.

## Next

You've made every kind of creation. The next tutorials do it all again from scratch in your own editor, without a coding helper.

# Tutorial 6: Your own world

**You'll end up with:** **Hearth Hollow**, a world made from its settings file, shared live and put on the market.
**Time:** about 20 minutes.
**You need:** [Tutorial 3](03-first-creature.md) (and its two creations, Honey Sandwich and Pocket Cat).

A world is data: the game keeps each of your worlds in its own folder with a `world.toml`.

## Make the file

1. Title screen: **Play alone**, **A new world** (or **Choose everything about a new world**), page **Settings file**, **Write it and open it**.
2. Replace what's there with this, or change the lines you care about (the game's copy has a comment on each):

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

3. Save, choose **Read it again**, then **Make the world**.

**You should see:** snow, a sunset that stays, and cats. A mistake is reported with its line, and the world isn't made until it's fixed. A world that already has blocks keeps its seed. `[creations]` lists creations by id (the folder name).

## Share and publish

- **Live, from your computer:** pause, **Share this world**, **Share it**. Friends use **Join a world**.
- **On the market:** share each creation the world runs first. Then **Play alone**, **Change or delete a world**, Hearth Hollow, **Share it on the market**, and **Share it as a world** or **as a game**.

## Troubleshooting

> **My edit didn't apply.** The file is read when you play the world, or with **Read it again**. Settings you change in the game are written back to it, without your comments.

## Next

[The creation API](https://linuxgroove.github.io/potluck/make/api.html) is the whole reference.

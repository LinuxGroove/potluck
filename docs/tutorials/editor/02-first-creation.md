# Tutorial 2: An item

**You'll end up with:** a **Honey sandwich**: a food item with its own picture and recipe, and two tests.
**Time:** about 20 minutes.
**You need:** [Tutorial 1](01-setup.md).

An item needs no code. It's all data in `potluck.toml`. Make a folder `honey-sandwich` (the folder name is the creation's id) with three files.

## potluck.toml

```toml title=honey-sandwich/potluck.toml
name = "Honey Sandwich"
by = "You"
kind = "item"
about = "A sticky, sweet sandwich. Make it at the Workbench from bread and honey, and eat it when you're hungry."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.27"

[items.honey_sandwich]
name = "Honey sandwich"
kind = "food"
food = 9
says = "You ate a honey sandwich. So sticky, so good!"
recipe = { Bread = 1, Honey = 1 }
makes = 2
colors = { b = "#c98a3c", c = "#e8c27a", h = "#f2b51d", d = "#8a5a22" }
picture = """
................
................
................
....dddddddd....
...dbbbbbbbbd...
..dbbccccccbbd..
..dbcccccccbbd..
..dhhhhhhhhhhd..
..dhhhhhhhhhhd..
..dbcccccccbbd..
..dbbccccccbbd..
...dbbbbbbbbd...
....dddddddd....
................
................
................
"""
```

`[needs]` lists the modules used and the oldest version that works; `world = "0.27"` is the version this one asks for. `[items.KEY]` adds one item. `kind` is `material`, `food`, `tool`, `weapon` or `armor`, and each kind has its own extra fields (`food` and `says` here). `picture` is 16 rows of 16 letters; `colors` names each letter; `.` is see-through. See **Items of its own** on [the API page](https://linuxgroove.github.io/potluck/make/api.html).

## main.luau

```luau title=honey-sandwich/main.luau
-- Honey Sandwich has no code to run: its item, with its picture,
-- its recipe and how much it fills, is all in potluck.toml.
```

## Run it

Open **Creations**, pick Honey Sandwich and **Bring in** (F). Open **Blocks** (E), go to **From creations** and choose the sandwich. In survival, one Bread and one Honey in the crafting grid make two.

## test.luau

```luau title=honey-sandwich/test.luau
--!strict
local test = require("@potluck/test@0.8")
local world = require("@potluck/world@0.27")

test.case("the honey sandwich is an item that fills you up", function()
	local item = world.item("Honey sandwich")
	test.check(item ~= nil, "the game should know a Honey sandwich")
	test.same(item.kind, "food", "kind")
	test.same(item.food, 9, "how much it fills")
end)

test.case("it can go in your pockets", function()
	local p = test.player("Ada", { survival = true })
	test.same(world.give(p, "Honey sandwich", 3), 3, "how many were given")
	test.same(world.has(p, "Honey sandwich"), 3, "how many Ada has")
end)
```

`test.case` runs in a fresh copy of the world with only your creation. `world.item(name)` reads an item back, and `test.player` makes a player.

```bash
target/release/potluck-server --typecheck=/path/to/creations/honey-sandwich
target/release/potluck-server --test=/path/to/creations/honey-sandwich
```

**You should see:** `2 of 2 cases passed`.

## Publish it

Check it with `target/release/potluck-share check /path/to/creations/honey-sandwich` (from source), then in the game: **Creations in this world**, Honey Sandwich, **Look inside**, **Share**, then **Share by code only** or **Share to Everyone**. Sharing again later makes a new version.

## Troubleshooting

> **`potluck.toml: …` and a line number.** Fix that line; common causes are a missing quote or a picture row that isn't 16 letters.

## Next

[Tutorial 3: A creature](03-first-creature.md).

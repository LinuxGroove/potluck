# Tutorial 2: Your first creation

**You'll end up with:** a brand new item, the **Honey sandwich**, that you made yourself. It has its own picture, fills you up when you eat it, is made at the workbench from bread and honey, has tests, and can be shared on the market.
**Time:** about 30 minutes.
**You need:** [Tutorial 1](01-setup.md) done (you know where your creations folder is), and a text editor. A coding helper is optional.

A creation is a folder with two kinds of file. `potluck.toml` says what it is. Luau files (like `main.luau`) hold code. An item doesn't need any code at all, because its picture, its recipe and how much it fills are all written in `potluck.toml`. That makes it the perfect first creation.

## Step 1: Make the folder

Open a terminal in your creations folder (Tutorial 1, Step 3) and make a folder for your creation:

```bash
mkdir honey-sandwich
cd honey-sandwich
```

The folder's name is the creation's **id**. Use lowercase letters, digits and dashes.

**You should see:** an empty folder called `honey-sandwich`.

## Step 2: Say what it is

Make a file called `potluck.toml` in that folder with your editor and put this in it. (Replace `You` with your name if you like.)

```toml title=honey-sandwich/potluck.toml
name = "Honey Sandwich"
by = "You"
kind = "item"
about = "A sticky, sweet sandwich."
main = "main.luau"
version = 1
license = "CC-BY-4.0"

[needs]
world = "0.27"
```

What each line says:

| Line | What it means |
|---|---|
| `name` | What it's called in the game |
| `by` | Who made it |
| `kind` | `item`: a creation that adds things to carry. (Others you'll meet: `creature`, `vehicle`, `game`) |
| `main` | The code file to run |
| `[needs]` | Which parts of the game's API it uses, and the oldest version it works with. `world = "0.27"` is the module that makes items |
| `license` | How others may reuse it. `CC-BY-4.0` is what the game's own creations use |

Every creation needs a `main` file, even if it has nothing to do. Make `main.luau`:

```luau title=honey-sandwich/main.luau
-- Honey Sandwich has no code to run: its item, with its picture,
-- its recipe and how much it fills, is all in potluck.toml.
```

**You should see:** two files in the folder: `potluck.toml` and `main.luau`.

## Step 3: Let the game find it

The game finds new creation folders whenever you open **Creations**, so there's no need to restart. (With a coding helper and the dev bridge on, you can also ask it *"reload honey-sandwich"*, and it uses the bridge's `reload` tool.)

Now press **Esc** (Start on a pad) and choose **Creations in this world**. **You should see:** a card called **Honey Sandwich**, marked *Item, by You*, with a purple **H** for a picture. Choose it and look at the right side: it shows your `about` line.

![The Creations screen, with a Honey Sandwich card first in the list](img/item-creations-card.jpg)

If the card isn't marked **In this world**, press **F** (X on a pad) on it to **Bring in** your creation, so it runs in this world.

> **Controller notes:** the pause menu is Start. Move with the D-pad or left stick, choose with A, go back with B.

## Step 4: Give it a picture and make it food

An item's picture is a grid of letters: sixteen letters across, sixteen rows down. Each letter stands for a color, and a `.` is see-through. Replace the whole of `potluck.toml` with this:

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

Look at the new part, `[items.honey_sandwich]`:

| Line | What it means |
|---|---|
| `[items.honey_sandwich]` | An item whose key is `honey_sandwich` (lowercase letters, digits and `_`) |
| `name` | What players see. It can't be the name of a block or item the game already has |
| `kind = "food"` | Eating it fills your belly. Other kinds are `material`, `tool`, `weapon` and `armor` |
| `food = 9` | How much it fills, from 1 to 20 |
| `says` | The line you see when you eat it |
| `recipe` | What the Workbench needs to make it: one Bread and one Honey. `makes = 2` means you get two sandwiches |
| `colors` | Each letter in the picture and the color it means (`#rrggbb`) |
| `picture` | The 16 by 16 icon. Squint at it: that's a sandwich |

Save the file.

**You should see:** a message at the top of the game, *Honey Sandwich reloaded*. That's hot reload: the game notices you saved, and applies it in about a second. If you made a mistake, the game says which line, and the last good version keeps running.

## Step 5: Find it and hold it

1. Press **E** (Y on a pad) for every block and item.
2. Press **Tab** until you're on the **From creations** page.
3. Type `honey` in the **Search** box. (The box looks for part of a name.)
4. Choose the sandwich with **Enter** (A).

**You should see:** your sandwich in your hand and in the hotbar.

### Make it at the Workbench

In survival, you make it by hand. Put one Bread and one Honey in any two squares of the crafting grid (in your backpack's 2 by 2 grid, or on a Workbench's 3 by 3) and your sandwiches appear in the result square. Eat one by holding it and pressing Interact (**F**, or X on a pad) while you're hungry: you'll see the line from `says`.

The **Item guide** (the button on the backpack and Workbench screens) lists your sandwich and its recipe too.

## Step 6: Give it tests

A test checks your creation still does what it should, every time you change it. Make `test.luau`:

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

Each `test.case` plays in a world of its own, with a made-up player named Ada, so nothing you try there reaches your real world. Run the tests:

- **With your helper:** ask *"Run the tests for honey-sandwich."* (the bridge's `test` tool)
- **From source:** in the `potluck` folder, `target/release/potluck-server --test=/path/to/creations/honey-sandwich`

**You should see:**

```
Honey Sandwich: 2 of 2 cases passed
  pass  the honey sandwich is an item that fills you up (0.0 s of play)
  pass  it can go in your pockets (0.0 s of play)
```

### Break it on purpose

Change `food = 9` to `food = 8`, save, and run the tests again. **You should see** `1 of 2 cases passed` and the line `test.luau:9: how much it fills: got 8, wanted 9`. That's a test doing its job. Change it back to 9.

## Step 7: Check the code

The **type checker** reads your files and tells you what it's sure is wrong: a misspelled name, text where a number goes. Look inside shows what it found, and your helper's `check` tool (or `target/release/potluck-server --typecheck=/path/to/honey-sandwich`) runs it too.

**You should see:** `Honey Sandwich: nothing the type checker is sure is wrong`.

## Step 8: Put it on the market

The market is where creations are shared, so friends can load them and anyone can remix them. Before you share, run the market's own checks on your folder. If you built Potluck from source:

```bash
target/release/potluck-share check /path/to/creations/honey-sandwich
```

**You should see** lines that start with `pass`, like `pass  Items: makes 1 item of its own` and `pass  Code: every file compiles`. A `warn` about the word list is normal on your own computer: the real market has a person check words.

Now share it, from the game:

1. Press **Esc**, choose **Creations in this world**, pick Honey Sandwich, then **Look inside** (Enter, or **L** while you're aiming at one of its creatures).
2. Choose **Share**.
3. Choose **Share by code only**. The game may first ask who's playing, so it can keep younger players safe.

**You should see:** a big code, like `K7FQ-2M9X`. Give it to a friend. They choose **Enter a code** on the title screen, type it, and your sandwich is in their world too.

To show it to **Everyone** on the market, choose **Share to Everyone**. A moderator looks at it first, and then it's listed. (Players under 13 share by code only.)

**With a coding helper:** ask it *"Share honey-sandwich by code."* It uses the bridge's `publish` tool, and the game always asks you first, naming the creation and who can see it. Nothing is shared unless you say yes.

![The game asking: Your coding helper asks to share Honey Sandwich on the market as you. Share by code, or Not now](img/item-helper-asks-to-share.jpg)

**A picture for its card:** put a `cover.png` (up to 960 by 540) in the folder, and it goes with the creation as the picture on its market card. With your helper, the bridge's `screenshot` tool can take one for you.

When you change your creation later, **Share a new version** makes version 2 and everyone who loads the code gets it.

## You did it!

You made an item from scratch: a folder, two files, a picture drawn in letters, a recipe, tests, and a market code. Next time you want one more food, copy the `[items.…]` table, give it a new key, a new name and a new picture. (An item creation can hold up to 32 of them.)

## Troubleshooting

> **My creation isn't in the Creations list.** The game finds new folders when you open **Creations**. Open it again (or use the helper's `reload`). If you're on an older version of Potluck, quit and start it again. Check that the folder is in the creations folder from Tutorial 1 and has a `potluck.toml` directly inside it.
>
> **The game says `potluck.toml: …` with a line number.** That's the file telling you where it got confused. Common ones: a missing `"` quote, a `=` left out, or the picture's `"""` lines not matching.
>
> **My picture looks wrong or the game complains about it.** Every row must be exactly 16 letters, there must be 16 rows, and every letter must be one of the ones in `colors` (or `.`).
>
> **"Honey sandwich" isn't on the From creations page.** The creation has to be brought in (Esc, **Creations in this world**, then **F**), and the toast *Honey Sandwich reloaded* should have appeared after you saved.
>
> **The name is refused.** An item's name can't be one of the game's own blocks or items. (`Honey` is taken; `Honey sandwich` isn't.)
>
> **Tests say "the game should know a Honey sandwich".** The `[items.honey_sandwich]` table is missing or has a mistake. Run the type checker and look at the log (Look inside shows it).
>
> **Sharing is grayed out or says a parent turned sharing off.** A grown-up can turn it back on in **Settings**, then **Family**.

## Next

[Tutorial 3: Your first creature](03-first-creature.md) makes something that walks, follows food and answers when you pat it.

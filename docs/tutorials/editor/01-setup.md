# Tutorial 1: Set up your editor

**You'll end up with:** Potluck running, your creations folder open in VS Code, and a way to see your changes, errors and test results.
**Time:** about 20 minutes.
**You need:** a computer that runs Potluck, and any text editor. This page uses [VS Code](https://code.visualstudio.com).

## Step 1: Install and start Potluck

Follow steps 1 to 3 of [the setup tutorial](../01-setup.md): install the game, start it, make a creative world and find your creations folder.

**You should see:** you're standing in your world.

## Step 2: Open the folder in your editor

With the snap:

```bash
mkdir -p ~/snap/potluck/common/creations
code ~/snap/potluck/common/creations
```

From source the folder is `~/.local/share/potluck/creations`.

Two VS Code extensions help: **Luau Language Server** (`JohnnyMorganz.luau-lsp`) colors and formats Luau, and **Even Better TOML** (`tamasfe.even-better-toml`) does the same for `potluck.toml`. The editor doesn't know Potluck's modules by itself, so don't rely on its completions or warnings about `@potluck/...`. The game's own type checker (Step 4) does know them.

## Step 3: Get the reference into your folder

In the game choose **Creations**, pick **Hedgehog**, and **Remix**.

**You should see:** a new folder in your editor with these files:

| File | What it is |
|---|---|
| `potluck.toml` | What the creation is and what it needs |
| `AGENTS.md` | The whole API, function by function. The same text as [the API page](https://linuxgroove.github.io/potluck/make/api.html) |
| `types/potluck.d.luau` | Every function's types. The quickest way to see a function's arguments |

Press Ctrl+Shift+F (Cmd+Shift+F on a Mac) to search them: searching `creature:say` or `ui.show` is the fastest way to learn a call.

## Step 4: The loop you'll use

1. **Save a file.** A creation that's running in your world reloads within a second. A new folder is found when you open **Creations**; bring it in with **F** to run it.
2. **Look at the game.** A message says it reloaded, or names the file and line that's wrong. The last good version keeps running.
3. **Look inside.** Aim at one of its creatures and press **L**, or open **Creations in this world** and pick it. It shows what `print` wrote, the last error, and under **The type checker spotted**, mistakes such as a misspelled function.

Try it: in your Hedgehog copy's `potluck.toml`, change the `about` line and save.

## Step 5: Tests from a terminal

A creation's tests are in `test.luau`. Without a coding helper, running them from a terminal needs Potluck built from source:

```bash
cargo build --release --bin potluck-server --bin potluck-share
target/release/potluck-server --typecheck=/path/to/your/creation
target/release/potluck-server --test=/path/to/your/creation
```

With only the snap, you can do everything in these tutorials except run tests: try the creation in your world instead.

## Troubleshooting

> **Nothing reloads when I save.** The creation has to be running: pick it in **Creations in this world** and **Bring in** (F).
>
> **My editor underlines `require("@potluck/world")`.** That's the editor, not the game. Trust the message in the game and **Look inside**.

## Next

[Tutorial 2: An item](02-first-creation.md).

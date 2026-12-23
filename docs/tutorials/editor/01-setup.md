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

Two VS Code extensions help: **Luau Language Server** (`JohnnyMorganz.luau-lsp`) for completion, hovering over a call to see what it takes, and catching typos, and **Even Better TOML** (`tamasfe.even-better-toml`) for `potluck.toml`.

The game sets your creations folder up for the first one. It writes these beside your creations when it starts, and when you remix:

| File | What it's for |
|---|---|
| `.potluck/` | One small file for each module and version, so `require("@potluck/world@0.25")` completes. The game keeps these up to date |
| `.luaurc` | Says where `@potluck` is. Yours to change |
| `.vscode/settings.json` | Tells the extension this isn't a Roblox project. Yours to change |

Open the whole creations folder, not one creation inside it. To check it works, finish Step 3, open the Hedgehog copy's folder in the file list, and in any `.luau` file type `local world = require("@potluck/world")` and then `world.` on the next line: a list of functions appears.

> **Red underlines in a remixed creation?** The base creations start with `--!strict`, and the editor's strict mode complains about much that runs perfectly well. Change that first line to `--!nonstrict` in your copy. The game's checker behaves the same either way.

## Step 3: Get the reference into your folder

In the game choose **Creations**, pick **Hedgehog**, and **Remix**.

**You should see:** a new folder in your editor with these files:

| File | What it is |
|---|---|
| `potluck.toml` | What the creation is and what it needs |
| `AGENTS.md` | What a creation is, the rules, and links to the guide's pages in `.potluck/guide`, beside your creations. All of it in one place is [the API page](https://linuxgroove.github.io/potluck/make/api.html) |
| `types/potluck.d.luau` | Every function's types. The quickest way to see a function's arguments |

Press Ctrl+Shift+F (Cmd+Shift+F on a Mac) to search them: searching `creature:say` or `ui.show` is the fastest way to learn a call.

## Step 4: The loop you'll use

1. **Save a file.** A creation that's running in your world reloads within a second. A new folder is found when you open **Creations**; bring it in with **F** to run it.
2. **Look at the game.** A message says it reloaded, or names the file and line that's wrong. The last good version keeps running.
3. **Look inside.** Aim at one of its creatures and press **L**, or open **Creations in this world** and pick it. It shows what `print` wrote, the last error, and under **The type checker spotted**, mistakes such as a misspelled function.

Try it: in your Hedgehog copy's `potluck.toml`, change the `about` line and save.

## Step 5: Tests from a terminal

A creation's tests are in `test.luau`. The game runs them, and the type checker, with no window:

```bash
potluck --typecheck=hedgehog
potluck --test=hedgehog
```

Each takes a creation's folder name, a folder, or `all`. With the snap, use the folder's name: the snap can't read folders outside its own. Built from source, the command is `target/release/potluck`.

**You should see:** `nothing the type checker is sure is wrong`, then `3 of 3 cases passed` (your remix has its own name in front). If the game opens a window instead, your Potluck is older than these commands: update it.

## Troubleshooting

> **Nothing reloads when I save.** The creation has to be running: pick it in **Creations in this world** and **Bring in** (F).
>
> **No completions.** Start the game once so it writes `.potluck/`, open the creations folder itself in VS Code, and run **Developer: Reload Window**. If your Potluck is older than this feature, update it.
>
> **The editor and the game disagree.** Trust the message in the game and **Look inside**.

## Next

[Tutorial 2: An item](02-first-creation.md).

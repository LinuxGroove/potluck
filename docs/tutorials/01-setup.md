# Tutorial 1: Set up your workshop

**You'll end up with:** Potluck running, a creations folder you can find, and a coding helper (like Claude Code) that can see inside your game.
**Time:** about 20 minutes, most of it waiting for downloads.
**You need:** a Linux, Windows or macOS computer, and a text editor. A coding helper is optional: everything in this series can be done by hand too.

Every creation in Potluck is a folder of plain text. In these tutorials you'll make several: an item, a creature, a vehicle, a mini game and a whole world. This first tutorial just sets up the workshop.

## Step 1: Get Potluck

Pick one.

**Linux, the easy way (a snap):**

```bash
sudo snap install potluck
```

**From source** (Linux; you need Rust 1.97 or newer). The first build takes a while, so go and get a snack:

```bash
sudo apt install pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
git clone https://github.com/LinuxGroove/potluck
cd potluck
cargo build --release --bin potluck --bin potluck-server
```

Windows and macOS builds are on the [Get Potluck page](https://linuxgroove.github.io/potluck/get.html) when they're out.

**You should see:** the snap says `potluck ... installed`, or the build ends with `Finished release`.

## Step 2: Start a creative world

1. Start Potluck. With the snap, type `potluck` or pick **Potluck** from your apps. From source, run `target/release/potluck`.
2. On the title screen, choose **Play alone**.
3. Choose **A new creative world**. (If you already have worlds, choose **A new world** instead and pick creative on its first page.) Creative gives you every block and lets you fly with a double jump, so it's the easiest place to try things out.

The very first time you start the game it asks how you'd like to look. Pick any look you like: you can change it later.

**You should see:** a sunny island with a stone wall that says Potluck.

> **On a controller:** move with the left stick, pick menu lines with the D-pad and A, and go back with B.

## Step 3: Find your creations folder

Your own creations live in the `creations` folder inside Potluck's data folder. Which one depends on how you got the game:

| How you got it | Your creations folder |
|---|---|
| The snap | `~/snap/potluck/common/creations` |
| From source | `~/.local/share/potluck/creations` |

Open a terminal and go there. If the folder doesn't exist yet, make it:

```bash
mkdir -p ~/snap/potluck/common/creations
cd ~/snap/potluck/common/creations
```

(From source, use `~/.local/share/potluck/creations` instead.)

You can also ask the game: **Settings**, **About Potluck** says where its log folder is, and that's right beside `creations`.

**You should see:** your terminal in the creations folder. It may be empty, or hold creations you've already remixed.

## Step 4: Turn on the dev bridge

The dev bridge lets a coding helper on **your own computer** look at your game: read what's running, reload your creations, take screenshots and run tests. It answers only programs on your computer, and it's off until you turn it on.

1. Press **Esc** (Start on a pad) to pause, then choose **Settings**.
2. Press **Tab** (or LB and RB on a pad) until you're on the **Online** page.
3. Turn on **Dev bridge for coding helpers on this computer**.

![Settings, Online page, with Dev bridge for coding helpers on this computer at the bottom](img/setup-bridge-setting.jpg)

You can also start the game with the bridge already on: `potluck --bridge` (or `target/release/potluck --bridge` from source).

**You should see:** the switch turned on. Check from your terminal that the bridge answers:

```bash
curl -s -X POST http://127.0.0.1:47130/mcp -H 'content-type: application/json' -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | head -c 200
```

You'll get a line of text starting with `{"id":1,"jsonrpc":"2.0","result":{"tools":[`. That's the bridge listing its tools.

## Step 5: Connect your coding helper

The bridge is an **MCP server** at `http://127.0.0.1:47130/mcp`. Any coding helper that can talk to an MCP server over HTTP can use it. In your creations folder, add it once.

**Claude Code** (install it from [code.claude.com](https://code.claude.com) if you haven't):

```bash
claude mcp add --transport http potluck http://127.0.0.1:47130/mcp
claude mcp list
```

**You should see:** a line like `potluck: http://127.0.0.1:47130/mcp (HTTP) - ✔ Connected` (the game has to be running, with the bridge on).

Other helpers work the same way, with their own add command:

| Helper | Command |
|---|---|
| Lumo Code | `lumo mcp add potluck http://127.0.0.1:47130/mcp` |
| Codex | `codex mcp add potluck --url http://127.0.0.1:47130/mcp` |
| Antigravity | `agy mcp add potluck http://127.0.0.1:47130/mcp` |
| Pi | `pi mcp add`, then give it the name `potluck` and that address, and type `/reload` |
| OpenCode | add the address to the `mcp` section of `opencode.json` (see [Make with a coding helper](https://linuxgroove.github.io/potluck/make/index.html#set-up)) |

Each one has a way to check the connection (`lumo mcp`, `codex mcp list`, `agy mcp list`, `opencode mcp list`). The [Make page](https://linuxgroove.github.io/potluck/make/index.html#set-up) has every helper's setup in full, with the files to edit by hand.

> **Using Claude Code and the project's `.mcp.json`?** A server added that way waits for you to approve it the first time you start `claude`. Say yes when it asks.

## Step 6: Say hello through the helper

Start your helper in your creations folder (for Claude Code: `claude`) and ask:

> Using the potluck tools, list the creations in my game and tell me which ones are mine.

The helper calls the bridge's `creations` tool. **You should see:** it names creations like Alpacas, Bees and Boats (they're the game's own, made by Potluck), and tells you which folders are yours.

Then ask it to read the guide:

> Read the potluck guide, so you know how creations work.

The `guide` tool hands over the start of the API's guide and the list of its pages (hud, stage, games, creatures and so on), then any page your helper asks for, or a whole small game to read. A helper that has read them won't guess at the API. Your helper may also list Potluck's ready-made requests: make a mini game, give my game its own look, find out why it's slow, get it ready to share.

> **No helper?** No problem. Every step in the next tutorials works with just a text editor. The helper only saves typing.

## Step 7: Check your tools

Two checks that every later tutorial uses: the **type checker** (it catches typos in your code) and a creation's own **tests**. You can run them two ways.

**Through your helper** (works with the snap too). Ask it:

> Use the potluck check and test tools on the hedgehog creation.

**In a terminal.** The game itself runs both, with no window:

```bash
potluck --typecheck=hedgehog
potluck --test=hedgehog
```

Built from source, the command is `target/release/potluck`. If the game opens a window instead, your Potluck is older than these commands: update it.

**You should see:** `Hedgehog: nothing the type checker is sure is wrong`, and then `Hedgehog: 3 of 3 cases passed` with a `pass` line for each case.

That's the workshop. Your game runs, you know where creations live, the bridge is on, and your helper can see in.

## Troubleshooting

> **The helper says it can't connect, or `claude mcp list` shows a failure.** The game has to be running, with the bridge turned on (Step 4). Check with the `curl` line.
>
> **`curl` says "Connection refused".** The bridge is off. Turn it on in Settings, Online, or start the game with `--bridge`.
>
> **Another Potluck is already running.** Only one game can use port 47130. Close the other one, or start this one with `potluck --bridge=47131` and add that port to your helper instead.
>
> **The helper can connect but can't write my creation.** Start the helper in your creations folder: helpers like Lumo Code can only write inside the folder they start in.
>
> **I can't find the creations folder.** Remix any creation (Creations, pick one, **Remix**) and the game makes the folder for you. **Edit in my editor** opens it.
>
> **"Server key invalid" when I try to go online.** Games built from source can't share with the public servers; they only share with a local server. Use the snap for online play.

## Next

[Tutorial 2: Your first creation](02-first-creation.md) makes a brand new item and puts it in your world.

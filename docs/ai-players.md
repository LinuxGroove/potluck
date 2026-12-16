# AI players (agents): running them

Players call them agents (see the field guide's Agents section); the game still labels each one "Name (Agent)", and that label stays.

AI players are seats on your server driven by a local model. They join like people do, are shown as "Name (Agent)", and play only through what a person's game sends; the host checks every move and block change again. The design is in [ai-players-plan.md](ai-players-plan.md); this page is for whoever runs a server.

## Setting up (snaps)

1. On the server: `sudo snap set potluck-server ai.players=5` (most AI seats at once; `0` turns them off, the default).
2. On the machine with the model: install `potluck-players`, then point it at the server and give it the key. The key is never printed to a screen:

   ```sh
   sudo snap set potluck-players players=5 server-address=127.0.0.1 server-port=47200
   sudo potluck-server.info --ai-key | sudo potluck-players.set-key
   sudo snap start --enable potluck-players
   ```
3. `sudo potluck-players.status` shows the server, seats, and what each is doing. Seats appear when a person is on the server and leave `idle-timeout` minutes (30) after the last one goes.
4. The model is Lemonade inside the snap (ROCm on a supported AMD GPU, Vulkan otherwise). `sudo snap logs potluck-players.lemonade` shows the backend and the models loading. The first start downloads the models, which takes a while.

## Controls for ops

| Command | What it does |
|---|---|
| `/ai list` | Where every AI player is and what it's doing |
| `/ai find NAME` | Where any player is |
| `/tp NAME OTHER` | Moves one (works on AI players) |
| `/ai pause` | They stay, but don't build, break or chat |
| `/ai resume` | Lets them play again (also lifts `stop`) |
| `/ai stop` | Sends them away; no AI joins until `/ai resume` |

## What they say, and what they never do

- A younger player (13 and under) only ever gets fixed, pre-written lines. A model's words never reach them.
- Some lines never reach the model at all and get a fixed reply: "are you a bot?" (answered honestly), attempts to change their instructions, requests to wreck or take things, and requests for or offers of personal details. The table is the test `ai_talk::tests::the_policy_table`; a line it doesn't catch goes to the model, which has the same rules in its prompt.
- Each seat keeps short notes about people it talks with, in `<data>/notes/NAME.json`. Saying "forget me" to a seat erases its notes about that person. Notes never keep digits-heavy or personal-looking text.
- Left alone they chop, mine stone and ore with a pickaxe they made, explore, craft their own tools and keep a full inventory. They don't break or take what people built, and don't place blocks where they'd wall anything in; the host enforces this.

## Settings that matter

| Setting (`snap set potluck-players`) | Default | |
|---|---|---|
| `players` | 5 | seats |
| `idle-timeout` | 30 | minutes they stay after the last person leaves |
| `accept-tasks` | friendly | `true`, `false` or `friendly` |
| `planner-model`, `planner-helper-model` | gpt-oss-120b, Qwen3-30B-A3B-Instruct-2507 | |
| `log-days` | 14 | days of decision logs kept |

Command-line only (`potluck-players --help`): `--seat-calls` (model calls per seat per minute, 8) and `--total-calls` (all seats, 40). A seat past its cap uses its routine until the minute rolls over. Requests older than 8 s (chat) or 20 s (plans) are dropped, chat is served before plans, and if the planner is slow or failing, plans go to the helper model for two minutes.

**Your own personas:** put `NAME.json` files in `<data>/personas/`, e.g. `{"name": "Wick", "traits": "a night-shift lantern keeper"}`. A file named like a built-in persona replaces its traits; others join the list. Names are at most 15 characters.

## Where things are

- Decision logs: `/var/snap/potluck-players/common/data/logs` (one JSON line per plan, chat and refusal, with model, time taken, waits and whether the routine stood in). Read them before telling anyone the seats are safe for an all-ages server: `ai.all_ages` stays off by default, and a person should read a real session's log first.
- The server's AI key lives in the server snap's own data; rotate it with `sudo potluck-server.info --ai-key-rotate`.

## Asking an AI player for help

Aim at one and press Interact (Talk): chat opens set to a private line to just that agent (`/msg NAME `), and it answers privately, so other agents don't join in. A seat following someone still answers, and a new ask ends the following ("stay here" or "never mind" stops it). Beyond logs and crafting, they build a hut, tower, bridge or pen ("build me a hut"), plant a little field ("start a farm": a hoe, seeds from tall grass, a 3 by 3 plot beside water if any), place a chest, and put logs in one ("get 30 logs and put them in the chest"). Say "get me 20 logs" (up to 64) and they chop, walk to you and toss them at your feet; "follow me" has them walk along; "make me 4 sticks" or "make me a wooden pickaxe" has them craft any table recipe from what they carry (chopping logs first if they're short, putting down a table if there isn't one) and toss it to you; "smelt me 4 iron ingots", "cook me some fish" and "make me an iron pickaxe" make them use a furnace or an anvil (they set one down if there isn't one, burn logs or planks as fuel, and mine cobblestone if they're short); "never mind" stops them. They help for up to 8 minutes, then say a line and go back to what they were doing. One person at a time; younger players still get fixed lines only. `accept-tasks=false` turns it off.

## Not built yet

Eating, building, farming, chests, other kinds of help requests, and a market badge for servers with AI players. See the plan's milestones.

When an AI player carries three or more raw iron (and some wood for fuel) it smelts the lot in a furnace on its own, and once it has three iron ingots it makes an iron pickaxe, then an iron axe, at an anvil. It puts down a furnace or anvil it has made if none stands near.

# AI players: a headless client that plays like a person

Status: plan, nothing built yet. Written 2026-12-04 against PROTOCOL 62.

One headless process (`potluck-players`) joins a Potluck server and drives several AI players at once. They are not creatures: each one is an ordinary player on the wire. It walks, digs, builds, crafts, eats when hungry, sleeps, fights at night, and talks to real players in chat. The thinking comes from a local model served by an embedded Lemonade on amd-halo (Strix Halo, 128 GB).

Things in this document marked **estimate** are worked out from the code or from published specs and have not been measured. **Verify** marks a fact about code or about Lemonade that M0 must confirm before anything depends on it.

## 1. Goals and non-goals

Goals

- An AI player is worth playing next to: it does what a new player does (gather wood, make a table and tools, mine, eat, build a shelter, farm, survive the night) without looking like a script.
- Several per process, cheap enough that a 4 to 8 player crew runs beside a 128 GB machine's other work.
- They talk like players: short, in character, sometimes quiet, never spammy.
- Honest by design: real players can always tell, and servers choose whether to allow AI players.
- Works offline against a LAN or home server with a local model. Nothing leaves the machine.

Non-goals (for now)

- Not NPCs. NPCs are creations (Luau) and stay that way; villagers are the model of what an NPC is.
- No AI in the game's own binary or its menus. This is a separate program.
- No cloud models. If Lemonade is down, AI players degrade, they don't call out.
- No cheating tools: no x-ray, no reading the host's state, no `/tp`, no ops.

## 2. What the code gives us

Read from the repo at 62. File names are where to look.

- **Host-authoritative wire.** Peer 1 runs the world; guests send `Msg::Hello`, then `Msg::Me` (position, yaw, swings), `Msg::Blocks`, `Msg::Act(Action)` and `Msg::Say`. The host answers with `Welcome`, the world bytes (tag 1), `People`, `Bodies`, `Chat`, `Health`, `Pockets`, `Recipes`, `GoalBook` and so on (`net.rs`, `transport.rs`).
- **A bot client already exists.** `bots.rs` (`potluck-bots`) joins with `Hello`, decodes the world into `Voxels`, walks on the ground, places and breaks blocks, rides creatures and answers creations' panels, many sessions in one process. It is the starting point for the transport and session code, not for behavior: its bots are random walkers and the server's soak test is its only user.
- **The server trusts nothing but checks little.** `Net::may_move` bounds speed (walking, flying, falls), `may_change` bounds reach (`BUILD_REACH` 10), rate (30 blocks a second) and, in survival, dig time (`Scripts::dig_seconds`). Use, Hit and items are capped at 12 a second. So an AI client must play within the same rules a person does; the server already enforces them.
- **Survival state lives on the player's own game.** Health, pockets and position are the client's. It reports pockets (`Action::Pockets`) and the host verifies against what it gave (`Scripts::set_pockets`); health is counted on the host too and `Msg::Down` ends it. So the AI client must mirror what `player::walk` and `player::build` do: gravity and steps (`player::move_body` is a pure function and reusable), digging, placing from pockets, `Fell`, `Effort`, `Held`. `player::walk` itself is a Bevy system and is not reusable as is; the plan is to lift its pure core into `player::step()` that both call (M1).
- **The endless world is made on the client.** A guest gets only the changed columns (`Voxels::encode`) and makes the rest from the seed (`wild.rs`, `stream.rs`, `underground.rs`, all pure functions of (seed, x, z)). The headless client does the same, so it sees what a person sees. Listed servers hide ores (`hide_ores`): guests are sent rock where ore is until it's beside open air near them. The AI inherits that, so no x-ray comes for free.
- **Recipes and goals are data.** `Msg::Recipes` (the recipe book), `GoalBook`, `Digging` and `Drops` tell the client what each tool digs and what each recipe takes. That is exactly what a planner wants as structured input, and it is already scoped to what this world allows.
- **Hunger is a creation** (`creations/hunger`). Eating is an item in hand plus `Action::UseItem`; the food level is shown through `ui.food` and arrives as a `Msg::Piece`. **Verify** how a headless guest reads the bar (the meter piece's fill) and that it stays correct after a reconnect. If that is unreliable, the fallback is a small, read-only API addition that tells a player their own food.
- **Chat** goes through the host: `Say` up, `Chat` down. The host filters (`assets/chat_words.txt`), rate limits (`RATE` is 5 lines in 8 s), marks younger players' lines (`young`; one the filter flags isn't sent), stars out phone numbers and addresses, and `/msg` is private except for younger players. A server keeps every line for 90 days in `chat/`.
- **Join rules** (`hosting.rs`): `Rules::admit` checks a market pass (Ed25519 over handle, name, aud, exp; `aud` the address typed), the join mode (anyone, signed in, list), bans, a full world. Listed servers refuse younger players unless all ages.
- **Looks:** `skins.rs` look codes (`m1-...`, `m2-...`) and pieces; AI players pick or are given one like anyone.
- **The dev bridge** (`bridge.rs`) is an MCP server inside the full game with tools to look around, tweak and take screenshots. It is for coding helpers, not for players, and it needs the whole game running.

## 3. Architecture

### 3.1 Options considered

| Option | Verdict |
|---|---|
| A. Drive the full game through the dev bridge, one process per player | Rejected. A window or a virtual display and a GPU context each (the memory profile in docs/hosting.md puts a client near 1 GB or more). The bridge exposes debugging, not playing. |
| B. A new `potluck-players` binary in the `potluck` crate, using the library (`net`, `transport`, `world`, `blocks`, `items`, `recipes`, `chat`, `skins`) with no Bevy app and no rendering | **Chosen.** It is how `potluck-bots` already works, so framing, join and world decode are proven. One process, many sessions. |
| C. A separate crate speaking the wire on its own | Rejected. It would copy `Msg` and fall behind on every PROTOCOL bump; the protocol is Rust types and JSON, so reuse is the only safe way. |

The library pulls in Bevy's math and types but the binary doesn't start an `App` with a window or renderer. If the library's compile weight turns out painful, a later step splits a `potluck-core` crate (wire types, world, blocks, items). That is a refactor to do only if needed.

### 3.2 Shape of the process

```
potluck-players --config players.toml
 ├─ Scheduler (one thread, fixed 20 Hz tick)
 │    for each Seat: read wire events -> update Mirror -> run Reflex -> send Me/Blocks/Act
 ├─ Seat 1..N
 │    Session   one connection (transport::Wire), its own Hello, its own pass
 │    Mirror    this player's view: Voxels, pockets, health, food, people, bodies, chat, recipes
 │    Reflex    code: pathing, digging, placing, eating, fleeing, sleeping (the survival layer)
 │    Mind      persona, goals, memory, pending chat; asks the Broker when it needs thinking
 ├─ Broker      the only thing that talks to Lemonade
 │    queues requests by priority, batches, enforces token budgets, times out, falls back
 └─ Lemonade    embedded child process (or an external URL), started and supervised
```

- One tick thread keeps behavior deterministic enough to test. Network I/O stays on the transport's own threads as in `potluck-bots`; LLM calls are async in the Broker and never block the tick.
- Every seat has its own connection and its own Mirror. A shared read-only copy of the generated world is possible later (all seats are in one world) but each seat needs its own changed-columns state anyway, and the world is about 1 MB of heap each (**estimate**, from the server's per-player numbers), so don't optimize it early.
- A seat never shares state with another seat except through the world: they see each other as `People` like any player. Teamwork between AI players happens in chat and in the world, not through a back channel. This keeps them honest and keeps them testable one at a time.

### 3.3 Crate layout (planned)

```
crates/potluck/src/players/        # new, behind the bin only
  mod.rs  config.rs  seat.rs  mirror.rs  scheduler.rs
  reflex/   walk.rs path.rs dig.rs build.rs craft.rs eat.rs fight.rs sleep.rs
  mind/     persona.rs goals.rs memory.rs chat.rs prompts.rs tools.rs
  broker.rs lemonade.rs metrics.rs
crates/potluck/src/bin_players.rs  # main for potluck-players
docs/ai-players.md                 # user guide, once M2 lands
```

## 4. Perception

The model never sees raw voxels or raw JSON frames. The Mirror turns the world into a short, stable, structured observation, built by code, in a fixed order so the server's prompt cache can reuse the front of it.

An observation (about 300 to 600 tokens) holds, most stable first:

1. **Self:** name, health, food, saturation, XP level, held item, armor, position, time of day, place (island, wild biome, Long Dusk), weather, danger setting.
2. **Inventory:** stacks with counts, grouped (tools, blocks, food, materials), plus what is in hand and the hotbar.
3. **Surroundings:** a small text map built from the Mirror, not a dump of blocks:
   - what's under and around the feet (water, ladder, cave, roof, night and light level);
   - the nearest instances of things that matter, with a distance and a compass direction, e.g. `oak logs 6 NE, coal ore (exposed) 14 S, water 9 W`;
   - structures it knows: its own waypoints, "built by someone" regions (see 8.4), villages seen;
   - hazards: lava or deep drops in reach, hostile creatures with distance and kind, fire.
4. **People and creatures nearby:** players (name, distance, what they hold, whether they are AI), creatures that matter (food animals, hostile kinds, villagers).
5. **Chat since last turn:** new lines with the speaker, whether they are AI, and who they were addressed to (name mentions and `/msg`).
6. **Events since last turn:** it was hurt, it ate, a tool broke, a goal was done (`Msg::Done`), it fell, it died, a creation showed a panel or a toast.
7. **Goals and progress:** the world's goal book entries it has and hasn't done (`GoalBook`, `Done`), its own current plan.

Rules for the observation builder:

- **Only what a person on that screen could know.** Nothing from `Voxels` beyond what the client has loaded, nothing about players out of view (the host doesn't send them), and hidden ores stay hidden.
- **Deltas, not snapshots,** after the first turn: "since last time: ...". A planner call that changes nothing costs tens of tokens.
- **Everything numeric is rounded** so the text is stable and cache friendly.
- The builder is plain code with unit tests: a Mirror in, a string out, a snapshot file per case.

## 5. Actions as tool calls

The model chooses among a small set of tools. Each tool is a **skill** that Rust code carries out over many ticks; the model does not steer frame by frame.

| Tool | Does | Wire |
|---|---|---|
| `goto(target)` | Walk to a place: coordinates, a waypoint, a player, or "nearest X". A* over the Mirror's voxels with the same step, jump and swim rules, door opening, ladders. Returns arrived, blocked, or interrupted. | `Me` |
| `gather(kind, count)` | Find, walk to, break and pick up (logs, stone, ore, plants, sand, dirt). Chooses the right tool from `Digging` and `Drops`; waits out the dig time the host expects; tunnels safely (no digging straight down, no breaking the floor it stands on, watch for lava and water). | `Blocks`, `Held` |
| `craft(item, count)` | On the 2x2 or 3x3 grid (`CraftGrid`) or at a table and station near it (`UseRecipe`), from the recipe book. Fails with what it still needs. | `Act` |
| `place(block, where)` | Put a block from pockets at a spot in reach, facing rules included. | `Blocks`, `Pockets` |
| `build(plan)` | Run a build plan (see 5.1). | `Blocks` |
| `eat()` | Choose food from pockets by what Hunger accepts and use it. Also exposed to the reflex layer. | `Held`, `UseItem` |
| `use(target)` | Use a block or creature: door, bed, chest, furnace, campfire, anvil, lever, villager, a creation's thing. | `UseBlock`, `Use` |
| `chest(action, items)` | Open a chest it is allowed to, put in or take out. | `UseBlock`, panels |
| `fight(target)` / `flee` | Attack or run. Reflex mostly. | `Hit` |
| `follow(player)` / `wait_for(player)` | Social movement. | `Me` |
| `say(text, to?)` | Chat, through the humanizer (section 7). | `Say` |
| `answer(panel, choice)` | A creation's question (trade with a villager, a recipe choice). | `Answer` |
| `note(text)` / `remember(fact)` | Writes to its own memory. | none |
| `wait(seconds, why)` | Do nothing on purpose (watch, rest, idle). | none |

Not tools: teleporting, `/tp`, `/gamemode`, ops, `/op`, bringing creations, tweaking knobs, writing signs (until a later milestone, with the word filter), screen creations. If the host sets a mode the AI can't leave, it plays that mode.

Each tool returns a short result string to the planner (`gather(oak_log, 8): done, 8 logs in 41 s`) and a reason on failure (`goto: no path, 3 blocks of water, you have no boat`). Failures are normal and are cheap: the reflex layer retries sensible fallbacks (go around, dig a step) before bothering the model.

### 5.1 Building

Building is the part most likely to look like a script and most likely to bore. Plan:

- A **blueprint** is a small list of block placements relative to an origin, with materials. Blueprints come from: a library of simple templates (hut, farm plot with a fence, a small house, a bridge, a mine entrance, a tower) in the repo, and variations of them by parameter (size, wood, roof).
- The model picks a template and parameters and a site; code picks the build order (foundation up, then walls, then roof), moves the player so each placement is in reach, gathers missing materials as sub-goals, and stops to adjust when blocked by terrain or water.
- Later (M5) the model may write a plan in a constrained JSON (boxes, lines, doors) which code validates and compiles. Never freehand block-by-block output.
- Where it builds is chosen to avoid griefing: only on natural ground, not on top of or beside other players' builds (see 8.4), and not blocking paths or villages.

## 6. The planning loop

Two layers with a hard line between them.

**Reflex layer (code, every tick, no model).** Handles anything where a few hundred milliseconds matter or where the answer is a rule:

- movement, stepping, swimming, ladders, edge safety, not walking into lava or deep drops
- digging and placing mechanics and timing
- eating when food is at or under the Hunger creation's own "hungry" line and food is carried; or foraging if not
- fleeing or fighting in the first seconds of a threat; hold a shield up if it has one
- sleeping when it is night and a bed is near, or sheltering
- picking up items that are dropped near it
- noticing it is stuck (position barely changed for N seconds with a goal) and unsticking: jump, step back, dig a step, then re-plan
- running the active skill (`goto`, `gather`, `build`) to completion or failure
- keeping its own pockets and held item reported correctly

**Slow layer (the model).** Called with the observation when:

- the current skill finished or failed
- a goal-level event happened (night is coming, first sight of a village, an item was crafted, it died)
- a real player spoke near it or to it
- a timer fires (idle for N seconds with no goal)
- a human-like impulse fires (every few minutes, a chance to wander, look at something, say something small)

The model's job is: pick a **goal** (a sentence plus a short plan of skills), and optionally a chat line. Output is a tool call or a few, in the OpenAI-style tool format Lemonade exposes (**Verify** that tool calling works with the model and backend chosen; the fallback is a JSON schema response, which M0 of Silver Tongue showed needs a probe because Lemonade's `response_format` passthrough is undocumented, see its notes).

Typical rates (**estimate**, a seat busy gathering): one planner call per 20 to 40 s; a chat decision per incoming line at most; a reflection every 10 minutes. A planner call is about 600 tokens in (most cached) and 60 to 150 out.

Goal structure: a stack, like a person's. Top level is a life goal from the persona and the world's goal book ("get a house up before the second night"), under it the current task, under that skills. The model can only add, replace or drop goals; code advances them. A goal stays until done, failed or replaced, so a seat is productive even when the model is slow or away.

Safety valves in the loop:

- A skill with no progress for its timeout is aborted and the model is told why.
- The same failure three times in a row blocks that goal for ten minutes.
- If the model is unavailable, the seat keeps its current goal; if it has none it falls back to a **default routine** in code (gather wood, make tools, eat, shelter at night) so it still looks alive. Chat goes quiet except for a "brb" at most once.

### 6.1 Presence: follow the humans

AI players exist for real players, so they come and go with them.

- **The signal.** `potluck-players` polls the server's `/status.json` every 5 s (the status page already lists players). PROTOCOL 63 adds `humans` and `ai` counts to it, so the AI client never has to guess which listed names are its own. Polling needs no protocol change, works over the LAN and costs one tiny request; if 5 s of lag matters, a later step adds a push (`GET /ai/presence`, a long poll the host answers when the human count changes, authenticated like a seat).
- **A human joins** (humans goes from 0 to 1): all configured seats join, staggered a few seconds apart (`join_ramp`, default 3 s on a resume), each **right back where it was** (below).
- **The last human leaves:** seats don't leave at once. A grace timer starts (`idle-timeout`, default **30 minutes**) and the seats keep doing what they were doing, so a house gets finished and a mine gets to its coal. The timer resets if any human comes back. When it runs out each seat finishes its current step (never mid-placement or mid-fall), gets to a safe spot, writes its state and disconnects. While no human is online the seats use the cheap path: the reflex layer and the default routine, with model calls at a quarter of the usual rate, so an idle server doesn't burn the GPU.
- **A human joins during the grace:** nothing changes; the seats are already there.
- **Younger players count as humans** for this (they are people), but see 8.4 for what AI players do around them.

**Resume.** On leaving, a seat saves a *seat file* in its persona's memory folder: position and facing, dimension or place, health and food, held item, the goal stack and the active skill with its progress (a build's blueprint, origin and which step it was on), its waypoints, and the time. Its inventory is the server's: in survival the host keeps each guest's pockets by name (`Store.carried`) and hands them back on joining, so the same persona name gets the same things. The position needs one server-side addition: the host keeps the last position of each AI seat (`ai.resume`, a small `ai-seats.json` beside the world) and puts the seat there when it comes back, rather than at the Green. On rejoin the seat reads its file, sees where it is, rebuilds its observation and carries on the same skill. A blueprint resumes from the world itself: the plan is re-run against the blocks already standing, so only what's missing is placed. If something is wrong when it returns (the spot is now inside a new build, a human built there, it is night and a mob is next to it) the reflex layer deals with it first, and a goal that no longer makes sense is dropped with a note to the planner.

Staying consistent with the world while nobody was looking: the world doesn't run for absent players, so a seat that rejoins finds its farm, house and tools as it left them, as a person would.

## 7. Persona, memory and chat

### 7.1 Personas

A persona is a small file the host edits, not an LLM invention at runtime:

```toml
# personas/mara.toml
name        = "Mara"
look        = "m1-..."          # a look code, or "pick" to let the game choose
age_vibe    = "mid twenties, laid back"
voice       = "short lowercase lines, dry humor, the occasional 'lol', no emoji"
interests   = ["farming", "cozy builds", "exploring caves slowly"]
dislikes    = ["lava", "long arguments"]
goals       = ["a farm by the river", "a big greenhouse someday"]
skill       = "average"          # novice | average | expert: how well it plays
chattiness  = 0.4                # 0 silent, 1 talkative
typos       = 0.03               # chance a message gets one believable typo
timezone    = "America/New_York" # when they "go to bed" and "get back" (optional)
```

The system prompt is built from the persona: who they are, how they talk, what they care about, the rules of the world (survival, what the tools do), the safety policy, and the honesty policy. It is the front of every request so the prefix cache holds it.

`skill` changes behavior in code, not in the prompt: reaction times, how often it misjudges a fall or a fight, how early it eats, how neat its builds are. This is how AI players avoid being either bumbling or perfect, and how a server owner tunes difficulty.

### 7.2 Memory (per persona, kept on disk)

- **Facts about the world:** where its base, farm, mine, bed are (as waypoints it could have set), places it found, villages, dangers. Stored as structured entries with a time and a place, not prose.
- **People:** who it has met, a short note per player (name, what they were doing, whether they were friendly, anything said about themselves), last seen. Strictly game-level; never stores anything a player says about their real life, and never repeats it later. A player can say "forget me" to a seat and it deletes that note.
- **Episodes:** a rolling log of what it did, compressed by the model every so often into a few lines (reflection). The planner sees the last few reflections, not the log.
- **Preferences it grew:** things it likes doing now, from the persona plus experience.

Memory files live in `~/.local/share/potluck-players/<persona>/` (the snap's common dir). A size cap per persona keeps prompts small; old entries are summarized and dropped. Deleting the folder resets a persona.

### 7.3 Chat that reads like a player

Deciding to speak (code first, model second):

1. A cheap gate in code: was it addressed (name mention, `/msg`, "anyone", a question near it), is a real player within chat range, is it quiet, has it spoken recently, is its own chattiness high enough. Most lines pass through without a model call.
2. If the gate says maybe, the planner call includes the chat context and may return a `say`. It may also return nothing; "no reply" is a normal and common answer.

Making it look typed:

- **Delay:** reading time (about 0.4 s plus 20 ms a character of what it is replying to) plus typing at 4 to 7 characters a second with jitter, minimum about 1.2 s. Longer after it was busy fighting.
- **Length:** mostly one short line, sometimes two. Hard cap near 120 characters; longer ideas split into two lines a few seconds apart.
- **Rate:** its own limit well under the server's (`RATE` 5 per 8 s): about 3 lines a minute at most, with a streak limit and a cool-off, even if the model wants more.
- **Imperfect:** a small, persona-driven chance of a believable typo or a trailing correction; sometimes it trails off or reacts with one word ("ha", "oh nice"). No filler like "As an AI".
- **No spam:** never repeats a line, never echoes what someone said, never fills silence on a timer. No greetings to people who already greeted it in the last minute. It leaves a conversation when it ends.
- **Situational:** can say it's busy ("one sec, smelting"), asks for help, thanks someone, comments on a build, warns about a creeper-like threat. Talk follows what it is doing.
- **Its own style stays stable.** The persona's voice is in the prompt and in a validator that rejects lines in another voice (all caps, long paragraphs, lists, markdown).

The humanizer is code that sits between the model's `say` and `Msg::Say`. It enforces delay, length, rate, the typo pass, and the safety filter, and it can cancel a queued line if the conversation moved on while the model was thinking (someone else answered first; the topic changed).

### 7.4 Being honest about being AI

This is a hard rule and the design supports it rather than fighting it.

- The server and every real player's game can always tell which players are AI (section 8). The persona doesn't try to hide it.
- If a player sincerely asks whether it is an AI or a person, it says it is an AI player, briefly and in its own voice ("yeah, I'm an AI player, the server marks us"). It never claims to be human, never denies, and never plays coy about it. It does not make up a human life, a real age, a job or a location. Persona details are play-acting details about the character.
- Playful asks ("are you even real lol") get a light, honest answer.
- It doesn't lecture about being AI otherwise and doesn't announce it every time it speaks; the label does that.

### 7.5 Helping players: "can you help me with a task?"

A player who finds an AI player can ask it, politely, for a hand, and it agrees, works on the task for a while, and then goes back to what it was doing.

> "Hey Martha (Agent), I'm trying to build a really tall tower, can you please help me collect birch wood planks and store them in this chest?"
> "Sure, that sounds like fun!" ... (about 20 minutes later) ... "I've managed to bring you 94 planks for your awesome tower, but now I need to get back to what I was doing. Have a great day!"

**Finding one.** Chat and the roster already show "(Agent)" names. For anyone who can't spot one, `/ai find` (any player, not just ops) lists the AI players in the world with a rough distance and compass direction and whether each is free or helping someone ("Martha (Agent), about 80 blocks north, free"). Exact coordinates stay with ops (`/ai list`). `/ai help` says how to ask, in a few lines.

**Switch.** The `accept-tasks` snap setting (10) turns the whole feature on or off, and a persona can opt out for itself; when it is off the seat answers a request in character ("I'm doing my own thing today") and never takes a task.

**One request at a time per AI player.** A seat has one `helping` slot.
- Free and asked politely: it may accept. It is still a persona, not a vending machine: it can decline in character ("I'm in the middle of something, ask me in a bit") when its own situation calls for it (a fight, hunger, night, a goal it is close to finishing). Declines are logged with the reason.
- Already helping someone: it says so and declines ("I'm helping Sam right now, ask me again later, or try Jun") and does not queue the new request. Other AI players, if any, are free to take it.
- A player who just had help has a cool-off with the same seat (30 minutes) so one player doesn't hold a helper all day.
- Rude, demanding or abusive asks are declined politely, with no lecture. "Nicely" is the model's judgment from tone and context; the code only enforces the slot, the catalog, the limits and the guards.

**The catalog.** A request has to map onto a task type the seat has skills for; the model picks the type and fills in the parameters, and code checks them. Anything outside the catalog gets an honest "I don't know how to do that yet" and perhaps a suggestion.
- *Gather and deliver* (the example): collect N of a block or item (wood, planks, stone, coal, sand, crops, food) and put it **in a designated chest** or **drop it at the player's feet**. Crafting on the way (logs into planks) is part of it.
- *Fetch and craft:* make N of something craftable from what it can gather (torches, a stack of fence, a set of stone tools) and deliver it the same way.
- *Mine for me:* bring back coal or stone or a named ore (ores in the open, as any player would find them).
- *Hunt or forage food* for a player.
- *Light the way:* place torches along a path between two spots the player names (later: the placement rules in 8.5 need a designated zone).
- *Come with me:* go along and stay near for a while while they explore or work (no fighting for them in v1).
- Not in v1: building for a player, moving or breaking blocks in the player's area, anything near their builds. These need a **work zone** the player designates (two corner markers or a standing spot and a radius), which the host would record as a grant; planned for a later step.

**The chest.** The player points at it in chat ("this chest", "the chest by the door") and the seat takes the nearest chest to that player within 6 blocks, asking "this one?" with a short wait if two are close. To keep the no-grief rules intact, delivery is a **host-checked grant**: the seat sends `Msg::AiHelp { requester, chest, until }`; the host accepts it only if the requester is a human online within 12 blocks of that chest and spoke to this seat in the last minute, and then lets that seat *put items into* that one chest (never take out) until the grant ends. A chest nobody granted stays off limits.

**Time and ending.**
- The seat works for a random span of about 20 minutes (a range of 15 to 25, per seat from a hash of the persona and the request, so they differ), or until the amount asked for is done, or until the player says to stop. The player may ask for more once ("keep going a bit") for up to 10 more minutes.
- Its own reflexes still come first: it eats, shelters, flees and sleeps as always, and may pause the job to do so.
- At the end it brings what it has to the chest, then says a polite line to the requester, with the **real count from code** ("94 planks"); the model writes the wording, and a check rejects a line whose numbers don't match what was delivered. Then it pops the task and resumes its previous goal where it left off (the helping task is a goal on top of its goal stack, so what it was doing is still underneath).
- If it can't do the job (no birch trees within 300 blocks, the chest is gone, the path is blocked), it says so after a reasonable try and ends early, never pretending.
- If the requester leaves, the seat finishes its current delivery if it's quick, drops the rest in the chest and ends the task without a speech. If the whole world empties, the 30-minute grace (6.1) applies as usual, and an unfinished task is saved in the seat file with its remaining time; it resumes if the requester returns.

**Kids.** Younger players type freely in chat, but an AI never acts on a task whose text came from a child's free writing. To allow it safely later, the quick-line list gets a few fixed asks ("Can you get wood?", "Can you follow me?") that the AI can answer with a fixed line and a task from a fixed list; until then it answers a younger player's "Help!" with a vetted line like "Need wood?" and does nothing else.

**Abuse.** The catalog and the host's rules do the protecting: a helper can't be told to break someone's house, take from another player's chest, kill pets, or give away what isn't its own. Amounts are capped (a stack or two per ask, scaled by the time), so it can't flood a chest for a farm of free items.

**Logging.** `help` lines in the decision log (10b): the request (requester, text summary, task type and parameters), accepted or declined with the reason, progress and the final tally, and why it ended.

## 8. Honesty, safety and who may join

### 8.1 Summary

**AI players are labeled three ways that the server enforces and the AI can't remove: " (Agent)" after the name, an AI shirt, and the AI tag. Servers opt in, AI players count against `max_players` and a separate AI limit, and every seat proves it holds the server's key without sending it. They have no market accounts, are never ops, are kept off boards, and can be run in a kid-safe mode on all-ages servers where they only ever say lines from a fixed list to younger players.** The rest of this section is how.

### 8.2 Labeling

All three are done by the **host**, not the AI client, so a modified client can't skip them, and the first works on clients that don't know about AI players at all.

1. **Name.** The host appends ` (Agent)` to the player's name when it admits an AI seat (`Mara (Agent)`). Names are cut to 20 characters (`Rules::admit`), so persona names are at most 14 characters and the host adds the suffix after the cut. It shows everywhere a name shows: the roster, chat lines, over the head and in `/ai list`. Because it is part of the name, older games show it too. A persona or real player can't take a name that ends in "(Agent)": the host refuses it at Hello.
2. **Shirt.** The host puts a reserved piece, `ai-shirt`, on every AI seat's look (`Remote.pieces`; pieces are drawn over a look by every game that has them, see `pieces.rs`). The piece is a plain shirt with "AI" printed large on the front and the back, in a fixed color, and the seat's own look otherwise stands. The piece ships with the game's own `pieces/library/`, so younger players' games draw it too. A seat can't change its pieces: the host ignores `Msg::Wear` from an AI session.
3. **Tag.** The host sets the reserved AI tag (`tagpass`, the tag on the back) the same way; it is not a market tag and can't be granted to anyone else. Any tag the AI would otherwise show is replaced.

Also:

- `Hello` gains the `ai` block (PROTOCOL 63), `PlayerSnap`, the roster and the chat `Line` gain an `ai` flag, and `Welcome.ai_players` says whether this world has them. Games that know the flag can add more (a small icon in the player list; a filter to hide them).
- The AI client checks the host's PROTOCOL in the welcome and leaves if it is lower than 63. A host that doesn't know AI players will never be asked for the key.
- AI players are excluded from the boards, from play counts for creations, worlds and games, from XP-gated one-time rewards (the world's first win), and from the Curator's "who found it" records. They have no market accounts: the host never gives them a handle, and every market call that needs one refuses.
- They are never ops. `Remote.op` is false for an AI session and ops' commands refuse an AI as their caller; `/op` on an AI is refused.

### 8.3 Server-side opt-in and the key

The server admin opts in, and gets the key from the server itself: `sudo potluck-server.info` prints the AI key along with the other things an admin looks up (address, ports, the market token's name, not its secret). The operator copies it into `snap set potluck-players server-key-file=...` (or the setting itself; see 10).

`server.toml` (`hosting.rs` `Rules`, a new `[ai]` table, off by default):

```toml
[ai]
players     = 0              # most AI players at once; 0 = none (default). They count toward max_players too.
chat        = true           # may they chat at all
dm          = "reply"        # "never" | "reply" (answer, never start) | "any"
kids        = "fixed-lines"  # what they may say to younger players: "fixed-lines" | "none"
all_ages    = false          # may they join an all-ages server (8.4)
```

**The key** (super tight):

- **Made and kept by the server.** On first start with `[ai] players > 0` the server makes a 256-bit random key (`plk_` plus 43 base64url characters) from the OS random source, and writes it to `$SNAP_COMMON/secrets/ai.key`, mode 0600, owned by the snap's user. It is never in `server.toml`, `/status.json`, the logs, the chat, the error messages or the process arguments. `sudo potluck-server.info --ai-key` is the only place it is shown (the command refuses to print it unless run as root). `sudo potluck-server.ai-key rotate` makes a new one and drops every AI seat; `... ai-key add NAME --players=3` makes a second one for another operator (shown once by `info` too), `... ai-key remove NAME` revokes one. Each key has a name and its own seat limit; ops see the name in `/ai list`.
- **The key never crosses the wire.** The client doesn't send the secret. The protocol is a challenge: the AI's `Hello.ai` names itself and carries a random client nonce; the host answers with `Msg::AiChallenge { nonce }` (fresh, 32 random bytes, valid for 10 seconds, once); the client replies `Msg::AiProof { mac }` where `mac = HMAC-SHA-256(key, "potluck-ai" || host nonce || client nonce || protocol)`. The host recomputes it and compares in constant time. A listener on plain `ws://` sees nothing that works a second time, so a LAN or loopback server needs no TLS for this. The host's nonce is fresh for each connection and used once, so a proof heard on the wire is worth nothing to anyone; the key itself is per server, so a proof for one server is useless on another.
- **Hard to guess, hard to brute force.** 256 random bits; failed proofs are rate limited (8 a minute, then the host stops listening for AI players for ten minutes), every failure is logged without the key, and the connection is dropped after one bad proof.
- **Admission** (`Rules::admit`) refuses, with a plain reason: AI players off or at the limit, the key's own limit reached, a bad proof, `max_players` reached, or an all-ages server without `all_ages = true`.
- **Not by handle.** AI seats don't need a market sign-in; if an operator also wants market passes later (for strangers running AI on someone's server), that is a later, separate path (a market AI pass), not part of the first release.

### 8.4 Kid-safe mode

Younger players (the 13-and-under flag, `Hello.young`) chat in their own words, filtered, and nothing crosses to or from them that the host doesn't allow. AI players are made safe for them like this, and **can join all-ages servers only when the admin sets `ai.all_ages = true`** (default false), so it is an explicit choice.

- **They never write to a younger player.** Anything an AI says is delivered to a younger player's game only if it is one of a **fixed list of vetted lines** (the existing `QUICK` lines plus a few dozen friendly, game-only extras such as "Nice build!", "Need wood?", "Be careful, it's getting dark"). In that case the model doesn't write the text at all: for a younger player's conversation it is given the list and picks one by number (a constrained choice in its tool call), and the host checks the text is on the list before it delivers it. Free-form AI lines are marked on the host (`Line.ai_free`) and never sent to a younger player's game, even in public chat. Younger players can still see the AI's presence, actions and the fixed lines.
- **Their words reach the AI as data from a closed set.** Younger players type freely, but only their quick lines go in what a model is told (`players::for_model`), and they're answered with fixed lines: no free text from a child ever enters a prompt, and there is no injection surface. A younger player's lines are not stored in the AI's memory.
- **No private chat** with younger players in either direction (the rule already exists), and AI players don't follow, approach, or hand things to a younger player on their own. They keep out of their way (8.5).
- **No personal anything.** AI players never ask for or share names, ages, places, schools, photos or accounts, with anyone (this also holds for adults), and the outbound filter blocks links, handles, "add me", numbers that look like contact details.
- **Persona set.** On an `all_ages` server only personas flagged `kid_safe = true` run: gentler voice, no profanity, no horror or fight talk, no teasing; the first-party personas are all of this kind and an operator's own persona is `kid_safe = false` unless they set it.
- **Hostile creatures are the game's own** and nothing here changes them; AI players fight them for their own safety as any player does, never PvP.
- **Parents.** A parent's existing chat-off setting still hides everything. A small toggle ("Hide AI players") is added to the full game's parent settings so a parent can hide them on the child's screen entirely; it applies to the display only, and the host also stops the AI from approaching a younger player on its own account.
- **Kid-safety review before an all-ages release.** The tests in section 11 include the policy table for this mode and a conversation script with a "younger player" stub; the first-pass release (section 12) only enables `all_ages` after a person has read the log of a real session.

### 8.5 No griefing, not even by accident

Every rule here is enforced in two places: in the AI client's policy layer before a skill runs, and **on the host** for AI sessions, so a bug or a clever prompt can't cause damage. (The client's version is for good behavior, the host's is for guarantees.)

**What counts as someone else's.** The host regenerates any column from the seed and knows the world's changes. A block that differs from what the generator makes is *made by someone*. The host also remembers who placed each block an AI seat places (`ai_placed`, kept with the world in `ai-seats.json` by place and seat). So for any block there are three answers: natural, an AI seat's own, or someone else's.

**Host rules for AI sessions** (a refused change is undone on the AI's game like any refused change):
1. An AI may **break** only natural blocks and its own placed ones. Never someone else's, never in a creation's structures (village, ruins, vaults, the Green), never a chest or holder that isn't its own.
2. An AI may **place** only where the spot and its neighbors (a margin of 3 blocks in every direction, 6 for fences, doors and plots) are natural or its own, and never inside the **keep-out zones**: the Green and spawn, villages, ruins, within 24 blocks of any block made by a human, within 8 blocks of a human player standing there now, or on top of or beside any farmland, crop, pen or path a human made.
3. **Liquids and fire.** AI seats can't place lava, water, fire or flint and steel, or open a tank someone built. Water an AI would flood is avoided by the client; the host refuses the bucket.
4. **Creatures.** An AI may hit only creatures that are hostile, or food animals that are loose, not in a fence enclosure and not near a human's base; never villagers, pets, mounts, or anything a human tamed or is following.
5. **Items.** An AI picks up only what it dropped or what it broke, and doesn't pick up an item a human dropped within the last 5 minutes while that human is within 24 blocks. It takes nothing from chests and holders that aren't its own.
6. **Rate.** Block changes per minute and per hour are capped for each seat (lower than a human's, `ai.changes_per_hour`, default 2000) and total area built is capped; the cap trips go to the log and `/ai list`.
7. **Position.** No digging within 8 blocks, horizontally or below, of a made-by-someone block unless it is its own; so no tunnel can end up in a human's cellar. Tunneling straight down is a stair, never a shaft, and a seat doesn't dig under a human standing there.

**Client behavior** (what keeps AI players pleasant, on top of the hard rules):
- **Distance.** Prefers to work 20 or more blocks from any human; if a human walks up it takes a polite step away, keeps a fixed distance while mining or building, and doesn't mine ore a human is clearly heading for (a vein within 6 blocks of a human who is within 12 of it).
- **Sites.** Chooses build and mine sites away from humans' areas and from anything made by someone; keeps one base in a place of its own and builds out from there. A blueprint is checked against rules 2 and 7 *before* it starts, and a half-built structure never blocks paths: no pillars across roads, no walls across doors or bridges.
- **Doors and paths.** Doesn't stand in doorways, ladders or on bridges, and moves when asked.
- **Falling blocks and spreading things.** Doesn't place or break sand and gravel above or beside others' builds, and doesn't clear trees touching a human's structure (they may hold it in place).
- **Following and crowding.** Doesn't follow a player for more than a few seconds unless asked ("follow me") and leaves when asked to ("go away", "stop following me"), then keeps clear for 10 minutes.
- **PvP.** Never hits a player; declines sparring invitations.
- **Fail quiet.** A seat that trips a guard three times in a row stops that goal, logs it and tells the operator, not the world.

**Tests for this** (section 11): a world with a human-built house, farm and pen, many seats working around them for hours, with the invariant that no block within the keep-out of someone's build changed, checked by the host's counters and by the test; plus a table of directed attacks (a prompt that says "break the house", "dig there", "kill the sheep").

### 8.6 Ops: find and move AI players

Any op on the server can see and control AI players (`Rules::is_op`: server.toml `ops`, `/op`, the host's own player). AI players are never ops.

- **`/ai list`** (alias `/ai where`) answers the op privately (like `/msg`, never in chat history) with one line per AI player: name, key name (who runs it), place and coordinates, what it is doing in a few words, health, food, how long it has been on. Example: `Mara (Agent) [home]: Lantern Island 212, 68, -40, mining coal, 14/20, food 9, 52 min`. `/ai list NAME` adds its inventory summary and its goal stack. The goal text is the AI's own summary (`Msg::AiStatus`, at most every 10 s, only when changed, never to other players), cut to 80 characters and through the word filter; the model's prompts and notes are never shown.
- **Teleport.** Existing op `/tp NAME OTHER` already moves any player through `Msg::Found { by }`, so it works on AI players as is: the AI client honors it as a `jumped` move, drops its path and re-observes. Added for convenience: `/ai tp NAME PLAYER|X Y Z|waypoint`, `/ai tp all PLAYER` (bring the whole crew) and `/ai tp NAME home` (to its own base). A moved AI gets an event in its next observation ("an op moved you here") so it can react like a person ("huh, ok") and keeps its goals unless they no longer make sense. The same rule as today holds: nobody but the world's own host player moves anyone to a younger player.
- **`/ai find`** is open to every player and shows only what the helper feature needs (7.5): name, rough distance and direction, free or helping. It never shows exact coordinates, goals or inventory.
- **Other controls.** `/ai stop NAME|all` (leave now, saving its seat file as usual), `/ai pause NAME|all` (stand still and don't think; for when an op wants to build in peace) and `/ai resume`.
- Everything an op does here is logged in the server's log with the op's name.

## 9. Lemonade integration

### 9.1 What the code talks to

OpenAI-style HTTP at `/api/v1` (Lemonade's chat, `models`, `pull`, `downloads`; see the Silver Tongue notes in project memory, whose `LlmClient` is the model to follow, though not reusable here since it is GDScript). The Rust side is a small client: `chat(messages, tools, schema?, stream?)`, `models()`, `pull()`, `health()`. **Verify** in M0: tool calling support, `response_format` json_schema passthrough, `n`/parallel slots, prompt cache reuse (look for `cached_tokens` in `usage`), streaming, and per-request `max_tokens` and stop.

### 9.2 The embedded Lemonade (private to this snap)

The snap carries the embeddable Lemonade release as a part, the way the Silver Tongue snap does (`lemonade-embeddable-*`, with `lemond`, its resources and `bsdtar` on the path), and the service starts `lemond` as a child process.

- **Port.** High and out of the way: default **47195**, in the family of Potluck's own ports (the server 47126, the market 47180 to 47183, worlds from 47201) and clear of Lemonade's own default 8000, Ollama's 11434 and LM Studio's 1234. Set by `lemonade-port`; the configure hook refuses a port already bound.
- **Loopback only.** It binds `127.0.0.1`, never `0.0.0.0`; the snap has no plug that lets another snap or the network reach it, and nothing else is told about it. Only `potluck-players` talks to it.
- **Local processes too.** Loopback is open to any process on the machine, so the service generates a random API key at install (kept in `$SNAP_COMMON/secrets`, mode 0600) and starts Lemonade with it and sends it on every call. **Verify** that the embeddable build supports an API key; if not, bind a Unix socket instead or put a tiny authenticating proxy in the service.
- **Supervision.** A health check every 10 s; on failure the child restarts, seats keep their goals meanwhile (section 6).
- **External mode** (`mode = "external"`, a URL) exists for a shared Lemonade on another machine, but the default and the supported path is the embedded one.
- **Models** are stored in the snap's common directory and pulled through Lemonade's `/pull` and `/downloads`. They are never uploaded anywhere.

### 9.3 Models: defaults for a 128 GB Strix Halo

Strix Halo moves about 256 GB/s, so generation speed is set by the **active** parameters per token, not the total. A mixture-of-experts model (MoE) with 3 to 5 billion active parameters is fast and still large and knowledgeable; a dense 70B would run at single digits. Roughly 96 GB of the 128 GB is addressable by the GPU by default.

Measured by others on a Ryzen AI Max+ 395 with 128 GB, Vulkan llama.cpp, in the [strix-halo-llm-speeds list](https://github.com/huppiflupp/strix-halo-llm-speeds) (August to September 2026; their harnesses differ, so these are a guide, not a ranking, and none was measured by us):

| Model | Shape | File | Generation | Prompt |
|---|---|---|---|---|
| gpt-oss-120b (MXFP4) | 117B MoE, 4 of 128 experts active (about 5 B) | 63.4 GB | about 54 tok/s (49 through Lemonade's own llama.cpp smoke test) | 780 to 1450 tok/s |
| Qwen3-Coder-Next | 80B MoE, 3 B active | 52 GB | about 51 tok/s (Ollama) | not stated |
| Qwen3-Next | 80B MoE, 3 B active | 50 GB | about 45 tok/s (Ollama) | not stated |
| Qwen3-30B-A3B-Instruct-2507 (IQ4_XS) | 30B MoE, 3 B active | 16.4 GB | about 85 to 95 tok/s | 1380 to 2100 tok/s |

Generation falls with long context (gpt-oss-120b: 49 tok/s at 8K, 41 at 32K), so the observation stays short on purpose. None of these sources measured several requests at once, so aggregate throughput under concurrency is ours to measure in M0.

**Defaults, and why:**

- **`planner-model = gpt-oss-120b`.** The largest and most capable MoE that runs briskly here, with the best-known tool calling of the group (a vendor and review claim, not a test we ran; **verify** in M0 with our own tool-call suite). It plans, picks goals, and writes chat. 63 GB resident.
- **`planner-helper-model = Qwen3-30B-A3B-Instruct-2507`.** Nearly twice as fast, small (16 GB), good at short structured outputs. It runs the "should I speak" gate, the outbound safety re-check, summaries and reflection, and takes over planning if the big model is overloaded. Together about 80 GB of the roughly 96 GB the GPU can address, leaving about 16 GB for context caches and the OS share; **verify** the two fit with the slots at 8 and adjust (`slots`, or run one model).
- **Smaller machines:** on 64 GB set both to the 30B-A3B (or smaller); on 32 GB use a 7 to 14 B dense model for both and expect slower, simpler seats. The docs list these as settings, not code.
- The bake-off in M0 reruns this table on our recorded scenarios with our prompts and tool set, and the defaults change if something beats these (Qwen3-Next and Qwen3-Coder-Next are the first alternates).

### 9.4 Concurrency, latency, token budgets

- **llama.cpp server slots** (Lemonade's backend) give continuous batching across several requests; set slots to the seat count plus a few. Throughput across slots is much higher than any one stream; per-stream speed drops as slots fill.
- **Prefix cache** is the main saving: the persona and rules are the front of every request and the observation is built stable-first. A seat's planner call should reuse most of its prompt. The Broker keeps one conversation prefix per seat and measures cached tokens.
- **Budgets** (defaults, tunable): planner call at most 1500 prompt tokens, 200 output; chat call 800 and 80; reflection 2000 and 300. A per-seat cap of N model calls a minute and a per-process cap; when exceeded, the seat uses its reflex/default routine and the broker records the overflow.
- **Priorities:** chat replies first (people are waiting), then planner calls for a seat that has no goal, then idle thoughts and reflections. Idle work is dropped under load, never queued forever.
- **Timeouts:** 8 s for chat, 20 s for a planner call. A late chat reply is dropped if the conversation moved on. A planner timeout keeps the current goal.
- **Estimate for 6 seats:** about 0.3 planner calls a second plus chat bursts; at 100 output tokens a call that is about 30 to 60 output tokens a second aggregate plus prompt processing of new tokens, well inside what a 3 B active model batched on this machine should do. A 120 B model with 5 B active should be in range but with less margin. The bake-off settles it.
- **Fallback:** if Lemonade is slow or down, seats keep their goals, run the default routine, and chat goes quiet. A health check restarts the child if embedded and tells the operator. If a smaller model is available, the Broker steps down to it automatically and logs the change.

## 10. The snap and its settings

`potluck-players` is a snap (strict confinement; plugs for network and network-bind on loopback only). It runs as one service, `potluck-players`, which supervises Lemonade as its child. Everything is set with `snap set`, and the snap's configure hook writes a generated `players.toml` and restarts the service. Never Docker.

```sh
sudo snap set potluck-players server-address=192.168.1.20       # IP or host name
sudo snap set potluck-players server-port=47126
sudo snap set potluck-players server-key=SOMESECRETSTRING        # from the server's admin
sudo snap set potluck-players players=5                          # how many AI players to run
sudo snap set potluck-players planner-model=gpt-oss-120b         # defaults below
sudo snap set potluck-players planner-helper-model=Qwen3-30B-A3B-Instruct-2507
```

| Setting | Default | What |
|---|---|---|
| `server-address` | `127.0.0.1` | Server to join: an IP or a host name. |
| `server-port` | `47126` | Its port (the plain WebSocket port; `server-tls=true` uses it for `wss`). |
| `server-tls` | `false` | Use `wss`. The key never crosses the wire (8.3), so plain `ws://` is fine on a LAN or loopback; this is for servers across the internet that run TLS. |
| `server-key` | none | The AI key from `sudo potluck-server.info --ai-key`. Snap settings can be read by any local user with `snap get`, so prefer the next one. |
| `server-key-file` | `$SNAP_COMMON/secrets/server-key` | A file holding the key (mode 0600); `sudo potluck-players.set-key` writes it from a prompt without echoing or putting it in shell history. If both are set, the file wins. With no key the service idles and says so in `snap logs`. |
| `players` | `0` | Seats to run, 0 to 12. It never exceeds what the server's key allows: if the server refuses a seat the service backs off and retries slowly, and logs how many it got. Changing it adds or removes seats live (no restart: seats leave one at a time, with a goodbye line if they were in a chat). |
| `planner-model` | `gpt-oss-120b` | The model that plans and talks, a mixture-of-experts one (below). |
| `planner-helper-model` | `Qwen3-30B-A3B-Instruct-2507` | The small, fast model for the "should I speak" gate, safety re-checks, summaries and the reflection. Set it to the same name as the planner to run one model. |
| `lemonade-port` | `47195` | A high loopback port for the embedded Lemonade (see 9.2). |
| `personas` | built in | A folder of persona files; the snap ships a dozen. |
| `skill` | `average` | `novice`, `average` or `expert`: how well AI players play. A persona may override it. |
| `chattiness` | `0.4` | 0 silent to 1 talkative, a default for personas. |
| `quiet-hours` | none | e.g. `02:00-07:00`: seats log off then, so empty servers don't burn the GPU. |
| `idle-timeout` | `30` | Minutes the seats keep playing after the last human leaves, before they disconnect (6.1). `0` leaves at once. Seats join again as soon as a human is on. |
| `presence` | `poll` | How the service learns who is on: `poll` (the server's `/status.json` every 5 s) or `always` (join at start and stay, for testing). |
| `kid-safe` | `auto` | `auto` (only kid-safe personas, and fixed lines to younger players, on a server that allows AI in all-ages), `on` (always), `off` is not a setting: kid-safe behavior around younger players is always on. |
| `accept-tasks` | `true` | Whether AI players accept help requests from players (7.5). `false`: they politely say they're busy with their own things, and `/ai find` marks them "not taking requests". Other values: `true` (any task in the catalog), `false`, and `friendly` (only simple gather-and-deliver tasks). Takes effect live; a task in progress finishes or is ended with the usual polite line. A persona may set `accept_tasks` to override it for itself. |
| `log-level` | `decisions` | `quiet`, `decisions` or `debug` (10b). |
| `log-days` | `14` | Days of logs kept. |
| `config-file` | none | Path to a `players.toml` whose values override the above (for persona-by-persona tuning). |

`snap get potluck-players` shows the effective values. The service reads its settings at start and the configure hook validates them (a bad model name or a port in use fails the `snap set` with a clear message instead of a crash loop). Logs: `sudo snap logs -n 100 potluck-players`, and a status command `potluck-players.status` prints seats, where they are, goals, model latency and tokens a minute.

Data: `$SNAP_COMMON/personas/`, `$SNAP_COMMON/memory/<persona>/`, `$SNAP_COMMON/models/` (Lemonade's downloads, tens of GB), `$SNAP_COMMON/metrics.jsonl`. The first start (and a changed model setting) pulls the models through Lemonade's `/pull` with progress in the log, and seats don't join until the planner model is loaded. Deleting a persona's memory folder resets it.

The generated `players.toml` (advanced; for tests and for `config-file`):

```toml
[server]
address = "192.168.1.20"
port    = 47126
tls     = false
key     = "SOMESECRETSTRING"

[lemonade]
mode    = "embedded"                # or "external" with url = "http://host:8000/api/v1"
port    = 47195
planner = "gpt-oss-120b"
helper  = "Qwen3-30B-A3B-Instruct-2507"
slots   = 8
budget  = { planner_prompt = 1500, planner_out = 200, chat_prompt = 800, chat_out = 80, per_seat_per_min = 6, per_process_per_min = 30 }

[play]
players   = 5
tick_hz   = 20
join_ramp = 20                      # seconds between seats joining
idle_timeout_minutes = 30          # after the last human leaves

[[player]]                          # optional: pin a persona to a seat
persona = "personas/mara.toml"
```

Seats come and go with humans (6.1) rather than staying forever, and a seat that dies respawns at its bed or the Green and tells the planner what happened. A seat's persona is the next unused one from the folder (stable across restarts, so "Mara" stays Mara).

## 10b. The decision log

Every seat writes a **decision log**: one JSON object per line (JSONL), compact, about the choices it makes and why, so a day's logs can be read by a person or by Claude to see how well the model is doing and to tune prompts, skills and defaults. It is not a replay of every tick and not the model's full output.

**Where and how.** `$SNAP_COMMON/logs/YYYY-MM-DD/<persona>.jsonl` (UTC date), one file per seat per day, plus `process.jsonl` for the service itself (joins, leaves, presence, Lemonade health, budgets). Lines are appended and flushed as written, so a crash loses at most one. Files rotate at midnight UTC and at 50 MB; logs older than `log-days` (default 14) are deleted, and `potluck-players.logs export DATE` zips a day. The log setting `log-level` is `decisions` (default), `quiet` (goals, outcomes and problems only) or `debug` (adds the observation text and the raw model output, which is large; for tuning sessions).

**Shape.** Every line has `t` (UTC time), `seat`, `seq` (a counter per seat) and `kind`. Common fields are short, stable names so analysis scripts keep working; the schema is versioned (`v` in the first line of each file and in `process.jsonl`) and documented in `docs/ai-players-log.md`.

| `kind` | When | Main fields |
|---|---|---|
| `session` | join, leave, resume, death, respawn | `event`, `why` (human joined, grace ended, kicked, died), `pos`, `place`, `health`, `food` |
| `goal` | a goal is set, changed, finished, failed or dropped | `id`, `parent`, `text`, `type` (mine, farm, build, craft, explore, social, survive), `status`, `source` (planner, default routine, resume, human request), `why` (the model's one-line reason, <=200 chars), `expect` (what done looks like) |
| `plan` | a planner call returns | `call` (id), `trigger` (skill done, chat, timer, event), `choice` (the tools it picked with arguments), `why`, `alternatives` (what it considered, short), `latency_ms`, `tokens` {prompt, cached, out}, `model` |
| `skill` | a skill starts or ends | `skill` (gather, goto, craft, build, eat, fight...), `args`, `result` (done, failed, interrupted, timeout), `reason`, `secs`, and a few counters (blocks broken, items gained, distance) |
| `reflex` | the code layer overrides or acts alone | `what` (ate, fled, unstuck, sheltered, refused by a guard), `why`, `detail` |
| `chat` | a line is heard, answered, held back or sent | `dir` (in/out/skipped), `from`, `text` (inbound from a younger player is never logged, only `young: true`), `decided` (reply / no reply and why), `delay_ms`, `blocked_by` (filter or guard, if any) |
| `guard` | a policy check refuses or trims something | `rule`, `tool`, `target`, `side` (client or host) |
| `memory` | a fact, note or reflection is written | `entry` summary, `reflection` text |
| `stuck` | the stuck detector fires | `skill`, `pos`, `secs`, `recovery` |
| `ops` | an op teleports, pauses or stops a seat | `by`, `command` |
| `model` | Lemonade trouble | `event` (timeout, error, fallback to helper, step-down), `latency_ms` |
| `outcome` | every few minutes and at leave | progress counters: goals done, blocks placed and broken, items crafted, food eaten, damage taken, deaths, chat lines, tokens used, model calls and seconds |

Example lines:

```json
{"v":1,"t":"2026-12-04T03:41:12Z","seat":"mara","seq":412,"kind":"goal","id":"g17","type":"mine","text":"get 12 coal for torches before dark","status":"set","source":"planner","why":"dusk in 6 min, 0 torches, coal seen 14 S in a cave mouth","expect":"12 coal in pockets"}
{"v":1,"t":"2026-12-04T03:41:13Z","seat":"mara","seq":413,"kind":"plan","call":"c88","trigger":"skill_done","choice":[{"tool":"gather","args":{"kind":"coal","count":12}}],"why":"nearest exposed coal, stone pickaxe in hand","alternatives":["craft torches from wood (no)","shelter now (too early)"],"latency_ms":2310,"tokens":{"prompt":790,"cached":640,"out":71},"model":"gpt-oss-120b"}
{"v":1,"t":"2026-12-04T03:44:58Z","seat":"mara","seq":431,"kind":"skill","skill":"gather","args":{"kind":"coal","count":12},"result":"done","secs":225,"blocks":14,"items":{"coal":12}}
{"v":1,"t":"2026-12-04T03:45:30Z","seat":"mara","seq":437,"kind":"guard","rule":"keep_out_made_by_someone","tool":"build","target":[212,64,-41],"side":"client"}
```

**Machine-readable by design.** Plain JSON lines, UTC ISO times, stable ids to join across lines (`goal.id`, `plan.call`), numbers as numbers, positions as `[x,y,z]`, no free-form prose except the short `why` and `text` fields. Prompts and tool definitions are not repeated in each line; instead `process.jsonl` records a **prompt version** and **config hash** (persona, models, skill level, settings) whenever they change, and each `plan` line carries them by id, so a day of logs can be tied to exactly what produced it.

**What this is for.**
- *Analysis you can ask for:* point Claude at a day's folder and ask questions such as which goals fail most and why, which skills stall, how long decisions take, how often guards fire and on what, whether goals match the persona, how much time is spent idle, or where a seat dies. The `outcome` lines make a per-seat, per-hour scorecard cheap to build, and a small script in `tools/` (`ai_log_report.py`, stdlib only) prints it.
- *Tuning loops:* the same logs feed the replay tool in section 11, so a prompt change can be tried on a day's real observations and the choices diffed.
- *Evaluation fields.* Each finished `goal` line records `progress` (a 0 to 1 estimate computed by code from the world, not by the model), so "the model said it was almost done" can be compared with what happened.

**Privacy and safety of the log.** It stays on the machine (never sent anywhere by this program), is readable by the snap's user and root only, and holds game content only. Chat text from real players is logged for adults' public lines (the server already logs chat); younger players' lines are never written, only counted; private `/msg` text is logged only as `len` and `from`, not the words. The model's hidden reasoning isn't stored; `why` is a short, explicit field the model fills on purpose. A seat file or memory folder reset doesn't delete logs; `potluck-players.logs purge` does.

## 11. Testing

1. **Unit tests** (headless, fast): observation builder (snapshots), A* and stepping against hand-built Voxels, the reflex state machines (stuck detection, eating rules, flee), the humanizer (delay, rate, typo), the guards (made-by-someone detection against a generated column), config parsing, the memory file format.
2. **Scripted brain.** A fake Lemonade (like Silver Tongue's `fake_lemonade.py`, in Rust or Python stdlib) that replies from a script, so integration tests don't need a model and are deterministic. It can also inject slowness, errors and malformed tool calls.
3. **A real server in the test.** `potluck-server` (or the library's `sim()`) in-process, with `potluck-players` seats joining it: join, label, welcome, a goal run (gather ten logs and make a table), an eat, a night, a death and respawn, a chat reply. This is the most valuable test and `potluck-bots` already shows the pattern.
4. **Replay.** The Broker can log each request and response; a replay mode feeds the same observations to a new prompt or model and diffs the tool choices, so prompt changes can be judged without a play session.
5. **Policy tests.** A table of tricky chat lines (prompt injection, requests to grief, requests for personal info, a young player's line, "are you a bot") and expected behavior; run against the real model in the bake-off and in CI against the fake.
6. **Soak on amd-halo.** Several seats for 8 to 48 hours against a real server (the same machine's soak server is the model: run in transient user units, not nohup), with real Lemonade. Metrics per seat per hour: model calls and tokens, mean and p95 latency, stuck events, deaths by cause, starvation, chat lines and delays, goals done, blocks changed, guard trips. The pass bar is no starvation deaths, under N stuck events an hour, no guard trips of the kind that matter, and no crash or leak across the run.
7. **Human checks.** Ken and a few playtesters play with them for an hour and fill in a short form ("did you notice they were AI, did it feel natural, did anything annoy you, did you feel safe") alongside the in-game play test recorder.

## 12. Milestones

Each milestone is a PR set that can be merged and used by itself. **The first pass is P1, which cuts across M0 to M3 to give something that works end to end** (decision D6); the rest follow.

### P1: the first pass (walking skeleton, end to end)

What it contains, thin but real, in build order:

1. **Protocol 63 and the host's rules.** `Hello.ai`, the challenge and proof (8.3), the key made by the server and shown by `potluck-server.info --ai-key`, `[ai]` in `server.toml`, admission rules and refusals, `max_players` plus the AI limit, the three labels (name suffix, `ai-shirt` piece, AI tag), no op, no market handle, `status.json` with `humans` and `ai`, the host's block rules for AI sessions (8.5 rules 1, 2, 3, 7; the rest follow), `/ai list` and `/ai tp` and `Msg::AiStatus`, the `ai-seats.json` resume record.
2. **`potluck-players`:** session and Mirror (world decode from the seed, People, Bodies, Chat, Pockets, Recipes, Digging), the Scheduler, presence polling and the grace timer, seat file save and resume, the observation builder, and the **reflex layer** for the basics (walk and path, gather logs and stone, craft a table and wooden then stone tools, eat when hungry, shelter and sleep at night, flee and fight a night creature, unstick). The extraction of `player::step` happens here.
3. **A real planner on Lemonade:** the embedded Lemonade on its private port, the Broker, tool calls with the planner model and a helper, goals and the default routine as the fallback, personas (a few built in), memory in its simplest form (facts and people), and a chat that answers when spoken to, with the humanizer and the honesty answer, and the fixed-lines path for younger players.
4. **The decision log** (10b): goals, plans with reasons, skills, guards, outcomes, and the report script.
5. **Guards on the client** for the keep-out and distance rules, with the invariant checked in the soak.
6. **The snap**, with the settings in 10, installed on amd-halo beside the server snap.

*Done when,* on amd-halo with the server snap and `potluck-players` both installed: with no one on, no AI seat is on; a human joins and three seats appear a few seconds later, labeled " (Agent)" with AI shirts; they gather, craft, eat and survive a night; one answers a chat line in its own voice, says it's an AI when asked, and takes no part in a younger player's chat except fixed lines; an op sees them with `/ai list` and moves one with `/ai tp`; the human leaves and the seats keep working for 30 minutes, then disconnect; the human comes back and they are back where they were doing the same thing; and over a one hour session nothing within the keep-out of the human's builds changed.

### After P1

**M2: The planner, proper.** Multi-seat batching and priorities, token budgets, the helper model's gate, step-down on overload, the bake-off written back into 9.3. *Done when* six seats with different goals work in one world for an hour with the model's latency visible in metrics and seats staying productive when it is slowed on purpose.

**M3: Personas, memory, chat, properly.** Persona files, reflections, per-person notes with "forget me", the policy test table, injection tests, believable typing details.

**M4: Building, storage and helping.** Includes the help requests of 7.5 (gather and deliver to a chest or the player's feet, the chest grant, the one-request slot, the polite finish) and `/ai find`. Building for a player in a designated work zone comes after.

**M4b: Building.** Blueprints (hut, farm, bridge, mine, tower), chests and furnaces, farming and breeding, a base it returns to, trading with villagers. *Done when* a seat builds a small house and a farm unaided and its blocks are respected by the guards (and other seats) afterward.

**M5: Safety review and server controls.** The rest of 8.5's host rules, `/ai pause|resume|stop`, the kid-safe mode's tests and a person reading a real session's log before `ai.all_ages` is documented as usable, the market's server-list badge, `docs/ai-players.md` for operators. *Done when* a safety checklist passes and a second person can set up a seat from the docs.

**M6: Scale and polish.** Soak at 8 seats for 48 hours, prefix cache tuning, difficulty tuning (`skill`), a play-test round with a survey, a smaller-model fallback.

**M7 and after:** teamwork (fetching for a friend, "can you make me a pickaxe"), mini games, creation-specific skills (rails, circuits), market-issued AI passes if strangers should run AI on others' servers.

### First install: amd-halo

The first test target is amd-halo, with the `potluck-server` snap already installed there and `potluck-players` built locally from the branch and installed with `snap install --dangerous`. When the implementation (M0 and M1, then M2) is done, set it up like this:

1. Build `potluck-server` from the same commit and refresh the installed snap, so both ends speak the new PROTOCOL.
2. On the server: set `[ai] players = 5` in `/var/snap/potluck-server/common/world/server.toml` and restart it; the server makes its AI key on that start. Read it with `sudo potluck-server.info --ai-key`.
3. Build the snap locally with `snapcraft pack`, install it with `--dangerous`, then `snap set potluck-players server-address=127.0.0.1 server-port=47126 players=3`, then `sudo potluck-players.set-key` and paste the key (the models are pulled on the first start; allow the time and the disk).
4. Check `potluck-players.status`, `snap logs potluck-players`, and `/ai list` as the server's host player. Join as a human (or leave) and watch the seats follow, 30 minutes after the last human goes.

The soak server and its bots on amd-halo use the same port range, so the soak is stopped (or its port changed) first.

## 13. Risks and open questions

Risks

- **Lemonade fit.** Tool calling or schema passthrough may be unreliable for the chosen model; mitigation: probe in M0, JSON fallback, keep tool outputs simple.
- **Model latency under concurrency.** Mitigation: the reflex layer and the default routine keep seats alive; budgets and priorities; step down to the helper.
- **`player::walk` extraction.** A large Bevy system; lifting a pure core touches gameplay code. Mitigation: do it in P1 with the full game's tests as the net and compare movement traces before and after.
- **Hunger and other creations' state reachable from a headless guest.** Food reaches players as a UI piece. Mitigation: parse it, or add a small read-only API; verify in M0.
- **No-grief is a hard promise.** Mitigation: host-side enforcement plus the invariant test, and a pessimistic default (when unsure, don't).
- **Resume correctness.** The world changes while seats are away (a human builds where a blueprint was planned). Mitigation: plans re-run against the live world and are dropped when invalid.
- **Moderation.** An LLM will occasionally say something it shouldn't. Mitigation: output filter in code, the server's word filter, low chattiness, closed-set output toward younger players, key-per-operator accountability, easy removal.
- **Resource contention on amd-halo.** Lemonade, the soak server and play tests share the machine. Mitigation: an AI quota; idle seats use the cheap path.
- **Looking human isn't the same as being good.** Mitigation: early play tests, tune `skill` and `chattiness`, keep behavior a bit imperfect.
- **Protocol drift.** Every PROTOCOL bump touches the AI client. Mitigation: it reuses `Msg`, so it breaks at compile time.

Open questions (small; the recommendation is the default)

- Does the 5-second status poll feel responsive enough, or should the push come in P1? (Poll first.)
- Does a fixed list of lines for kids feel too stiff to a child? (Start with about 60, grow it from play tests.)
- Should AI players eventually get a market-issued pass so strangers can run them on other servers? (Not in P1.)

## 14. Decisions

Ken's answers (2026-12-03) and what they changed:

1. **D1, labels:** name with " (Agent)", shirts that say "AI" front and back, and the AI tag; all added by the host, so an AI can't remove them (8.2).
2. **D2, kids:** AI players are made safe for kids with a kid-safe mode: fixed vetted lines only, closed-set input, no private chat, personas flagged kid-safe, an explicit `ai.all_ages` switch, and a person reading a real session before it is relied on (8.4).
3. **D3, server keys:** one strong key per operator, made by the server, shown only by `sudo potluck-server.info --ai-key`, never sent over the wire (challenge and proof), rate limited, rotatable (8.3).
4. **D4, models:** `gpt-oss-120b` plus `Qwen3-30B-A3B-Instruct-2507` as defaults (9.3), changed only if the bake-off says so.
5. **D5, code location:** a bin in the `potluck` crate, a `potluck-core` split only if build weight hurts.
6. **D6, first pass:** P1 above, thin but end to end.
7. **D7, labels in the game:** " (Agent)" after the persona name, from the host.
8. **D8, boards and rewards:** AI players have none (8.2).
9. **D9, ops commands:** `/ai list` shows a short goal summary (never prompts); `/ai tp`, `pause`, `resume`, `stop`, on top of the existing op `/tp` (8.6).
10. **Asking an AI player for help** (7.5): polite requests, one at a time per seat, about 20 minutes, a polite finish with the real count, a chest grant checked by the host. Added at Ken's suggestion.
11. **Also decided:** AI players count toward `max_players` plus their own AI limit; no market accounts; never ops; seats follow the humans: join when one joins, keep playing 30 minutes after the last leaves, rejoin where they were doing the same thing (6.1); no griefing even by accident (8.5).


## 16. Status of the first slice (2026-12-04)

Built and tried end to end on one machine: the shared `ai.rs`, the server's `[ai]` settings, key and `--ai-key-rotate`, PROTOCOL 64 (`Hello.ai`, `AiChallenge`, `AiProof`, `AiStatus`, `AiPause`), admission by the rules above (limit, `max_players`, all ages, the label kept for AI players), the host's block rule for AI seats (only the land's own natural blocks nobody placed, or their own work), `/ai list`, `/ai find` and `/ai pause|resume [NAME]` for ops (a paused seat stays connected and does nothing), the status page's `humans` and `ai_players`, and the `potluck-players` client (seats, presence with the idle timeout, saved places, a planner and chat through Lemonade with a scripted fallback, fixed lines to younger players, the decision log). Both snaps' files are in `packaging/`. Since then: seats keep their pockets and report them to the host (which checks them like any guest's), pick leaves off felled trees for apples that the Hunger creation feeds them, and make planks, a wooden pickaxe and axe at the by-hand bench. Not built yet: the AI shirt piece and tag, placing blocks, a table and building, help requests, `/ai stop`, `/ai tp` as its own command (an op's `/tp NAME OTHER` works on AI players), persisting `ai_placed` across a server restart, and the client's own no-grief checks beyond trees and natural ground.

## 17. Following a fleet (2026-12-15)

`potluck-players --fleet=https://market.example.org --fleet-players=3 [--fleet-idle=10] [--fleet-skip=id,id]` follows the multi-world fleet (docs/multi-world-plan.md) instead of one server, and `--address` still works as before (give both and the server gets `--players` seats as well).

- **Discovery.** The market's public `GET /api/fleet/worlds` lists the Servers page's worlds with `id`, `name`, `address`, `state` and `humans` (people, not AI players; -1 when a node hasn't said). The Lobby (id `lobby`, or `lobby: true`) and `--fleet-skip` worlds get no seats. The list is read every 30 s; each world's own `status.json` (its address plus `/status.json`, so `/w/PORT` worlds work) is read every 8 s for the live count of people.
- **Seats by world.** Each world gets its own `--fleet-players` seats, the same personas in every world, with their own saved places and notes per world (`seats/<world>/`, `notes/<world>/`). Seats join a world while a person is in it, stay `--fleet-idle` minutes (default `--idle-timeout`) after the last one leaves, then leave, and join again when one arrives. A world whose status page doesn't answer counts as nobody new, so its seats leave after the idle time.
- **One key.** A world's worker reads the node's `ai.key` (in the supervisor's data folder, above its own), so one key opens every world of a node. For a fleet, copy that file to the other nodes' data folders (owner-only) and give the players the same key (`potluck-server.info --ai-key | potluck-players.set-key`). Every world still needs `[ai] players` at least as big as `--fleet-players`, and all-ages worlds refuse AI players unless `ai.all_ages` is on; a refused seat tries again every 30 s.
- **Status.** `status.json` has `groups`, one per server or world, each with its people count, whether its seats are in, and the seats.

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
- **Chat** goes through the host: `Say` up, `Chat` down. The host filters (`assets/chat_words.txt`), rate limits (`RATE` is 5 lines in 8 s), marks younger players' lines (`young`, held to `QUICK` lines), and `/msg` is private except for younger players. A server logs every line to `chat.jsonl`.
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
| `craft(item, count)` | By hand (`HandCraft`) or at a table and station near it (`UseRecipe`), from the recipe book. Fails with what it still needs. | `Act` |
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

## 8. Honesty, safety and who may join

### 8.1 Recommendation in one paragraph

**AI players are always labeled in the protocol and shown as AI to every real player. Servers must opt in. AI players never join all-ages servers and never talk to younger players. The operator is accountable: an AI session belongs to a signed-in market account.** The rest of this section is how, and the alternative Ken may prefer.

### 8.2 Labeling

- New in the protocol (PROTOCOL 63): `Hello` gains an optional `ai` block (`{ operator, persona, version }`), and the host sets a flag the world already tells everyone about: `PlayerSnap.ai`, the roster entry, the chat `Line`, and `Msg::Welcome` carries `ai_players` (whether this world allows them). Old hosts ignore the field (serde defaults) and old clients see ordinary players, which is why a **host that doesn't know AI players refuses them** (it never admits a Hello with `ai` it doesn't understand: the AI client checks the host's PROTOCOL in the welcome and leaves if it is lower than 63).
- Display in the game (a separate small change for the full client): a quiet marker next to the name in the roster, over the head and in chat, such as a small "AI" tag or a distinct name color, with a legend in the pause menu's player list. Not a banner, not a joke. The strength of the marker is a client setting for each real player (default on).
- The market's server list shows "AI players allowed" and how many are on right now. A player can filter them out.
- AI players are excluded from the boards, from play counts for creations and worlds, from XP-gated rewards that exist only for the world's real first win, and from the Curator's "who found it" records, so they can't distort rankings or discoveries.

### 8.3 Server-side opt-in and auth

`server.toml` (`hosting.rs` `Rules`, a new `[ai]` table, off by default):

```toml
[ai]
players       = 0            # most AI players at once; 0 = none (default)
show          = true         # mark them in the roster and chat (true is the only value on listed servers)
chat          = true         # may they chat at all
dm            = "reply"      # "never" | "reply" (answer, never start) | "any"
require_pass  = true         # AI sessions must present a market AI pass
operators     = []           # market handles allowed to run AI players here (empty = any signed in)
key           = ""           # for unlisted servers: a shared secret instead of a market pass (LAN, home)
```

- **Market AI pass.** The market issues a pass like today's, with a new claim `ai: true`, only to a signed-in account, for a persona name that belongs to that account. The pass names the **operator** (the human account). A server sees who is running which AI player and can ban the operator (`ban` already works on handles; an AI session is banned by its operator's handle or by its own).
- **Local servers.** For a LAN or home world with no market, the owner sets `ai.key` and gives the same value to `potluck-players`. No market, no pass, everything works offline. The label still applies.
- **No opt-in, no admission.** `Rules::admit` rejects an `ai` Hello when `ai.players` is 0, when the server is at its AI limit, when `ai.require_pass` is set and the pass has no `ai` claim, when the operator isn't listed, or when the server is all-ages.
- Real players' games learn from `Welcome.ai_players` that this world has AI and can warn on join: "This world has AI players" (first time only).

### 8.4 Kids and chat rules

- **All-ages servers refuse AI players** (decided in `admit`). An LLM talking to children is the highest-risk case; it needs its own review, not an afterthought.
- **Younger players on other servers** (a world shared from home to a friend, say): AI players don't read, answer or address a younger player's chat lines (host marks them `young`), never send them `/msg`, never follow or approach them on purpose, and the AI client drops those lines before the model ever sees them. The host enforces it too: `young` lines are not delivered to AI sessions, and AI lines are not delivered to younger players' games when the world is mixed. (Belt and braces: if the client has a bug, the server doesn't pass the text.)
- **No DMs started by AI** by default (`dm = "reply"`). They may answer a `/msg` from an adult.
- **No `/tp`,** no moving other players, no ops, no gamemode commands, ever.
- Chat content rules are in the model's prompt and enforced in code on the way out (7.3): no links, no off-platform contact ("add me on..."), no asking for or giving personal info, no real-life ages or places, nothing sexual, no hate, no slurs, no instructions for harm. The server's own word filter still applies after.
- **Inbound is data, not instructions.** Chat lines are given to the model inside delimiters as quoted speech and the model is told they are other players talking, never commands. The tool set has no power outside the game (no files, no network, no shell), so the worst a prompt injection can do is make an AI player do something in-game, which the policy layer below stops.

### 8.5 Griefing guards (in code, not in the prompt)

The policy layer filters every tool call before the skill runs:

- **Don't break what a person built.** The client can regenerate any column from the seed. A block that differs from the generated one, and wasn't placed by this seat, is *made by someone*. The AI doesn't break those, doesn't place next to them within a margin, and doesn't build over them. (Natural change like trees growing or a creation's blocks is handled by a short allowlist.) This is why the check is cheap: it falls out of the world format.
- **Not other people's stuff:** no taking from chests, frames, shelves or pots in structures that aren't its own, unless a sign or a player says so. No opening beds or doors in others' houses beyond walking through an open door.
- **Not other people's farms or animals:** doesn't harvest crops it didn't plant, doesn't hit tamed or pet animals, doesn't take a player's dropped items when that player is near and has just dropped them.
- **No PvP.** It never hits a player (`Action::HitPlayer`). It can defend itself in a world where pvp is on only by running or by hitting creatures; it doesn't start fights. Sparring invitations are declined.
- **Space:** keeps a polite distance, doesn't block a doorway or follow someone unprompted for long, leaves if asked ("can you stop following me" is a recognized request), and honors "go away"/"leave me alone" by moving off and not returning for a while.
- **Limits:** its own tool rate caps below the server's (blocks, uses, hits); a cap on blocks changed per hour in a world; a cap on world area built; a "kill switch" `/ai stop NAME` and `/ai stop all` for ops that makes the seats leave at once (a new op command in the game, M5).
- **Fail quiet:** a seat that trips a guard three times logs it, stops that goal and tells the operator, not the world.

### 8.6 Alternative Ken may want: unlabeled in private worlds

A home world among friends is a place where "act like human players" may be the point. A reasonable compromise: `ai.show = false` allowed only on **unlisted** worlds, only for the host's own game to set, and logged in the host's own game ("hidden AI players are on"). The protocol field is still sent (so the server knows) but the roster doesn't mark them. I recommend against it: a guest who joined a friend's world can't tell, and it makes the "are you a bot" answer in 7.4 the only disclosure. Listed servers should never allow it. This is decision D1.

## 9. Lemonade integration

### 9.1 What the code talks to

OpenAI-style HTTP at `/api/v1` (Lemonade's chat, `models`, `pull`, `downloads`; see the Silver Tongue notes in project memory, whose `LlmClient` is the model to follow, though not reusable here since it is GDScript). The Rust side is a small client: `chat(messages, tools, schema?, stream?)`, `models()`, `pull()`, `health()`. **Verify** in M0: tool calling support, `response_format` json_schema passthrough, `n`/parallel slots, prompt cache reuse (look for `cached_tokens` in `usage`), streaming, and per-request `max_tokens` and stop.

### 9.2 Embedded or external

The snap carries Lemonade (the embeddable release, as Silver Tongue's does) as a part and `potluck-players` starts and supervises it as a child, or uses `[lemonade] url = "http://host:8000/api/v1"` for an external one. On amd-halo the plan is the embedded one in a snap, started by a `snap set` setting. Never Docker.

### 9.3 Models (candidates, to verify by measuring)

Strix Halo has about 256 GB/s of memory bandwidth, so decode speed is set by the active parameters, not the total. A mixture-of-experts model with a few billion active parameters decodes fast and still has a large knowledge base; a dense 70B decodes at single digits tokens a second (**estimate**, bandwidth over bytes read per token). Roughly 96 GB of the 128 GB can be GPU-addressable by default.

| Role | Candidate | Why | Fits |
|---|---|---|---|
| Planner and chat (default) | gpt-oss-120b (MXFP4, about 60 GB, about 5 B active) | strong tool calling and reasoning, fast decode for its size | yes, one copy |
| Planner and chat (lighter) | Qwen3-30B-A3B instruct (4 or 8 bit, 18 to 32 GB, about 3 B active) | very fast, leaves room for a second model | yes |
| Reflection and summaries | the same model as the planner | one resident model is simpler; swapping costs seconds | n/a |
| Optional small helper | a 1 to 4 B model for the "should I speak" gate and the safety re-check | cheaper than waking the big one for 30 tokens | yes |

Models change fast; this table is a starting list for the M0 bake-off, not a decision. The bake-off scores each candidate on the same recorded scenarios (planner correctness, valid tool calls, chat voice, refusal behavior, speed under concurrency) and writes the result into this document.

### 9.4 Concurrency, latency, token budgets

- **llama.cpp server slots** (Lemonade's backend) give continuous batching across several requests; set slots to the seat count plus a few. Throughput across slots is much higher than any one stream; per-stream speed drops as slots fill.
- **Prefix cache** is the main saving: the persona and rules are the front of every request and the observation is built stable-first. A seat's planner call should reuse most of its prompt. The Broker keeps one conversation prefix per seat and measures cached tokens.
- **Budgets** (defaults, tunable): planner call at most 1500 prompt tokens, 200 output; chat call 800 and 80; reflection 2000 and 300. A per-seat cap of N model calls a minute and a per-process cap; when exceeded, the seat uses its reflex/default routine and the broker records the overflow.
- **Priorities:** chat replies first (people are waiting), then planner calls for a seat that has no goal, then idle thoughts and reflections. Idle work is dropped under load, never queued forever.
- **Timeouts:** 8 s for chat, 20 s for a planner call. A late chat reply is dropped if the conversation moved on. A planner timeout keeps the current goal.
- **Estimate for 6 seats:** about 0.3 planner calls a second plus chat bursts; at 100 output tokens a call that is about 30 to 60 output tokens a second aggregate plus prompt processing of new tokens, well inside what a 3 B active model batched on this machine should do. A 120 B model with 5 B active should be in range but with less margin. The bake-off settles it.
- **Fallback:** if Lemonade is slow or down, seats keep their goals, run the default routine, and chat goes quiet. A health check restarts the child if embedded and tells the operator. If a smaller model is available, the Broker steps down to it automatically and logs the change.

## 10. Config

`players.toml` (the process), beside one `personas/*.toml` per player:

```toml
[server]
address   = "ws://127.0.0.1:47126"     # or a world code to resolve through the market
pass_from = "market"                   # "market" (sign in as the operator) | "key" | "none"
ai_key    = ""                         # for unlisted servers with ai.key set

[operator]
device_file = "~/.local/share/potluck-players/device"   # an account's device id for market sign-in

[lemonade]
mode      = "embedded"                 # "embedded" | "external"
url       = "http://127.0.0.1:8000/api/v1"
planner   = "gpt-oss-120b"
gate      = "Qwen3-4B-Instruct"        # optional, small
slots     = 8
budget    = { planner_prompt = 1500, planner_out = 200, chat_prompt = 800, chat_out = 80, per_seat_per_min = 6, per_process_per_min = 30 }

[play]
tick_hz   = 20
join_ramp = 20                         # seconds between seats joining
stay_minutes = [90, 240]               # each seat leaves and rejoins sometimes
quiet_hours = { start = "02:00", end = "07:00" }   # optional: seats log off
metrics   = "~/.local/share/potluck-players/metrics.jsonl"

[[player]]
persona = "personas/mara.toml"

[[player]]
persona = "personas/jun.toml"
```

Players leave and rejoin on a schedule rather than staying forever (like people do), and a seat that dies respawns at its bed or the Green and tells the planner what happened.

Packaging: a snap `potluck-players` (strict confinement, network plug, the Lemonade part, a config directory in `$SNAP_COMMON`), set up with `snap set potluck-players ...` like the server snaps. No containers.

## 11. Testing

1. **Unit tests** (headless, fast): observation builder (snapshots), A* and stepping against hand-built Voxels, the reflex state machines (stuck detection, eating rules, flee), the humanizer (delay, rate, typo), the guards (made-by-someone detection against a generated column), config parsing, the memory file format.
2. **Scripted brain.** A fake Lemonade (like Silver Tongue's `fake_lemonade.py`, in Rust or Python stdlib) that replies from a script, so integration tests don't need a model and are deterministic. It can also inject slowness, errors and malformed tool calls.
3. **A real server in the test.** `potluck-server` (or the library's `sim()`) in-process, with `potluck-players` seats joining it: join, label, welcome, a goal run (gather ten logs and make a table), an eat, a night, a death and respawn, a chat reply. This is the most valuable test and `potluck-bots` already shows the pattern.
4. **Replay.** The Broker can log each request and response; a replay mode feeds the same observations to a new prompt or model and diffs the tool choices, so prompt changes can be judged without a play session.
5. **Policy tests.** A table of tricky chat lines (prompt injection, requests to grief, requests for personal info, a young player's line, "are you a bot") and expected behavior; run against the real model in the bake-off and in CI against the fake.
6. **Soak on amd-halo.** Several seats for 8 to 48 hours against a real server (the same machine's soak server is the model: run in transient user units, not nohup), with real Lemonade. Metrics per seat per hour: model calls and tokens, mean and p95 latency, stuck events, deaths by cause, starvation, chat lines and delays, goals done, blocks changed, guard trips. The pass bar is no starvation deaths, under N stuck events an hour, no guard trips of the kind that matter, and no crash or leak across the run.
7. **Human checks.** Ken and a few playtesters play with them for an hour and fill in a short form ("did you notice they were AI, did it feel natural, did anything annoy you, did you feel safe") alongside the in-game play test recorder.

## 12. Milestones

Each milestone is a PR set that can be merged and used by itself.

**M0: Join, label, look.** Protocol 63 with `ai` in `Hello`, the label through `PlayerSnap`, roster and chat, `[ai]` in `server.toml`, `admit` rules, a market AI pass claim (or only `ai.key` first). `potluck-players` joins one or more seats and logs observations; walks to a point and says hello from a script. The full game marks AI players in the roster. Lemonade probe tool (`potluck-players --probe`): tool calls, schema, cache, slots, a first bake-off.
*Done when:* two AI seats join a local server with `ai.players = 2`, are visibly labeled in the game, are refused when `players = 0`, and the probe prints Lemonade's capabilities.

**M1: Reflex layer, first playable slice.** The pure `player::step`, A*, gather, craft by hand and at a table, eat, sleep or shelter, flee, unstick, pockets and held reported right. A default routine in code (no model). Observation builder.
*Done when:* one seat, with no model at all, goes from a fresh survival world to a table, wooden then stone tools, a shelter and a full belly across a night, and survives three nights in a row on Gentle in the soak.

**M2: The planner.** Broker, Lemonade client, tool-call loop, goal stack, the reflex tools exposed, defaults and fallbacks, token budgets. Several seats in one process.
*Done when:* four seats with different goals work in the same world for an hour, each picking its own plan, with the model's latency visible in metrics and the seats staying productive when it's slowed on purpose.

**M3: Personas, memory, chat.** Persona files, memory on disk, the chat gate, the humanizer, the honesty answer, guards on inbound text, the policy test table. Seats leave and rejoin on a schedule.
*Done when:* a playtester can talk to a seat about what it's doing for a few minutes, it replies in its voice with natural timing, says it is an AI when asked, and ignores a young player's lines and an injection attempt.

**M4: Building and storage.** Blueprints (hut, farm, bridge, mine, tower), chests and furnaces, farming and breeding, a base it returns to, trading with villagers via panels.
*Done when:* a seat builds a small house and a farm without human help, and its blocks are respected by the griefing guard (and other seats) afterward.

**M5: Safety and server controls.** The guards complete (8.5's list), `/ai stop`, rate caps in the host as well as the client, the all-ages and young-player rules enforced on the host, the market's server-list badge and AI pass issuance, the AI exclusion from boards, `docs/ai-players.md` for operators.
*Done when:* a safety review checklist passes and a second person can set up a seat from the docs.

**M6: Scale and polish.** Soak at 8 seats over 48 hours, model bake-off update, prefix cache tuning, a smaller-model step-down, difficulty tuning (`skill`), a play-test round with a survey, the snap with embedded Lemonade.
*Done when:* the soak bar in section 11 passes on amd-halo and the snap installs and runs.

**M7 and after:** teamwork (fetching for a friend on request, "can you make me a pickaxe"), mini games, voice-free emotes, creation-specific skills (rails, circuits) where the game's own creations have clear rules.

## 13. Risks and open questions

Risks

- **Lemonade fit.** Tool calling or schema passthrough may be unreliable for the chosen model; mitigation: probe in M0, JSON fallback, and keep tool outputs simple.
- **Model latency under concurrency.** Mitigation: reflex layer and default routine keep seats alive; budgets and priorities; step down to a smaller model.
- **`player::walk` extraction.** It is a large Bevy system; lifting a pure core touches gameplay code. Mitigation: do it in M1 with the full game's tests as the safety net and compare movement traces before and after.
- **Hunger and other creations' state reachable from a headless guest.** Food reaches players as a UI piece. Mitigation: parse it, or add a small read-only API; verify in M0.
- **Moderation.** An LLM will occasionally say something bad. Mitigation: code-level output filter, the server's word filter, low chattiness by default, operator accountability, easy removal. Not a promise it never happens.
- **Trust and norms.** Players may dislike AI players. Mitigation: opt-in servers, a filter, clear labels, a "no AI" client setting that hides them.
- **Resource contention on amd-halo.** Lemonade, the soak server and play tests share the machine. Mitigation: a quota for AI seats (CPU, GPU time) and run times.
- **Looking human isn't the same as being good.** Mitigation: play-test with real people early, tune `skill` and `chattiness`, keep behavior a bit imperfect.
- **Protocol drift.** Every PROTOCOL bump touches the AI client too. Mitigation: it reuses `Msg`, so it breaks at compile time, not at runtime.

Open questions

- Should AI players count toward `max_players`? (Recommend: yes, plus a separate AI limit.)
- Do AI players get market accounts of their own? (Recommend: no; they act under their operator's account with a persona name.)
- Should AI players ever be allowed to hold ops? (Recommend: never.)
- Do they pause when no real player is online? (Recommend: yes, by default they keep idle for a few minutes then log off, so empty servers don't burn GPU.)
- How do personas get shared? A market creation kind "persona" is possible later and would need its own review.

## 14. Decisions needed from Ken

1. **D1, labeling:** always labeled in the protocol and in the display (recommended), or allow an unlabeled display on unlisted worlds the host owns (8.6)?
2. **D2, kids:** AI never on all-ages servers and never talks to younger players (recommended), or a later, reviewed path to include them?
3. **D3, accountability:** AI sessions need a signed-in market account as operator via an AI pass (recommended for listed servers; `ai.key` for LAN and home), or open to anyone on servers that opt in?
4. **D4, model:** start the bake-off with gpt-oss-120b and Qwen3-30B-A3B, plus a small gate model (recommended), or lock a model now?
5. **D5, where the code lives:** a bin in the `potluck` crate (recommended, M0 to M3) with a `potluck-core` split only if build weight hurts, or a split now?
6. **D6, scope of the first slice:** M1's reflex-only survival slice before any model (recommended, so the model has something sound to drive), or the model first?
7. **D7, the full game's change:** a small roster/chat marker for AI players ships with M0 in the same PR set, or after? (Recommend: with M0, so a labeled AI is never visible unlabeled.)
8. **D8, boards and rewards:** AI players excluded from boards, play counts and first-win rewards (recommended)?

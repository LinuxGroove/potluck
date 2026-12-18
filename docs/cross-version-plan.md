# Playing across versions: a plan

Status: stage 1 built (2026-12-18: `compat.rs`, PROTOCOL 85, `Hello` and `Welcome` carry `compat`, crouch is the first gated feature, the host accepts the supported range); stage 3's loader is built too (`adapter.rs`: keyring from `POTLUCK_ADAPTER_KEYS`, signed manifest, deny list, cache, data rules, and the Luau sandbox), and stage 4's delivery too: the market serves `/api/compat/FROM/TO` and `/api/compat/deny` from files kept by `potluck-share compat-add` and `compat-deny` (signed offline, never by the market), a host sends `Msg::Incompatible` before refusing, and the game fetches and verifies the adapter in the background. A kept adapter is now applied to a live connection: when a host answers a join with `Incompatible`, the game remembers what that address speaks and fetches the adapter, and the next join there goes through `compat::proxy`, which translates each frame both ways (so the person retries once; no automatic rejoin yet). Signing is built as the `potluck-adapter` tool (`keygen`, `sign`) and the manual "Sign adapters" workflow, which uses the `adapter-signing` environment's `POTLUCK_ADAPTER_SIGNING_KEY` secret and refuses a key not in `adapter.keys`; the public keys are committed in `adapter.keys` (read by build.rs; with none, every adapter is refused). An adapter signed with a key this build lacks marks the device, and the next refused join says "Your game needs an update to play online" until an update with new keys. Still to do: Ken makes the first key (`potluck-adapter keygen k1`, secret into the environment, public into `adapter.keys`) and the hardware key at GA. Written against PROTOCOL 83. Decisions Ken made on 2026-12-18 are in the last section and shape everything above it. Only builds made after this work are supported, so there is no legacy to carry: the 79 and 83 used below are examples of today's wire, not versions we must keep working. Ken's ask: a client on protocol 79 should be able to play on a server on 83, and a client on 83 on a server on 79. His idea is to download a small payload at run time that teaches one side the other's protocol. Anything downloaded and executed must be signed by the game and checked before it runs. He's open to other ideas.

Standing rules this plan keeps: everything works offline (a world you host alone never needs a download); every feature works on a controller; snaps only; younger players' protections never get weaker because of a version gap.

## What we have today

- **One number, exact match.** `net::PROTOCOL` (u32, now 83) goes in `Msg::Hello.protocol`. The host refuses any other value with "This world runs a different version of Potluck." (`net.rs`, both the normal and the AI path). The same number is on `/status.json`, the fleet heartbeat, the supervisor (`state: "mismatch"` in `portals.list`) and the LAN beacon label `POTLUCK{PROTOCOL}|...`. Nothing else looks at it.
- **The wire is JSON.** A frame is a tag byte then `serde_json` of `Msg` (tag 0, about 75 variants) or world bytes (tag 1, the `POTLUCKW5` save form, `Voxels::encode`). Receivers do `serde_json::from_slice(..).ok()`, so **a message this build doesn't know is silently dropped today**, and serde ignores unknown fields (there is no `deny_unknown_fields` on `Msg` or `PlayerSnap`).
- **Most bumps are additive.** Looking at 79 to 83: 79 added a flag to the welcome (map), 80 an `aim` field, 81 the spectator `Msg::Watch`, 82 chest lids, 83 `crouch` on `PlayerSnap`. Every one of those fields has `#[serde(default)]`. An 83 host talking to a 79 client would have worked, with the new things simply not shown, if the host hadn't refused at `Hello`. The number is doing a safety job (it catches the rare change that isn't additive) but also blocking all the changes that are.
- **Things that really do break across versions** and aren't just message shapes:
  - `world::GEN` (now 7). Every device makes the land it hasn't been sent from the seed (`wild.rs`, `underground.rs`, `dusk.rs`, trees). Different generators give different terrain, so a client on another `GEN` sees ground that isn't where the host's is. Bumping it already bumps `PROTOCOL`.
  - Block, item and made-block id layout (`blocks.rs`, `FIRST_*`; "never renumber"), the atlas, and the `POTLUCKW*` save format.
  - Rules the client runs itself: walking, swimming, digging speed, `Me::dig_speed`, `may_move` limits. The host checks guests' moves against its own copy of the rules, so a client with older movement can be rubber-banded.
  - The creation API (`script.rs` `MODULES`, `docs/api.md`) already versions itself per module and only grows. Client halves (`halves.rs`) run on each client and bind a subset of it.
- **Signing we already do.** The market signs manifests and passes with Ed25519; `share::verify` checks them (`verify_strict`); release builds carry the key as `POTLUCK_MARKET_KEY` (other markets are trusted on first use in `market-keys.json`, which is **not** good enough for code). `portals.rs` has a `Signer` for tickets. Luau already runs sandboxed in this process (`script.rs`: one VM per creation, memory cap, interrupt deadline, no files, network, clock or `loadstring`).
- **Versions in the field.** Snaps on edge, candidate and stable; Windows and macOS zips; fleet nodes on the market's machines; servers run by others. They update at different times, which is why this matters.

## What problem we're solving

Two different things get called "versions":

1. **The player's game is a few releases behind the server.** Common, mostly additive. We want them to play with some things missing, plus a nudge to update.
2. **The player's game is newer than the server** (an operator who hasn't refreshed, a LAN host on an old build). Same, in the other direction.

The hard part of Ken's idea is easy to miss: **a payload can only teach a build that already knows how to load payloads.** A client on 79 has no loader, so nothing we publish now can ever make a 79 client speak 83. Whatever we build has to say, per pair, **which side does the translating**:

| Pair | Who knows both versions | Who translates |
|---|---|---|
| Old client, new server (79 to 83) | The server (it's newer, so its authors knew 79) | **The server**, for that connection |
| New client, old server (83 to 79) | The client (it's newer) | **The client**, for that connection |
| Old client, newer server, where the client predates the loader | Only the server | The server, always |
| Old client with a loader, server newer than anything the client was built with | The server and the published adapter | Either: the client downloads the adapter, or the server applies it |

In the first three rows the newer side can have the old protocol's knowledge **built in** (it was written after the old version existed) and a download isn't needed at all. The download earns its place only in the last row: **a build that can't know about the future, meeting the future**. That is exactly the case that gets worse over time, so a loader that ships early and stays is the valuable piece.

## Options compared

| # | Approach | What it gives | Against |
|---|---|---|---|
| A | **Keep strict equality, but publish an update path** (today, plus a better message and an in-game update prompt) | Nothing to build | Players on a server that's a week ahead can't play. Doesn't answer Ken's ask |
| B | **N-1 (or N-k) window in the same build**: accept `protocol >= MIN_COMPAT` and keep `protocol_adapters` compiled in | Simple, no download, no new trust surface; fully testable in CI | Only covers old clients and servers the build's authors saw; a build can't meet a future server |
| C | **Capability negotiation and tolerant decoding**: `Hello` and `Welcome` carry a `min`, a `max` and a set of named features. A message or field is sent only if the other side listed it; unknown ones are ignored. `PROTOCOL` becomes "the oldest we're still willing to speak", bumped only on a break | Removes most bumps outright (79 to 83 above would have been feature flags); free; keeps working with no loader | Doesn't help with real breaks (`GEN`, ids); discipline needed in every change |
| D | **Per-pair translation layers compiled into the build** | Fast, typed, easiest to test | Same limit as B; code grows with every pair unless pruned |
| E | **Downloaded native code** (a `.so` or `.dll`) | Could do anything | **Rejected.** Needs per-OS builds, can't be sandboxed, snap and store policy trouble, and a stolen signing key would run code on every player's machine |
| F | **Downloaded WASM adapters** | Sandboxed, fast, any language | A big new runtime (wasmtime or wasmi) for the game and server; more attack surface than the problem needs |
| G | **Downloaded declarative rules** (field renames, defaults, drops, message maps, as data) | Not code at all; trivially safe; covers most real changes (the 79 to 83 list above) | Can't express a computation (re-encode a binary form, convert ids) |
| H | **Downloaded Luau adapters in the sandbox we already have** | Same engine, limits and test habit as creations; expresses real conversions; interpreted, so one artifact runs on every OS | The sandbox's guarantees must hold for code that handles every packet; throughput must be proven |
| I | **A stable core plus versioned extensions** (frozen tiny core: join, move, blocks, chat; everything else an extension negotiated by name) | The cleanest long-term shape | A big rewrite of `Msg` for a game already at 83; best reached gradually through C |

## Recommendation

**C first, then B and D for the window we can see, then G and H as the signed escape hatch for the future we can't.** In one sentence: *negotiate features so most releases need no translation; translate the rest in the newer side; and let a build that meets a newer server fetch a signed adapter, data first and Luau only when data isn't enough.*

Why this order:

- C costs the least and removes the most. The history says four of the last five bumps would not have been bumps.
- B/D covers every pair where the newer side knows the older one, with no download and nothing to sign.
- G/H is Ken's idea in its safest form. It is the only thing that helps a build that predates the server it meets, but it is rare, so it comes last and carries the most review.
- E and F are rejected for the reasons in the table. I is where C should drift over time, not a project of its own.

## 1. Negotiation (the base)

`Hello` gains, all `#[serde(default)]`:

- `protocol` stays, and means **the build's own version**.
- `min_protocol`: the oldest protocol this build still speaks.
- `features`: a sorted list of named capabilities (`"crouch"`, `"chest_lids"`, `"aim"`, `"watch"`, `"map"`...).

`Welcome` replies with the host's `protocol`, `min_protocol` and `features`. Both sides then work with `agreed = intersection(features)` and `level = min(protocol_a, protocol_b)`.

Rules for the code:

1. A new message or field is sent **only when `agreed` has its feature**. `PlayerSnap.crouch` is skipped for guests who didn't list `"crouch"`; a guest that doesn't know chest lids simply never gets them.
2. A message a build doesn't know is **dropped and counted** (not silently): `Unknown` is logged once per kind per session and shown in the dev bridge.
3. `PROTOCOL` is bumped only for a **break**: something that can't be a feature (a changed meaning, a removed field, a changed `GEN`, a changed id layout). `MIN_COMPAT` is raised when we stop supporting an older level.
4. Every change to `net.rs` says in its doc comment which of the two it is, as it says "PROTOCOL 83" today. A test greps for new `Msg` variants and fields missing a feature name or a `PROTOCOL` note.
5. The refusal text gets better: "This server runs Potluck 2026.51; update to join" or "needs a newer game / older game", chosen from the two versions, with the game's own update path (snap refresh, download page).

Hard breaks keep failing closed. A server whose `GEN` differs from the client's refuses with a message (and, once the adapter machinery exists, may name an adapter, see below).

## 2. Translation in the newer side

When `level` is lower than a build's own protocol, the newer side routes that connection's frames through an **adapter** for the pair: a function `up(msg) -> msg` for what it receives and `down(msg) -> msg` for what it sends, over the same JSON `Msg` values (`serde_json::Value` at the edges so an adapter never needs the other version's Rust types).

- Built-in adapters (B and D) are Rust, live in `net/compat/`, and cover `MIN_COMPAT..PROTOCOL-1`. They are small (rename a field, fill a default, drop a message, turn one message into two).
- The **window** is a policy: keep the last N protocol levels, say four, where N is a number of breaking bumps rather than releases (which is why C matters: it makes the count small).
- The adapter for a pair is chosen by `level`, composed from steps (`83 to 82`, `82 to 81`...), so each break adds one step and any distance is the chain of steps between.
- The world bytes (tag 1, `POTLUCKW5`) aren't JSON. `Voxels::encode` already reads older save formats (W1 to W4), and the host can write an older form for a guest on an older level. The generator is the exception (next section).

### Things an adapter can't fix, and what we do

| Break | What happens |
|---|---|
| `GEN` differs | Refuse, with the reason ("this server's land is generated differently") and the update hint. A later step may let the host send the columns it would otherwise leave for the seed (`Voxels::encode` sending everything), which works for a small world and not a big one |
| Block or item ids differ | An adapter carries an id map (data) for the pair. Ids are "never renumber", so this is expected to be empty, and a test enforces it |
| Movement or digging rules differ | The host's `may_move` and `may_change` checks run on the server's rules as today; a client's mismatch shows up as corrections (`Msg::Back`), not as an exploit. Per-feature, not per-adapter |
| A new creation API module a client half needs | The existing `MODULES` rule applies: a half that needs a module the client lacks isn't started (and the host knows from `Hello`'s features) |
| New things to draw (a new creature body, a new block) | An old client draws the fallback it already has (an "Unknown block" box, the player's fallback look, as `skins` do). The adapter never invents art |

## 3. Downloaded adapters (Ken's idea, the safe form)

For a build that meets a protocol newer than it was written for, and where the newer side hasn't been updated to translate for it (a long-lived LAN host, an unrefreshed server):

1. **When it triggers.** `Welcome` (or the refusal) says `protocol: 91, min_protocol: 87`. The client has 83. It asks the market's `/api/compat?from=83&to=91` for an adapter. If one exists and verifies, it is cached and used; otherwise the player gets the update message. The same works the other way: a **server** that refuses an old client can say "your game can use adapter 79-83".
2. **What it is.** A small signed file: `manifest.json` (`from`, `to`, `format`, `needs_loader >= n`, `sha256` of the body, `created`, `expires`, `key_id`) and a body that is either **a declarative rule set** (tier 1: field maps, defaults, drops, message maps) or **a Luau chunk** (tier 2) with the same `up`/`down` shape as a built-in adapter. Data first: tier 2 is only used when data can't say it.
3. **Where it runs.** Never on the network thread's hot path as native code. Tier 1 is interpreted by Rust. Tier 2 runs in a fresh Luau VM of its own (reusing `script.rs`'s sandbox set-up), **not** the creation VMs.
4. **Where it comes from.** The market's `/api/compat`, from the object store the market already has (`store.rs`), so it is cacheable and mirrorable. A server never serves adapters to guests (a hostile server must not be a code source); the client only fetches from the market it trusts.
5. **A client with no loader (before this ships)** is never helped by this. That is why stage 3 below ships the loader early, even with an empty catalog.

### Signing and keys

- **A dedicated "protocol adapter" key**, separate from the market's manifest key. The market's key signs creations and passes, is held by an online service, and in other markets is trusted on first use. Adapters are code that runs on every player's machine, so they need a key that is **never on a server**: held offline (a hardware key or an air-gapped machine) and used by the release process by hand, or by a signing step that needs a human approval.
- **The public key is built into the game and the server** (`const ADAPTER_KEYS: &[(KeyId, [u8; 32])]` in the source, like `POTLUCK_MARKET_KEY` at build time). **No trust on first use, no key fetched from the market, no key from a server.** A build with no key refuses all adapters.
- **A keyring, not a key**: two or three public keys, each with an id. The signed manifest names its `key_id`. Rotation is "ship a build that adds the next key, then retire the old one after the window"; revocation is a signed **deny list** (`key_id`s and adapter hashes) fetched with the catalog, checked on every load, plus a built-in minimum `created` date.
- **What is signed** is the canonical manifest, including the body's SHA-256 and `from`/`to`/`expires`, verified with `verify_strict` as `share::verify` does. The body is read only after the signature passes. A cached adapter is **re-verified on every start**, not trusted because it is on disk.
- **Rollback and replay**: manifests carry a counter per pair; the cache keeps the highest seen and refuses lower. They expire (say 180 days) so a leaked old adapter can't live forever.
- **Never signed by anyone else.** Creators' creations aren't adapters, and operators can't add adapters to their servers. The release workflow produces the adapter file with the rest of the release artifacts and a human signs it.

### Sandbox limits for tier 2

Same posture as creations, tighter:

- **Capabilities**: none. No world, no herd, no settings, no network, no files, no clock, no randomness, no `loadstring`, no `require` of anything but the adapter's own helpers. The only input is one message value and the pair's metadata; the only output is zero or more message values.
- **Pure**: same input gives the same output (so it is testable and replayable). The VM is created per connection and holds no state except a small table the adapter itself owns, capped.
- **Budgets**: memory cap of 4 MB; an interrupt deadline per call (say 2 ms) and a per-second total (a few percent of a core); output size bounded (a message becomes at most 8 messages, each under the normal frame limit); a budget breach **ends that connection** with a plain message, never degrades to "pass through unchecked".
- **Fail closed**: a bad adapter ends the session, it never skips validation.
- **Size**: the body is limited to 64 KB.
- **Treated like a creation for review**: the same Luau checker (`check.rs`) runs over it in CI.

## 4. Kids and safety

- **Adapters can't touch identity or admission.** `Hello` and its checks (the market's pass, `young`, `all_ages`, bans, ops) are handled by native code before any adapter sees a frame. An adapter only sees messages from after `Welcome`.
- **Everything the adapter outputs goes through the same host checks as any message**: `Net::may_change`, `may_move`, `may_bring`, the chat tidy and word filter, `young` limits, all-ages creations. Translation happens **before** validation on the way in and **after** on the way out, so an adapter can neither loosen a host rule nor skip a filter.
- **No new way to talk.** A younger player's chat, private lines, pieces and tags are decided by the host from its own state; an adapter never sees `young` and can't set it. A version gap never changes which creations a younger player may see: an old client that can't tell whether a creation is checked for all ages is treated as unable to (`Payload.all_ages` required, else the player is turned away with the reason).
- **Parent controls and the PIN** stay in the game, local, outside the protocol.
- **Nothing downloaded is shown.** An adapter can't put text or pictures on the screen.
- **Telemetry**: the client reports no player data to fetch an adapter; the request carries two numbers and a build version, no handle or device id.
- **A compromised key is the worst case**, which is why the key is offline, rotated, revocable and the sandbox has no capabilities: the worst a bad adapter can do is break or garble a session (which also gets noticed), not read files or reach the network.

## 5. Testing across versions

- **Frozen transcripts.** At each release, record a scripted session per version (a join, walking, digging and placing, chat, a creation event, a mini game, a portal move) as JSON frames into `tests/compat/<protocol>/`. Never edited after the release.
- **Pair matrix in CI.** For every pair in the window, run the adapter over the recorded frames of one side and **validate the output against the other side's schema** (a `Msg` schema snapshot kept per protocol level, produced by `schemars` or a hand-written list, committed), and assert the receiving build decodes it with no `Unknown`.
- **Real old binaries.** CI downloads the last N release builds of `potluck` and `potluck-server` (the `potluck-players` and `potluck-bots` clients already speak the wire) and runs `potluck-bots` from an old build against the new server and the reverse, for a minute, checking joins, movement, a block placed and chat. The existing soak tools are the harness.
- **Property tests** for adapters: any decodable message in either direction produces something decodable or nothing, never a panic; budgets hold on hostile input.
- **Loader tests**: a bad signature, a wrong key id, a changed byte, an expired manifest, a lower counter, a revoked hash, a body over 64 KB, an infinite loop, a memory bomb, an adapter that tries `loadstring` or a global: each refused, with the session ending cleanly.
- **Feature gating test**: each new `Msg` variant or field is checked to be skipped for a peer that didn't list its feature.
- **A "version drift" dev command** (`--pretend-protocol=N`) for playing locally against a server as an older build.

## 6. Build order

| Stage | What | Result |
|---|---|---|
| 0 | **Policy and inventory.** Doc this plan's rules into `net.rs`'s header and `docs/hosting.md`; list every `Msg` and field with its "feature or break" tag; snapshot the schema for 83 | A baseline to freeze against; no behavior change |
| 1 | **Negotiation.** `min_protocol` and `features` in `Hello`/`Welcome`; the host accepts `min..=PROTOCOL`; gate additive messages by feature; count unknown messages; better refusal text; status page and fleet heartbeat report `min_protocol` too; `portals.list`'s `mismatch` becomes `incompatible` only below the window. **Ship the next game build with this and with the loader hook below** | Most future releases stop breaking play. Old (pre-1) clients still get refused by new servers' `Hello` rule, so servers keep a **legacy rule**: a hello without `min_protocol` is accepted only at an equal protocol |
| 2 | **Built-in adapters and the window.** `net/compat/`, the chain, the pair tests with recorded transcripts and old binaries in CI; world bytes for older levels; raise `MIN_COMPAT` by policy | Builds meet older builds with no download |
| 3 | **The loader.** The keyring in source, manifest format, verifier, cache with re-verify, deny list, tier 1 interpreter, tier 2 VM with the budgets and tests above. Ship it with an **empty catalog** | Every build from here on can learn future protocols; this is what makes row 4 of the first table possible |
| 4 | **Delivery.** The market's `/api/compat`, the object store, the offline signing procedure, the release workflow producing the unsigned adapter and a hand step to sign it; the client's and server's fetch and cache; the in-game message ("Getting ready to play on this server...") and a controller-friendly "Update the game" screen as the fallback | The first real adapter can be published after a break |
| 5 | **Every release's habit.** The release checklist says: is this a feature or a break? If a break, write the adapter and its transcript before merging. A weekly CI job warns when a published build can no longer meet main | The cost of each break is small and known |
| 6 | **Retire.** Raise `MIN_COMPAT`, drop old built-in adapters, expire old published ones | The window stays bounded |

Stages 1 to 2 are useful without any downloaded code, and are worth building even if Ken decides never to do 3 to 4. Stage 3 should ship early (before it's needed) because of the loader point above.

## Risks

- **Discipline.** Negotiation only helps if every change is tagged. The test in stage 1 and the checklist in stage 5 are the guard, and reviews should ask "feature or break?".
- **Adapters hide bugs.** A translated session can look fine and be subtly wrong (a block placed at a rounded position). The pair tests and real-binary runs exist for this, and the host's checks still catch exploits.
- **Silent downgrade.** Players on old clients might never update. The game shows a short, plain note on joining ("This world is on a newer version; some things may not show") and the status line names the missing features.
- **The key.** Offline signing is a chore; it must be written down (who, where the key is, how to rotate) before stage 4, and tested by a rotation drill.
- **Snaps and stores.** Interpreted, signed, data-like adapters are in line with how store apps download content, but check policy wording for each store before shipping stage 4 (the Snap Store, and any later ones).
- **`GEN` and ids** remain hard breaks. If we want them to cross versions, that is a separate plan (a versioned generator kept in the build, as `Voxels::encode` keeps older save formats), and costs binary size.
- **Throughput.** Tier 2 on every packet must be measured on the weakest target (a Steam Deck, a 16-player server) before anything but rare messages are routed through it. The adapter can mark messages it doesn't touch as pass-through by tag so most traffic never enters the VM.

## Decided (Ken, 2026-12-18)

1. **Decoupling: features now, core later.** Ship feature negotiation first (section 1). Then move messages into a frozen core and named, versioned extensions gradually, as each is touched, instead of one rewrite of the roughly 75 messages. The goal is to be much more resilient than Minecraft's exact-version match: capabilities are matched, not versions.
2. **Generator and ids: keep old generators.** A world records the generator version it was made with, and the build keeps older generators and id layouts, so a client or server plays a world by its own rules whatever the build. This makes `GEN` and the id layout versioned data, not a reason to refuse. Costs binary size and test time, so each kept generator needs a frozen-output test (a seed's columns hashed per version). It replaces the "refuse" row in the table in section 2.
3. **Adapters: data plus sandboxed Luau.** Section 3 as written: rules first, Luau only when data can't say it.
4. **Support window: a per-server setting.** About a year by default (roughly four breaking levels); an operator can tighten or loosen it (`compat_window`, and `compat = false` for exact match only). The market's server list shows "needs update" for a world outside the current window.

5. **Key custody, in two phases.**
   - **Before GA: a CI secret.** The adapter signing key is a GitHub secret on a protected environment (only the Release workflow on main or a tag can use it, with a required approval on the release), so signing doesn't slow releases. Pre-GA adapters expire quickly (say 30 days) so a leaked key has a short life, and the keyring already has two key ids from the first build (the active key and a spare), so rotation is exercised early.
   - **At GA: a hardware key for every platform.** The GA build adds the hardware key's public half to the keyring and drops the CI key; adapters are signed by hand with the hardware key from then on.
   - **Rotation is a game update.** A build trusts only the keys built into it. When a key changes, a client that doesn't know the new key can't verify what it signs, so on launch (and when joining) it says "This version needs an update to play online" with the game's own update path, and the update brings the new key. To avoid stranding anyone, adapters are signed with both the old and new key during an overlap, and `min_protocol` (not the key) decides who is refused outright. A signed deny list can retire a leaked key for builds that have seen it.

### Build order, as decided

Stage 1 (negotiation) and stage 3 (the loader, empty catalog) ship in the same release, because the loader only helps builds that already have it. Then stage 2 (built-in adapters and tests), the generator versioning from decision 2 (alongside stage 2), stage 4 (delivery), and the gradual move to core plus extensions as part of every later change to `net.rs`.

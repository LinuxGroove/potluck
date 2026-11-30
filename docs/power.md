# Power: generators, solar and things that need them

**Status:** plan for review, no code yet (2026-11-29).
**Specification by Phqen1x (Drew, drew@vandine.org).** Ken asked for the plan; the idea of coal generators in tiers, powered lights and machines, solar panels and whole solar farms is Drew's. Plan written with Claude.

Mockups (made for this plan, 1280x720): [generator](power/26-potluck-power-generator.png), [power meter](power/26-potluck-power-meter.png), [solar farm](power/26-potluck-power-farm.png), [lights](power/26-potluck-power-lights.png). Sources are in game-ideas' project files under `mockups/26-potluck-power/`.

## 1. What players get

Coal-fired generators in four tiers (each costs more to build, burns coal faster and makes more power), solar panels that grow into whole solar farms, batteries, and a lot of new things to build that need power: better lights, doors, a lift, an electric furnace, a pump, a crusher, a beacon tower, a quarry drill, a teleport pad. A **power meter** shows what a grid makes and uses. Everything is controller friendly: panels are menus, nothing is keyboard only.

## 2. How Circuits works today (what we fit into)

- Power in `creations/circuits` is **on or off**, nothing in between. Sources (lever, button, plate, daylight sensor) power **copper wire**; wire joins into networks; inverters and delays give a signal; lamps, gates, pistons and note blocks react. The circuit is worked out ten times a second (`step()`), networks only when a part is placed or broken (`shape()`).
- Parts are kept by place in Circuits' own store. Other creations read power **by block name** beside them (Rails' powered rails, Lost Workshops' vault door read "Live wire" and friends). Circuits never hears blocks another creation puts down; it picks them up when a part beside them is placed or used (`join`).
- So: **signals stay in Circuits, watts are new.** Copper wire keeps meaning "a signal" (a switch, a sensor, a timer). A new heavy **power cable** carries watts. A small bridge joins the two.

## 3. Design: two layers

| Layer | Carries | Blocks | Owner |
|---|---|---|---|
| Signal | on or off | copper wire, levers, sensors, inverters, delays | Circuits (unchanged) |
| Power | watts, with a budget | power cable, generators, solar, batteries, consumers | new creation **Power** |

**The bridge (small Circuits change):** a **Grid tap** block (Circuits owns it, 2 ids: off, live). Place a tap beside power cable and beside copper wire: the tap is *live* when its grid is making more than it uses, and Circuits treats a live tap as one more source (`tap` joins `SOURCES`, reading the block's own name, like the other parts' looks). The other way, a consumer with a **switch input** (floodlights, doors, the lift) reads a "Live wire" or lit part beside it by name, like Rails does. Power creates no new rule for Circuits besides one source kind.

**Grids.** Power cable blocks join into networks like wire does (`shape()` only on place and break). Per grid, every tick (10 a second, in a budget of well under 1 ms for a typical grid):

1. `supply` = every generator that wants to run + every solar panel's output now.
2. `demand` = every consumer that's switched on (its draw in watts).
3. Batteries absorb extra and cover a shortfall, in order.
4. If there's still a shortfall: **brownout**. Consumers are in four classes and shed lowest first: **Lights → Farm → Machines → Heavy.** A shed class doesn't switch off at random; each machine runs *slower* by its share (crusher at 78%), lights stay full until the very end. A consumer on its own never makes the grid brown out for others without telling the player, and the meter says who got how much (mockup 2).

Generators burn only what the grid needs (they throttle between idle and rated output), so the owner of a big generator on a small grid doesn't waste coal.

## 4. Generators (coal)

Fuel is any burnable the Furnaces creation already knows (coal best, then charcoal, logs, planks), taken from the player's pockets into the generator's fuel slots and kept there. Energy per coal rises with tier (better steam use), so an upgrade is worth it, but each tier burns faster at full tilt.

| Tier | Name | Makes | Coal at full power | Energy per coal | Build (stone, copper/iron ingots) | Extra |
|---|---|---|---|---|---|---|
| 1 | Pity generator | 20 W | 1 per 60 s (60 an hour) | 1.2 kJ | 8 stone, 6 copper | none |
| 2 | Basic generator | 60 W | 1 per 40 s (90 an hour) | 2.4 kJ | 12 stone, 10 copper, 2 iron | chimney 2 tall |
| 3 | Intermediate generator | 160 W | 1 per 24 s (150 an hour) | 3.8 kJ | 16 stone, 12 copper, 8 iron, 2 glass | chimney 3 tall |
| 4 | Superior generator | 400 W | 1 per 15 s (240 an hour) | 6.0 kJ | 24 stone, 12 copper, 16 iron, 4 glass | chimney 6 tall, a water bucket once |

- **Upgrading** is in place: use the next tier's kit item on the generator (a made item: Basic upgrade kit, Intermediate upgrade kit, Steam kit). Fuel and the grid stay.
- **Chimneys** are a new stack block; they must reach open sky (Fire's smoke is the model). A tier with too short a chimney runs at half power and the panel says so. This gives builders something to build and keeps big generators a visible landmark.
- A generator with no fuel is quiet and cold; with fuel and no demand it's idle.
- **Hands-free fuel** (later): Storage's chutes and dispensers already move items between blocks by name; a hopper-fed generator reads a chest beside it.
- Hot generators warm the block beside them (Armor's cold nights read "warm" places the same way as campfires).
- Each tier's energy cost shows in the coal economy below (section 8).

## 5. Solar

- **Solar panel:** a one-cell slab, 8 W at noon on a clear day. 1 iron ingot, 2 glass, 1 copper ingot at the workbench.
- **Output** = 8 W × `world.daylight(pos)` (so the Long Dusk's Glare gives steady full, the Gold less, the Gloaming a sliver, the Long Night nothing, as `daylight(pos)` already says) × weather (clear 1.0, cloudy 0.8, rain 0.3, storm 0.15, snow 0.5, fog 0.6; read from `sky.weather`) × open-sky (a roof over it gives 0; leaves count half). Panels show a dark face when they make nothing.
- **Tracker mast** (1 cell, needs 3 W): each mast in the middle of a 3x3 of panels adds +50% to the eight round it, so a full 3x3 *tracker array* is 8 panels x 8 W x 1.5 = 96 W at noon. The mast must stand in daylight too. This is the "solar farm" building unit.
- **Solar farm** is just many arrays on one grid. Mockup 3 shows nine arrays: 864 W at noon, 832 W at the moment shown, and zero at night, so it needs batteries to run the teleport pad or the beacon through the night. The farm panel (meter, daily curve) is the same meter UI, grid-wide.
- **Things that need a farm:** Beacon tower 250 W, Quarry drill 400 W, Greenhouse array 350 W, Teleport pad 600 W while it charges. A big farm is worth coal too: it's slower to build and costs nothing to run.
- Panels and arrays are cheap and slow: a 100 W of solar costs about 13 panels. A tier 2 generator is 60 W for about 90 coal an hour. Solar wins for always-on loads in the day; coal wins at night and for peaks; batteries tie them together.

## 6. Batteries

- **Battery** (3 pictures: low, mid, full): stores 36 kJ (ten minutes at 60 W). Charges from surplus, covers shortfalls; many on a grid add up. Cost: 4 iron, 2 copper, 1 coal.
- **Battery shed** is just several batteries together; there is no multi-block block.
- Charge is kept in the store by place. The meter shows percent and "about 11 min left" at the current gap.
- A **Breaker** (switch block, 2 ids) splits or joins grids and has a Circuits switch input, so a lever can cut the farm off at night.

## 7. New things to build that need power

Draw in watts while on; class in brackets. Everything has an off and an on look unless noted.

**Lights (class: Lights)** are why you'd bother:
- Wall lantern 2 W (warm, small reach), Street lamp 4 W (post, warm), **Floodlight** 12 W (turns four ways like an inverter, a wide beam, color knob), **Spotlight** 15 W (a long narrow beam, four turns), **Neon tube** 3 W (eight colors), **Grow lamp** 10 W (Farming reads it: crops under it grow at night), **Beacon tower** 250 W (a tall light with a sky beam, and shows on the map; Heavy).
- Lights have their own color and reach; the mockup 4 table has the numbers. A floodlight's turn and color are chosen on a small menu (turn, tilt, color, when: powered or dusk to dawn).

**Machines (class: Machines unless noted):**
- **Electric furnace** 30 W: smelts with no fuel (uses the Furnaces creation's recipes, same speed), so a smelter row works in a base far from coal.
- **Pump** 25 W: draws water to a spout (Water creation), fills troughs and bucket stations; **Sprinkler** 8 W (Farm): wets farmland in a radius (Farming reads wet farmland).
- **Heater** 20 W: a warm block that cancels cold nights in a few blocks (Armor's Warm).
- **Powered door** 5 W (+20 W while moving): a two-block sliding door that opens for any player in reach or a Circuits signal. Door blocks made by creations: a pair of ids, off and open, for each half.
- **Lift** 40 W: carries a platform up and down a shaft (Rails' cart code is the model).
- **Conveyor** 6 W per belt: moves items between blocks (works with Storage's chutes and dispensers).

**Heavy things:**
- **Rock crusher** 120 W: stone to gravel and sand, cobble to stone, ore chunks to more ore.
- **Arc furnace** 300 W: moonsilver and evensteel recipes, fast.
- **Quarry drill** 400 W: digs a 5x5 column down, items into a chest (never past land nobody has loaded).
- **Greenhouse array** 350 W: a dome of grow lamps for a 9x9 bed.
- **Teleport pad** 600 W to charge, 18 kJ a trip: goes only to places the player has stood at (waypoints' own rule and wait). Never between the Long Dusk and home; younger players don't use it for friends' places.

## 8. Numbers and balance

Rules for the table above:

- One **coal** is 1 coal in the furnace = 8 smelting lots today; here 1 coal runs a Pity 60 s. A player who strips a coal vein (Mining gives 1-2 a coal ore) can run Tier 2 for an hour on about 90 coal.
- **Upgrade math.** Tier 1 to Tier 2 is 3x the power for 1.5x the coal rate (2x the energy per coal). Tier 3 to 4 is 2.5x the power for 1.6x the coal. That is deliberate: builders ask "when is the next tier worth it?" when demand passes the old tier.
- **A starter base:** 6 street lamps (24 W) + 2 floodlights (24 W) + electric furnace (30 W) = 78 W: one Tier 2 generator at 85% load, 77 coal an hour. Two tracker arrays (192 W at noon) do the same by day for free.
- **Balance targets** (checked by a headless sim, `tools/power_sim`): a tier's upgrade pays back its extra coal within one in-game day of a demand over the old tier; a full day of solar on a 3x3 array (about 55% of peak averaged over the day) matches about 50 W continuous; batteries sized in minutes of the demand; no consumer's off-class starves lights.
- Day length and weather tables come from `render::Clock` and the Weather creation; the sim reads them rather than guessing, so these numbers are set again against real day length in the first balance pass (open question 3).
- Knobs (Tweak): every wattage, burn rate, panel output and battery size is a knob on Power, so a remix (and a server) can retune it.

## 9. Creations and modding hooks

- **Power is a base creation** (`creations/power`) built from blocks and items it makes, like Circuits and Rails, and nothing in Rust to start (sections 12, 14).
- **Phase 1-3 hook: names.** Like Rails reading power by name, a creation's own block can be a consumer by being listed in the Power creation's `consumers` table (a remix of Power adds a row: block name, watts, class). Simple, no new API.
- **Phase 7 hook: `@potluck/power` 0.1** (a new module, with the API promise in `docs/api.md`, the types in `creations/types/potluck.d.luau`, and `MODULES` in `script.rs` and the market's `checks.rs`):
  - `power.consume(at, watts, class)` and `power.supply(at, watts)` register a block as a load or a source for the grid it's on.
  - `power.state(at)` gives `{ grid, supply, demand, share, battery }`, `power.on("brownout", fn)` and `power.on("restored", fn)`.
  - Creations that already read blocks by name (Rails' powered rails, Lost Workshops' vault) can later read the grid instead of a Live wire.
  - Tests: `test.power(grid, watts)` in `@potluck/test` 0.10 sets a grid's supply for a case.
- **Remix-friendly:** wattages and tiers live in one data table at the top of `main.luau`, as `BLOCKS` does in Circuits.
- The market checks Power's blocks, items and sounds like any creation's (`block_problems`, `item_problems`).

## 10. Multiplayer: the host checks

Everything runs on the **host** (an ordinary creation; guests only see block swaps and panels), so there is no new rule to trust a guest on:

- Fuel goes in with `world.take` from the player's own pockets on the host (survival counts it; creative doesn't take anything), only within `USE_REACH` of the generator, at most 12 uses a second like any interaction.
- Menus open by `ui.show` and answer by `Action::Answer`; the host checks the answer against that player's panel (upgrade, turn, color, priority), with the reach and the kit item in pockets checked at the moment.
- Teleport pad: the host runs it through `world.send` and the waypoint rules (stood at, wait, rest); a server's `teleport = false` turns the pad off; no pad for younger players' friends.
- Collaborative mode off: guests can't bring their own copy of Power (the host's creations run); on, a guest's remix of Power is the world's one.
- Servers: brownouts, fuel use and battery charge are the host's. A soak with `potluck-bots` builds a 400-device grid to price it (section 11). Everything is rate-limited per player like block events (`BLOCK_EVENTS_A_TICK`).
- **A grid only runs where its parts are loaded.** Land nobody is near isn't loaded (reads as air). A farm 300 blocks from the base can't power it unless columns between stay loaded; see open question 1.

## 11. Save format and PROTOCOL

- **World save (`POTLUCKW5`): no change.** Blocks save by id and made blocks by name, so a world keeps its generators even if the creation is gone (they just do nothing, as Brickworks does).
- **Power's own state** goes in its store (`store.json` beside the world), compact arrays by place, like Circuits' `parts`:
  - generator: `[x, y, z, tier, fuel (in kJ), burning]`; battery: `[x, y, z, charge]`; breaker/tap: place and on.
  - The store is 64 KB per creation: at about 40 bytes a device that's about 1,400 devices; pad it: store as a string table with deltas, and keep derived things (grids, watts) out.
- **Version it:** `{ v = 1, ... }`, loaded forgivingly; a new field never changes an old one (as `Stood` does).
- **PROTOCOL: no bump for Phases 1-3** (blocks, items and panels are creations' ordinary messages: `Msg::Made`, `Msg::MadeItems`, `Msg::Piece`/`Panel`). **Bump (to 54; 53 widened the id layout) for any engine change:**
  - a new block key for light reach, color and beam in `[blocks.x]` (made.rs `read` and the market's `block_problems`; the table is sent as written),
  - a read for `sky.weather` if there is none a creation can use on the host (check `@potluck/sky` 0.2 first),
  - `@potluck/power` if it holds any state the host sends.
  Each of those needs `world::GEN` untouched (nothing in the world generator changes).
- Not changed: boards (no new reports), the launch ping, game-server, the market's API.

## 12. Block id budget

Made blocks take ids from `FIRST_MADE` (8192) and a world holds 8192 of them (`MADE_BLOCKS`); the base game may use 4096. The real limit is the atlas's pictures (`ids_and_tiles_used_are_far_from_their_limits` prints it). The base now uses about 126 made-block ids counting turned copies (Circuits 38, Farming 20, Rails 17, and many 1 to 5). The layout is widened now (PROTOCOL 53) and that count test exists, so this plan has room:

| Group | Blocks | Ids (with on/off and turns) |
|---|---|---|
| Generators, 4 tiers + chimney | 4 + 1 | 9 (off and lit per tier; chimney 1) |
| Power cable, pole, breaker | 3 | 5 |
| Battery (low, mid, full) | 1 | 3 |
| Solar panel (light, dark), tracker mast | 2 | 3 |
| Meter block | 1 | 1 |
| Grid tap (in Circuits) | 1 | 2 |
| Lights: lantern 2, street lamp 2, floodlight 8, spotlight 8, neon tube 9, grow lamp 2, beacon 2 | 7 | 33 |
| Machines: furnace 2, pump 2, sprinkler 2, heater 2, door 4, lift 2, conveyor 8 | 7 | 22 |
| Heavy: crusher 2, arc furnace 2, quarry 2, greenhouse 2, teleport pad 2 | 5 | 10 |
| **Total** | **31** | **88 ids** |

That's too many to land at once next to what's there, so it ships in waves (section 14) and we trim turns first: floodlight and spotlight can share one aim menu (a block with `turns` is four ids; a menu-aimed one is one). Trim target: **about 60 ids**. New **items** (Multimeter, upgrade kits Basic, Intermediate and Superior, a Solar kit) are 5 of the 8192 made-item slots from 16384.

## 13. Engine (Rust) changes, kept small

1. Light reach, color and a beam on made blocks (floodlight, spotlight, beacon): `[blocks.x] light_reach`, `light_color`, `beam`; `render::lamp` draws a spot or a point light for the nearest few (`CREATURE_LIGHTS`-style cap, so Low stays at its budget). PROTOCOL bump.
2. A way for a creation on the host to read weather (verify `sky.weather` is readable from a creation; it is set there today).
3. Pinned columns for a farm (open question 1), only if Ken wants far farms.
4. Later: `@potluck/power` 0.1 (section 9).
Everything else (grids, fuel, batteries, panels, meters) is Luau in the Power creation. Light cost is judged on the p16g3 at 1440p: each tier holds 60 fps, Low holds 40 on a Steam Deck (the nearest N lights only).

## 14. Build order (each is a PR; commit credit in section 16)

0. **Count and spec.** Block-id count test; sign off numbers, class order and names with Drew. (small)
1. **Core.** `creations/power`: power cable, grid solve, Tier 1 generator, street lamp, meter block, Grid tap in Circuits, tests (`test.luau`), docs/api.md untouched. Screenshot: generator and lamp.
2. **Tiers and batteries.** Tiers 2-4, chimneys, upgrade kits, batteries, breaker, brownout and the meter panel. Balance sim.
3. **Solar.** Panels, trackers, weather/daylight, the farm panel; read `sky.weather`.
4. **Lights.** Engine light keys (PROTOCOL 54), floodlight, spotlight, neon, grow lamp (Farming reads it).
5. **Machines.** Electric furnace, pump, sprinkler, heater, door, lift, conveyor.
6. **Heavy things.** Crusher, arc furnace, quarry, greenhouse, beacon, teleport pad.
7. **`@potluck/power` 0.1**, docs, types, market checks, remix examples.
8. **Polish.** Field guide on the website, screenshots (p16g3), soak with 400-device grids, play test on amd-halo.
Each step runs `cargo test` (including the base creations' own tests and `base_creations_pass_their_own_tests`) and the type check; every screen is shot on the p16g3.

## 15. Open questions for Ken and Drew

1. **Far farms.** Should a farm far from home be able to power the base? That needs pinned columns (an engine cost) or a limit ("a grid works where its parts are loaded", about 160 blocks). The plan assumes the limit first.
2. **Which things are in the first release?** Waves 1-3 first (power, tiers, solar) with lights, then machines; or lights and doors first?
3. **Day length.** The balance numbers use the Clock and Weather creations as they are; Drew's spec may have numbers in mind.
4. **Names.** Pity, Basic, Intermediate, Superior generator are placeholders.

## 16. Commit credit

Drew wrote the spec, so every commit for this feature (these plan docs and the build later) is authored by Phqen1x `<drew@vandine.org>` with Ken as the committer, which GitHub shows as "authored by Phqen1x and committed by Ken":

```sh
GIT_COMMITTER_NAME="Ken VanDine" GIT_COMMITTER_EMAIL="<Ken's address>" \
  git commit --author="Phqen1x <drew@vandine.org>" -m "..."
```

At a minimum, each commit carries `Co-authored-by: Phqen1x <drew@vandine.org>`. Later build threads follow this, and the plan and the project memory say so.

## 17. Status (2026-11-30)

On main, in the Power creation with its own tests (`--test=creations/power`, 25 cases):

- Pity, Basic, Intermediate and Superior generators with chimneys (half power without) and upgrade kits; power cable, batteries, breaker, meter, Grid tap (Circuits).
- Solar panels and tracker masts (daylight, weather, roofs, leaves).
- Lights: street lamp, wall lantern, floodlight, red, green and blue neon tubes, grow lamp (Farming grows crops by one at night), beacon tower (250 W). Lit lights have their own colors and a weaker glow on Medium and up (checked on the p16g3, screenshots in `docs/power/`).
- Machines: heater (a light, so Armor counts it as warmth), sprinkler (Farming wets what's round it), electric furnace (Furnaces smelts in it with no fuel), rock crusher, arc furnace, pump, quarry drill, greenhouse array, powered door, lift pad and teleport pad. Lit and unlit machines share one pattern in bright and dim colors.
- `@potluck/power` 0.1: other creations `consume`, `release`, `got` and `loads` on a grid; only the Power creation may `deliver`. Loads are shed from the highest class first, and released when their creation stops.
- Engine: a creation can make 64 blocks; lit blocks can say `brightness` and `tone` (world 0.37, PROTOCOL 54); box lights glow and sit at their lamp head. Ultra's ambient occlusion matches High, with no contact shadows and a 2048 shadow map, for about 57 to 60 fps at 1440p on the p16g3.

Not built: conveyor, beams, and the balance sim as its own tool (the Power tests' balance case covers the numbers). Known weak: ray traced Ultra lights the ground very little from box lamps.

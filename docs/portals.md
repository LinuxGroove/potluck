# Gates and titles

Potluck draws glowing **gates** and big **titles** in the world. The Lobby uses them for its worlds. Players can build their own gates, and any creation can place them with `@potluck/holo`.

## Gates

| Style | Looks like |
|---|---|
| `rift` | A veil of light that rises and twists inside a dark frame. The Lobby uses this one. |
| `glyph` | An arch of glowing hex cells, a scan beam and two rings of runes turning against each other. |
| `voxel` | Glowing blocks that rise, a crumbled stepped frame and cubes drifting round it. |

Each has two colors, a soft rim, scanlines, rising motes and a glow on the floor. They never move the camera. With **Reduce flashing** on, flicker and glitch are off. They are cheap on Low.

## Titles

| Style | Looks like |
|---|---|
| `rift` | Soft glowing letters. |
| `glyph` | Letters in sharp HUD brackets. |
| `voxel` | Chunky pixel letters. |
| `graffiti` | Sprayed on a mossy stone slab with vines and lanterns. The second line is a small stone plaque under it. |

A title faces you but never tips over. It gets bigger as you move away and smaller as you come close, so you can read it from far away and it doesn't fill the screen up close.

A Lobby the server makes has no map or waypoints (see [hosting.md](hosting.md)).

## Building gates in the game

The **Gates** creation adds three stones: **Rift stone**, **Glyph stone** and **Voxel stone**. Make four of each at a Workbench from 4 Stone bricks plus an Ember, a Crystal or a Copper ingot.

1. Build a closed frame of one kind of stone, from 3 wide by 4 tall up to 7 by 9, with air in the middle. The ground can be the bottom.
2. Light it with Flint and steel (or an Ember) on any stone of the frame. The gate fills with light.
3. Make a **plaque** (Rift, Glyph, Voxel or Graffiti plaque: Stone bricks plus Ember, Crystal, Copper ingot or Mossy brick) and use it on a Sign. Type a name on the first line (and a second line if you like). The title shows over the sign.
4. Put the sign above a lit frame. Two lit gates with the same name take you to each other. A third with that name is refused.

Walking in takes you out in front of the other gate. There is a 3 second wait before the next trip. Both gates must be in the same world. Breaking a stone or the plaque closes the gate. It works only where travel is on.

## For creations

```lua
local holo = require("@potluck/holo@0.2")

holo.gate("door", {
	style = "rift", -- "rift", "glyph" or "voxel"
	at = vector.create(10.5, 24, 10.5), -- bottom middle of the opening
	facing = "south", -- "north", "east", "south" or "west"
	-- or (holo 0.2) toward = vector.create(0, 24, 0), to face a spot at any angle
	width = 3, height = 5,
	color = "#3ddc84", color2 = "#b8ffd8",
	frame = false, -- true draws the style's own frame
})
holo.title("name", {
	style = "graffiti", text = "SURVIVAL", line2 = "Survival - 3 playing",
	at = vector.create(10.5, 31, 10.5), width = 12, color = "#3ddc84",
})
holo.remove("door")
```

`width` of a title is how many blocks wide it looks from 20 blocks away. Names are up to 24 letters and the second line up to 40. Keys, gates and titles are yours, and a creation can hold 256 of them.

Add `holo = "0.1"` to `[needs]` in `potluck.toml`. The Lobby creation (`creations/lobby`) and Gates (`creations/gates`) are the examples.

The player counts in the Lobby and the Worlds menu are live, two or three seconds behind at most. A server tells its own worlds as they change; worlds on its other servers it asks every two seconds while anyone's there to see (every half minute otherwise), at their `/status.json`.

## Screenshots

`tools/portals-shots.sh` takes the pictures in `docs/screenshots/portals`.

![Rift, Glyph and Voxel gates with all four title styles, by day](screenshots/portals/all-day.jpg)
![The same at night](screenshots/portals/all-night.jpg)
![A Glyph gate up close](screenshots/portals/glyph-close.jpg)
![A Voxel gate](screenshots/portals/voxel-high.jpg)
![The Lobby from spawn at night](screenshots/portals/lobby-spawn-night.jpg)
![The Lobby up close at night](screenshots/portals/lobby-close-night.jpg)
![The Lobby by day](screenshots/portals/lobby-close-day.jpg)

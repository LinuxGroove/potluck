# Tags and the splash, as drawn

Pictures of the LinuxGroove tag on walls and of the LinuxGroove splash, to
show how they look in the game ([docs/tags.md](../../tags.md) says how they
work). Taken on 29 November 2026 with a release build on an NVIDIA RTX PRO 3000
laptop graphics card, on Medium lighting at 2560 x 1440, and made 1600 wide.

Tags are rare (a chunk tries about 2.7 spots, and most don't fit), so the
tag pictures set `POTLUCK_TAG_ONE_IN` to try more spots. A spot tried with a
bigger number is tried with any smaller one too, so a tag found with 100 is
there with 10.

| Picture | What it shows |
|---|---|
| `villa-wall.jpg` | The tag on the sunlit east wall of the sandstone villa, straight on |
| `villa-colonnade.jpg` | The tag on the villa's west wall under the colonnade roof: in the shade, as the wall is |
| `cave-wall.jpg` | The tag on a slate cave wall at y = -50, lit as the rock round it |
| `cave-lighting-before-after.jpg` | Before (30db154, left) a cave tag glowed with the full sky's light; after (3f03e36, right) it takes its wall's share |
| `splash.jpg` | The splash at the end of its 1.5 s at full strength, over the title |
| `splash-fading.jpg` | The splash fading into the title |

## Taking them again

Build with `cargo build --release --bin potluck`, then (with a scratch
`POTLUCK_HOME` so your own world and settings stay as they are):

```sh
POTLUCK_TAG_ONE_IN=10 target/release/potluck --shot=villa-wall.png --after=8 --at=68,28.88,212,90,0 --exact --time=0.42 --size=2560x1440 --screen=play --clean
POTLUCK_TAG_ONE_IN=100 target/release/potluck --shot=villa-colonnade.png --after=8 --at=43.2,26.88,202,-90,0 --exact --time=0.42 --size=2560x1440 --screen=play --clean
POTLUCK_TAG_ONE_IN=100 target/release/potluck --shot=cave-wall.png --after=8 --at=238,-50.12,73,180,0 --exact --time=0.42 --size=2560x1440 --screen=play --clean
```

The before and after pair was taken at 30db154 and 3f03e36, before tags
were placed the way they are now, at
`POTLUCK_TAG_ONE_IN=300 ... --at=72,-50.12,125,-90,0`; that spot has no tag
any more.

Shots don't show the splash, so its pictures are of an ordinary start
(`cargo run --bin potluck`), caught by the game itself as it played.

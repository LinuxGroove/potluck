# Tags

Sprayed pictures on walls, found while exploring: in caves, on cliffs and
inside old workings, and once in a long while on a big built wall. The
**LinuxGroove tag** (the penguin and the lettering) is the house tag. It
belongs to nobody.

A tag needs a clear wall as big as its picture. The big house tag is 6 x 3
blocks, so it is found in caves and on cliffs; a village house never has room
for it (a window or a door breaks up every wall). So there are two smaller
ones: the penguin on its own, 2 x 2, which fits a house's back and side
walls, and the penguin with the lettering, 3 x 2, for plain walls a bit
wider than that (not houses, which never have three clear blocks in a row). Pictures of how they look are in [screenshots/tags](screenshots/tags/).

## How they appear

`tags::place` works out each chunk's tags from the seed and the blocks alone:

- a chunk tries about one in `tags::ONE_IN` of its positions (2 or 3 spots,
  `tags::tries`) as a tag's lower left corner, each facing one of four ways;
  the spots come straight from the seed and the chunk's place, so this costs
  next to nothing next to meshing the chunk;
- a try works only if every block behind the picture is solid and opaque and
  every block in front of it is air, and the whole picture sits inside the
  one chunk (so changing a block in a neighbor never leaves one floating);
- the tag is picked by weight from the registry.

Nothing is saved or sent: every game with the same blocks finds the same tags,
a tag goes when its wall does, and a new wall can grow one. It's drawn as a
flat square (`tags::spawn`) a hair off the wall, made again with the chunk
(`mesh::remesh`). It's lit as its wall is: each corner of its blocks carries
the share of sky the wall's faces there see (`mesh::Sky`, `tags::Found`),
read through the chunks' ambient curve, so a tag deep in a cave is as dark as
the rock round it rather than glowing. It's pixels, so it's drawn with nearest
filtering, and it isn't part of the ray traced scene (`NotRaytraced`).

## The list

`assets/tags/tags.toml` lists the tags: id, name, picture, size in blocks, weight
and, for a player's tag, owner. Pictures are PNGs in `assets/tags/` listed in
`IMAGES` in `tags.rs`. The house tag has weight 8, a player's tag always 1.

## Players' own tags (reserved, not built)

A very few players will be allowed their own tag, earned and approved by
LinuxGroove. **One each, ever.** `Registry::grant(owner, tag)` is where it
lands: it refuses a second tag for the same owner (`Refused::OwnerHasOne`, any
case), a taken id, a size over `MAX_BLOCKS` and a missing owner. A granted tag
is spawned like the house tag.

Not built yet, and left for later:

- how a player earns or is given the right (the market would know it, by
  account);
- how a tag is submitted, checked (size, art, words) and approved by a
  moderator;
- how the game gets the list: the market would send the granted tags (id, owner,
  size, picture) when the game starts, the game would call `tags::grant` for each
  and load their pictures into `tags::Looks` (`setup` reads only the tags that
  ship with the game), and a tag leaves with its owner's grant;
- credit for the artist in About.

Tags don't change what the seed makes (they are drawn, not blocks), so
`world::GEN` never moves for them. A host and its guests must see the same
tags in the same places, so bump `net::PROTOCOL` when the placement rule
changes (where spots are tried or what makes one fit): PROTOCOL 49 is the
spots picked straight from the seed (`tags::tries`). Adding a tag to the
list needs no bump.

## Splash

`splash.rs` shows the LinuxGroove splash (`assets/splash/linuxgroove.png`,
the same Street Tag picture as the other games, 16:10, cropped to the window) over
everything for 1.5 seconds, then fades it over half a second. Its clock
starts with the first frame that shows it: at the start, frames come and go
showing nothing while pipelines compile (most of a second), so it asks for
pictures of the window until one isn't black and counts from that frame (3 s
at most), and a hitch counts as a fifteenth of a second. A key, click or
button skips it after 0.4 seconds. Not shown in shots, recordings, `--play`,
`--look` or with `--nosplash`.

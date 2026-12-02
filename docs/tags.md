# Tags

Sprayed pictures on walls, found while exploring: in caves, on cliffs and
inside old workings, and once in a long while on a big built wall. The
**LinuxGroove tag** (the penguin and the lettering) and the **Potluck tag**
(the game's title, 9 x 3, with a 6 x 2 one for tighter walls) are the house
tags. They belong to nobody.

The house tag comes in three sizes: the full picture, 6 x 3 blocks, a 3 x 2
one (`linuxgroove-small.png`, the same penguin and lettering rearranged, not
scaled) and the penguin alone, 2 x 2, each tried at the same spot where the
one before doesn't fit. A tag needs a
clear wall at least as big as its picture, so the small ones fit between a
built wall's windows where the big one can't. A village house is 5 blocks a
side with a door or a window in the middle of every wall, so it has no clear
3 x 2, but its back and side walls have 2 x 2 patches for the penguin. Don't
count on finding one on any particular building. Pictures of how they look are in
[screenshots/tags](screenshots/tags/).

## The tag wall by the start

A stone wall 12 blocks long and 6 high stands ahead and to the left of where
a new player starts, running north and south, so it is seen at an angle with
the way to the Green left open (`places::TAG_WALL`, built with the island, so
it is the same in every world). Two tags always hang on its east face: the
Potluck title at the top left and the small LinuxGroove tag at the bottom
right, two thirds of it under the title. `tags::place` puts both first in the
wall's chunk (`places::tag_wall_spots`), and they go with the wall like any
other. The trees where it stands are taken away. Worlds saved before it keep
what players changed and get the wall in ground they hadn't touched.

## How they appear

`tags::place` works out each chunk's tags from the seed and the blocks alone:

- a chunk tries about one in `tags::ONE_IN` of its positions (2 or 3 spots,
  `tags::tries`) as a tag's lower left corner, each facing one of four ways;
  the spots come straight from the seed and the chunk's place, so this costs
  next to nothing next to meshing the chunk;
- a try works only if every block behind the picture is solid and opaque and
  every block in front of it is air, and the whole picture sits inside the
  one chunk (so changing a block in a neighbor never leaves one floating);
- the tag is picked by weight from the registry, and where it doesn't fit,
  its `smaller` picture is tried at the same spot once every spot has tried
  its own, so a 3 x 2 never takes a 6 x 3's wall (the house tag's 3 x 2 has
  weight 0, so it's found only that way).

Nothing is saved or sent: every game with the same blocks finds the same tags,
a tag goes when its wall does, and a new wall can grow one. It's drawn as a
flat square (`tags::spawn`) a hair off the wall, made again with the chunk
(`mesh::remesh`). It's lit as its wall is: each corner of its blocks carries
the share of sky the wall's faces there see (`mesh::Sky`, `tags::Found`),
read through the chunks' ambient curve, so a tag deep in a cave is as dark as
the rock round it rather than glowing. It's pixels, so it's drawn with nearest
filtering, and it isn't part of the ray traced scene (`NotRaytraced`).

## The list

`assets/tags/tags.toml` lists the tags: id, name, picture, size in blocks, weight,
a smaller picture of the same tag (`smaller`) and, for a player's tag, owner.
Pictures are PNGs in `assets/tags/` listed in `IMAGES` in `tags.rs`. The house
tag has weight 8 and its 3 x 2 weight 0; a player's tag always 1 (and no
smaller picture, for now).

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
spots picked straight from the seed (`tags::tries`), 50 the 3 x 2 tried
where the 6 x 3 doesn't fit, 55 the tag wall by the start (below), and 56 that
wall's move to the side. Adding a tag to the list needs no bump.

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

## Players' own tags, and tags on backs

A few players have a tag of their own, and LinuxGroove team members may wear
the house tags.

- **Market groups and rights** (`groups.rs` in the market): groups have
  members and admins, and rights (`own_tag`, `house_tags`) belong to an
  account or a group. The LinuxGroove group holds `house_tags`; only its
  admins add or remove members (`potluck-share group add linuxgroove NAME admin`
  names the first ones, and `/api/groups/{slug}` does the rest). An own tag is
  one per account, ever; a ban takes it away.
- **Getting one** (`tags.rs` in the market): `POST /api/tags/request` with a
  name and a PNG of whole 32 px blocks, at most 9 x 3. The name goes through the
  word filter, the picture through the automatic check, and a moderator
  decides (`GET /api/tags/queue`, `POST /api/tags/{id}/decide`, or
  `potluck-share tag ...`). Removing a listed tag takes the right away.
  Younger players and banned accounts can't ask.
- **The pass**: `GET /api/tagpass` is a signed statement (handle, own tag,
  house right, expiry a day on). The game sends it with the tag it wants to a
  host (`Msg::Tag`); the host checks the signature, the expiry and the
  handle with the market's key and tells everyone only the result
  (`PlayerSnap::tag`: `own:ID`, `house:linuxgroove`, `house:potluck`). With no
  key or no pass a host shows nothing, and offline there is no tag. PROTOCOL 62.
- **On a back**: Make your own, Clothes, has a Tag on your back row (None, My
  tag, LinuxGroove, Potluck) only for accounts with a right. It's kept in
  settings, not in the look code. The tag is a flat picture on the back of the
  torso (`tagpass::decal`); an own tag shows only on the Hoodie, house tags on
  any shirt.
- **On a wall**: the Tag item (creative Materials page) is used on a wall's
  side, and the host checks it's in hand and the tag is the placer's own (never a house tag, and whatever they wear on their back). It's kept as a note on the block (like a sign), so breaking the
  block takes it too. Using the Tag on a tagged block takes the tag off if it's
  yours, or you run the world: the host, or an op on a server. Tags never
  appear on walls by themselves; `tags::place` is unchanged.
- **Survival**: a player with an own tag the host checked is given one Tag
  item as they play (it isn't used up by placing), so the item works in survival
  too.
- **From the command line**: `potluck-share tag set HANDLE FILE.png [NAME]`
  makes the player's tag from a PNG and lists it at once (the same checks as a
  request); `tag remove ID` takes it back. House tags:
  `potluck-share group add linuxgroove HANDLE`.
- Not built: a web form for requests and a page for group admins (the API and
  `potluck-share` do it).

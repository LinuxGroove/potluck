# Players' looks

How a player looks to everyone else: the four looks the game has now, and a plan for looks players make, upload, or make from a photo. Nothing past the first section is built yet; the questions at the end are Ken's to answer before it is.

## What's built

**Four looks** (`skins.rs`, `LOOKS`): Rambler and Tinker on a broad body, Gardener and Skipper on a slim one. Each is a body of boxes like every other `Person`: legs, shoes, sleeves, hands, a shirt, a belt and a head, with hair, faces and clothes made of more boxes on top (a scarf, a bib and straps, a daisy in the hair, a ponytail, stripes). The boxes' names choose their textures (`textures::skins::Skin::of`: cloth, bare skin, hair, smooth), so the looks are drawn from code, need no picture files, and look the same at every lighting tier, ray traced too. They keep the armor's part names and sizes, so caps, coats, leggings, boots, shields and what's in hand fit all four (a test checks hair stays under a cap).

**The choice** is `Settings::skin`, kept in `settings.toml`:

```toml
[skin]
source = "builtin"
id = "tinker"
```

A player who never chose gets one of the four from their device's id, the same every time (`skins::pick`), so a crowd that never opens the picker still looks mixed.

**A skin is a source and an id** (`skins::SkinId`). The source is `builtin`, `uploaded` or `generated`; a source a newer game knows and this one doesn't loads as `unknown`, so old games never fail to read new settings or messages. Only `builtin` ids are drawn today. Anything a game can't draw (an unknown id, any other source) is drawn as the player's fallback pick, so a new kind of look never breaks an older game: its player just looks like one of the four there.

**Over the network** (PROTOCOL 35): the `Hello` carries the joining player's skin, `Msg::Skin` says when they change it, and `PlayerSnap.skin` goes to each player who sees them when they first come into view and again only when it changes, as names do. The host keeps what it's told only when it's tidy (an id of at most 72 letters, digits, `-` and `_`) and drops anything but a `builtin` skin from a younger player. Bots pick one from their names.

**Your look** is on Settings, You. The camera comes round to face the player, like a mirror, with a light on them (and a stand-in for it when ray traced), and turns them with left and right or a click on Turn round; the look under the cursor is shown on them before it's chosen (with empty hands, so nothing hides it), and choosing one wears it straight away, in a world or on the title.

## Looks players make (later)

### Before uploads: a look maker

The cheapest next step needs no uploads at all: a maker in the game that picks a body (broad or slim), a skin tone, a hair style and colour, eyes, and clothes with their colours, all from lists the game has. Its result is a short `builtin` id that spells out the choices (`m-b2-s4-h7c3-...`), drawn from code like the four, so every game draws it, nothing needs moderating, and younger players can use it. It's also the editor the later steps build on.

### Uploaded looks

**What's uploaded.** A look is a Blockbench model of the person body, painted, made from a template we publish (the parts and sizes of the broad or slim body, by name). The game already reads and draws painted Blockbench models for creatures (`model.rs`, `creatures::painted_mesh`) and the market already reads their cubes (`model_cubes`), Blockbench is free, open source and runs on Linux, and keeping the template's parts keeps armor and held things fitting. A flat PNG painted over the template's layout could come too, for players who'd rather paint in any editor; the game would turn it into the same model.

**Limits** (all checked by the market and again by the game before drawing):

- One texture, at most 128 x 128 pixels, a file of at most 64 KB.
- The template's parts at their sizes, plus a few small extras (a hat brim, a tail) inside the body's reach, so nobody's hit box or armor lies.
- No see-through pixels on the face, body or limbs (no invisible players), and nothing that glows.
- The id is the file's SHA-256 (64 hex digits, inside the 72 the host allows), with the source `uploaded`. The same picture is the same id everywhere, and games cache it by hash as they cache creations' files.

**Moderation.** Looks go through the market like creations: its checks first, then the moderators' queue before anyone but their maker sees them (a `waiting` version), then reports, which hide a look after enough players report it (`market::report`, `decide`). Until a look is OK'd its maker sees it on their own game and everyone else sees their fallback. A moderator can mark a look all ages, as `versions.all_ages` does for creations. An automatic image check on the market's machine (an open model for nudity and hate symbols) could take load off moderators; that's a question below.

**Younger players** never upload. Their games show built-in looks and looks marked all ages only, and draw every other look as that player's fallback. The host already drops a younger player's own non-built-in skin.

**Hosting.** The market keeps each look as one row in SQLite and the file in its store by hash (`store.rs`, folder or S3), and signs a small manifest for it (owner, hash, state, all ages) with the key it signs creations with. Looks don't need Forgejo: there's no history or code to keep. A game fetches a look's file and manifest by its hash, checks both, and keeps it in `looks/` in its data folder.

**Getting it to other players.** The id travels as it does now. Each game fetches looks from the market itself. Where it can't (a LAN with no internet), the host can pass on files it holds with the market's signature, once per look per player and at most 64 KB each, so nobody can pass unchecked pictures round a LAN. Worlds shared from home and the relay carry the same messages, so they need nothing more.

## Looks made from a photo (much later, if ever)

**What.** A player picks or takes a photo of themselves; the game turns it into a look (skin tone, hair colour and length, glasses, clothes' colours), which they finish in the look maker. What comes out is an ordinary look, uploaded and moderated like any other, with the source `generated`, so nothing new travels.

**Privacy.** The photo never leaves the computer and is never kept: it's read, turned into choices or a picture, and dropped. Only the look is saved. It's asked for each time, in plain words that say this. Nothing that could pick the person out (face measurements, the photo, a thumbnail) is stored or sent.

**Younger players**: off, with no parent setting to turn it on at first.

**Open source on Linux.** There are two ways to do it:

- **Measure, don't generate** (recommended first). A small open face-landmark model and colour sampling read skin tone, hair colour and length, and glasses, and pick the nearest choices in the look maker. It runs on any CPU, it's a small download, it can't draw anything it shouldn't, and the result is a `builtin` maker id, so it needs no moderation at all.
- **Generate the picture** with an open image model through Lemonade on the player's machine, as Silver Tongue runs its models. It's a big download, wants a GPU, and gives pictures that still need moderating.

**Legal.** Have a lawyer read this before building either way. Photos of faces are personal data under COPPA (US) and the GDPR; measuring a face can count as biometric data (GDPR article 9, Illinois' BIPA, Texas' CUBI) even when it never leaves the device; and the UK's Age Appropriate Design Code asks for privacy by default for anyone who might be a child.

## Questions for Ken

1. **Names.** The four are named for their clothes (Rambler, Tinker, Gardener, Skipper), and the game never says man or woman. Keep those names, or call them Look 1 to 4?
2. **When to choose.** Ask new players to pick a look the first time they play, or leave it in Settings, You?
3. **Next step.** Build the look maker (skin tones, hair, colours from lists, fine for younger players) before uploads?
4. **Upload format.** Our own template painted in Blockbench, a flat PNG over the template, or both? Taking the 64 x 64 skin layout other block games use would bring people's skins with them, but our bodies are a different shape (they'd stretch), and it invites uploading other people's art.
5. **Image moderation.** Moderators only, or an automatic check on the market's machine as well?
6. **Photo looks.** Measure and pick (small, safe, no moderation), generate (bigger and more striking), or not at all? Either way, after a lawyer has looked.

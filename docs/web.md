# Potluck in the browser

An experimental build that runs the game in a web page (WebAssembly, drawn with
WebGPU). It's for trying the world, the look and the controls quickly; it isn't
a replacement for the snap or the desktop zips yet.

## Running it

- **From CI:** Actions, Web build, Run workflow. Download the `potluck-web`
  artifact, unzip it, run `python3 -m http.server` in the folder and open
  `http://localhost:8000`. (The page has to come over http or https, not file.)
  Tick **publish** to put it on GitHub Pages instead; that replaces the website
  there until the Website workflow next runs on main.
- **Locally:** `tools/web.sh` (needs `rustup target add wasm32-unknown-unknown`
  and `wasm-bindgen-cli` at the version in Cargo.lock), then
  `python3 -m http.server -d build/web 8080`.

The page needs a browser with **WebGPU**: recent Chrome or Edge, Safari 26, or
Firefox with it turned on. The address stands in for the command line:
`index.html?play` goes straight into the world, `?lighting=medium` asks for
more than the default Low, `?size=1280x720` is ignored (the canvas fills the
page).

## What works

- The world: terrain, biomes, caves, building and breaking, the sky, weather,
  water, the island and the Green, creatures' bodies, the menus, controller and
  keyboard and mouse.
- Joining a server by address (`wss://` only, since pages can't open `ws://`),
  through the browser's own WebSocket.

## What doesn't (and why)

- **Creations don't run.** They're Luau, which is C++ and needs a C library the
  browser target doesn't have. `crates/mlua-web` is a stand-in with mlua's API
  in which every call fails, so each creation shows as failed to load and the
  game plays as the bare world: no villagers, mobs, tools' wear, crops,
  crafting and the rest, which are all creations. Running them needs Luau built
  for wasm (wasi-sdk's libc++ plus setjmp support) or a Luau written in Rust.
- **Nothing is saved.** Settings, worlds and waypoints use files, which the
  browser doesn't have; saving them in the page's storage is the next step.
- **No market, codes or sign-in:** the HTTP calls are replaced by ones that say
  they're offline (`ureq_web.rs`), and the market doesn't allow cross-origin
  requests yet.
- **No hosting, LAN or worlds shared from home:** a page can't listen or open
  QUIC (`p2p_web.rs`, `transport.rs`).
- **No clipboard paste, dev bridge, type checking or play bots.**
- Lighting starts at Low; the ray traced tier isn't in the web build.
- Music and sound start only after the first click, as browsers require.

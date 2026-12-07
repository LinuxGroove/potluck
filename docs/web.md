# Potluck in the browser

An experimental build that runs the game in a web page (WebAssembly, drawn with
WebGPU). It's for trying the world, the look and the controls quickly; it isn't
a replacement for the snap or the desktop zips yet.

## Running it

- **From CI:** Actions, Web build, Run workflow. Download the `potluck-web`
  artifact, unzip it, run `python3 -m http.server` in the folder and open
  `http://localhost:8000`. (The page has to come over http or https, not file.)
  Tick **publish** to put it at `/play` on GitHub Pages: the website is built
  again and published with it, and the build is kept in the `web-latest`
  release so the Website workflow puts it back at `/play` on every push to main.
- **Locally:** `tools/web.sh` (needs `rustup target add wasm32-unknown-unknown`
  and `wasm-bindgen-cli` at the version in Cargo.lock), then
  `python3 -m http.server -d build/web 8080`.

The page needs a browser with **WebGPU**: recent Chrome or Edge, Safari 26, or
Firefox with it turned on. The address stands in for the command line:
`index.html?play` goes straight into the world, `?lighting=medium` asks for
more than the default Low, `?size=1280x720` is ignored (the canvas fills the
page).

**Chrome on Linux** has WebGPU but gives pages no GPU unless it's turned on, and
with Vulkan alone the GPU is lost on the first frame (Dawn can't import the
canvas memory). Start it with ANGLE on Vulkan too:

    google-chrome --ozone-platform=x11 --enable-unsafe-webgpu --enable-features=Vulkan,VulkanFromANGLE,DefaultANGLEVulkan --use-angle=vulkan

`--ozone-platform=x11` matters on a Wayland desktop: Chrome can't show Vulkan output as a Wayland window, so the window stays black while the game runs. (Close every Chrome window first, or the flags are ignored.) Without the flags the
page says so instead of showing an empty screen.

## What works

- The world: terrain, biomes, caves, building and breaking, the sky, weather,
  water, the island and the Green, creatures' bodies, the menus, controller and
  keyboard and mouse.
- Joining a server by address (`wss://` only, since pages can't open `ws://`),
  through the browser's own WebSocket.

- Creations run: Luau (C++) is built for the browser with wasi-sdk (`tools/web.sh`
  fetches it): its libc++ and setjmp, with `crates/wasm-libc` answering the
  allocator and the clock, and `web/env.js` and `web/wasi.js` filling the few
  imports left. Villagers, mobs, tools and the rest play as on the desktop.
  Type checking isn't there (`check_web.rs`).

## What doesn't (and why)

- **Saving is small.** Files are kept in the page's localStorage (`crates/potluck/src/fs.rs`,
  std::fs on a desktop): settings, waypoints, the creations you make and a world's changes
  are saved, but the browser allows only about 5 MB for the whole site, a full store makes
  saving fail with a message, and clearing the site's data erases it all.
- **No market, codes or sign-in:** the HTTP calls are replaced by ones that say
  they're offline (`ureq_web.rs`), and the market doesn't allow cross-origin
  requests yet.
- **No hosting, LAN or worlds shared from home:** a page can't listen or open
  QUIC (`p2p_web.rs`, `transport.rs`).
- **No clipboard paste, dev bridge, type checking or play bots.**
- Lighting starts at Low; the ray traced tier isn't in the web build.
- Music and sound start only after the first click, as browsers require.

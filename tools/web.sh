#!/bin/sh
# Builds Potluck for the browser into build/web (the game as WebAssembly, its
# JavaScript glue and web/index.html). Needs the wasm32 target and a
# wasm-bindgen-cli of the same version as the wasm-bindgen in Cargo.lock.
#
#   tools/web.sh            # then: python3 -m http.server -d build/web 8080
#
# The page needs WebGPU (recent Chrome or Edge). See docs/web.md.
set -eu
cd "$(dirname "$0")/.."

want=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[version = "]/, ""); print; exit }' Cargo.lock)
have=$(wasm-bindgen --version 2>/dev/null | awk '{ print $2 }' || true)
if [ "$want" != "$have" ]; then
  echo "wasm-bindgen $want is needed (found '${have:-none}'): cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi

# getrandom picks the browser's randomness by cfg, not by feature
RUSTFLAGS="${RUSTFLAGS:-} --cfg getrandom_backend=\"wasm_js\"" \
  cargo build --profile web --bin potluck --target wasm32-unknown-unknown

rm -rf build/web
mkdir -p build/web
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir build/web --out-name potluck \
  target/wasm32-unknown-unknown/web/potluck.wasm
if command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -Os -o build/web/potluck_bg.wasm.opt build/web/potluck_bg.wasm && mv build/web/potluck_bg.wasm.opt build/web/potluck_bg.wasm
fi
cp web/index.html build/web/index.html
ls -l build/web

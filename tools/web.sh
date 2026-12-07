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

# Luau is C++, built with wasi-sdk (libc, libc++ and setjmp for wasm32): WASI_SDK is its folder,
# fetched into build/wasi-sdk when not set
if [ -z "${WASI_SDK:-}" ]; then
  WASI_SDK="$PWD/build/wasi-sdk/wasi-sdk-30.0-x86_64-linux"
  if [ ! -x "$WASI_SDK/bin/clang" ]; then
    mkdir -p build/wasi-sdk
    curl -sSfL https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-30/wasi-sdk-30.0-x86_64-linux.tar.gz | tar xz -C build/wasi-sdk
  fi
fi
SR="$WASI_SDK/share/wasi-sysroot"
L="$SR/lib/wasm32-wasip1"
export CC_wasm32_unknown_unknown="$WASI_SDK/bin/clang" CXX_wasm32_unknown_unknown="$WASI_SDK/bin/clang++" AR_wasm32_unknown_unknown="$WASI_SDK/bin/llvm-ar"
export CFLAGS_wasm32_unknown_unknown="--sysroot=$SR -isystem $SR/include/wasm32-wasip1"
export CXXFLAGS_wasm32_unknown_unknown="--sysroot=$SR -isystem $SR/include/wasm32-wasip1/c++/v1 -isystem $SR/include/c++/v1 -isystem $SR/include/wasm32-wasip1 -DLUA_USE_LONGJMP=1 -mllvm -wasm-enable-sjlj"
export CXXSTDLIB_wasm32_unknown_unknown=c++

# getrandom picks the browser's randomness by cfg, not by feature. crt1-reactor.o keeps lld from
# wrapping every export in the C++ constructors (main runs them once); the rest is Luau's libc.
RUSTFLAGS="${RUSTFLAGS:-} --cfg getrandom_backend=\"wasm_js\" -L native=$L -C link-arg=-lc++abi -C link-arg=-lsetjmp -C link-arg=-lc -C link-arg=--allow-undefined -C link-arg=$L/crt1-reactor.o -C link-arg=--allow-multiple-definition" \
  cargo build --profile web --bin potluck --target wasm32-unknown-unknown

rm -rf build/web
mkdir -p build/web
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir build/web --out-name potluck \
  target/wasm32-unknown-unknown/web/potluck.wasm
if command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -Os -o build/web/potluck_bg.wasm.opt build/web/potluck_bg.wasm && mv build/web/potluck_bg.wasm.opt build/web/potluck_bg.wasm
fi
cp web/index.html web/env.js web/wasi.js build/web/
# the page shows download progress against the wasm's real size (servers compress it on the way)
sed -i "s/name=\"potluck-wasm-size\" content=\"0\"/name=\"potluck-wasm-size\" content=\"$(wc -c < build/web/potluck_bg.wasm)\"/" build/web/index.html
ls -l build/web

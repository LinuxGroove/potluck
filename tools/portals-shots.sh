#!/bin/sh
# Screenshots of every gate and title style, for docs/portals.md, from the
# demo set (POTLUCK_HOLO_DEMO=1: three gates and the four title styles near
# the start). Lobby shots need a server of several worlds: run
# potluck-server with [lobby] mode = "auto" and two [[world]]s, then give
# this script's game --join=ws://127.0.0.1:PORT.
#
#   tools/portals-shots.sh [out dir] [size] [game binary]
set -eu
out=${1:-docs/screenshots/portals}
size=${2:-2560x1440}
bin=${3:-target/release/potluck}
mkdir -p "$out"
export POTLUCK_HOME="${POTLUCK_HOME:-/tmp/potluck-portals-home}"
export POTLUCK_HOLO_DEMO=1
# name, --at (x,y,z,yaw,pitch), --time
for v in "all-day:192,33,296,0,-6:0.5" "glyph-close:192,30,284,0,-4:0.5" "all-night:192,33,296,0,-6:0.0" "voxel-high:204,41,282,0,-20:0.5"; do
    IFS=: read -r name at tod <<EOF
$v
EOF
    "$bin" --shot="$out/$name.png" --after=14 --at="$at" --time="$tod" --size="$size" --lighting=high --screen=play --no-vsync > "$out/$name.log" 2>&1 || true
    rm -f "$out/$name.log"
done

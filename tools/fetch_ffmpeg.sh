#!/usr/bin/env bash
# Puts a static ffmpeg in DEST for the desktop builds to carry (`record.rs`
# looks for it beside the game). Run from the repository root:
#   tools/fetch_ffmpeg.sh windows dist/potluck
#   tools/fetch_ffmpeg.sh macos dist/Potluck.app/Contents/MacOS
# The builds are GPL (with x264) and run as a program of their own, which the
# game's AGPL allows; their licence text goes in DEST as ffmpeg-LICENSE.txt.
set -euo pipefail
os=${1:?windows or macos}
dest=${2:?where to put ffmpeg}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$dest"
case "$os" in
  windows)
    curl -fsSL -o "$tmp/ff.zip" https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip
    7z x -y "-o$tmp/x" "$tmp/ff.zip" >/dev/null
    cp "$tmp"/x/*/bin/ffmpeg.exe "$dest/"
    cp "$tmp"/x/*/LICENSE.txt "$dest/ffmpeg-LICENSE.txt"
    ;;
  macos)
    # one build, for Intel Macs, which Apple silicon runs through Rosetta
    # The download is a third party's and has gone missing before (HTTP 410
    # on 2026-12-25), so a failure here must not stop a release: the game
    # records only when it finds an ffmpeg, and plays the same without one.
    if ! { curl -fsSL --retry 3 -o "$tmp/ff.zip" https://evermeet.cx/ffmpeg/getrelease/zip &&
           unzip -q -o "$tmp/ff.zip" -d "$tmp/x"; }; then
      echo "::warning::Couldn't fetch ffmpeg for macOS; this build can't record video"
      exit 0
    fi
    cp "$tmp/x/ffmpeg" "$dest/ffmpeg"
    chmod +x "$dest/ffmpeg"
    echo "ffmpeg is licensed under the GPL: https://ffmpeg.org/legal.html" > "$dest/ffmpeg-LICENSE.txt"
    ;;
  *) echo "unknown os $os" >&2; exit 1 ;;
esac

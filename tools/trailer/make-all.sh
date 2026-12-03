#!/bin/sh
# The whole trailer, from nothing, on amd-halo. Read docs/trailer-footage.md first.
# Assumes the work folder ~/potluck-trailer (this tools/trailer copied into it, the release build in target/,
# a POTLUCK_HOME at home/ with age_asked = true), Lemonade running (ACE-Step-Music) and Chrome.
set -e
cd "$HOME/potluck-trailer"
python3 plans/gen.py                         # camera plans (plans/NN-name.json), flags in plans/*.flags
./final.sh 1                                 # every plan -> clips/NN-name-take1.mp4 (2560x1440 60 fps)
# (edit final.sh's tier: High is steadier than Ultra, which is grainy)
(cd web && node rec.js)                      # website clips -> clips/_web/*.webm (convert with ffmpeg)
sh trailer/music-gen.sh                      # three 110 s tracks -> trailer/music/track1..3.wav
(cd trailer/cards && node cards.js)          # title, end and caption PNGs from the site's own logo and fonts
python3 trailer/build.py track3              # cut to the music's onsets -> trailer/out/potluck-trailer-track3.mp4

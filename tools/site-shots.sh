#!/bin/sh
# The website's pictures (site/img/shots): scenes, creatures and screens
# from the game itself, shot on a real graphics card in a scratch world.
#
#   tools/site-shots.sh [out dir] [size] [game binary] [only]
#
# Defaults: /tmp/potluck-site-shots, 2560x1440 and target/release/potluck
# (build it with `cargo build --release --bin potluck --features raytracing`).
# `only` is a word a shot's name must contain (`creature`, `screen`). Each
# shot is <name>.png, its log <name>.log. tools/website.py turns them into the
# JPEGs the site uses (site/img/shots/<name>-1600.jpg and -800.jpg).
#
# Every shot holds a lock (POTLUCK_SHOT_LOCK, /tmp/potluck-capture.lock by
# default) while its game runs, so two runs on one machine take turns rather
# than fighting over the graphics card: give other capture tools the same file.
set -eu
out=${1:-/tmp/potluck-site-shots}
size=${2:-2560x1440}
bin=${3:-target/release/potluck}
only=${4:-}
mkdir -p "$out"
export POTLUCK_HOME="$out/home"
# the player's name in the pictures, which the game takes from USER
export USER=Robin
lock=${POTLUCK_SHOT_LOCK:-/tmp/potluck-capture.lock}

# name | lighting | the shot's own options (see `--shot` in src/main.rs:
# --at=x,y,z,yaw,pitch with yaw 0 looking north and 90 west, and a height of
# 0 or less that far above the ground; --time 0.25 sunrise, 0.5 noon,
# 0.75 sunset)
green='--at=186,-3,293,-8,-7'
paddock='--at=228,-6,252,90,-10'
forest='--at=200,-1.7,142,180,2'
camp='--at=291,-1.7,328,90,2'
shots="hero-green-evening|ultra|$green --time=0.71
hero-green-morning|ultra|$green --time=0.33
green-noon|high|$green --time=0.47
paddock-evening|ultra|$paddock --time=0.7
green-night|ultra|$green --time=0.92
rooftop-sunset|ultra|--at=58,33.6,212,80,-6 --time=0.735
misty-forest|ultra|$forest --time=0.3
camp-meadow|ultra|$camp --time=0.47
camp-above|ultra|--at=300,-44,360,40,-22 --time=0.72
balcony-dusk|high|--at=46.4,27.4,207.2,82,-3 --time=0.745
library|ultra|--at=61,27.6,206,90,4 --time=0.6
farm-night|ultra|--at=241,-1.7,309,90,8 --time=0.93
season-autumn|ultra|$forest --time=0.42 --season=autumn:0.6
season-winter|ultra|$green --time=0.45 --season=winter:0.6 --weather=snow:0.6
weather-rain|ultra|$paddock --time=0.55 --weather=rain:0.8:3,1
weather-storm|ultra|$green --time=0.62 --weather=storm:0.9:6,2
weather-fog|ultra|$forest --time=0.28 --weather=fog:0.8
cave-torch|high|--at=181.5,-95,282.5,-90,-46 --exact --time=0.5 --put=184,-95,283,Torch --hold=Torch
cave-torch-ultra|ultra|--at=181.5,-95,282.5,-90,-46 --exact --time=0.5 --put=184,-95,283,Torch --hold=Torch
cave-moonsilver|high|--at=179.5,-98,328.5,-79,-45 --exact --time=0.5 --hold=Torch
cave-gold|high|--at=193.5,-73,261.5,72,43 --exact --time=0.5 --hold=Torch
cave-workings|high|--at=169.5,-6,299.5,-164,-9 --exact --time=0.5 --hold=Torch
cave-workings-ultra|ultra|--at=169.5,-6,299.5,-164,-9 --exact --time=0.5 --hold=Torch
person-armor|ultra|$camp --time=0.76 --person=30 --wear=Iron helmet,Iron coat,Iron leggings,Iron boots,Shield --hold=Torch
person-green|ultra|$green --time=0.68 --person=200 --hold=Stone pickaxe --lines
tiers-low|low|$green --time=0.71
tiers-medium|medium|$green --time=0.71
tiers-high|high|$green --time=0.71
creature-mossback|ultra|--at=creature:mossback --time=0.4
creature-rodeo-ram|ultra|--at=creature:rodeo-ram --time=0.4
creature-woolly|ultra|--at=creature:woolly --time=0.4
creature-duck|ultra|--at=creature:duck --time=0.4
creature-frog|ultra|--at=creature:frog --time=0.4
creature-pebble-crab|ultra|--at=creature:pebble-crab --time=0.4
creature-pup|ultra|--at=creature:pup --time=0.4
creature-glowbug|ultra|--at=creature:glowbug --time=0.88
creature-gnome|ultra|--at=creature:gnome --time=0.4
creature-jelly|ultra|--at=creature:jelly --time=0.4
creature-villagers|ultra|--at=creature:villagers --time=0.4
creature-tag-bot|ultra|--at=creature:tag-bot --time=0.4
creature-curator|ultra|--at=creature:curator --time=0.4
creature-hedgehog|ultra|--at=creature:hedgehog --time=0.4
creature-mole|ultra|--at=creature:mole --time=0.4
creature-goats|ultra|--at=creature:goats --time=0.4
creature-hens|ultra|--at=creature:hens --time=0.4
creature-bees|ultra|--at=creature:bees --time=0.4
screen-title|high|$green --time=0.71 --screen=title
screen-inside|high|--at=creature:mossback --time=0.45 --screen=inside
screen-tweak|high|--at=creature:mossback --time=0.45 --screen=tweak
screen-creations|high|$green --time=0.5 --screen=creations
screen-market|high|$green --time=0.5 --screen=market
screen-share|high|$green --time=0.5 --screen=share
screen-map|high|$green --time=0.5 --screen=map
screen-backpack|high|$green --time=0.5 --screen=backpack
screen-blocks|high|$green --time=0.5 --screen=blocks
screen-question|high|--at=creature:gnome --time=0.45 --screen=question
screen-chat|high|$green --time=0.5 --screen=chat --lines
screen-settings|high|$green --time=0.5 --screen=settings
screen-friends|high|$green --time=0.5 --screen=friends
screen-worlds|high|$green --time=0.5 --screen=worlds"

: > "$out/fps.txt"
echo "$shots" | while IFS='|' read -r name tier opts; do
    case "$name" in *"$only"*) ;; *) continue ;; esac
    # in the world unless a shot says which screen
    case "$opts" in *--screen=*) ;; *) opts="$opts --screen=play" ;; esac
    log="$out/$name.log"
    # one option a line, so --wear's spaces survive
    set -f
    old_ifs=$IFS
    IFS='
'
    # shellcheck disable=SC2046
    set -- $(echo "$opts" | sed 's/ --/\n--/g')
    IFS=$old_ifs
    set +f
    flock "$lock" "$bin" --shot="$out/$name.png" --after=14 --size="$size" --lighting="$tier" --no-vsync "$@" > "$log" 2>&1 || true
    fps=$(grep -o '[0-9]* frames a second' "$log" | head -1)
    echo "$name $tier: ${fps:-no frame rate}" | tee -a "$out/fps.txt"
done

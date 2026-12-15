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
# Two options are the script's own: --stage=creation:Kind@x,z,yaw[,lift];...
# stands creatures there (POTLUCK_SHOT_STAGE, for flyers that wouldn't
# turn up on their own), and --rise makes the Phoenix rise at once (its Tweak
# knob "delay" at 0, in a home of its own).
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
# 0.75 sunset; --clean leaves out the HUD and what's in hand, --hand keeps
# the hand, whose torch lights a cave)
green='--at=186,-3,293,-8,-7'
paddock='--at=228,-6,252,90,-10'
forest='--at=204,-5,157,200,-5'
camp='--at=291,-1.7,328,90,2'
shots="hero-green-evening|ultra|$green --time=0.71 --clean
green-noon|high|$green --time=0.47 --clean
paddock-evening|ultra|$paddock --time=0.7 --clean
green-night|ultra|$green --time=0.92 --clean
rooftop-sunset|ultra|--at=58,33.6,212,80,-6 --time=0.735 --clean
misty-forest|ultra|$forest --time=0.3 --weather=fog:0.25 --clean
camp-meadow|ultra|$camp --time=0.47 --clean
library|ultra|--at=61,27.6,206,90,4 --time=0.6 --clean
farm-night|ultra|--at=241,-1.7,309,90,8 --time=0.93 --clean
season-autumn|ultra|$forest --time=0.42 --season=autumn:0.6 --clean
season-winter|ultra|$green --time=0.45 --season=winter:0.6 --weather=snow:0.6 --clean
weather-rain|ultra|$paddock --time=0.55 --weather=rain:0.8:3,1 --clean
weather-storm|ultra|$green --time=0.62 --weather=storm:0.9:6,2 --clean
weather-fog|ultra|$forest --time=0.28 --weather=fog:0.8 --clean
cave-torch|high|--at=181.5,-95,282.5,-90,-46 --exact --time=0.5 --put=184,-95,283,Torch --hold=Torch --clean --hand
cave-moonsilver|high|--at=181.3,-100.3,328.1,-79,-42 --exact --time=0.5 --hold=Torch --clean --hand
cave-gold|high|--at=193.5,-73,261.5,72,43 --exact --time=0.5 --hold=Torch --clean --hand
cave-workings|high|--at=169.5,-6,299.5,-164,-9 --exact --time=0.5 --hold=Torch --clean --hand
person-armor|ultra|--at=291,-1.9,328,90,-4 --dist=5 --time=0.74 --person=skipper --wear=Iron helmet,Iron coat,Iron leggings,Iron boots,Shield --hold=Torch --clean
person-green|ultra|--at=186,0,293,-8,-8 --dist=4.5 --time=0.68 --person=gardener --hold=Stone pickaxe --lines
tiers-low|low|$green --time=0.71 --clean
tiers-medium|medium|$green --time=0.71 --clean
tiers-high|high|$green --time=0.71 --clean
creature-mossback|ultra|--at=creature:mossback --time=0.4 --clean
creature-rodeo-ram|ultra|--at=creature:rodeo-ram --time=0.4 --clean
creature-woolly|ultra|--at=creature:woolly --time=0.4 --clean
creature-duck|ultra|--at=creature:duck --time=0.4 --clean
creature-frog|ultra|--at=creature:frog --time=0.4 --clean
creature-pebble-crab|ultra|--at=creature:pebble-crab --time=0.4 --clean
creature-pup|ultra|--at=creature:pup --time=0.4 --clean
creature-glowbug|ultra|--at=creature:glowbug --time=0.88 --clean
creature-gnome|ultra|--at=creature:gnome --time=0.4 --clean
creature-jelly|ultra|--at=creature:jelly --time=0.4 --clean
creature-villagers|ultra|--at=creature:villagers --time=0.4 --after=10 --clean
creature-tag-bot|ultra|--at=creature:tag-bot --time=0.4 --clean
creature-curator|ultra|--at=creature:curator --time=0.4 --clean
creature-hedgehog|ultra|--at=creature:hedgehog --time=0.4 --clean
creature-mole|ultra|--at=creature:mole --time=0.4 --after=17 --clean
creature-goats|ultra|--at=creature:goats --time=0.4 --clean
creature-hens|ultra|--at=creature:hens --time=0.4 --after=12 --clean
creature-bees|ultra|--at=creature:bees --time=0.4 --clean
creature-songbirds|ultra|--at=creature:songbirds --time=0.4 --after=10 --clean --stage=songbirds:Azure lark@190,283,30,2.2;songbirds:Ember finch@192,284,-40,3.0;songbirds:Moss warbler@188,284,70,1.8
creature-hybrids|ultra|--at=creature:hybrids --time=0.78 --after=10 --clean --stage=hybrids:Batmare@193,284,20,3;hybrids:Owlpig@189,287,-30
creature-griffin|ultra|--at=creature:griffin --time=0.45 --after=10 --clean --stage=griffin:Griffin@196,272,20,7
creature-phoenix|ultra|--at=creature:phoenix --time=0.45 --after=20 --clean --rise
screen-title|high|$green --time=0.71 --screen=title
screen-inside|high|--at=creature:mossback --time=0.45 --screen=inside
screen-tweak|high|--at=creature:mossback --time=0.45 --screen=tweak
screen-creations|high|$green --time=0.5 --screen=creations
screen-market|high|$green --time=0.5 --screen=market
screen-share|high|$green --time=0.5 --screen=share
screen-map|high|$green --time=0.5 --screen=map
screen-backpack|high|$green --time=0.5 --screen=backpack
screen-workbench|high|$green --time=0.5 --screen=workbench
screen-find|high|$green --time=0.5 --screen=find
screen-look|high|$green --time=0.5 --screen=look
screen-maker|high|$green --time=0.5 --screen=maker
screen-birthday|high|$green --time=0.5 --screen=birthday
screen-blocks|high|$green --time=0.5 --screen=blocks
screen-chat|high|$green --time=0.5 --screen=chat --lines
screen-settings|high|$green --time=0.5 --screen=settings
screen-controls|high|$green --time=0.5 --screen=settings:1
screen-friends|high|$green --time=0.5 --screen=friends
screen-worlds|high|$green --time=0.5 --screen=worlds"

: > "$out/fps.txt"
echo "$shots" | while IFS='|' read -r name tier opts; do
    case "$name" in *"$only"*) ;; *) continue ;; esac
    # --stage is a shot's last option, to the end of the line
    stage=
    case "$opts" in *--stage=*) stage=${opts#*--stage=}; opts=${opts%% --stage=*} ;; esac
    # in the world unless a shot says which screen
    case "$opts" in *--screen=*) ;; *) opts="$opts --screen=play" ;; esac
    log="$out/$name.log"
    home="$out/home"
    case "$opts" in *--rise*)
        opts=$(echo "$opts" | sed 's/ --rise//')
        home="$out/home-phoenix"
        # the world the other shots made, so this one starts in it
        [ -d "$home" ] || cp -r "$out/home" "$home"
        echo '{"phoenix":{"delay":0}}' > "$home/tweaks.json" ;;
    esac
    # one option a line, so --wear's spaces survive
    set -f
    old_ifs=$IFS
    IFS='
'
    # shellcheck disable=SC2046
    set -- $(echo "$opts" | sed 's/ --/\n--/g')
    IFS=$old_ifs
    set +f
    # 14 seconds unless a shot says (a fern may stand in front of a mole)
    case "$opts" in *--after=*) after= ;; *) after=--after=14 ;; esac
    POTLUCK_HOME="$home" POTLUCK_SHOT_STAGE="$stage" flock "$lock" "$bin" --shot="$out/$name.png" ${after:+"$after"} --size="$size" --lighting="$tier" --no-vsync "$@" > "$log" 2>&1 || true
    fps=$(grep -o '[0-9]* frames a second' "$log" | head -1)
    echo "$name $tier: ${fps:-no frame rate}" | tee -a "$out/fps.txt"
done

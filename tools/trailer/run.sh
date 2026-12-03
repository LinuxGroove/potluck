#!/bin/sh
# plans/NAME.flags (optional) adds game flags such as --weather=rain:0.8 --season=winter:0.5
# run.sh NAME [size] [fps] [lighting] [extra flags]  : plans/NAME.json -> clips/NAME-take.mp4
name=$1; size=${2:-1920x1080}; fps=${3:-30}; light=${4:-ultra}; shift 4 2>/dev/null; flags=$(cat plans/$name.flags 2>/dev/null)
export POTLUCK_HOME=$HOME/potluck-trailer/home USER=Robin
exec 9>/tmp/potluck-capture.lock; flock 9
mkdir -p clips/$name.d
env -u VK_ICD_FILENAMES $HOME/potluck-trailer/target/release/potluck --play --demo=$HOME/potluck-trailer/clips/$name.d --film=$name.mp4:$HOME/potluck-trailer/plans/$name.json --size=$size --fps=$fps --lighting=$light $flags "$@" > logs/$name.log 2>&1

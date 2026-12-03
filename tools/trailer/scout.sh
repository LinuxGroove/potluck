#!/bin/sh
# scout.sh name x z [rel-height] [yaw] : a one-second look at a spot, scout/name.png
n=$1; x=$2; z=$3; h=${4:-6}; yaw=${5:-0}
cat > plans/_scout-$n.json <<J
{"secs":1,"clock":[{"t":0,"v":0.55}],"cam":[{"t":0,"at":[$x,-$h,$z],"yaw":$yaw,"pitch":-12}]}
J
./run.sh _scout-$n 1280x720 30 high
ffmpeg -y -loglevel error -ss 0.5 -i clips/_scout-$n.d/_scout-$n.mp4 -frames:v 1 scout/$n.png
rm -rf clips/_scout-$n.d plans/_scout-$n.json

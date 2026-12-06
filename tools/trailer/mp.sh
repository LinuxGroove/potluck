#!/bin/sh
# mp.sh: re-film the multiplayer skin clips (30-32) against a local server with six dressed bots
cd $HOME/potluck-trailer
rm -rf mp/server2; mkdir -p mp/server2
POTLUCK_HOME=$PWD/mp/server2 target/release/potluck-server --port=47300 --data=$PWD/mp/server2 --no-beacon > mp/server2.log 2>&1 &
SP=$!; sleep 8
NAMES=$(awk '{printf "%s%s",(NR>1?",":""),$1}' looks.txt); LOOKS=$(awk '{printf "%s%s",(NR>1?",":""),$2}' looks.txt)
POTLUCK_BOT_RADIUS=6 target/release/potluck-bots --address=ws://127.0.0.1:47300 --bots=6 --minutes=0 --build --names=$NAMES --looks=$LOOKS > mp/bots2.log 2>&1 &
BP=$!; sleep 25
for n in 30-multiplayer-skins-green 31-multiplayer-skins-wide 32-multiplayer-skins-night; do
  ./run.sh $n 2560x1440 60 high --join=ws://127.0.0.1:47300 >/dev/null 2>&1
  [ -f clips/$n.d/$n.mp4 ] && mv clips/$n.d/$n.mp4 clips/$n-take2.mp4 && rm -rf clips/$n.d
  echo "$(date +%T) $n mp done" >> final2.log
done
kill $BP $SP

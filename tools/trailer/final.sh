#!/bin/sh
# final.sh [take]: every plan at 2560x1440 60 fps, High lighting (Ultra is grainy), into clips/NAME-takeN.mp4
cd $HOME/potluck-trailer
take=${1:-2}
for p in plans/[0-9]*.json; do
  n=$(basename $p .json)
  case $n in 08-*|1[5-8]-*) HAND=--hand ;; *) HAND= ;; esac
  ./run.sh $n 2560x1440 60 high $HAND >/dev/null 2>&1
  [ -f clips/$n.d/$n.mp4 ] && mv clips/$n.d/$n.mp4 clips/$n-take$take.mp4 && rm -rf clips/$n.d
  echo "$(date +%T) $n done" >> final2.log
done
echo finished >> final2.log

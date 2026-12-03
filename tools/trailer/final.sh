#!/bin/sh
# final.sh [take]: every plan rendered 2560x1440 at 60 fps into clips/NAME-takeN.mp4
cd $HOME/potluck-trailer
take=${1:-1}
for p in plans/[0-9]*.json; do
  n=$(basename $p .json)
  case $n in 1[5-8]-underground*|19-*|2[0-5]-*) tier=high ;; *) tier=ultra ;; esac
  case $n in 08-*|1[5-8]-*) HAND=--hand ;; *) HAND= ;; esac
  ./run.sh $n 2560x1440 60 $tier $HAND >/dev/null 2>&1
  [ -f clips/$n.d/$n.mp4 ] && mv clips/$n.d/$n.mp4 clips/$n-take$take.mp4 && rm -rf clips/$n.d
  echo "$(date +%T) $n done" >> final.log
done
echo finished >> final.log

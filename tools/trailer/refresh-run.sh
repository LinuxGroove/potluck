#!/bin/sh
# refresh-run.sh SIZE FPS TAKE names... : render each plan at High into clips/NAME-takeTAKE.mp4
cd $HOME/potluck-trailer
size=$1; fps=$2; take=$3; shift 3
for n in "$@"; do
  rm -rf clips/$n.d
  ./run.sh $n $size $fps high
  [ -f clips/$n.d/$n.mp4 ] && mv clips/$n.d/$n.mp4 clips/$n-take$take.mp4 && rm -rf clips/$n.d
  echo "$(date +%T) $n done" >> refresh.log
done

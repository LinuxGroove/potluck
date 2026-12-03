#!/bin/sh
cd $HOME/potluck-trailer
for n in 01-explore-meadow 02-explore-blossom-grove 03-explore-pine-snow 04-explore-desert 05-explore-savanna 06-explore-rainforest 07-explore-coast-reef 08-build-cottage 09-weather-storm 10-weather-snow-winter 11-day-to-night-green 12-golden-hour-rain 14-contraption-lever-lamps; do
  case $n in 08-*) H=--hand ;; *) H= ;; esac
  ./run.sh $n 2560x1440 60 high $H >/dev/null 2>&1
  if [ -f clips/$n.d/$n.mp4 ]; then
    mv clips/$n-take1.mp4 clips/ultra/ ; mv clips/1080p60/$n-take1.mp4 clips/ultra/$n-take1-1080p.mp4
    mv clips/$n.d/$n.mp4 clips/$n-take1.mp4; rm -rf clips/$n.d
    ffmpeg -y -loglevel error -i clips/$n-take1.mp4 -vf scale=1920:1080:flags=lanczos -c:v libx264 -preset medium -crf 18 -maxrate 30M -bufsize 60M -profile:v high -level 4.2 -pix_fmt yuv420p -g 60 -movflags +faststart clips/1080p60/$n-take1.mp4
  fi
  echo "$(date +%T) $n" >> refilm2.log
done
echo finished >> refilm2.log

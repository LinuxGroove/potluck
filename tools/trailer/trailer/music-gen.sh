#!/bin/sh
cd $HOME/potluck-trailer/trailer/music
i=0
for seed in 11 22 33; do
  i=$((i+1))
  curl -s -m 1500 localhost:13305/v1/audio/generations -H 'Content-Type: application/json' -o track$i.wav -d "{\"model\":\"ACE-Step-Music\",\"prompt\":\"upbeat playful adventure game trailer, 128 bpm, bright synths, punchy drums, plucky marimba and bass, big uplifting build to a drop, joyful, cinematic energy, instrumental\",\"lyrics\":\"[Instrumental]\",\"duration\":110,\"seed\":$seed}"
  echo "$(date +%T) track$i $(ls -la track$i.wav | awk '{print $5}')" >> gen.log
done
echo finished >> gen.log

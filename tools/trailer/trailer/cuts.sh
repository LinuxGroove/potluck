#!/bin/sh
cd $HOME/potluck-trailer/trailer
python3 build.py electro "loops/2024-q3/x/Sketchbook 2024-07-04.ogg" --short > out/short.log 2>&1
python3 build.py electro "loops/2024-q3/x/Sketchbook 2024-07-04.ogg" --short --vertical > out/vert.log 2>&1
echo finished > out/cuts.done

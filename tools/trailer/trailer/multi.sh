#!/bin/sh
cd $HOME/potluck-trailer/trailer
L=loops
python3 build.py chiptune-penguins "$L/chiptune/x/Three Red Hearts Penguins vs Rabbits.ogg"
python3 build.py dnb-sketchbook "$L/2024-q1/x/Sketchbook 2024-02-07.ogg"
python3 build.py electro-sketchbook "$L/2024-q3/x/Sketchbook 2024-07-04.ogg"
echo finished > out/multi.done

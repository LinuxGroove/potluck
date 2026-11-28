"""The website's screenshots (tools/site-shots.sh's PNGs, or JPEGs made
from them) made into the JPEGs site/img/shots keeps: each at 1600 and 800
pixels wide, and the frame rates the lighting tiers' shots logged.
"""

import json
import re
from pathlib import Path

from . import pictures

WIDTHS = (1600, 800)


def import_shots(src, dest):
    src, dest = Path(src), Path(dest)
    dest.mkdir(parents=True, exist_ok=True)
    made = 0
    for png in sorted([*src.glob("*.png"), *src.glob("*.jpg")]):
        for w in WIDTHS:
            pictures.web_jpeg(png, dest / f"{png.stem}-{w}.jpg", w)
        made += 1
    # what each shot's log said about frames, for the tiers' captions
    fps = {}
    for log in sorted(src.glob("*.log")):
        m = re.findall(r"(\d+(?:\.\d+)?) frames a second", log.read_text(errors="replace"))
        if m:
            fps[log.stem] = float(m[-1])
    if fps:
        (dest / "fps.json").write_text(json.dumps(fps, indent=1, sort_keys=True) + "\n")
    print(f"{made} shots into {dest}")

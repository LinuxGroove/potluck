# Animation credits

`humanoid_clips.json` holds clips baked from **KayKit Character Animations 1.1**
by Kay Lousberg (https://kaylousberg.itch.io/kaykit-character-animations), released
under CC0 (public domain), so no credit is required; the About page names Kay
anyway. `tools/anim/bake_kaykit.py` makes the file from the pack's glTF in Blender
(run headless, see its header), turning each clip into per-joint rotations
from the standing rest pose (the first frame of `Idle_A`). The pack's free
download is enough; the paid tier only adds `.blend` sources.

The walk keeps the pack's spine, head, hip sway and timing from `Walking_A`, but
its arms and legs are made by the script (`walk_aims`).

`humanoid_clips_large.json` comes from the same pack's **Rig_Large** skeleton
(the big, heavy build used for the Gloam's three keepers), baked by the same
script with `--rig Rig_Large --suffix _large`. Its clips are baked at a hip height
of 0.6 and scaled to each body at run time; the walk and run are made by the
script as above.

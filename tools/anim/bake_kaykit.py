"""Bakes KayKit Rig_Medium clips into the compact JSON Potluck samples.

blender -b --factory-startup -P tools/anim/bake_kaykit.py [-- [--rig Rig_Medium|Rig_Large] [--root-scale S] [--suffix _name]]

--rig Rig_Large bakes the big characters' clips (bosses: `--rig Rig_Large --suffix _large`, written to
out/humanoid_clips_large.json and shipped as assets/anim/humanoid_clips_large.json). They are baked at the
medium body's size (hips at 0.6) and the game scales them to the body's own hip height.

--root-scale changes the root (hips translation) scale and the stride numbers (default 1.5303);
--suffix names the output humanoid_clips<suffix>.json and its report (default _limbs).

Axes are Potluck's: y up, faces -z, right = +x. All rotations are absolute, not relative to a parent joint.
spine and head are armature-space deltas from the rest pose (frame 0 of Idle_A).
The eight limb joints are made for straight boxes: the shortest arc (no twist) that takes straight down,
(0, -1, 0), onto the segment's direction in armature space, from its joint to the next one. Idle_A plays
no part in them. The elbow or knee turn alone is inverse(arm) * fore, inverse(leg) * shin.
The walk's limbs are made here (`walk_aims`), not taken from Walking_A, which lifts the thighs to the waist
and never swings the arms past the body (a march, on these bodies): each boot goes back at one speed for
half the cycle and swings forward for the other, the knee bends by a set curve, the hips ride at the height
that puts the planted boot on the ground, and the arms swing evenly each way against the legs. Walking_A
still gives the spine, the head, the hips' sway and the cycle's length.
Loop clips hold frames 0..N-1 of the cycle (the duplicate end frame is dropped): wrap N back to 0,
so a cycle lasts N / fps seconds. Non-loop clips last (N - 1) / fps seconds.
"""
import bpy, json, math, os, struct, sys
from mathutils import Quaternion, Vector

HERE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
args = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
OPTS = dict(zip(args[::2], args[1::2]))
SRC = os.path.join(HERE, 'dl/anim-extracted/KayKit_Character_Animations_1.1/Animations/gltf')
OUT = os.path.join(HERE, 'out')
SUFFIX = OPTS.get('--suffix', '_limbs')
RIG = OPTS.get('--rig', 'Rig_Medium')

FPS = 30
ROOT_SCALE = float(OPTS.get('--root-scale', 1.5303 if RIG == 'Rig_Medium' else 0.6251))
DEATH_FLOOR = -0.55
HIP_HEIGHT = 0.6  # Potluck hip height, for the report
MAX_BYTES = 700 * 1000
DOWN = Vector((0, -1, 0))  # Potluck axes: where a straight box limb points
# limb joint -> KayKit bones whose heads are the two ends of the segment
LIMBS = {
    'arm_l': ('upperarm.l', 'lowerarm.l'), 'arm_r': ('upperarm.r', 'lowerarm.r'),
    'fore_l': ('lowerarm.l', 'wrist.l'), 'fore_r': ('lowerarm.r', 'wrist.r'),
    'leg_l': ('upperleg.l', 'lowerleg.l'), 'leg_r': ('upperleg.r', 'lowerleg.r'),
    'shin_l': ('lowerleg.l', 'foot.l'), 'shin_r': ('lowerleg.r', 'foot.r'),
}
JOINTS = ['hips', 'spine', 'head', *LIMBS]

# name -> (KayKit action, loop)
LARGE_CLIPS = {
    'idle': ('Idle_A', True),
    'idle2': ('Idle_B', True),
    'walk': ('Walking_A', True),
    'run': ('Running_A', True),
    'hit': ('Hit_A', False),
    'death': ('Death_A', False),
    'dodge': ('Dodge_Forward', False),
    'slam': ('Melee_2H_Attack', False),
    'slash': ('Melee_1H_Slash', False),
    'stab': ('Melee_1H_Stab', False),
    'punch': ('Melee_Unarmed_Punch', False),
    'kick': ('Melee_Unarmed_Kick', False),
    'flex': ('Flexing', False),
    'transform': ('EXPERIMENTAL_Large_Transform', False),
}
MEDIUM_CLIPS = {
    'idle': ('Idle_A', True),
    'idle2': ('Idle_B', True),
    'walk': ('Walking_A', True),
    'run': ('Running_A', True),
    'sneak': ('Sneaking', True),
    'crawl': ('Crawling', True),
    'jump': ('Jump_Full_Short', False),
    'fall': ('Jump_Idle', True),
    'swing': ('Melee_1H_Attack_Slice_Diagonal', False),
    'swing2': ('Melee_1H_Attack_Slice_Horizontal', False),
    'stab': ('Melee_1H_Attack_Stab', False),
    'spin_attack': ('Melee_2H_Attack_Spin', False),
    'block': ('Melee_Block', False),
    'hit': ('Hit_A', False),
    'hit2': ('Hit_B', False),
    'death': ('Death_A', False),
    'death2': ('Death_B', False),
    'dodge': ('Dodge_Forward', False),
    'sit_down': ('Sit_Chair_Down', False),
    'sit_idle': ('Sit_Chair_Idle', True),
    'sit_up': ('Sit_Chair_StandUp', False),
    'cheer': ('Cheering', False),
    'wave': ('Waving', False),
    'interact': ('Interact', False),
    'throw': ('Throw', False),
    'bow_draw': ('Ranged_Bow_Draw', False),
    'bow_shoot': ('Ranged_Bow_Release', False),
    'cast': ('Ranged_Magic_Shoot', False),
}

CLIPS = LARGE_CLIPS if RIG == 'Rig_Large' else MEDIUM_CLIPS


def gltf_json(path):
    with open(path, 'rb') as f:
        data = f.read()
    n = struct.unpack('<I', data[12:16])[0]
    return json.loads(data[20:20 + n])


def pack_files():
    found = []
    for rig in (RIG,):
        d = os.path.join(SRC, rig)
        found += [(rig, os.path.join(d, f)) for f in sorted(os.listdir(d)) if f.endswith('.glb')]
    return found


def list_names():
    """Writes every action name in the pack; returns Rig_Medium's {action: file}."""
    lines, medium = [], {}
    for rig, path in pack_files():
        j = gltf_json(path)
        lines.append(f'## {os.path.basename(path)}')
        for a in j.get('animations', []):
            seconds = max(j['accessors'][s['input']]['max'][0] for s in a['samplers'])
            lines.append(f"{a['name']}\t{seconds:.4f} s")
            if a['name'] != 'T-Pose':
                medium[a['name']] = path
        lines.append('')
    head = [f'{RIG} actions without T-Pose: {len(medium)}', '', 'Mapping used (game name <- KayKit action, loop):']
    head += [f'{k} <- {a}{" (loop)" if loop else ""}' for k, (a, loop) in CLIPS.items()]
    absent = [w for w in ('swim', 'climb', 'danc') if not any(w in n.lower() for n in medium)]
    head += ['', 'No action in the pack for: ' + ', '.join('dance' if w == 'danc' else w for w in absent), '']
    with open(os.path.join(OUT, 'clip_names.txt'), 'w') as f:
        f.write('\n'.join(head + lines))
    return medium


def load(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = FPS  # before import: glTF times become 30 fps frames
    bpy.context.scene.render.fps_base = 1.0
    bpy.ops.import_scene.gltf(filepath=path)
    arm = next(o for o in bpy.data.objects if o.type == 'ARMATURE' and o.name.startswith(RIG))
    m = arm.matrix_world
    assert all(abs(m[r][c] - (r == c)) < 1e-5 for r in range(4) for c in range(4)), m
    return arm


def sample(arm, name):
    """Per frame: {bone: (armature-space rotation, head position)}."""
    action = bpy.data.actions.get(name) or next(a for a in bpy.data.actions if a.name.startswith(name + '_Rig'))
    ad = arm.animation_data or arm.animation_data_create()
    for t in ad.nla_tracks:
        t.mute = True
    ad.action = None
    for pb in arm.pose.bones:
        pb.matrix_basis.identity()
    ad.action = action
    slots = [s for s in action.slots if s.name_display == arm.name] or list(action.slots)
    ad.action_slot = slots[0]
    lo, hi = action.frame_range
    assert abs(lo - round(lo)) < 1e-3, (name, lo)
    count = int(math.floor(hi - lo + 1e-3)) + 1
    frames = []
    for i in range(count):
        bpy.context.scene.frame_set(int(round(lo)) + i)
        frames.append({pb.name: (pb.matrix.to_quaternion(), pb.head.copy()) for pb in arm.pose.bones})
    return frames


# Blender armature space (x, y, z) -> glTF (x, z, -y) -> turned pi about y: (-x, z, y)
def to_potluck_v(v):
    return Vector((-v.x, v.z, v.y))


def to_potluck_q(q):
    return Quaternion((q.w, -q.x, q.z, q.y))


# the walk made here: blocks, degrees (+ = forward) and shares of the cycle
WALK = {
    'stride': 0.56,  # how far a planted ankle travels back
    # the knee's bend through one leg's cycle: it lands (0), stands, pushes off (0.5) and swings through
    'knee': [(0.0, 6.0), (0.12, 16.0), (0.3, 8.0), (0.5, 46.0), (0.68, 64.0), (0.86, 24.0)],
    'handoff': 0.1,  # how long, either side of a landing, the hips take to pass from one boot to the other
    'arm': 26.0,  # an upper arm's swing, each way
    'elbow': (18.0, 32.0),  # the elbow's bend with the arm back, and forward
}
ARM_OUT = math.radians(36)  # arms are held out this far, since the game pulls them in (anim.rs, ARMS_IN)
LIMB = 0.3  # Potluck's thigh, and shin
SOLE = (-0.17, 0.14)  # a boot's toe and heel, along z from under the leg


def aim(deg, side=0.0, spread=0.0):
    """Where a limb points: pitched `deg` forward, and `spread` radians out to a side."""
    p = math.radians(deg)
    return Vector((side * math.sin(spread), -math.cos(spread) * math.cos(p), -math.cos(spread) * math.sin(p)))


def eased(keys, t):
    """A smooth loop through (time, value) keys over 0 to 1."""
    loop = [(keys[-1][0] - 1, keys[-1][1]), *keys, (keys[0][0] + 1, keys[0][1]), (keys[1][0] + 1, keys[1][1])]
    for (t0, a), (t1, b) in zip(loop, loop[1:]):
        if t0 <= t <= t1:
            k = (t - t0) / (t1 - t0)
            return a + (b - a) * k * k * (3 - 2 * k)
    raise ValueError(t)


def leg_for(step):
    """The thigh and shin `step` through a leg's cycle, and how far under the hip its boot then reaches."""
    half = WALK['stride'] / 2
    if step < 0.5:  # planted, going back
        z = -half + 4 * half * step
    else:  # swinging forward, leaving and landing at the planted boot's speed
        t = (step - 0.5) * 2
        z = (half * (2 * t**3 - 3 * t**2 + 1) + 2 * half * (t**3 - 2 * t**2 + t)
             - half * (-2 * t**3 + 3 * t**2) + 2 * half * (t**3 - t**2))
    bend = eased(WALK['knee'], step)
    # the leg's line from hip to ankle, tipped to put the ankle at z
    line = math.degrees(math.asin(-z / (2 * LIMB * math.cos(math.radians(bend) / 2))))
    thigh, shin = aim(line + bend / 2), aim(line - bend / 2)
    turn = DOWN.rotation_difference(shin)
    boot = min((turn @ Vector((0, 0, e))).y for e in SOLE)  # a tilted boot's lower corner
    return thigh, shin, -(LIMB * thigh.y + LIMB * shin.y + boot)


def walk_aims(i, count):
    """The limbs' directions and the hips' height (from standing) on frame i of the walk."""
    phase = i / count  # the left boot lands at 0, the right at 0.5
    out, reach, weight = {}, [], []
    for side, x, offset in (('l', -1.0, 0.0), ('r', 1.0, 0.5)):
        step = (phase + offset) % 1.0
        out['leg_' + side], out['shin_' + side], down = leg_for(step)
        reach.append(down)
        # how much this boot carries: all of it while planted, passing over smoothly at each end
        near = min(max((0.25 - abs((step - 0.25 + 0.5) % 1.0 - 0.5)) / WALK['handoff'] * 0.5 + 0.5, 0.0), 1.0)
        weight.append(near * near * (3 - 2 * near))
        forward = -math.cos(2 * math.pi * step)  # an arm is back as its leg lands ahead
        swing = WALK['arm'] * forward
        back, front = WALK['elbow']
        bend = back + (front - back) * (forward + 1) / 2
        out['arm_' + side] = aim(swing, x, ARM_OUT)
        out['fore_' + side] = aim(swing + bend, x, ARM_OUT)
    hips = sum(r * w for r, w in zip(reach, weight)) / sum(weight)
    return out, hips - HIP_HEIGHT


def bake(frames, rest, key):
    roots, rots = [], {j: [] for j in JOINTS[1:]}
    aims = []  # where each limb points, frame by frame
    for i, f in enumerate(frames):
        def d(bone):
            q = f[bone][0] @ rest[bone][0].inverted()
            q.normalize()
            return q

        def segment(start, end):
            return to_potluck_v(f[end][1] - f[start][1]).normalized()

        dirs = {joint: segment(*ends) for joint, ends in LIMBS.items()}
        if key == 'walk':  # the last source frame repeats the first
            dirs, height = walk_aims(i, len(frames) - 1)
        aims.append(dirs)
        pose = {
            'spine': to_potluck_q(d('spine').slerp(d('chest'), 0.5)),
            'head': to_potluck_q(d('head')),
            **{joint: DOWN.rotation_difference(v) for joint, v in dirs.items()},
        }
        for joint, q in pose.items():
            q.normalize()
            prev = rots[joint][-1] if rots[joint] else Quaternion()
            if q.dot(prev) < 0:  # keep neighbouring frames in one hemisphere, so nlerp is safe
                q.negate()
            rots[joint].append(q)
        root = to_potluck_v((f['hips'][1] - rest['hips'][1]) * ROOT_SCALE)
        if key == 'walk':
            root.y = height
        roots.append(root)
    return roots, rots, aims


def num(v, places):
    v = round(v, places)
    return 0 if v == 0 else (int(v) if v == int(v) else v)


def angle(a, b):
    return math.degrees(2 * math.acos(min(1.0, abs(a.dot(b)))))


def stance_speed(frames, bones):
    """KayKit units/s: median backward speed of a foot while it is on the floor (Blender +y is back)."""
    steps = []
    for bone in bones:
        track = [f[bone][1] for f in frames]
        floor = min(p.z for p in track)
        steps += [(b.y - a.y) * FPS for a, b in zip(track, track[1:]) if max(a.z, b.z) < floor + 0.02 and b.y > a.y]
    steps.sort()
    return (steps[len(steps) // 2] if steps else 0.0), len(steps)


def quat(v):
    return Quaternion((v[3], v[0], v[1], v[2]))


def direction(v):
    """Where a written limb quaternion points a straight-down box."""
    return quat(v) @ DOWN


def from_down(d):
    return math.degrees(d.angle(DOWN))


def pitch(d):
    """Degrees from straight down in the side view: positive = the far end is forward (-z)."""
    return math.degrees(math.atan2(-d.z, -d.y))


def limb_rows(clips):
    idle, walk, rows = clips['idle']['rot'], clips['walk']['rot'], []
    for joint in LIMBS:
        first = direction(idle[joint][0])
        steps = [direction(v) for v in walk[joint]]
        pitches = [pitch(d) for d in steps]
        top, where = max((from_down(direction(v)), key) for key, c in clips.items() for v in c['rot'][joint])
        rows.append(f'{joint:7s} {from_down(first):8.1f} {pitch(first):+7.1f} {max(map(from_down, steps)):9.1f}'
                    f' {max(pitches):+8.1f} {min(pitches):+8.1f} {top:9.1f} {where}')
    return rows


def main():
    os.makedirs(OUT, exist_ok=True)
    where = list_names()
    missing = [a for a, _ in CLIPS.values() if a not in where]
    assert not missing, missing

    arm = load(where['Idle_A'])
    rest = sample(arm, 'Idle_A')[0]
    rest_hips = rest['hips'][1].copy()

    sampled = {}
    for path in sorted({where[a] for a, _ in CLIPS.values()}):
        arm = load(path)
        for key, (action, _) in CLIPS.items():
            if where[action] == path:
                sampled[key] = sample(arm, action)

    clips, notes, strides, wanted = {}, [], [], {}
    for key, (action, loop) in CLIPS.items():
        frames = sampled[key]
        roots, rots, wanted[key] = bake(frames, rest, key)
        source = len(frames)
        seam = max(angle(r[0], r[-1]) for r in rots.values()), (roots[0] - roots[-1]).length
        if key.startswith('death') and min(v.y for v in roots) < DEATH_FLOOR:
            notes.append(f'{key}: root y clamped from {min(v.y for v in roots):.4f} to {DEATH_FLOOR}')
            for v in roots:
                v.y = max(v.y, DEATH_FLOOR)
        if loop:
            if seam[0] > 1.0 or seam[1] > 0.005:
                notes.append(f'{key}: loop seam is open in the source: {seam[0]:.2f} deg, root {seam[1]:.4f}')
            roots = roots[:-1]
            rots = {j: r[:-1] for j, r in rots.items()}
        out_root = [[num(c, 4) for c in v] for v in roots]
        out_rot = {j: [[num(c, 4) for c in (q.x, q.y, q.z, q.w)] for q in r] for j, r in rots.items()}
        n = len(out_root)
        if not loop:
            while n > 1 and out_root[n - 1] == out_root[n - 2] and all(r[n - 1] == r[n - 2] for r in out_rot.values()):
                n -= 1
            out_root = out_root[:n]
            out_rot = {j: r[:n] for j, r in out_rot.items()}
        clips[key] = {'loop': loop, 'frames': n, 'root': out_root, 'rot': out_rot}
        if n != source:
            notes.append(f'{key}: {source} source frames -> {n}')

        if key in ('walk', 'run', 'sneak', 'crawl'):
            seconds = n / FPS
            foot, samples = stance_speed(frames, ('foot.l', 'foot.r'))
            toe, _ = stance_speed(frames, ('toes.l', 'toes.r'))
            spans = [max(f[b][1].y for f in frames) - min(f[b][1].y for f in frames) for b in ('foot.l', 'foot.r')]
            path = [sum((b[bone][1] - a[bone][1]).length for a, b in zip(frames, frames[1:]))
                    for bone in ('foot.l', 'foot.r')]
            strides.append(
                f'{key:6s} cycle {seconds:.4f} s | foot fore-aft span {sum(spans) / 2 * ROOT_SCALE:.3f}'
                f' | 2 x span {sum(spans) * ROOT_SCALE:.3f} | foot path length {sum(path) / 2 * ROOT_SCALE:.3f}\n'
                f'       planted foot: {foot * ROOT_SCALE:.3f} u/s -> {foot * ROOT_SCALE * seconds:.3f} u/cycle'
                f' ({samples} samples) | planted toes: {toe * ROOT_SCALE:.3f} u/s -> {toe * ROOT_SCALE * seconds:.3f} u/cycle')
            if key == 'walk':
                speed = WALK['stride'] / (seconds / 2)
                strides.append(f'       as made here: planted boot {speed:.3f} u/s; anim.rs WALK_SPEED matches this')

    doc = {'fps': FPS, 'joints': JOINTS, 'clips': clips}
    json_path = os.path.join(OUT, f'humanoid_clips{SUFFIX}.json')
    with open(json_path, 'w') as f:
        json.dump(doc, f, separators=(',', ':'), allow_nan=False)

    # ---------- check what was written ----------
    size = os.path.getsize(json_path)
    with open(json_path) as f:
        got = json.load(f)
    assert size < MAX_BYTES, size
    assert list(got['clips']) == list(CLIPS)
    rows = []
    for key, c in got['clips'].items():
        n = c['frames']
        assert len(c['root']) == n and all(len(v) == 3 for v in c['root']), key
        assert sorted(c['rot']) == sorted(JOINTS[1:]), key
        step = 0.0
        for r in c['rot'].values():
            assert len(r) == n, key
            assert all(abs(math.sqrt(sum(x * x for x in q)) - 1) < 2e-3 for q in r), key
            qs = [Quaternion((q[3], q[0], q[1], q[2])) for q in r]
            pairs = list(zip(qs, qs[1:])) + ([(qs[-1], qs[0])] if c['loop'] else [])
            step = max([step] + [angle(a, b) for a, b in pairs])
        ys = [v[1] for v in c['root']]
        seconds = (n if c['loop'] else n - 1) / FPS
        rows.append(f"{key:12s} {CLIPS[key][0]:34s} {n:4d} {str(c['loop']):5s} {seconds:6.3f} "
                    f"{min(ys):8.4f} {max(ys):8.4f} {step:7.1f}")
    # the rest frame must bake to identity (root, spine, head); limbs must point where the source segments do
    first = got['clips']['idle']
    assert first['root'][0] == [0, 0, 0] and all(first['rot'][j][0] == [0, 0, 0, 1] for j in ('spine', 'head'))
    miss = 0.0
    for key, c in got['clips'].items():
        for joint, (start, end) in LIMBS.items():
            for v, aim in zip(c['rot'][joint], wanted[key]):
                want = aim[joint]
                miss = max(miss, math.degrees(direction(v).angle(want)))
    assert miss < 0.1, miss
    left = to_potluck_v(rest['upperarm.l'][1])
    assert left.x < 0, left

    limbs = limb_rows(got['clips'])

    report = [
        f'{json_path}: {size} bytes, {len(clips)} clips, {sum(c["frames"] for c in clips.values())} frames, loads OK',
        f'rest hips height {rest_hips.z:.4f} KayKit -> {rest_hips.z * ROOT_SCALE:.4f} Potluck; '
        f'left upper arm at Potluck x {left.x:.3f}',
        f'root scale {ROOT_SCALE}; the scale that puts KayKit hips at Potluck {HIP_HEIGHT} is {HIP_HEIGHT / rest_hips.z:.4f}',
        'spine = slerp(spine delta, chest delta, 0.5); loop clips drop the end frame (duration N/30)',
        'arm/fore/leg/shin = shortest arc from (0, -1, 0) to the segment direction (straight boxes, no Idle_A); the '
        'walk\'s directions are made by walk_aims',
        f'limb check: written quaternions point within {miss:.3f} deg of their aims on every frame (the source segments, '
        'or as made here for the walk)',
        '',
        f"{'clip':12s} {'action':34s} {'N':>4s} {'loop':5s} {'secs':>6s} {'rootYmin':>8s} {'rootYmax':>8s} {'maxdeg':>7s}",
        *rows, '',
        'maxdeg = largest joint turn between neighbouring frames (loop seam included)', '',
        f'Stride estimates, Potluck units (KayKit distance x {ROOT_SCALE}); match speed with a "planted" number',
        *strides, '',
        'Limb angles in degrees from straight down. pitch: side view, + = far end forward (-z), - = back.',
        f"{'joint':7s} {'idle0':>8s} {'pitch':>7s} {'walk max':>9s} {'walk fwd':>8s} {'walk bk':>8s}"
        f" {'all clips':>9s} clip",
        *limbs, '          (walk fwd / walk bk: highest and lowest pitch over the walk)', '',
        'Notes', *notes,
    ]
    with open(os.path.join(OUT, f'humanoid_clips{SUFFIX}_report.txt'), 'w') as f:
        f.write('\n'.join(report) + '\n')
    print('\n'.join(report))


try:
    main()
except BaseException:
    import traceback
    traceback.print_exc()
    sys.exit(1)

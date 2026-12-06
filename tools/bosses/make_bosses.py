#!/usr/bin/env python3
"""Makes the Gloam's three keepers as painted Blockbench models.

    python3 tools/bosses/make_bosses.py [out=creations/gloam]

Writes warden.bbmodel, sovereign.bbmodel and bellwright.bbmodel: cubes laid
out as in the approved boss mockups (game-ideas, mockups/27-potluck-boss),
each face painted by paint.py into one palette PNG kept inside the file (a
creation file is at most 128 KB). The creation (creations/gloam/main.luau)
reads them with `world.model`, takes the limbs by their names, and keeps or
drops cubes by their prefix (`plate_` only while plated, `bare_` only once the
plates are off).  Designed facing +z (the game's own front is -z, so z is
flipped here); sizes are in blocks, scaled when the creation reads them.
Cubes named `glow...` shine as a whole, so they carry only what should
shine, on a clear ground.
"""
import base64
import io
import json
import os
import sys

from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paint  # noqa: E402

T = 22  # texels to a block, before the creation scales the model
FACE_NAMES = ('east', 'west', 'south', 'north', 'up', 'down')


class Cube:
    def __init__(self, name, mat, c, s, o=None, front_only=False):
        self.name, self.mat, self.c, self.s, self.o = name, mat, c, s, o or {}
        self.front_only = front_only


def humanoid(P, cubes, mats):
    """The limbs and trunk, as the creation's `humanoid` makes them, as cubes."""
    hy = P['leg']
    sp = hy + 0.3
    sh = sp + P['torso_h'] - 0.55
    neck = sp + P['torso_h']
    add = cubes.append
    add(Cube('pelvis', mats['dark'], (0, hy, 0), (P['hip_w'], 0.7, P['torso_d'] * 0.8)))
    add(Cube('torso', mats['body'], (0, sp + P['torso_h'] / 2, 0), (P['torso_w'], P['torso_h'], P['torso_d'])))
    for side, sg in (('l', -1), ('r', 1)):
        up, fo = P.get('up_' + side, P['up']), P.get('fore_' + side, P['fore'])
        aw = P.get('arm_w_' + side, P['arm_w'])
        hd = P.get('hand_' + side, P['hand'])
        ax = sg * (P['torso_w'] / 2 + P['sh_out'])
        fw = aw * P['fore_scale']
        add(Cube('arm_up_' + side, mats['body'], (ax, sh - up / 2, 0), (aw, up, aw)))
        add(Cube('arm_fore_' + side, mats['plate'], (ax, sh - up - fo / 2, 0), (fw, fo, fw)))
        add(Cube('hand_' + side, mats['hand'], (ax, sh - up - fo - hd / 2, 0.05), (hd, hd * 1.05, hd)))
        lx = sg * P['hip_w'] * 0.32
        th = P['leg'] * 0.5
        sl = P['leg'] - th - 0.35
        add(Cube('thigh_' + side, mats['body'], (lx, hy - th / 2, 0), (P['leg_w'], th, P['leg_w'])))
        add(Cube('shin_' + side, mats['plate'], (lx, hy - th - sl / 2, 0), (P['leg_w'] * 0.9, sl, P['leg_w'] * 0.9)))
        add(Cube('foot_' + side, mats['dark'], (lx, 0.175, P['leg_w'] * 0.3), (P['leg_w'] * 1.05, 0.35, P['leg_w'] * 1.7)))
    return dict(hy=hy, sp=sp, sh=sh, neck=neck)


def M(mat, **o):
    return (mat, o)


# ------------------------------------------------------------------ warden
def warden():
    P = dict(leg=2.3, hip_w=1.7, torso_h=2.4, torso_w=2.7, torso_d=1.7, up=1.5, fore=1.7, arm_w=0.95, hand=1.15,
             leg_w=0.95, sh_out=0.55, fore_scale=1.1)
    mats = dict(body=M('slate', color='#2b3040', moss=True), dark=M('iron', color='#15171e'),
                plate=M('plate', color='#6a7488', seam=True), hand=M('plate', color='#566074'))
    cubes = []
    J = humanoid(P, cubes, mats)
    sp, sh, neck = J['sp'], J['sh'], J['neck']
    out = P['torso_w'] / 2 + P['sh_out']
    add = cubes.append
    SILVER = M('plate', color='#9aa4b8', seam=True)
    # the chest: a cavity where the vault's lamps hung, and a cold core in it
    add(Cube('cavity', M('iron', color='#0d0f14'), (0, sp + 1.45, 0.88), (1.3, 1.2, 0.2)))
    add(Cube('glow_core', M('core', color='#8fdcf2'), (0, sp + 1.45, 0.78), (0.9, 0.8, 0.5)))
    add(Cube('plate_chest_l', SILVER, (-0.82, sp + 1.5, 0.95), (1.0, 1.5, 0.35)))
    add(Cube('plate_chest_r', SILVER, (0.82, sp + 1.5, 0.95), (1.0, 1.5, 0.35)))
    add(Cube('plate_belly', SILVER, (0, sp + 0.55, 0.9), (2.3, 0.45, 0.4)))
    add(Cube('plate_gorget', SILVER, (0, sp + 2.2, 0.9), (1.9, 0.5, 0.4)))
    add(Cube('plate_pauldron_l', SILVER, (-out, sh - 0.05, 0), (1.5, 1.1, 1.5)))
    add(Cube('plate_pauldron_r', SILVER, (out, sh - 0.05, 0), (1.5, 1.1, 1.5)))
    add(Cube('plate_slab_l', M('plate', color='#8d98ae', seam=True), (-out - 0.85, sh - P['up'] - 1.1, 0.2), (0.5, 2.6, 1.9)))
    add(Cube('plate_slab_in_l', M('iron', color='#14161c'), (-out - 1.15, sh - P['up'] - 1.1, 0.2), (0.2, 2.2, 1.5)))
    # runes cut into the plates, lit from within
    add(Cube('glow_rune_chest_l', M('rune', color='#9fe8ff', strokes=6), (-0.82, sp + 1.5, 1.135), (0.9, 1.4, 0.03), front_only=True))
    add(Cube('glow_rune_chest_r', M('rune', color='#9fe8ff', strokes=6), (0.82, sp + 1.5, 1.135), (0.9, 1.4, 0.03), front_only=True))
    add(Cube('glow_rune_slab', M('rune', color='#9fe8ff', strokes=8), (-out - 1.115, sh - P['up'] - 1.1, 0.2), (0.03, 2.2, 1.6), front_only='east'))
    # what is left when the plates burst
    add(Cube('bare_pauldron_l', M('slate', color='#323849'), (-out, sh - 0.05, 0), (0.9, 0.7, 1.0)))
    add(Cube('bare_pauldron_r', M('slate', color='#323849'), (out, sh - 0.05, 0), (0.9, 0.7, 1.0)))
    add(Cube('bare_cavity', M('iron', color='#0d0f14'), (0, sp + 1.45, 0.88), (1.7, 1.6, 0.2)))
    add(Cube('bare_glow_core', M('core', color='#8fdcf2'), (0, sp + 1.45, 0.78), (1.3, 1.2, 0.7)))
    add(Cube('bare_glow_crack', M('moonsilver_glow', color='#bff4ff', count=7, len=22), (0, sp + 1.25, 0.995), (2.5, 2.2, 0.03), front_only=True))
    for side, sg in (('l', -1), ('r', 1)):
        add(Cube('arm_band_' + side, M('iron', color='#15171e'), (sg * out, sh - P['up'] - P['fore'] * 0.5, 0), (P['arm_w'] * 1.4, 0.3, P['arm_w'] * 1.4)))
        add(Cube('knee_' + side, SILVER, (sg * P['hip_w'] * 0.32, P['leg'] - P['leg'] * 0.5, 0.15), (1.1, 0.5, 1.1)))
    hd = neck + 0.15
    add(Cube('head_helm', M('iron', color='#1a1c24'), (0, hd + 0.5, 0), (1.1, 0.95, 1.1)))
    add(Cube('head_glow_eyes', M('eye', color='#eaffff'), (0, hd + 0.58, 0.56), (0.9, 0.12, 0.1)))
    add(Cube('head_face', SILVER, (0, hd + 0.1, 0.58), (0.4, 0.3, 0.1)))
    add(Cube('head_horn_l', SILVER, (-0.45, hd + 1.15, 0), (0.12, 0.5, 0.12)))
    add(Cube('head_horn_r', SILVER, (0.45, hd + 1.15, 0), (0.12, 0.5, 0.12)))
    return cubes


# ---------------------------------------------------------------- sovereign
def sovereign():
    P = dict(leg=3.2, hip_w=1.1, torso_h=2.6, torso_w=1.75, torso_d=1.0, up=2.3, fore=2.5, arm_w=0.42, hand=0.6,
             leg_w=0.5, sh_out=0.3, fore_scale=1.0)
    mats = dict(body=M('hide', color='#2a2240'), dark=M('hide', color='#14111f'), plate=M('hide', color='#352b52'),
                hand=M('hide', color='#1c172b'))
    cubes = []
    J = humanoid(P, cubes, mats)
    sp, sh, neck = J['sp'], J['sh'], J['neck']
    out = P['torso_w'] / 2 + P['sh_out']
    add = cubes.append
    # ribs lit through a torn chest
    for i in range(4):
        add(Cube('glow_rib%d' % i, M('vein', color='#8f74e8'), (0, sp + 0.8 + i * 0.36, 0.52), (1.0 - i * 0.05, 0.1, 0.12)))
    add(Cube('glow_rib_spine', M('vein', color='#8f74e8'), (0, sp + 1.35, 0.53), (0.12, 1.5, 0.1)))
    hd = neck + 0.15
    add(Cube('head_skull', M('bone'), (0, hd + 0.55, 0.25), (0.8, 1.0, 0.8)))
    add(Cube('head_jaw', M('bone', color='#8a8374'), (0, hd + 0.05, 0.6), (0.55, 0.3, 0.3)))
    for sg, n in ((-1, 'l'), (1, 'r')):
        add(Cube('head_glow_eye_' + n, M('eye', color='#e4d8ff'), (sg * 0.2, hd + 0.7, 0.66), (0.2, 0.14, 0.1)))
    G = M('glass', color='#4a2cb0')
    for sg, n in ((-1, 'l'), (1, 'r')):
        w = 0.2
        for i in range(4):
            x = sg * (0.3 + i * 0.3 + i * i * 0.03)
            add(Cube('head_glow_antler_%s%d' % (n, i), G, (x, hd + 1.1 + i * 0.5, 0.05), (w, 0.62, w)))
            if i in (1, 3):
                add(Cube('head_glow_tine_%s%d' % (n, i), G, (x + sg * 0.3, hd + 1.35 + i * 0.5, 0.05), (0.55, 0.14, 0.14)))
            w *= 0.9
        add(Cube('head_glow_tip_' + n, M('vein', color='#a68cff'), (sg * (0.3 + 3 * 0.3 + 0.27), hd + 3.0, 0.05), (0.12, 0.3, 0.12)))
    for i in range(6):
        ln = 3.0 + (i * 7 % 5) * 0.4
        add(Cube('cloak_%d' % i, M('cloak'), (-0.65 + i * 0.26, sp + P['torso_h'] - 0.2 - ln / 2, -0.55), (0.3 + (i % 2) * 0.12, ln, 0.05)))
    for i in range(4):
        ln = 2.0 + (i * 3 % 4) * 0.35
        add(Cube('cloak_h%d' % i, M('cloak'), (-0.4 + i * 0.27, P['leg'] - 0.1 - ln / 2, -0.3), (0.22, ln, 0.05)))
    for n, sg in (('l', -1), ('r', 1)):
        add(Cube('pauldron_' + n, G, (sg * out, sh - 0.05, 0), (0.8, 0.6, 0.8)))
        low = sh - P['up'] - P['fore'] - P['hand']
        for i in (-1, 0, 1):
            add(Cube('arm_claw_%s%d' % (n, i + 1), M('bone', color='#d8d0c0'), (sg * out + i * 0.2, low - 0.4, 0.05), (0.11, 1.15, 0.11)))
    return cubes


# --------------------------------------------------------------- bellwright
def bellwright():
    P = dict(leg=1.9, hip_w=2.0, torso_h=2.5, torso_w=3.2, torso_d=2.1, up=1.5, fore=1.7, arm_w=0.9, hand=1.0,
             leg_w=1.2, sh_out=0.7, fore_scale=1.1, up_l=1.9, fore_l=2.1, arm_w_l=1.7, hand_l=2.2, up_r=1.3,
             fore_r=1.5, arm_w_r=0.8, hand_r=0.9)
    mats = dict(body=M('rock', color='#4a443d'), dark=M('iron', color='#1c1a19'), plate=M('rock', color='#574f46'),
                hand=M('rock', color='#625a50'))
    cubes = []
    J = humanoid(P, cubes, mats)
    sp, sh, neck = J['sp'], J['sh'], J['neck']
    out = P['torso_w'] / 2 + P['sh_out']
    add = cubes.append
    IRON = M('iron', color='#24262c')
    add(Cube('belt', IRON, (0, sp + 0.1, 0), (3.5, 0.5, 2.3)))
    add(Cube('hump', M('rock', color='#40392f'), (0, sp + P['torso_h'] - 0.7, -0.6), (3.0, 1.4, 1.5)))
    add(Cube('glow_veins', M('moonsilver_glow', color='#aee8ff', count=9, len=18), (0, sp + 1.2, 1.085), (2.8, 2.2, 0.03), front_only=True))
    hd = neck + 0.15
    add(Cube('head_mask', IRON, (0, hd + 0.35, 0.75), (1.2, 1.0, 1.1)))
    add(Cube('head_mouth', M('iron', color='#111010'), (0, hd - 0.1, 0.95), (0.7, 0.3, 0.9)))
    for n, x in (('l', -0.3), ('r', 0.3)):
        add(Cube('head_glow_eye_' + n, M('eye', color='#ffd070'), (x, hd + 0.45, 1.33), (0.28, 0.16, 0.1)))
    for i in range(3):
        add(Cube('head_spike%d' % i, M('plate', color='#aab4c8'), (-0.4 + i * 0.4, hd + 1.0 + i * 0.05, 0.7), (0.2, 0.5 + i * 0.1, 0.2)))
    widths, heights = (1.0, 1.5, 2.0, 2.5, 3.0), (0.5, 0.55, 0.6, 0.6, 0.4)
    top, cum = neck + 2.7, 0
    for i in range(5):
        add(Cube('bell%d' % (i + 1), M('bell') if i < 4 else IRON, (0, top - cum - heights[i] / 2, -1.6), (widths[i], heights[i], widths[i])))
        cum += heights[i]
    add(Cube('bell_glow_rim', M('vein', color='#aee8ff'), (0, top - cum, -1.6), (3.1, 0.12, 3.1)))
    add(Cube('clapper', IRON, (0, top - cum - 0.5, -1.6), (0.5, 1.2, 0.5)))
    add(Cube('bell_chain', M('iron', color='#30333b'), (0, top + 0.3, -1.6), (0.3, 0.6, 0.3)))
    # the crack, glowing, across the bell's back and sides
    add(Cube('glow_bell_crack_back', M('moonsilver_glow', color='#aee8ff', count=3, len=26), (0, top - 1.3, -3.115), (2.2, 2.2, 0.03), front_only='south'))
    add(Cube('glow_bell_crack_front', M('moonsilver_glow', color='#aee8ff', count=2, len=18), (0, top - 1.2, -0.485), (1.6, 1.6, 0.03), front_only='north'))
    for i in range(4):
        add(Cube('hand_rivet_l%d' % i, M('plate', color='#aab4c8'), (-out - 0.8 + i * 0.5, sh - P['up_l'] - P['fore_l'] - P['hand_l'] + 0.2, 0.95), (0.4, 0.4, 0.4)))
    for i in range(3):
        add(Cube('arm_ring_l%d' % i, IRON, (-out, sh - P['up_l'] - 0.4 - i * 0.55, 0), (P['arm_w_l'] * 1.2, 0.14, P['arm_w_l'] * 1.2)))
    for i in range(3):
        add(Cube('arm_chain_r%d' % i, M('iron', color='#30333b'), (out, sh - P['up_r'] - P['fore_r'] - P['hand_r'] - 0.3 + i * 0.5, 0.15 - i * 0.2), (0.16, 0.5, 0.16)))
    return cubes


# ------------------------------------------------------------------ atlas
class Atlas:
    def __init__(self, width):
        self.w = width
        self.items = []  # (key, image)

    def add(self, img):
        self.items.append(img)
        return len(self.items) - 1

    def pack(self):
        order = sorted(range(len(self.items)), key=lambda i: -self.items[i].size[1])
        x = y = row = 0
        spots = {}
        for i in order:
            w, h = self.items[i].size
            if x + w + 1 > self.w:
                x, y, row = 0, y + row + 1, 0
            spots[i] = (x, y)
            x += w + 1
            row = max(row, h)
        height = 1
        while height < y + row + 1:
            height *= 2
        height = max(height, 16)
        sheet = Image.new('RGBA', (self.w, height), (0, 0, 0, 0))
        for i, (x, y) in spots.items():
            sheet.paste(self.items[i], (x, y))
        return sheet, spots


def build(cubes, seed0, width=384):
    atlas = Atlas(width)
    jobs = []
    for n, c in enumerate(cubes):
        w, h, d = c.s
        dims = {'east': (d, h), 'west': (d, h), 'south': (w, h), 'north': (w, h), 'up': (w, d), 'down': (w, d)}
        faces = {}
        for fi, f in enumerate(FACE_NAMES):
            px = [max(2, round(v * T)) for v in dims[f]]
            mat, opts = c.o.get('mat', None) or c.mat
            keep = c.front_only is False or c.front_only is True and f == 'north' or c.front_only == f
            if not keep or f == 'down':
                img = paint.clear(1, 1, f, 0, {})
            else:
                img = paint.MATS[mat](px[0], px[1], f, seed0 + n * 17 + fi, opts)
                if mat not in ('moonsilver_glow', 'rune', 'eye', 'vein', 'core', 'clear'):
                    img = paint.shade(img, f, bevel=1 if min(px) < 14 else 2)
            faces[f] = (atlas.add(img), img.size)
    sheet, spots = atlas.pack()
    return sheet, spots, atlas


def model(cubes, seed0, name):
    sheet, spots, atlas = build(cubes, seed0)
    # quantise to a palette that keeps the glow colours: a creation file is at most 128 KB
    q = sheet.quantize(colors=64, method=Image.FASTOCTREE, dither=Image.NONE)
    buf = io.BytesIO()
    q.save(buf, 'PNG', optimize=True)
    png = buf.getvalue()
    W, H = sheet.size
    elements = []
    idx = 0
    for n, c in enumerate(cubes):
        w, h, d = c.s
        x, y, z = c.c
        lo = [round(v, 2) for v in ((x - w / 2) * 16, (y - h / 2) * 16, (-z - d / 2) * 16)]
        hi = [round(v, 2) for v in ((x + w / 2) * 16, (y + h / 2) * 16, (-z + d / 2) * 16)]
        faces = {}
        for f in FACE_NAMES:
            sx, sy = spots[idx]
            iw, ih = atlas.items[idx].size
            idx += 1
            if f == 'down':
                continue
            faces[f] = {'uv': [sx, sy, sx + iw, sy + ih], 'texture': 0}
        elements.append({'name': c.name, 'type': 'cube', 'from': lo, 'to': hi, 'faces': faces})
    doc = {'meta': {'format_version': '4.10', 'model_format': 'free', 'box_uv': False}, 'name': name,
           'resolution': {'width': W, 'height': H}, 'elements': elements, 'outliner': [],
           'textures': [{'name': name + '.png', 'uv_width': W, 'uv_height': H, 'id': '0',
                         'source': 'data:image/png;base64,' + base64.b64encode(png).decode()}]}
    return doc, sheet, len(png)


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), '..', '..', 'creations', 'gloam')
    sheets = os.environ.get('BOSS_SHEETS')
    for name, fn, seed in (('warden', warden, 101), ('sovereign', sovereign, 202), ('bellwright', bellwright, 303)):
        cubes = fn()
        doc, sheet, png = model(cubes, seed, name)
        text = json.dumps(doc, separators=(',', ':'))
        path = os.path.join(out, name + '.bbmodel')
        with open(path, 'w') as f:
            f.write(text)
        print(f'{name}: {len(cubes)} cubes, texture {sheet.size}, png {png // 1024} KB, file {len(text) // 1024} KB')
        assert len(cubes) <= 64, name
        assert len(text) <= 128 * 1024, name
        if sheets:
            sheet.save(os.path.join(sheets, name + '-sheet.png'))


if __name__ == '__main__':
    main()

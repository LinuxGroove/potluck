"""Painting for the Gloam's keepers: procedural textures for Blockbench cubes.

Pure Pillow, deterministic. Each material makes the picture of one face from
its size in texels, its kind (front, back, side, up, down), a seed and
options; `shade` then bakes light into it (lit from above and the front
left), so a keeper keeps its form even in flat light. Glowing parts are
drawn on `glow` cubes (the whole cube shines), with transparent texels where
nothing should show.
"""
import math
import random

from PIL import Image, ImageChops, ImageDraw, ImageFilter


def rgb(h):
    h = h.lstrip('#')
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


def mix(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def scale(c, f):
    return tuple(max(0, min(255, int(v * f))) for v in c)


class Pen:
    """Draws with real alpha: strokes go on a clear layer, laid over the picture at the end."""

    def __init__(self, img):
        self.img = img
        self.layer = Image.new('RGBA', img.size, (0, 0, 0, 0))
        self.d = ImageDraw.Draw(self.layer)

    def __enter__(self):
        return self.d

    def __exit__(self, *a):
        self.img.alpha_composite(self.layer)


def noise(w, h, cell, seed):
    """Smooth value noise, 0..255, with features about `cell` texels across."""
    rng = random.Random(seed * 7919 + cell)
    cw, ch = max(2, w // cell + 3), max(2, h // cell + 3)
    small = Image.new('L', (cw, ch))
    small.putdata([rng.randrange(256) for _ in range(cw * ch)])
    big = small.resize((cw * cell, ch * cell), Image.BICUBIC)
    return big.crop((cell, cell, cell + w, cell + h))


def fbm(w, h, seed, cells=(12, 6, 3), weights=(0.5, 0.3, 0.2)):
    out = Image.new('L', (w, h), 0)
    for cell, wt in zip(cells, weights):
        n = noise(w, h, cell, seed).point(lambda v, wt=wt: int(v * wt))
        out = ImageChops.add(out, n)
    return out


def mottled(w, h, color, seed, amp=0.35, cells=(10, 5, 2)):
    """A colour with light and dark patches."""
    n = fbm(w, h, seed, cells)
    base = Image.new('RGB', (w, h), color)
    lo = Image.new('RGB', (w, h), scale(color, 1 - amp))
    hi = Image.new('RGB', (w, h), scale(color, 1 + amp * 0.8))
    return Image.composite(hi, lo, n).convert('RGBA')


def streaks(img, color, seed, vertical=True, count=20, alpha=40, length=0.5):
    rng = random.Random(seed)
    pen = Pen(img)
    d = pen.d
    w, h = img.size
    for _ in range(count):
        x, y = rng.randrange(w), rng.randrange(h)
        n = int((h if vertical else w) * length * rng.random())
        c = (*color, alpha)
        if vertical:
            d.line((x, y, x, y + n), fill=c)
        else:
            d.line((x, y, x + n, y), fill=c)
    pen.__exit__()


def specks(img, color, seed, count, alpha=120, size=1):
    rng = random.Random(seed)
    pen = Pen(img)
    d = pen.d
    w, h = img.size
    for _ in range(count):
        x, y = rng.randrange(w), rng.randrange(h)
        d.rectangle((x, y, x + size - 1, y + size - 1), fill=(*color, alpha))
    pen.__exit__()


def cracks(img, color, seed, count=3, length=14, alpha=255, width=1):
    """Jagged hairline cracks, random walks."""
    rng = random.Random(seed)
    pen = Pen(img)
    d = pen.d
    w, h = img.size
    for _ in range(count):
        x, y = rng.randrange(w), rng.randrange(h)
        a = rng.random() * math.tau
        pts = [(x, y)]
        for _ in range(length):
            a += rng.uniform(-0.9, 0.9)
            x += math.cos(a) * 2.2
            y += math.sin(a) * 2.2
            pts.append((x, y))
        d.line(pts, fill=(*color, alpha), width=width)
    pen.__exit__()


def seams(img, seed, rows, cols, color=(0, 0, 0), alpha=110, light=(255, 255, 255), lalpha=30):
    """Panel seams: a dark line with a light line under it."""
    pen = Pen(img)
    d = pen.d
    w, h = img.size
    for r in range(1, rows):
        y = r * h // rows
        d.line((0, y, w, y), fill=(*color, alpha))
        d.line((0, y + 1, w, y + 1), fill=(*light, lalpha))
    for c in range(1, cols):
        x = c * w // cols
        d.line((x, 0, x, h), fill=(*color, alpha))
        d.line((x + 1, 0, x + 1, h), fill=(*light, lalpha))
    pen.__exit__()


def rivets(img, step, inset, color, size=1):
    pen = Pen(img)
    d = pen.d
    w, h = img.size
    x = inset
    while x < w - inset + 1:
        for y in (inset, h - inset - 1):
            d.rectangle((x, y, x + size, y + size), fill=(*scale(color, 1.25), 255))
            d.point((x + size + 1, y + size + 1), fill=(0, 0, 0, 130))
        x += step
    y = inset + step
    while y < h - inset - 1:
        for x in (inset, w - inset - 1):
            d.rectangle((x, y, x + size, y + size), fill=(*scale(color, 1.25), 255))
            d.point((x + size + 1, y + size + 1), fill=(0, 0, 0, 130))
        y += step
    pen.__exit__()


FACE_LIGHT = {'up': 1.28, 'north': 1.0, 'south': 0.62, 'east': 0.8, 'west': 0.9, 'down': 0.45}


def shade(img, face, bevel=1, strength=0.22):
    """Bakes light in: a face's own brightness, a bright top-left edge and a dark bottom-right one."""
    img = img.convert('RGBA')
    w, h = img.size
    f = FACE_LIGHT.get(face, 1.0)
    r, g, b, a = img.split()
    lut = [min(255, int(i * f)) for i in range(256)]
    img = Image.merge('RGBA', (r.point(lut), g.point(lut), b.point(lut), a))
    ov = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(ov)
    for i in range(bevel):
        k = int(255 * strength * (1 - i / max(1, bevel)))
        d.line((i, i, w - 1 - i, i), fill=(255, 255, 255, k))
        d.line((i, i, i, h - 1 - i), fill=(255, 255, 255, int(k * 0.7)))
        d.line((i, h - 1 - i, w - 1 - i, h - 1 - i), fill=(0, 0, 0, int(k * 1.6)))
        d.line((w - 1 - i, i, w - 1 - i, h - 1 - i), fill=(0, 0, 0, int(k * 1.3)))
    # a darkening toward the underside of a side face
    if face in ('north', 'south', 'east', 'west'):
        grad = Image.linear_gradient('L').resize((w, h)).point(lambda v: int(v * 0.30))
        ov = Image.alpha_composite(ov, Image.merge('RGBA', (Image.new('L', (w, h), 0),) * 3 + (grad,)))
    return Image.alpha_composite(img, ov)


# ---- materials: (w, h, face, seed, opts) -> RGBA picture --------------------

def slate(w, h, face, seed, o):
    c = rgb(o.get('color', '#2c3140'))
    img = mottled(w, h, c, seed, 0.38, (9, 4, 2))
    seams(img, seed, max(1, h // 11), max(1, w // 13), alpha=120)
    streaks(img, (0, 0, 0), seed + 1, True, w // 3, 40, 0.6)
    specks(img, scale(c, 1.9), seed + 2, w * h // 70, 90)
    specks(img, (0, 0, 0), seed + 3, w * h // 90, 120)
    if o.get('moss'):
        specks(img, (60, 80, 60), seed + 4, w * h // 150, 50)
    return img


def plate(w, h, face, seed, o):
    """Tarnished moonsilver plating: brushed, riveted, scratched."""
    c = rgb(o.get('color', '#8b96ad'))
    img = mottled(w, h, c, seed, 0.28, (14, 6, 2))
    streaks(img, scale(c, 1.5), seed + 1, False, w // 2, 45, 0.9)
    streaks(img, (10, 14, 24), seed + 2, False, w // 2, 55, 0.7)
    # tarnish at the edges
    ov = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    if w > 4 and h > 4:
        ImageDraw.Draw(ov).rectangle((1, 1, w - 2, h - 2), outline=(20, 28, 40, 90))
    img = Image.alpha_composite(img, ov)
    if w > 12 and h > 12:
        rivets(img, max(5, w // 4), 2, c)
    if o.get('seam') and h > 10:
        seams(img, seed, 2, 1, alpha=120)
    cracks(img, (14, 18, 28), seed + 5, 2, 7, 150)
    specks(img, (255, 255, 255), seed + 6, w * h // 120, 70)
    return img


def iron(w, h, face, seed, o):
    c = rgb(o.get('color', '#1b1d24'))
    img = mottled(w, h, c, seed, 0.45, (8, 4, 2))
    streaks(img, scale(c, 2.4), seed + 1, False, w // 2, 40, 0.8)
    specks(img, (120, 70, 40), seed + 2, w * h // 140, 70)  # rust
    if w > 10 and h > 10:
        rivets(img, max(5, w // 4), 2, scale(c, 2.2))
    return img


def hide(w, h, face, seed, o):
    """The Sovereign's body: ash black, streaked, with faint violet veins."""
    c = rgb(o.get('color', '#17141f'))
    img = mottled(w, h, c, seed, 0.5, (6, 3, 2))
    streaks(img, scale(c, 2.2), seed + 1, True, w, 45, 0.7)
    cracks(img, (130, 95, 230), seed + 2, max(1, w * h // 350), 12, 150)
    specks(img, scale(c, 1.9), seed + 5, w * h // 40, 90)
    return img


def cloak(w, h, face, seed, o):
    """Ragged cloth: vertical threads and a torn hem with gaps."""
    c = rgb(o.get('color', '#0e0f17'))
    img = mottled(w, h, c, seed, 0.5, (5, 3, 2))
    streaks(img, scale(c, 2.6), seed + 1, True, w * 2, 50, 0.9)
    rng = random.Random(seed)
    a = img.getchannel('A')
    d = ImageDraw.Draw(a)
    for x in range(w):
        cut = int(rng.random() ** 2 * min(h * 0.18, 10)) + (3 if x % 5 == 0 else 0)
        d.line((x, h - cut, x, h), fill=0)
    img.putalpha(a)
    return img


def bone(w, h, face, seed, o):
    c = rgb(o.get('color', '#a29b8a'))
    img = mottled(w, h, c, seed, 0.3, (7, 3, 1))
    streaks(img, scale(c, 0.6), seed + 1, True, w // 2 + 2, 70, 0.8)
    cracks(img, scale(c, 0.35), seed + 2, 2, 9, 190)
    specks(img, scale(c, 0.5), seed + 3, w * h // 60, 80)
    return img


def glass(w, h, face, seed, o):
    """Black glass with a violet heart and a bright sheen streak."""
    img = mottled(w, h, rgb(o.get('color', '#150f22')), seed, 0.4, (6, 3, 2))
    pen = Pen(img)
    d = pen.d
    d.line((0, h // 3, w, h // 3 - h // 4), fill=(190, 160, 255, 90), width=1)
    d.line((w // 2, 0, w // 2, h), fill=(110, 70, 200, 70), width=max(1, w // 6))
    pen.__exit__()
    return img


def rock(w, h, face, seed, o):
    """The Bellwright's hide: grey-brown stone, lumpy, cut by cracks."""
    c = rgb(o.get('color', '#4a443d'))
    img = mottled(w, h, c, seed, 0.55, (8, 4, 2))
    seams(img, seed, max(1, h // 9), max(1, w // 9), alpha=70)
    streaks(img, (0, 0, 0), seed + 1, True, w // 2, 50, 0.5)
    specks(img, scale(c, 1.7), seed + 2, w * h // 60, 90)
    specks(img, (0, 0, 0), seed + 3, w * h // 60, 110)
    cracks(img, (14, 12, 12), seed + 4, 2, 12, 200)
    return img


def bell(w, h, face, seed, o):
    """Moonsilver, blue-silver and green with age, with engraved bands."""
    c = rgb(o.get('color', '#9fb0c4'))
    img = mottled(w, h, c, seed, 0.3, (10, 5, 2))
    pen = Pen(img)
    d = pen.d
    for y in range(3, h - 2, max(5, h // 3)):
        d.line((0, y, w, y), fill=(20, 40, 60, 120))
        d.line((0, y + 1, w, y + 1), fill=(220, 240, 255, 50))
    specks(img, (70, 130, 120), seed + 2, w * h // 50, 80)  # verdigris
    streaks(img, (30, 60, 80), seed + 3, True, w // 2, 60, 0.8)
    pen.__exit__()
    return img


def moonsilver_glow(w, h, face, seed, o):
    """Pale blue light cracks on a clear ground (a `glow` cube laid over a surface)."""
    img = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    col = rgb(o.get('color', '#aee8ff'))
    cracks(img, scale(col, 0.7), seed, o.get('count', 3), o.get('len', 16), 255, 2)
    cracks(img, col, seed, o.get('count', 3), o.get('len', 16), 255, 1)
    return img


def eye(w, h, face, seed, o):
    """A glowing eye or slit: hot white centre, coloured halo, clear edges."""
    col = rgb(o.get('color', '#eaffff'))
    img = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, w - 1, h - 1), fill=(*scale(col, 0.55), 255))
    if w > 4 and h > 3:
        d.rectangle((1, 1, w - 2, h - 2), fill=(*col, 255))
    if w > 6 and h > 4:
        d.rectangle((2, h // 2 - 1, w - 3, h // 2), fill=(255, 255, 255, 255))
    return img


def core(w, h, face, seed, o):
    """A cold core: a bright heart with radiating cracks."""
    col = rgb(o.get('color', '#cff6ff'))
    img = Image.new('RGBA', (w, h), (*scale(col, 0.45), 255))
    d = ImageDraw.Draw(img)
    cx, cy = w / 2, h / 2
    for r in range(max(w, h) // 2, 0, -1):
        t = 1 - r / (max(w, h) / 2)
        c = mix(scale(col, 0.4), scale(col, 1.0), t ** 1.4)
        d.ellipse((cx - r, cy - r * h / w, cx + r, cy + r * h / w), fill=(*c, 255))
    cracks(img, scale(col, 0.4), seed, 4, 8, 255)
    return img


def vein(w, h, face, seed, o):
    img = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    col = rgb(o.get('color', '#aee8ff'))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, w - 1, h - 1), fill=(*col, 255))
    if w > 2:
        d.line((w // 2, 0, w // 2, h), fill=(255, 255, 255, 255))
    return img


def rune(w, h, face, seed, o):
    """A few glowing strokes, like an engraved sigil, on a clear ground."""
    img = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    col = rgb(o.get('color', '#9fe8ff'))
    rng = random.Random(seed)
    d = ImageDraw.Draw(img)
    for _ in range(o.get('strokes', 5)):
        x, y = rng.randrange(2, max(3, w - 2)), rng.randrange(2, max(3, h - 2))
        if rng.random() < 0.5:
            d.line((x, y, min(w - 1, x + rng.randrange(3, max(4, w // 2))), y), fill=(*col, 255))
        else:
            d.line((x, y, x, min(h - 1, y + rng.randrange(3, max(4, h // 2)))), fill=(*col, 255))
    return img


def plain(w, h, face, seed, o):
    return Image.new('RGBA', (w, h), (*rgb(o.get('color', '#202020')), 255))


def clear(w, h, face, seed, o):
    return Image.new('RGBA', (w, h), (0, 0, 0, 0))


MATS = {k: v for k, v in globals().items() if k in (
    'slate plate iron hide cloak bone glass rock bell moonsilver_glow eye core vein rune plain clear').split()}

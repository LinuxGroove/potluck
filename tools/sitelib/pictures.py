"""Pictures for the website (tools/website.py): block icons from the game's
tiles, item icons, creatures drawn from the boxes their creations give
them, and the screenshots made smaller for the web. Needs Pillow and numpy.
"""

import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter


def _tile(path, size=None):
    im = Image.open(path).convert("RGBA")
    if size and im.size[0] != size:
        im = im.resize((size, size), Image.NEAREST)
    return im


def _face(tile, out_size, origin, du, dv, shade, alpha=1.0):
    """The tile drawn as a parallelogram: tile (u, v) goes to origin + u*du + v*dv."""
    t = tile.size[0]
    # forward: x = ox + a*u + b*v; y = oy + c*u + d*v (u, v in tile pixels)
    a, c = du[0] / t, du[1] / t
    b, d = dv[0] / t, dv[1] / t
    det = a * d - b * c
    ia, ib, ic, id_ = d / det, -b / det, -c / det, a / det
    ox, oy = origin
    # Pillow wants output -> input
    data = (ia, ib, -(ia * ox + ib * oy), ic, id_, -(ic * ox + id_ * oy))
    im = tile.transform((out_size, out_size), Image.AFFINE, data, resample=Image.NEAREST)
    px = np.asarray(im).astype(np.float32)
    # the transform repeats edge pixels outside the tile: keep only the parallelogram
    ys, xs = np.mgrid[0:out_size, 0:out_size] + 0.5
    u = ia * (xs - ox) + ib * (ys - oy)
    v = ic * (xs - ox) + id_ * (ys - oy)
    inside = (u >= 0) & (u <= t) & (v >= 0) & (v <= t)
    px[..., :3] *= shade
    px[..., 3] *= inside * alpha
    return Image.fromarray(px.clip(0, 255).astype(np.uint8), "RGBA")


def block_icon(top, side, out, size=128, shape="solid"):
    """An isometric cube from the top and side tiles, or the side tile alone
    for plants and models (whose side tile is a picture of the model)."""
    out = Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    if shape in ("plant", "model"):
        im = _tile(side)
        im.resize((size, size), Image.NEAREST).save(out, optimize=True)
        return
    big = size * 2
    top_t, side_t = _tile(top, 64), _tile(side, 64)
    alpha = 0.78 if shape == "water" else 1.0
    s = big
    canvas = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    left = _face(side_t, s, (0, s / 4), (s / 2, s / 4), (0, s / 2), 0.8, alpha)
    right = _face(side_t, s, (s / 2, s / 2), (s / 2, -s / 4), (0, s / 2), 0.62, alpha)
    topf = _face(top_t, s, (s / 2, 0), (s / 2, s / 4), (-s / 2, s / 4), 1.0, alpha)
    for f in (left, right, topf):
        canvas = Image.alpha_composite(canvas, f)
    canvas.resize((size, size), Image.LANCZOS).save(out, optimize=True)


def flat_icon(tile, out, size=96):
    out = Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    _tile(tile).resize((size, size), Image.NEAREST).save(out, optimize=True)


def _rgb(hexcolor):
    h = hexcolor.lstrip("#")
    return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], dtype=np.float32)


def _rot(yaw, pitch):
    cy, sy = math.cos(yaw), math.sin(yaw)
    cp, sp = math.cos(pitch), math.sin(pitch)
    ry = np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    rx = np.array([[1, 0, 0], [0, cp, -sp], [0, sp, cp]])
    return rx @ ry


# a box's faces: normal and which corners (as -1/+1 per axis) make it
FACES = [
    ((1, 0, 0), [(1, -1, -1), (1, 1, -1), (1, -1, 1)]),
    ((-1, 0, 0), [(-1, -1, 1), (-1, 1, 1), (-1, -1, -1)]),
    ((0, 1, 0), [(-1, 1, -1), (-1, 1, 1), (1, 1, -1)]),
    ((0, -1, 0), [(-1, -1, 1), (-1, -1, -1), (1, -1, 1)]),
    ((0, 0, 1), [(-1, -1, 1), (-1, 1, 1), (1, -1, 1)]),
    ((0, 0, -1), [(1, -1, -1), (1, 1, -1), (-1, -1, -1)]),
]


def creature(parts, out, size=320, yaw=-35.0, pitch=24.0, seed=0):
    """A creature's body, its boxes drawn with a depth buffer from in front
    and to one side (creatures face negative z), lit from above, each face
    speckled a little as the game's painted skins are."""
    out = Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    sup = 3
    w = size * sup
    # the camera looks along -z of view space; a creature faces -z, so turn it round
    r = _rot(math.radians(180 + yaw), math.radians(pitch))
    light = np.array([-0.35, 0.85, 0.4])
    light /= np.linalg.norm(light)
    boxes = []
    pts = []
    for p in parts:
        c = np.array(p["at"], dtype=np.float64)
        h = np.array(p["size"], dtype=np.float64) / 2
        boxes.append((c, h, p))
        for sx in (-1, 1):
            for sy in (-1, 1):
                for sz in (-1, 1):
                    pts.append(r @ (c + h * np.array([sx, sy, sz])))
    if not pts:
        return False
    pts = np.array(pts)
    lo, hi = pts[:, :2].min(0), pts[:, :2].max(0)
    # the ground under it, for the shadow
    ground = [r @ np.array([x, 0.0, z]) for x in (lo[0] - 1, hi[0] + 1) for z in (-3, 3)]
    span = max(hi[0] - lo[0], hi[1] - lo[1], 0.5)
    scale = w * 0.78 / span
    mid = (lo + hi) / 2

    def screen(v):
        return np.array([w / 2 + (v[0] - mid[0]) * scale, w / 2 - (v[1] - mid[1]) * scale + w * 0.02])

    color = np.zeros((w, w, 3), np.float32)
    alpha = np.zeros((w, w), np.float32)
    depth = np.full((w, w), -1e9, np.float32)
    # a soft shadow on the ground, under the middle of the body
    feet = [b for b in boxes if b[2].get("leg")] or boxes
    fx = np.mean([b[0][0] for b in feet])
    fz = np.mean([b[0][2] for b in feet])
    reach_x = max(abs(b[0][0]) + b[1][0] for b in boxes)
    reach_z = max(abs(b[0][2] - fz) + b[1][2] for b in boxes)
    shadow = Image.new("L", (w, w), 0)
    sh = np.zeros((w, w), np.float32)
    ys, xs = np.mgrid[0:w, 0:w] + 0.5
    ring = []
    for k in range(48):
        a = k / 48 * math.tau
        ring.append(screen(r @ np.array([fx + math.cos(a) * reach_x * 0.95, 0.0, fz + math.sin(a) * reach_z * 0.95])))
    ring = np.array(ring)
    from PIL import ImageDraw
    ImageDraw.Draw(shadow).polygon([tuple(p) for p in ring], fill=110)
    shadow = shadow.filter(ImageFilter.GaussianBlur(w / 40))
    sh = np.asarray(shadow).astype(np.float32) / 255
    rng = np.random.default_rng(seed)
    for bi, (c, h, p) in enumerate(boxes):
        base = _rgb(p.get("color", "#888888"))
        glow = p.get("glow") or p.get("light", 0) > 0
        for normal, (o, ua, va) in FACES:
            n = r @ np.array(normal, dtype=np.float64)
            if n[2] <= 1e-6:
                continue
            p0 = r @ (c + h * np.array(o))
            p1 = r @ (c + h * np.array(ua))
            p2 = r @ (c + h * np.array(va))
            s0, s1, s2 = screen(p0), screen(p1), screen(p2)
            e1, e2 = s1 - s0, s2 - s0
            det = e1[0] * e2[1] - e1[1] * e2[0]
            if abs(det) < 1e-6:
                continue
            quad = np.array([s0, s1, s2, s1 + e2])
            x0, y0 = np.floor(quad.min(0)).astype(int)
            x1, y1 = np.ceil(quad.max(0)).astype(int)
            x0, y0 = max(x0, 0), max(y0, 0)
            x1, y1 = min(x1, w), min(y1, w)
            if x0 >= x1 or y0 >= y1:
                continue
            gx = xs[y0:y1, x0:x1] - s0[0]
            gy = ys[y0:y1, x0:x1] - s0[1]
            su = (gx * e2[1] - gy * e2[0]) / det
            tv = (e1[0] * gy - e1[1] * gx) / det
            inside = (su >= 0) & (su <= 1) & (tv >= 0) & (tv <= 1)
            z = p0[2] + su * (p1[2] - p0[2]) + tv * (p2[2] - p0[2])
            win = inside & (z > depth[y0:y1, x0:x1])
            if not win.any():
                continue
            shade = 1.08 if glow else 0.5 + 0.55 * max(0.0, float(n @ light))
            # a speckle of eight texels a block, as the game's skins have
            lu = np.linalg.norm(p1 - p0)
            lv = np.linalg.norm(p2 - p0)
            tu = np.floor(su * max(lu, 0.05) * 8).astype(np.int64)
            tt = np.floor(tv * max(lv, 0.05) * 8).astype(np.int64)
            hsh = ((tu * 73856093) ^ (tt * 19349663) ^ (bi * 83492791 + seed)) & 0xFFFF
            speck = 1.0 + ((hsh / 65535.0) - 0.5) * (0.04 if glow else 0.13)
            col = base[None, None, :] * (shade * speck)[..., None]
            region = color[y0:y1, x0:x1]
            region[win] = col[win]
            depth[y0:y1, x0:x1][win] = z[win]
            alpha[y0:y1, x0:x1][win] = 1.0
    rgba = np.zeros((w, w, 4), np.float32)
    # shadow first, then the body over it
    rgba[..., 3] = np.maximum(alpha, sh * (1 - alpha))
    rgba[..., :3] = color * alpha[..., None] + np.array([20, 24, 18])[None, None, :] * (1 - alpha[..., None])
    im = Image.fromarray(np.clip(rgba * [1, 1, 1, 255], 0, 255).astype(np.uint8), "RGBA")
    im = Image.fromarray(np.dstack([np.clip(rgba[..., :3], 0, 255), np.clip(rgba[..., 3] * 255, 0, 255)]).astype(np.uint8), "RGBA")
    im.resize((size, size), Image.LANCZOS).save(out, optimize=True)
    return True


def web_jpeg(src, out, width, quality=82):
    """A screenshot made smaller for the web."""
    out = Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    im = Image.open(src).convert("RGB")
    if im.size[0] > width:
        im = im.resize((width, round(im.size[1] * width / im.size[0])), Image.LANCZOS)
    im.save(out, "JPEG", quality=quality, optimize=True, progressive=True)
    return im.size

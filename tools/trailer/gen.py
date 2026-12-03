#!/usr/bin/env python3
"""Writes the scene plans (plans/NAME.json) for the film mode."""
import json, math, os
here = os.path.dirname(os.path.abspath(__file__))

def save(name, plan):
    json.dump(plan, open(os.path.join(here, name + ".json"), "w"), indent=1)

def orbit(center, radius, height, start, end, t0, t1, steps=6, pitch_to=None):
    """Camera keys circling a point, looking at it (offsets from an origin)."""
    keys = []
    for i in range(steps + 1):
        u = i / steps
        phi = start + (end - start) * u
        r = math.radians(phi)
        x = center[0] + radius * math.sin(r)
        z = center[2] + radius * math.cos(r)
        d = math.hypot(radius, 0)
        pitch = -math.degrees(math.atan2(height - center[1], radius))
        keys.append({"t": round(t0 + (t1 - t0) * u, 3), "at": [round(x, 2), height, round(z, 2)], "yaw": round(phi, 2), "pitch": round(pitch, 2)})
    return keys

def fill(t, a, b, block):
    return {"t": round(t, 3), "fill": list(a) + list(b) + [block]}

def put(t, p, block):
    return {"t": round(t, 3), "put": list(p) + [block]}

# ---------- 08 build: a cottage goes up on the Green's meadow ----------
def cottage():
    ev = []
    t = 0.2
    ev.append(fill(t, (-12, -5, -12), (12, -1, 12), "Dirt"))
    ev.append(fill(t, (-12, -1, -12), (12, -1, 12), "Grass"))
    ev.append(fill(t, (-12, 0, -12), (12, 16, 12), "Air"))
    t = 1.5
    ev.append(fill(t, (-6, 0, -5), (5, 0, 6), "Cobblestone")); t += 0.8
    # four layers of walls, logs at the corners
    for y in range(1, 5):
        ev.append(fill(t, (-6, y, -5), (5, y, -5), "Planks"))
        ev.append(fill(t, (-6, y, 6), (5, y, 6), "Planks"))
        ev.append(fill(t, (-6, y, -5), (-6, y, 6), "Planks"))
        ev.append(fill(t, (5, y, -5), (5, y, 6), "Planks"))
        for cx, cz in ((-6, -5), (5, -5), (-6, 6), (5, 6)):
            ev.append(put(t, (cx, y, cz), "Oak log"))
        t += 0.7
    # windows and a doorway
    t += 0.2
    for wx in (-3, 2):
        ev.append(fill(t, (wx, 2, -5), (wx + 1, 3, -5), "Glass"))
        ev.append(fill(t, (wx, 2, 6), (wx + 1, 3, 6), "Glass"))
    ev.append(fill(t, (-6, 2, 0), (-6, 3, 2), "Glass"))
    ev.append(fill(t, (5, 2, 0), (5, 3, 2), "Glass"))
    ev.append(fill(t, (0, 1, -5), (0, 2, -5), "Air"))
    t += 0.8
    # a gabled roof, ridge east to west
    for k in range(0, 7):
        y = 5 + k
        zlo, zhi = -6 + k, 7 - k
        if zlo > zhi: break
        ev.append(fill(t, (-7, y, zlo), (6, y, zlo), "Stone bricks"))
        ev.append(fill(t, (-7, y, zhi), (6, y, zhi), "Stone bricks"))
        if k >= 1:
            ev.append(fill(t, (-6, y, zlo + 1), (5, y, zhi - 1), "Air"))
        t += 0.5
    ev.append(fill(t, (-7, 5 + 6, 0), (6, 5 + 6, 1), "Stone bricks"))
    # a path, lanterns, flowers, a fence round a garden
    t += 0.4
    ev.append(fill(t, (0, 0, -12), (0, 0, -6), "Stone bricks"))
    for p in ((-1, 1, -6), (1, 1, -6)):
        ev.append(put(t, p, "Lantern"))
    ev.append(put(t, (-5, 1, 5), "Lantern")); ev.append(put(t, (4, 1, 5), "Lantern"))
    t += 0.5
    for i, fx in enumerate(range(-5, 5)):
        ev.append(put(t + 0.05 * i, (fx, 1, -9), ["Flower red", "Flower blue", "Flower white", "Flower violet"][i % 4]))
        ev.append(put(t + 0.05 * i, (fx, 0, -9), "Grass"))
    t += 0.6
    for fx in range(-8, 9):
        ev.append(put(t + 0.03 * (fx + 8), (fx, 1, -11), "Fence"))
    return ev, t

ev, tend = cottage()
secs = 26
save("08-build-cottage", {
    "secs": secs, "origin": [205, 320],
    "clock": [{"t": 0, "v": 0.60}, {"t": secs * 0.7, "v": 0.74}, {"t": secs, "v": 0.84}],
    "events": ev,
    "cam": orbit((0, 4, 0), 24, 9, -60, 20, 0, 14, 5) + orbit((0, 5, 0), 26, 13, 20, 150, 14.1, secs, 5)[1:],
})

# ---------- explore: long slow glides ----------
def glide(name, pts, secs, clock, extra=None, warm=12):
    """pts: list of (x, height above ground, z, yaw, pitch), evenly spaced in time."""
    n = len(pts) - 1
    cam = [{"t": round(secs * i / n, 3), "at": [p[0], -p[1], p[2]], "yaw": p[3], "pitch": p[4]} for i, p in enumerate(pts)]
    plan = {"secs": secs, "warm": warm, "clock": [{"t": round(secs * i / (len(clock) - 1), 3), "v": v} for i, v in enumerate(clock)], "cam": cam, "events": []}
    if extra: plan.update(extra)
    save(name, plan)

# the island at golden hour, low over the meadow and up over the Green
glide("01-explore-meadow", [(170, 4, 300, -30, -4), (186, 6, 293, -8, -6), (205, 9, 280, 20, -8), (225, 14, 262, 45, -10)], 22, [0.69, 0.73, 0.76])
glide("02-explore-blossom-grove", [(560, 20, 330, 90, -14), (600, 20, 320, 75, -14), (650, 20, 305, 60, -15), (700, 22, 290, 50, -16)], 22, [0.70, 0.74, 0.76])
glide("03-explore-pine-snow", [(-300, 22, 1100, 20, -14), (-270, 22, 1075, 25, -14), (-235, 24, 1055, 30, -14), (-200, 24, 1040, 35, -14)], 22, [0.30, 0.33, 0.36])
glide("04-explore-desert", [(-720, 24, 400, 10, -12), (-690, 24, 430, 0, -12), (-660, 26, 455, -15, -12), (-640, 26, 480, -20, -12)], 22, [0.45, 0.50, 0.55])
glide("05-explore-savanna", [(-640, 20, 330, 50, -10), (-610, 20, 350, 40, -10), (-580, 22, 375, 30, -10), (-550, 22, 400, 20, -10)], 22, [0.66, 0.70, 0.73])
glide("06-explore-rainforest", [(-1100, 28, 160, 0, -16), (-1090, 28, 190, 10, -16), (-1075, 30, 220, 20, -16)], 20, [0.42, 0.46, 0.50])
glide("07-explore-coast-reef", [(900, 14, 230, 80, -14), (930, 14, 240, 85, -14), (965, 14, 260, 90, -14), (1000, 14, 275, 95, -14)], 20, [0.50, 0.53, 0.56])

# weather and day-night over the Green
green = [(150, 8, 320, -20, -6), (172, 9, 305, -10, -7), (186, 12, 293, 0, -9), (205, 12, 280, 15, -10)]
glide("09-weather-storm", green, 20, [0.60, 0.62, 0.64], {"events": []})
glide("10-weather-snow-winter", green, 20, [0.45, 0.47, 0.50], {"events": [{"t": -1, "cmd": "/season set winter"}, ]})
glide("11-day-to-night-green", [(172, 14, 305, -15, -10), (186, 16, 295, -5, -11), (205, 18, 280, 10, -12)], 28, [0.40, 0.55, 0.70, 0.82, 0.95])
glide("12-golden-hour-rain", green, 20, [0.70, 0.72, 0.74], {"events": []})

# ---------- 14 powered contraption: lever, copper wire, lamps ----------
def contraption():
    ev = [fill(0.1, (-12, -4, -8), (12, -1, 8), "Dirt"), fill(0.1, (-12, -1, -8), (12, -1, 8), "Grass"), fill(0.1, (-12, 0, -8), (12, 12, 8), "Air"),
          fill(0.6, (-9, 0, -4), (9, 0, 4), "Stone bricks")]
    t = 1.5
    ev.append(put(t, (-8, 1, 0), "Lever")); t += 0.4
    for x in range(-7, 8):
        ev.append(put(t, (x, 1, 0), "Copper wire")); t += 0.12
    t += 0.3
    for x in (-5, -1, 3, 7):
        ev.append(put(t, (x, 1, 1), "Copper lamp")); ev.append(put(t, (x, 1, -1), "Copper lamp")); t += 0.5
    return ev, t
ev, t = contraption()
ev.append({"t": 9.5, "press": "interact"})
save("14-contraption-lever-lamps", {
    "secs": 18, "origin": [205, 320], "warm": 14,
    "clock": [{"t": 0, "v": 0.86}, {"t": 16, "v": 0.88}], "events": ev,
    "cam": [{"t": 0, "at": [-3, 9, 17], "yaw": -8, "pitch": -26}, {"t": 6, "at": [-8, 4, 8], "yaw": -20, "pitch": -16},
            {"t": 8.5, "at": [-6, 3, 3], "yaw": 33, "pitch": -29}, {"t": 10.5, "at": [-6, 3, 3], "yaw": 33, "pitch": -29}, {"t": 12.5, "at": [-2, 3.5, 6], "yaw": 5, "pitch": -20}, {"t": 18, "at": [6, 4, 9], "yaw": 30, "pitch": -18}],
})

# ---------- underground ----------
def cave(name, at, yaw, pitch, to, secs=16, extra=None):
    ev = [{"t": -1, "cmd": "/gamemode spectator"}, {"t": 0, "hold": "Torch"}]
    plan = {"secs": secs, "warm": 25, "hand": True, "events": ev, "clock": [{"t": 0, "v": 0.5}],
            "cam": [{"t": 0, "at": at, "yaw": yaw, "pitch": pitch, "abs": True}, {"t": secs, "at": to[0], "yaw": to[1], "pitch": to[2], "abs": True}]}
    if extra: plan.update(extra)
    save(name, plan)
cave("15-underground-vault-hall", [186, -90, 293], 0, 0, ([163, -90, 270], -30, 0), 24, {"cam": [
    {"t": 0, "at": [186, -90, 293], "yaw": 0, "pitch": 0, "abs": True}, {"t": 8, "at": [179, -90, 285], "yaw": -5, "pitch": 0, "abs": True},
    {"t": 16, "at": [171, -90, 277], "yaw": -10, "pitch": 0, "abs": True}, {"t": 24, "at": [163, -90, 270], "yaw": -30, "pitch": 0, "abs": True}]})
cave("16-underground-torch-cave", [181.5, -95, 282.5], -90, -40, ([180.5, -94.5, 282.5], -60, -25), 14)
cave("17-underground-moonsilver", [181.3, -100.3, 328.1], -79, -40, ([181.8, -99.8, 327.3], -50, -20), 14)
cave("18-underground-gold", [193.5, -73, 261.5], 72, 40, ([192.8, -72.5, 262.2], 40, 20), 14)

# ---------- creator screens (the real menus, over the world at dusk) ----------
def screen(name, sc, secs=8, extra_ev=None):
    plan = {"secs": secs, "warm": 10, "clock": [{"t": 0, "v": 0.5}],
            "events": [{"t": 0.2, "screen": sc}] + (extra_ev or []),
            "cam": [{"t": 0, "at": [180, -4, 300], "yaw": -10, "pitch": -6}, {"t": secs, "at": [186, -6, 296], "yaw": -5, "pitch": -8}]}
    save(name, plan)
screen("19-creator-inside-the-code", "inside:mossback", 9)
screen("20-creator-tweak-knobs", "tweak:mossback", 9)
screen("21-creator-creations-library", "creations", 9)
screen("22-creator-block-palette", "blocks", 8)
screen("23-world-map", "map", 8)
screen("24-share-friends-worlds", "friends", 8)
screen("25-market-link", "market", 8)

# ---------- 40 power: a generator fuelled with coal lights a street ----------
def power():
    ev = [{"t": -1, "cmd": "/gamemode survival"},
          fill(0.1, (-14, -4, -10), (14, -1, 10), "Dirt"), fill(0.1, (-14, -1, -10), (14, -1, 10), "Grass"), fill(0.1, (-14, 0, -10), (14, 14, 10), "Air"),
          fill(0.6, (-9, 0, -5), (10, 0, 5), "Stone bricks")]
    t = 1.5
    ev.append(put(t, (-6, 1, 0), "Pity generator")); t += 0.5
    ev.append(put(t, (-6, 2, 0), "Chimney")); ev.append(put(t + 0.2, (-6, 3, 0), "Chimney")); t += 0.8
    for x in range(-5, 9):
        ev.append(put(t, (x, 1, 0), "Power cable")); t += 0.12
    t += 0.3
    for x in (-2, 2, 6):
        ev.append(put(t, (x, 1, 1), "Street lamp")); ev.append(put(t, (x, 1, -1), "Street lamp")); t += 0.4
    ev.append(put(t, (9, 1, 0), "Floodlight")); t += 0.4
    ev.append(put(t, (-4, 1, 1), "Power meter"))
    ev.append({"t": 8.5, "hold": "Coal"})
    ev.append({"t": 9.5, "press": "interact"})
    return ev
save("40-power-generator-street", {
    "secs": 20, "origin": [205, 320], "warm": 14, "god": True,
    "clock": [{"t": 0, "v": 0.86}, {"t": 20, "v": 0.88}], "events": power(),
    "cam": [{"t": 0, "at": [-3, 9, 17], "yaw": -8, "pitch": -26}, {"t": 7, "at": [-6, 4, 9], "yaw": -14, "pitch": -20},
            {"t": 8.5, "at": [-4.5, 3.2, 3.0], "yaw": 21.8, "pitch": -39}, {"t": 11, "at": [-4.5, 3.2, 3.0], "yaw": 21.8, "pitch": -39},
            {"t": 15, "at": [3, 3.5, 8], "yaw": -5, "pitch": -16}, {"t": 20, "at": [11, 4, 9], "yaw": 25, "pitch": -14}],
})

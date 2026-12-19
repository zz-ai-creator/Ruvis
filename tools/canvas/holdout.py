"""Deterministic, independently seeded holdout scenes for the RGBA matrix."""
import hashlib
import json
import math
from random import Random

SEED = "ruvis-holdout-v1"
FAMILIES = ("layers", "cutout", "sourceIn", "multiply", "disc", "star",
            "cubic", "ring", "transform", "gradient", "shadow", "clip")
SCALES = ("1", "1.25", "1.5", "2")
SIZE = [160, 96]


def scene(kind, seed):
    rng = Random(seed)
    pick = rng.randint

    def color(alpha=255):
        return [1, pick(0, 255), pick(0, 255), pick(0, 255), alpha]

    def box():
        return [2, pick(1, 52), pick(1, 32), pick(55, 107), pick(33, 63)]

    if kind == "layers":
        commands = []
        for _ in range(pick(2, 5)):
            commands.extend([color(pick(20, 240)), box()])
        return commands
    if kind == "cutout":
        return [color(pick(30, 250)), box(), [3, pick(36, 64), pick(16, 32),
                                             pick(24, 54), pick(20, 36)]]
    if kind in ("sourceIn", "multiply"):
        return [color(pick(32, 224)), box(), [10, 1 if kind == "sourceIn" else 11],
                color(pick(32, 224)), box()]
    if kind == "disc":
        radius = pick(6, 44)
        return [[13, pick(radius, 160-radius), pick(radius, 96-radius), radius], [14]]
    if kind == "star":
        tips = pick(4, 8)
        phase = rng.random() * math.tau
        rx, ry = pick(46, 75), pick(30, 45)
        depth = rng.uniform(.39, .62)
        vertices = []
        for j in range(2*tips):
            angle = phase + math.pi * j / tips
            scale = depth if j % 2 else 1
            vertices.append([25 if j else 16, round(80 + rx*scale*math.cos(angle), 5),
                             round(48 + ry*scale*math.sin(angle), 5)])
        return vertices + [[26], [14]]
    if kind == "cubic":
        return [[16, pick(2, 18), pick(28, 52)], [29, pick(140, 157), pick(29, 51)],
                [28, pick(25, 62), pick(-20, 8), pick(90, 129), pick(72, 96)],
                [25, pick(115, 140), pick(75, 94)], [25, pick(18, 42), pick(72, 92)],
                [26], [14]]
    if kind in ("ring", "clip"):
        path = [[8, pick(1, 12), pick(1, 8), pick(130, 146), pick(77, 87)],
                [8, pick(20, 38), pick(15, 26), pick(50, 86), pick(25, 46)]]
        if kind == "clip":
            return path + [[9], color(), [2, 0, 0, 160, 96]]
        return path + [[14]]
    if kind == "transform":
        return [[4], [6, pick(60, 108), pick(30, 64)], [4],
                [27, rng.choice([-1, 1]), rng.choice([.5, 1, 1.5])],
                [7, round(rng.uniform(-1.4, 1.4), 6)],
                [2, -22, -10, pick(30, 64), pick(15, 32)], [5], [5]]
    if kind == "gradient":
        return [[6, pick(3, 88), pick(4, 29)], [11, 0],
                [2, pick(-8, 8), 0, pick(40, 68), pick(25, 63)]]
    if kind == "shadow":
        return [[20, rng.choice([1, 2, 3, 4])], color(), box()]
    raise ValueError(kind)


SECOND_SEED = "ruvis-holdout-v2"
DIGESTS = {
    SEED: "6aed3295619cc5fa714ad0722f60891adf4d5bae02f138ab825b8e0fa19ec8ea",
    SECOND_SEED: "bdf9e8e0e33de906cc05ee0d6f16f871d483ccda2483f1083c307bcc062f00e3",
}


def fixtures(seed=SEED):
    groups = {s: {} for s in SCALES}
    for j in range(25):
        for i, kind in enumerate(FAMILIES):
            key = f"{kind}-{j:02}"
            scale = SCALES[(i+j) % len(SCALES)]
            groups[scale][key] = scene(kind, seed + "/" + key)
    flat = [json.dumps(v) for g in groups.values() for v in g.values()]
    assert len(set(flat)) == len(flat) == 300
    payload = json.dumps([SIZE, groups], separators=(",", ":"), sort_keys=True)
    digest = hashlib.sha256(payload.encode()).hexdigest()
    assert digest == DIGESTS[seed]
    return groups, digest

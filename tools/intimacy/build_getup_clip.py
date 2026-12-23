#!/usr/bin/env python3
"""
build_getup_clip.py - builds the post-finisher get-up clip (`mods/intimacy/assets/getup.panim`).

After a finisher the scene no longer snaps straight back to standing: the male gets up from a
kneel and the female from lying prone. The clip is assembled from poses already in the shipped
packs (no hand-keyed rotations), so it stays on the same skeletons and conventions as every
other `.panim`:

  male   (actor0): kneeling (doggystyle)  -> one knee up -> standing
  female (actor1): prone (billyy prone)   -> all fours (doggystyle) -> kneeling up
                   -> one knee up -> standing

Every key pose is turned to face the same way (heading from the hip axis, through forward
kinematics on the bind rigs in `rigs/`), then the poses are blended with eased slerp. The
"one knee up" poses are the kneel with one leg re-aimed (thigh forward, shin down).

Usage:
    python tools/intimacy/build_getup_clip.py            # writes mods/intimacy/assets/getup.panim
    python tools/intimacy/build_getup_clip.py --report   # also prints pose diagnostics
"""

import argparse
import json
import math
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, HERE)
from compile_pack import joaat32, q_mul, q_norm, write_panim  # noqa: E402

PACKS = os.path.join(ROOT, "packs")
OUT = os.path.join(ROOT, "mods", "intimacy", "assets", "getup.panim")
FPS = 30.0

# ---------------------------------------------------------------------------------------------
# Math


def q_conj(q):
    return (-q[0], -q[1], -q[2], q[3])


def q_rot(q, v):
    x, y, z, w = q_mul(q_mul(q, (v[0], v[1], v[2], 0.0)), q_conj(q))
    return (x, y, z)


def q_axis_angle(axis, rad):
    s = math.sin(rad * 0.5)
    n = math.sqrt(sum(a * a for a in axis)) or 1.0
    return q_norm((axis[0] / n * s, axis[1] / n * s, axis[2] / n * s, math.cos(rad * 0.5)))


def q_between(a, b):
    """Shortest rotation taking unit vector a onto unit vector b."""
    a, b = norm(a), norm(b)
    d = dot(a, b)
    if d > 0.999999:
        return (0.0, 0.0, 0.0, 1.0)
    if d < -0.999999:
        perp = cross(a, (1.0, 0.0, 0.0))
        if length(perp) < 1e-4:
            perp = cross(a, (0.0, 1.0, 0.0))
        return q_axis_angle(perp, math.pi)
    c = cross(a, b)
    return q_norm((c[0], c[1], c[2], 1.0 + d))


def q_slerp(a, b, t):
    d = sum(x * y for x, y in zip(a, b))
    if d < 0.0:
        b = tuple(-x for x in b)
        d = -d
    if d > 0.9995:
        return q_norm(tuple(x + (y - x) * t for x, y in zip(a, b)))
    th = math.acos(max(-1.0, min(1.0, d)))
    s = math.sin(th)
    wa = math.sin((1.0 - t) * th) / s
    wb = math.sin(t * th) / s
    return q_norm(tuple(wa * x + wb * y for x, y in zip(a, b)))


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def length(a):
    return math.sqrt(dot(a, a))


def norm(a):
    n = length(a) or 1.0
    return (a[0] / n, a[1] / n, a[2] / n)


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def lerp3(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def smooth(t):
    return t * t * (3.0 - 2.0 * t)


# ---------------------------------------------------------------------------------------------
# Clip IO


def read_panim(path):
    d = open(path, "rb").read()
    _, _, flags, fps, fc, ac, _, _, _, _ = struct.unpack_from("<4sHHfIHHIfI", d, 0)
    o = 32
    actors = []
    for _ in range(ac):
        ox, oy, oz, yaw, tc, rk, _, _, _ = struct.unpack_from("<ffffHHIII", d, o)
        o += 32
        tracks = {}
        for _ in range(tc):
            h, ch = struct.unpack_from("<IB", d, o)
            o += 8
            rot = trans = None
            if ch & 1:
                rot = [struct.unpack_from("<4f", d, o + 16 * i) for i in range(fc)]
                o += 16 * fc
            if ch & 2:
                trans = [struct.unpack_from("<3f", d, o + 12 * i) for i in range(fc)]
                o += 12 * fc
            tracks[h] = (rot, trans)
        actors.append({"offset": (ox, oy, oz), "yaw": yaw, "rig_kind": rk, "tracks": tracks})
    return {"fps": fps, "frames": fc, "actors": actors}


class Rig:
    def __init__(self, kind):
        name = "mr1" if kind == 0 else "fr1"
        self.kind = kind
        bones = json.load(open(os.path.join(HERE, "rigs", f"target_{name}_bind.json")))

        # Only bones whose whole parent chain is in the file (helper bones can hang off
        # bones the export left out).
        def rooted(n):
            while n is not None:
                if n not in bones:
                    return False
                n = bones[n]["parent"]
            return True

        self.bones = {n: b for n, b in bones.items() if rooted(n)}
        self.order = []
        placed = set()
        while len(self.order) < len(self.bones):
            for n in sorted(self.bones, key=lambda n: self.bones[n]["idx"]):
                p = self.bones[n]["parent"]
                if n not in placed and (p is None or p in placed):
                    self.order.append(n)
                    placed.add(n)
        self.by_hash = {joaat32(n): n for n in self.order}
        self.children = {n: [] for n in self.order}
        for n in self.order:
            p = self.bones[n]["parent"]
            if p:
                self.children[p].append(n)


RIGS = {0: Rig(0), 1: Rig(1)}


class Pose:
    """One frame of one actor: bone name -> local rotation, plus the ROOT translation."""

    def __init__(self, rig, rots, root_t):
        self.rig = rig
        self.rots = dict(rots)
        self.root_t = tuple(root_t)

    @staticmethod
    def from_clip(rel, actor, frame):
        clip = read_panim(os.path.join(PACKS, rel))
        a = clip["actors"][actor]
        rig = RIGS[a["rig_kind"]]
        rots = {}
        root_t = (0.0, 0.0, 0.0)
        for h, (rot, trans) in a["tracks"].items():
            n = rig.by_hash.get(h)
            if n is None:
                continue
            if rot:
                rots[n] = q_norm(rot[frame])
            if n == "SKEL_ROOT" and trans:
                root_t = trans[frame]
        root_t = add(root_t, a["offset"])
        return Pose(rig, rots, root_t)

    def copy(self):
        return Pose(self.rig, self.rots, self.root_t)

    def local_rot(self, n):
        return self.rots.get(n) or tuple(self.rig.bones[n]["local_rot"])

    def fk(self):
        """World (scene-anchor frame) rotation and position of every bone."""
        wr, wp = {}, {}
        for n in self.rig.order:
            p = self.rig.bones[n]["parent"]
            lr = self.local_rot(n)
            if p is None:
                wr[n] = lr
                wp[n] = self.root_t
            else:
                wr[n] = q_norm(q_mul(wr[p], lr))
                wp[n] = add(wp[p], q_rot(wr[p], self.rig.bones[n]["local_pos"]))
        return wr, wp

    def heading(self):
        """Facing from the hip axis (left thigh -> right thigh) x up: the chest direction when
        upright, the head direction when lying prone or on all fours."""
        _, wp = self.fk()
        hip = sub(wp["SKEL_R_Thigh"], wp["SKEL_L_Thigh"])
        f = cross((0.0, 0.0, 1.0), hip)
        return math.atan2(f[1], f[0])

    def turned(self, target_heading, xy):
        """This pose turned about the vertical to face `target_heading`, its ROOT moved to `xy`."""
        q = q_axis_angle((0.0, 0.0, 1.0), target_heading - self.heading())
        out = self.copy()
        out.rots["SKEL_ROOT"] = q_norm(q_mul(q, self.local_rot("SKEL_ROOT")))
        out.root_t = (xy[0], xy[1], self.root_t[2])
        # Keep the pelvis (not the ROOT pivot) over `xy`.
        _, wp = out.fk()
        d = sub(wp["SKEL_Pelvis"], out.root_t)
        out.root_t = (xy[0] - d[0], xy[1] - d[1], out.root_t[2])
        return out

    def lowest_z(self):
        _, wp = self.fk()
        return min(p[2] for n, p in wp.items() if "Finger" not in n)

    def grounded(self, floor_z, support=None):
        """Moved up/down so its lowest joint sits on `floor_z`. With `support` (bone names), only
        those joints are kept on the floor: the knee or foot the body rests on while the other
        leg swings."""
        if support:
            _, wp = self.fk()
            low = min(wp[n][2] for n in support)
        else:
            low = self.lowest_z()
        out = self.copy()
        out.root_t = (self.root_t[0], self.root_t[1], self.root_t[2] + floor_z - low)
        return out

    def aim(self, bone, world_dir):
        """Rotates `bone` so its first child points along `world_dir` (keeps the parent chain)."""
        child = self.rig.children[bone][0]
        wr, wp = self.fk()
        cur = norm(sub(wp[child], wp[bone]))
        q = q_between(cur, norm(world_dir))
        parent = self.rig.bones[bone]["parent"]
        new_world = q_norm(q_mul(q, wr[bone]))
        self.rots[bone] = q_norm(q_mul(q_conj(wr[parent]), new_world))

    def report(self, label):
        _, wp = self.fk()
        pel = wp["SKEL_Pelvis"]
        head = wp["SKEL_Head"]
        hands = (wp["SKEL_L_Hand"][2] - pel[2], wp["SKEL_R_Hand"][2] - pel[2])
        knees = (wp["SKEL_L_Calf"][2], wp["SKEL_R_Calf"][2])
        feet = (wp["SKEL_L_Foot"][2], wp["SKEL_R_Foot"][2])
        print(
            f"  {label:<28} heading {math.degrees(self.heading()):7.1f}  pelvis z {pel[2]:6.2f}  head z {head[2]:6.2f}"
            f"  head-pelvis xy {math.hypot(head[0] - pel[0], head[1] - pel[1]):4.2f}  hands-pelvis {hands[0]:5.2f},{hands[1]:5.2f}"
            f"  knees z {knees[0]:5.2f},{knees[1]:5.2f}  feet z {feet[0]:5.2f},{feet[1]:5.2f}  low {self.lowest_z():5.2f}"
        )


def blend(a, b, t):
    out = a.copy()
    names = set(a.rots) | set(b.rots)
    out.rots = {n: q_slerp(a.local_rot(n), b.local_rot(n), t) for n in names}
    out.root_t = lerp3(a.root_t, b.root_t, t)
    return out


# ---------------------------------------------------------------------------------------------
# Poses

LEG_BONES = ("Thigh", "Calf", "Foot", "Toe0", "Toe10", "Toe20")
ARM_KEYS = ("Clavicle", "UpperArm", "Forearm", "Hand", "Finger")
FLOOR_Z = -0.98
# While one leg steps forward: the knee that stays down plus the stepping leg's knee and foot
# (whichever is lowest touches the floor, so the stepping foot never sinks through it).
M_REAR_KNEE = ("SKEL_R_Calf", "SKEL_L_Calf", "SKEL_L_Foot")
F_REAR_KNEE = ("SKEL_L_Calf", "SKEL_R_Calf", "SKEL_R_Foot")


def with_arms(pose, arms_from):
    """`pose` with both arms (clavicle down to the fingers) taken from `arms_from`."""
    p = pose.copy()
    for n, q in arms_from.rots.items():
        if any(f"_{k}" in n for k in ARM_KEYS):
            p.rots[n] = q
    return p


def knee_lift(kneel, side, heading):
    """`kneel` with the `side` knee lifted off the floor, shin trailing back: the step between
    kneeling and planting that foot."""
    p = kneel.copy()
    fwd = (math.cos(heading), math.sin(heading), 0.0)
    p.aim(f"SKEL_{side}_Thigh", add(fwd, (0.0, 0.0, -1.1)))
    p.aim(f"SKEL_{side}_Calf", add(tuple(-x for x in fwd), (0.0, 0.0, -0.3)))
    return p


def one_knee_up(kneel, stand, side, heading):
    """`kneel` with the `side` ('L'/'R') foot planted in front: thigh forward, shin down."""
    p = kneel.copy()
    for b in LEG_BONES:
        n = f"SKEL_{side}_{b}"
        if n in stand.rots:
            p.rots[n] = stand.rots[n]
    fwd = (math.cos(heading), math.sin(heading), 0.0)
    p.aim(f"SKEL_{side}_Thigh", add(fwd, (0.0, 0.0, -0.25)))
    p.aim(f"SKEL_{side}_Calf", add((0.0, 0.0, -1.0), tuple(0.12 * x for x in fwd)))
    # Torso leans over the front knee, ready to push up.
    for n, deg in (("SKEL_Spine0", 8.0), ("SKEL_Spine2", 6.0)):
        side_axis = cross((0.0, 0.0, 1.0), fwd)
        wr, _ = p.fk()
        parent = p.rig.bones[n]["parent"]
        q = q_axis_angle(side_axis, math.radians(deg))
        p.rots[n] = q_norm(q_mul(q_conj(wr[parent]), q_mul(q, wr[n])))
    return p


def best_standing_frame(kind):
    """The most neutral standing frame in the shipped packs for this rig: upright torso, legs
    straight, hands lowest (arms down)."""
    best = None
    for pack in sorted(os.listdir(PACKS)):
        pj = os.path.join(PACKS, pack, "pack.json")
        if not os.path.isfile(pj):
            continue
        for st in json.load(open(pj, encoding="utf-8")).get("stages", []):
            path = os.path.join(pack, st["file"])
            try:
                clip = read_panim(os.path.join(PACKS, path))
            except Exception:
                continue
            for ai, a in enumerate(clip["actors"]):
                if a["rig_kind"] != kind:
                    continue
                for f in range(0, clip["frames"], max(1, clip["frames"] // 8)):
                    p = Pose.from_clip(path, ai, f)
                    _, wp = p.fk()
                    pel, head = wp["SKEL_Pelvis"], wp["SKEL_Head"]
                    tall = head[2] - min(wp["SKEL_L_Foot"][2], wp["SKEL_R_Foot"][2])
                    if tall < 1.35:
                        continue
                    lean = math.hypot(head[0] - pel[0], head[1] - pel[1])
                    feet = abs(wp["SKEL_L_Foot"][2] - wp["SKEL_R_Foot"][2])
                    hands = (wp["SKEL_L_Hand"][2] + wp["SKEL_R_Hand"][2]) * 0.5 - pel[2]
                    score = hands + 2.0 * lean + 2.0 * feet - 0.5 * tall
                    if best is None or score < best[0]:
                        best = (score, path, ai, f)
    if best is None:
        raise SystemExit(f"no standing frame found for rig {kind}")
    return best[1:]


def keyframes(heading, report):
    """[(time_s, Pose)] for each actor."""
    m_kneel = Pose.from_clip("mandy_bedroom_core/08_doggystyle_slow.panim", 0, 0)
    f_prone = Pose.from_clip("billyy_extended/03_prone.panim", 1, 0)
    f_fours = Pose.from_clip("mandy_bedroom_core/08_doggystyle_slow.panim", 1, 0)
    f_kneel = Pose.from_clip("public_wall/08_wall_kneeling.panim", 1, 0)
    m_stand_src = best_standing_frame(0)
    f_stand_src = best_standing_frame(1)
    m_stand = Pose.from_clip(*m_stand_src)
    f_stand = Pose.from_clip(*f_stand_src)
    if report:
        print("sources:")
        for label, p in (
            ("male kneel", m_kneel),
            (f"male stand {m_stand_src}", m_stand),
            ("female prone", f_prone),
            ("female all fours", f_fours),
            ("female kneel", f_kneel),
            (f"female stand {f_stand_src}", f_stand),
        ):
            p.report(label)

    # He kneels behind her; she lies in front of him, head away from him. Both end up standing
    # where they were, facing the same way.
    fwd = (math.cos(heading), math.sin(heading))
    m_xy = (-0.55 * fwd[0], -0.55 * fwd[1])
    f_xy = (0.25 * fwd[0], 0.25 * fwd[1])
    # The packs' floor in the scene-anchor frame (ped origin ~1 m above the feet).
    floor = FLOOR_Z

    def place(p, xy):
        return p.turned(heading, xy).grounded(floor) if p is not None else None

    m_kneel_p = place(m_kneel, m_xy)
    m_stand_p = place(m_stand, m_xy)
    m_lift_p = knee_lift(m_kneel_p, "L", heading).grounded(floor, M_REAR_KNEE)
    m_knee_p = one_knee_up(m_kneel_p, m_stand_p, "L", heading).grounded(floor, M_REAR_KNEE)

    f_prone_p = place(f_prone, f_xy)
    f_fours_p = place(f_fours, f_xy)
    # The kneeling source has her hands up on a wall: use the standing arms instead.
    f_kneel = with_arms(f_kneel, f_stand)
    f_kneel_p = place(f_kneel, f_xy)
    f_stand_p = place(f_stand, f_xy)
    f_lift_p = knee_lift(f_kneel_p, "R", heading).grounded(floor, F_REAR_KNEE)
    f_knee_p = one_knee_up(f_kneel_p, f_stand_p, "R", heading).grounded(floor, F_REAR_KNEE)

    # (time, pose, joints kept on the floor until the next key; None = lowest joint).
    male = [
        (0.0, m_kneel_p, None),
        (0.35, m_kneel_p, M_REAR_KNEE),
        (0.8, m_lift_p, M_REAR_KNEE),
        (1.25, m_knee_p, ("SKEL_L_Foot",)),
        (2.35, m_stand_p, None),
        (4.2, m_stand_p, None),
    ]
    female = [
        (0.0, f_prone_p, None),
        (0.45, f_prone_p, None),
        (1.35, f_fours_p, None),
        (2.15, f_kneel_p, F_REAR_KNEE),
        (2.55, f_lift_p, F_REAR_KNEE),
        (2.95, f_knee_p, ("SKEL_R_Foot",)),
        (3.9, f_stand_p, None),
        (4.2, f_stand_p, None),
    ]
    if report:
        print("placed:")
        for t, p, _ in male:
            p.report(f"male   t={t:.2f}")
        for t, p, _ in female:
            p.report(f"female t={t:.2f}")
    return male, female


def sample(keys, t):
    """The pose at `t`: eased blend of the surrounding keys, kept on the floor (a blend of two
    grounded poses can dip a shin through it or float)."""
    for (t0, a, support), (t1, b, _) in zip(keys, keys[1:]):
        if t <= t1:
            x = 0.0 if t1 <= t0 else (t - t0) / (t1 - t0)
            return blend(a, b, smooth(max(0.0, min(1.0, x)))).grounded(FLOOR_Z, support)
    return keys[-1][1]


def tracks_for(keys, frames):
    poses = [sample(keys, f / FPS) for f in range(frames)]
    rig = poses[0].rig
    tracks = []
    for n in rig.order:
        rots = []
        prev = None
        for p in poses:
            q = p.local_rot(n)
            # Keep quaternion signs continuous for the runtime's linear sampler.
            if prev is not None and sum(x * y for x, y in zip(prev, q)) < 0.0:
                q = tuple(-x for x in q)
            rots.append(q)
            prev = q
        tr = {"bone_hash": joaat32(n), "rot": rots}
        if n == "SKEL_ROOT":
            tr["trans"] = [p.root_t for p in poses]
        tracks.append(tr)
    return tracks


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=OUT)
    ap.add_argument("--report", action="store_true")
    args = ap.parse_args()

    # Face the way the male faces in the standing foreplay clip (the packs' own forward).
    heading = Pose.from_clip("mandy_bedroom_core/01_kiss_foreplay.panim", 0, 0).heading()
    male, female = keyframes(heading, args.report)
    duration = max(male[-1][0], female[-1][0])
    frames = int(round(duration * FPS)) + 1
    actors = [
        {"rig_kind": 0, "root_offset": (0.0, 0.0, 0.0), "root_yaw": 0.0, "tracks": tracks_for(male, frames)},
        {"rig_kind": 1, "root_offset": (0.0, 0.0, 0.0), "root_yaw": 0.0, "tracks": tracks_for(female, frames)},
    ]
    os.makedirs(os.path.dirname(args.out), exist_ok=True)
    write_panim(args.out, FPS, frames, False, actors)
    print(f"wrote {args.out}: {frames} frames ({duration:.2f} s), heading {math.degrees(heading):.1f} deg")


if __name__ == "__main__":
    main()

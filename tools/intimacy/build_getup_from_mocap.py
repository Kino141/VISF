#!/usr/bin/env python3
"""
build_getup_from_mocap.py - builds the post-finisher get-up clip from mocap .glb files.

Takes one single-actor mocap clip per character (Mixamo-style bone names: Hips, Spine, LeftUpLeg,
LeftHandIndex1, ... as written by video-mocap tools and Mixamo), retargets each onto the game's
`SKEL_*` rig (male mr1 / female fr1, `rigs/target_*_bind.json`) and writes one two-actor,
non-looping `.panim`: actor0 = male, actor1 = female. That is the clip the runtime plays after the
finisher (`mods/intimacy/src/lib.rs`, `try_start_getup`).

Retargeting is the same world-space scheme as `hkx_to_panim.py`:
  target_world(bone) = D_src(t) * Q_corr * target_rest_world
where D_src(t) = src_world(t) * conj(src_rest_world) is the mapped source bone's rotation away from
its rest (T-)pose, and Q_corr turns the target's rest bone onto the source's rest bone (arms,
hands, fingers, legs: A-pose vs T-pose). Spine, neck and head keep Q_corr = identity.

Placement matches the old built-in clip (`build_getup_clip.py`): both face the packs' forward
(the male's heading in the standing foreplay clip), he starts ~0.55 m behind the anchor, she
~0.35 m in front; lying down, her head points away from him (on her back his knees end up by her
legs). Ped origin ~1 m above the floor. Each clip keeps its own root motion.
Grounding: every frame the lowest joint sits as high above the floor as the source's lowest joint
did (scaled), so contacts stay on the floor and jumps stay jumps, whatever the proportions.

The shorter clip holds its last (standing) frame until the longer one ends.

Usage:
    python tools/intimacy/build_getup_from_mocap.py --report
      (defaults: tools/Glb-clean/male-getup.glb + female-getup.glb ->
       mods/intimacy/assets/getup.panim, embedded in the DLL, and
       packs/after-finisher/getup.panim, loaded instead of the embedded one when present)
"""

import argparse
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, HERE)
from compile_pack import (  # noqa: E402
    joaat32,
    q_mul,
    q_norm,
    quat_gltf_to_rage,
    read_accessor,
    read_glb,
    sample_linear,
    vec_gltf_to_rage,
    write_panim,
)
from build_getup_clip import (  # noqa: E402
    FLOOR_Z,
    RIGS,
    Pose,
    add,
    cross,
    norm,
    q_axis_angle,
    q_conj,
    q_rot,
    q_slerp,
    sub,
)
from hkx_to_panim import make_ortho_basis, rot_between_bases  # noqa: E402

FPS = 30.0
DEFAULT_MALE = os.path.join(ROOT, "tools", "Glb-clean", "male-getup.glb")
DEFAULT_FEMALE = os.path.join(ROOT, "tools", "Glb-clean", "female-getup.glb")
DEFAULT_OUTS = (
    os.path.join(ROOT, "mods", "intimacy", "assets", "getup.panim"),
    os.path.join(ROOT, "packs", "after-finisher", "getup.panim"),
)
# Same spots as the old built-in clip (metres along the packs' forward from the anchor).
MALE_FWD = -0.55
FEMALE_FWD = 0.35

# ---------------------------------------------------------------------------------------------
# Bone map: target SKEL_* bone -> source bone, or (source_a, source_b, t) = slerp of the two
# source deltas (spreads 3 source spine bones over the target's 7, the neck over 3).

SPINE_MAP = {
    "SKEL_Pelvis": "Hips",
    "SKEL_Spine_Root": "Hips",
    "SKEL_Spine0": ("Hips", "Spine", 0.5),
    "SKEL_Spine1": "Spine",
    "SKEL_Spine2": ("Spine", "Spine1", 0.5),
    "SKEL_Spine3": "Spine1",
    "SKEL_Spine4": ("Spine1", "Spine2", 0.5),
    "SKEL_Spine5": "Spine2",
    "SKEL_Spine6": "Spine2",
    "SKEL_Neck0": "Neck",
    "SKEL_Neck1": ("Neck", "Head", 0.33),
    "SKEL_Neck2": ("Neck", "Head", 0.66),
    "SKEL_Head": "Head",
}

FINGERS = (("Thumb", "0", ("0", "1", "2")),
           ("Index", "1", ("1", "2", "3")),
           ("Middle", "2", ("1", "2", "3")),
           ("Ring", "3", ("1", "2", "3")),
           ("Pinky", "4", ("1", "2", "3")))


def side_map(side):
    s = "Left" if side == "L" else "Right"
    m = {
        f"SKEL_{side}_Clavicle": f"{s}Shoulder",
        f"SKEL_{side}_UpperArm": f"{s}Arm",
        f"SKEL_{side}_Forearm": f"{s}ForeArm",
        f"SKEL_{side}_Hand": f"{s}Hand",
        f"SKEL_{side}_Thigh": f"{s}UpLeg",
        f"SKEL_{side}_Calf": f"{s}Leg",
        f"SKEL_{side}_Foot": f"{s}Foot",
        f"SKEL_{side}_Toe0": f"{s}ToeBase",
    }
    for src, fi, joints in FINGERS:
        for k, j in enumerate(joints):
            m[f"SKEL_{side}_Finger{fi}{j}"] = f"{s}Hand{src}{k + 1}"
    return m


BONE_MAP = dict(SPINE_MAP)
BONE_MAP.update(side_map("L"))
BONE_MAP.update(side_map("R"))

# ---------------------------------------------------------------------------------------------
# Source clip


class SourceClip:
    """A single-armature glTF animation: world transforms (RAGE Z-up) of every node, at rest and
    per frame."""

    def __init__(self, path):
        self.path = path
        gltf, bin_chunk = read_glb(path)
        self.nodes = gltf["nodes"]
        self.by_name = {n.get("name", ""): i for i, n in enumerate(self.nodes)}
        self.parent = {c: i for i, n in enumerate(self.nodes) for c in n.get("children", [])}
        anim = gltf["animations"][0]
        self.channels = {}
        end = 0.0
        for ch in anim["channels"]:
            path_ = ch["target"]["path"]
            if path_ not in ("rotation", "translation"):
                continue
            smp = anim["samplers"][ch["sampler"]]
            times = read_accessor(gltf, bin_chunk, smp["input"])
            vals = read_accessor(gltf, bin_chunk, smp["output"])
            self.channels.setdefault(ch["target"]["node"], {})[path_] = (times, vals)
            end = max(end, times[-1])
        self.duration = end
        self.frames = int(round(end * FPS)) + 1
        # Parents before children.
        self.order = []
        placed = set()

        def visit(i):
            if i in placed:
                return
            p = self.parent.get(i)
            if p is not None:
                visit(p)
            placed.add(i)
            self.order.append(i)

        for i in range(len(self.nodes)):
            visit(i)
        self.rest = self._world(None)

    def _local(self, i, t):
        n = self.nodes[i]
        tr = tuple(n.get("translation", (0.0, 0.0, 0.0)))
        rot = tuple(n.get("rotation", (0.0, 0.0, 0.0, 1.0)))
        if t is not None and i in self.channels:
            ch = self.channels[i]
            if "translation" in ch:
                tr = sample_linear(*ch["translation"], t)
            if "rotation" in ch:
                rot = sample_linear(*ch["rotation"], t, is_quat=True)
        return tr, rot

    def _world(self, t):
        """{name: (pos, rot)} in RAGE Z-up (glTF world, then Y-up -> Z-up)."""
        wp, wr = {}, {}
        for i in self.order:
            lt, lr = self._local(i, t)
            p = self.parent.get(i)
            if p is None:
                wp[i], wr[i] = lt, q_norm(lr)
            else:
                wp[i] = add(wp[p], q_rot(wr[p], lt))
                wr[i] = q_norm(q_mul(wr[p], lr))
        return {
            self.nodes[i].get("name", ""): (vec_gltf_to_rage(wp[i]), quat_gltf_to_rage(wr[i]))
            for i in self.order
        }

    def frame(self, f):
        return self._world(min(f / FPS, self.duration))

    @staticmethod
    def heading(w):
        """Facing from the hip axis (as `Pose.heading`): chest direction standing, head
        direction prone."""
        hip = sub(w["RightUpLeg"][0], w["LeftUpLeg"][0])
        f = cross((0.0, 0.0, 1.0), hip)
        return math.atan2(f[1], f[0])

    @staticmethod
    def start_heading(w):
        """The direction to turn the clip's first frame to the packs' forward: lying down
        (head well clear of the hips sideways), the hips -> head direction, so the head points
        away from the partner whatever side she lies on; otherwise the hip-axis facing."""
        hips, head = w["Hips"][0], w["Head"][0]
        dx, dy = head[0] - hips[0], head[1] - hips[1]
        if math.hypot(dx, dy) > 0.3:
            return math.atan2(dy, dx)
        return SourceClip.heading(w)

    @staticmethod
    def lowest(w):
        return min(p[2] for n, (p, _) in w.items() if "Hand" not in n or n.endswith("Hand"))


# ---------------------------------------------------------------------------------------------
# Rest-pose corrections


def rest_corrections(src_rest, rig):
    """Q_corr per target bone: turns the target's rest bone onto the source's rest bone."""
    g = {n: tuple(b["world_pos"]) for n, b in rig.bones.items()}
    s = {n: p for n, (p, _) in src_rest.items()}
    corr = {}
    fwd = (0.0, -1.0, 0.0)  # both rest poses face -Y
    for side in ("L", "R"):
        S = "Left" if side == "L" else "Right"

        def G(b):
            return g[f"SKEL_{side}_{b}"]

        def Sp(b):
            return s[f"{S}{b}"]

        s_palm_w = sub(Sp("HandIndex1"), Sp("HandPinky1"))
        g_palm_w = sub(G("Finger11"), G("Finger41"))
        s_palm_n = norm(cross(sub(Sp("HandIndex1"), Sp("Hand")), sub(Sp("HandPinky1"), Sp("Hand"))))
        g_palm_n = norm(cross(sub(G("Finger11"), G("Hand")), sub(G("Finger41"), G("Hand"))))

        def put(bone, g_dir, s_dir, g_hint, s_hint):
            corr[f"SKEL_{side}_{bone}"] = rot_between_bases(
                make_ortho_basis(g_dir, g_hint), make_ortho_basis(s_dir, s_hint)
            )

        put("Clavicle", sub(G("UpperArm"), G("Clavicle")), sub(Sp("Arm"), Sp("Shoulder")), (0, 0, 1), (0, 0, 1))
        put("UpperArm", sub(G("Forearm"), G("UpperArm")), sub(Sp("ForeArm"), Sp("Arm")), g_palm_n, s_palm_n)
        put("Forearm", sub(G("Hand"), G("Forearm")), sub(Sp("Hand"), Sp("ForeArm")), g_palm_n, s_palm_n)
        put("Hand", sub(G("Finger21"), G("Hand")), sub(Sp("HandMiddle1"), Sp("Hand")), g_palm_w, s_palm_w)
        for src, fi, joints in FINGERS:
            gj = [G(f"Finger{fi}{j}") for j in joints]
            sj = [Sp(f"Hand{src}{k}") for k in (1, 2, 3)] + [s[f"{S}Hand{src}3_end"]]
            last = None
            for k, j in enumerate(joints):
                if k + 1 < len(gj):
                    last = rot_between_bases(
                        make_ortho_basis(sub(gj[k + 1], gj[k]), g_palm_n),
                        make_ortho_basis(sub(sj[k + 1], sj[k]), s_palm_n),
                    )
                corr[f"SKEL_{side}_Finger{fi}{j}"] = last
        put("Thigh", sub(G("Calf"), G("Thigh")), sub(Sp("Leg"), Sp("UpLeg")), fwd, fwd)
        put("Calf", sub(G("Foot"), G("Calf")), sub(Sp("Foot"), Sp("Leg")), fwd, fwd)
        # Feet: both rigs stand flat facing -Y; matching the ankle->toe vector would only add a
        # bogus tiptoe pitch (different ankle heights), as in hkx_to_panim.py.
    return corr


# ---------------------------------------------------------------------------------------------
# Retarget


def retarget(src, rig, heading, fwd_offset, frames, report):
    rest = src.rest
    corr = rest_corrections(rest, rig)
    bind = rig.bones
    # Scale: target pelvis height above the floor over the source hips height above its floor.
    src_floor = SourceClip.lowest(rest)
    scale = (bind["SKEL_Pelvis"]["world_pos"][2] - FLOOR_Z) / (rest["Hips"][0][2] - src_floor)

    f0 = src.frame(0)
    yaw = q_axis_angle((0.0, 0.0, 1.0), heading - SourceClip.start_heading(f0))
    fwd = (math.cos(heading), math.sin(heading), 0.0)
    target_xy = (fwd[0] * fwd_offset, fwd[1] * fwd_offset)
    start_hips = q_rot(yaw, f0["Hips"][0])

    def place(p):
        r = q_rot(yaw, p)
        return (
            (r[0] - start_hips[0]) * scale + target_xy[0],
            (r[1] - start_hips[1]) * scale + target_xy[1],
            (r[2] - src_floor) * scale + FLOOR_Z,
        )

    def delta(w, spec):
        if isinstance(spec, tuple):
            a, b, t = spec
            return q_slerp(delta(w, a), delta(w, b), t)
        # Source delta from rest, then the placement turn (rest poses share one frame, so the
        # turn is applied on the left only).
        d = q_mul(w[spec][1], q_conj(rest[spec][1]))
        return q_norm(q_mul(yaw, d))

    root_rot = tuple(bind["SKEL_ROOT"]["local_rot"])
    poses = []
    for f in range(frames):
        w = src.frame(f)
        world = {}
        rots = {}
        for n in rig.order:
            b = bind[n]
            p = b["parent"]
            if n == "SKEL_ROOT":
                world[n] = root_rot
                rots[n] = root_rot
                continue
            spec = BONE_MAP.get(n)
            if spec is None:
                local = tuple(b["local_rot"])
                world[n] = q_norm(q_mul(world[p], local))
                rots[n] = local
                continue
            tw = q_norm(q_mul(delta(w, spec), q_mul(corr.get(n) or (0.0, 0.0, 0.0, 1.0), tuple(b["world_rot"]))))
            world[n] = tw
            rots[n] = q_norm(q_mul(q_conj(world[p]), tw))
        hips = place(w["Hips"][0])
        # ROOT keeps its bind rotation; the pelvis hangs at its bind offset below it.
        pel_off = q_rot(root_rot, tuple(bind["SKEL_Pelvis"]["local_pos"]))
        pose = Pose(rig, rots, sub(hips, pel_off))
        # Grounding: lowest joint as far above the floor as the source's (scaled).
        want = FLOOR_Z + (SourceClip.lowest(w) - src_floor) * scale
        pose = pose.grounded(want)
        poses.append(pose)

    if report:
        print(f"{os.path.basename(src.path)} -> rig {rig.kind}: {src.frames} frames ({src.duration:.2f} s), "
              f"scale {scale:.3f}, start heading {math.degrees(SourceClip.start_heading(f0)):.1f} -> {math.degrees(heading):.1f}")
        _, wp = poses[0].fk()
        chest = norm(cross(sub(wp["SKEL_Head"], wp["SKEL_Pelvis"]), sub(wp["SKEL_R_UpperArm"], wp["SKEL_L_UpperArm"])))
        print(f"  start chest normal z {chest[2]:+.2f} ({'face down' if chest[2] < -0.5 else 'face up' if chest[2] > 0.5 else 'upright/side'})")
        step = max(1, frames // 8)
        for f in list(range(0, frames, step)) + [frames - 1]:
            poses[f].report(f"f{f:3d} t={f / FPS:4.2f}")
    return poses


def tracks_for(poses):
    rig = poses[0].rig
    tracks = []
    for n in rig.order:
        rots, prev = [], None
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
    ap.add_argument("--male", default=DEFAULT_MALE)
    ap.add_argument("--female", default=DEFAULT_FEMALE)
    ap.add_argument("--out", action="append", help="output .panim (repeatable; default: assets + packs/after-finisher)")
    ap.add_argument("--report", action="store_true")
    args = ap.parse_args()

    heading = Pose.from_clip("mandy_bedroom_core/01_kiss_foreplay.panim", 0, 0).heading()
    male, female = SourceClip(args.male), SourceClip(args.female)
    frames = max(male.frames, female.frames)
    m_poses = retarget(male, RIGS[0], heading, MALE_FWD, frames, args.report)
    f_poses = retarget(female, RIGS[1], heading, FEMALE_FWD, frames, args.report)
    actors = [
        {"rig_kind": 0, "root_offset": (0.0, 0.0, 0.0), "root_yaw": 0.0, "tracks": tracks_for(m_poses)},
        {"rig_kind": 1, "root_offset": (0.0, 0.0, 0.0), "root_yaw": 0.0, "tracks": tracks_for(f_poses)},
    ]
    for out in args.out or DEFAULT_OUTS:
        os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
        n = write_panim(out, FPS, frames, False, actors)
        print(f"wrote {out}: {frames} frames ({(frames - 1) / FPS:.2f} s), {n} bytes")


if __name__ == "__main__":
    main()

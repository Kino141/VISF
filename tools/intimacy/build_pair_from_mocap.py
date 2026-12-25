#!/usr/bin/env python3
"""
build_pair_from_mocap.py - builds a looping two-actor stage clip from one mocap .glb that holds
two Mixamo-style armatures (bone names Hips, Spine, LeftUpLeg, ... as video-mocap tools write
them), e.g. tools/Glb-clean/doggyStyle.glb ("Person 1" / "Person 2", one animation each).

`compile_pack.py` keeps only SKEL_* / FB_* / PH_* bones, so such files come out empty there. This
script retargets each armature onto the game rig (male mr1 = actor0, female fr1 = actor1) with the
same per-bone scheme as `build_getup_from_mocap.py`, but places the two together: one shared turn,
one shared scale and one shared origin, so their spacing and contact from the mocap are kept.

Placement follows the bed packs (`billyy_extended`): the receiver faces the packs' forward
(-90 deg heading), the midpoint of both hips at frame 0 sits over the anchor, floor at FLOOR_Z.
Every frame each actor's lowest joint is kept as high above the floor as in the source (scaled),
so knees and feet stay planted whatever the body proportions.

Which armature is which: by default the one lying / on all fours at frame 0 (head furthest from
its hips sideways) is the receiver (actor1, female rig). Override with --male / --female names.

Usage:
    python tools/intimacy/build_pair_from_mocap.py --glb tools/Glb-clean/doggyStyle.glb \
        --out packs/billyy_extended/01_doggy.panim --report
"""

import argparse
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from compile_pack import joaat32, q_mul, q_norm, read_accessor, read_glb, write_panim  # noqa: E402
from build_getup_clip import FLOOR_Z, RIGS, Pose, blend, cross, norm, q_axis_angle, q_conj, q_rot, sub  # noqa: E402
from build_getup_from_mocap import BONE_MAP, FPS, SourceClip, rest_corrections, tracks_for  # noqa: E402
import build_getup_from_mocap as mocap  # noqa: E402

PACK_HEADING = math.radians(-90.0)


class ArmatureClip(SourceClip):
    """One armature of a multi-armature glTF: only its node subtree, and the animation that
    drives it (names repeat between armatures, so the subtree keeps them apart)."""

    def __init__(self, path, armature):
        self.path = path
        self.armature = armature
        gltf, bin_chunk = read_glb(path)
        self.nodes = gltf["nodes"]
        self.parent = {c: i for i, n in enumerate(self.nodes) for c in n.get("children", [])}
        roots = [i for i, n in enumerate(self.nodes) if n.get("name") == armature]
        if len(roots) != 1:
            raise SystemExit(f"{path}: armature '{armature}' found {len(roots)} times")
        sub_ = set()
        stack = [roots[0]]
        while stack:
            i = stack.pop()
            sub_.add(i)
            stack.extend(self.nodes[i].get("children", []))
        anims = [a for a in gltf["animations"] if any(c["target"]["node"] in sub_ for c in a["channels"])]
        if len(anims) != 1:
            raise SystemExit(f"{path}: {len(anims)} animations drive '{armature}'")
        anim = anims[0]
        self.anim_name = anim.get("name", "")
        self.channels = {}
        end = 0.0
        for ch in anim["channels"]:
            node, path_ = ch["target"]["node"], ch["target"]["path"]
            if node not in sub_ or path_ not in ("rotation", "translation"):
                continue
            smp = anim["samplers"][ch["sampler"]]
            times = read_accessor(gltf, bin_chunk, smp["input"])
            vals = read_accessor(gltf, bin_chunk, smp["output"])
            self.channels.setdefault(node, {})[path_] = (times, vals)
            end = max(end, times[-1])
        self.duration = end
        self.frames = int(round(end * FPS)) + 1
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

        for i in sorted(sub_):
            visit(i)
        self.by_name = {self.nodes[i].get("name", ""): i for i in self.order}
        self.rest = self._world(None)


def armature_names(path):
    gltf, _ = read_glb(path)
    return [s.get("name") for s in gltf.get("skins", [])]


def lying_score(clip):
    w = clip.frame(0)
    hips, head = w["Hips"][0], w["Head"][0]
    return math.hypot(head[0] - hips[0], head[1] - hips[1])


def pair_retarget(src, rig, yaw, origin_xy, scale, frames, report):
    """`build_getup_from_mocap.retarget` with placement handed in (shared by both actors)."""
    rest = src.rest
    corr = rest_corrections(rest, rig)
    bind = rig.bones
    src_floor = SourceClip.lowest(rest)

    def place(p):
        r = q_rot(yaw, p)
        return ((r[0] - origin_xy[0]) * scale, (r[1] - origin_xy[1]) * scale, (r[2] - src_floor) * scale + FLOOR_Z)

    def delta(w, spec):
        if isinstance(spec, tuple):
            a, b, t = spec
            return mocap.q_slerp(delta(w, a), delta(w, b), t)
        d = q_mul(w[spec][1], q_conj(rest[spec][1]))
        return q_norm(q_mul(yaw, d))

    root_rot = tuple(bind["SKEL_ROOT"]["local_rot"])
    pel_off = q_rot(root_rot, tuple(bind["SKEL_Pelvis"]["local_pos"]))
    poses = []
    for f in range(frames):
        w = src.frame(f)
        world, rots = {}, {}
        for n in rig.order:
            b = bind[n]
            p = b["parent"]
            if n == "SKEL_ROOT":
                world[n] = rots[n] = root_rot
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
        pose = Pose(rig, rots, sub(place(w["Hips"][0]), pel_off))
        pose = pose.grounded(FLOOR_Z + (SourceClip.lowest(w) - src_floor) * scale)
        poses.append(pose)
    if report:
        print(f"{src.armature} ({src.anim_name}) -> rig {rig.kind}: {src.frames} frames ({src.duration:.2f} s)")
        _, wp = poses[0].fk()
        chest = norm(cross(sub(wp["SKEL_Head"], wp["SKEL_Pelvis"]), sub(wp["SKEL_R_UpperArm"], wp["SKEL_L_UpperArm"])))
        print(f"  start chest normal z {chest[2]:+.2f}")
        step = max(1, frames // 6)
        for f in list(range(0, frames, step)) + [frames - 1]:
            poses[f].report(f"f{f:3d} t={f / FPS:4.2f}")
    return poses


def loop_seam(poses):
    """Largest bone rotation (deg) between the last and first frame."""
    a, b = poses[0], poses[-1]
    worst = 0.0
    for n in a.rig.order:
        q, r = a.local_rot(n), b.local_rot(n)
        d = abs(sum(x * y for x, y in zip(q, r)))
        worst = max(worst, math.degrees(2.0 * math.acos(min(1.0, d))))
    return worst


def close_loop(poses, k):
    """Eases the last `k` frames into frame 0 so the loop has no pop (mocap rarely ends where it
    starts)."""
    n = len(poses)
    k = min(k, n - 1)
    out = list(poses)
    for j in range(k):
        i = n - k + j
        t = (j + 1) / k
        t = t * t * (3.0 - 2.0 * t)
        out[i] = blend(poses[i], poses[0], t)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--glb", required=True)
    ap.add_argument("--out", required=True, action="append")
    ap.add_argument("--male", help="armature name for actor0 (default: the upright one)")
    ap.add_argument("--female", help="armature name for actor1 (default: the lying / all-fours one)")
    ap.add_argument("--no-loop", action="store_true")
    ap.add_argument("--seam-frames", type=int, default=15, help="frames eased into frame 0 to close the loop (0 = off)")
    ap.add_argument("--report", action="store_true")
    args = ap.parse_args()

    names = armature_names(args.glb)
    if len(names) != 2:
        raise SystemExit(f"{args.glb}: expected 2 armatures, found {names}")
    clips = {n: ArmatureClip(args.glb, n) for n in names}
    if args.male and args.female:
        male, female = clips[args.male], clips[args.female]
    else:
        female = max(clips.values(), key=lying_score)
        male = next(c for c in clips.values() if c is not female)
        if args.male:
            male, female = clips[args.male], next(c for n, c in clips.items() if n != args.male)
        elif args.female:
            female, male = clips[args.female], next(c for n, c in clips.items() if n != args.female)
    print(f"actor0 (male rig) = {male.armature}, actor1 (female rig) = {female.armature}")

    f0m, f0f = male.frame(0), female.frame(0)
    yaw = q_axis_angle((0.0, 0.0, 1.0), PACK_HEADING - SourceClip.heading(f0f))
    hm, hf = q_rot(yaw, f0m["Hips"][0]), q_rot(yaw, f0f["Hips"][0])
    origin = ((hm[0] + hf[0]) / 2.0, (hm[1] + hf[1]) / 2.0)

    def scale_for(clip, rig):
        rest = clip.rest
        return (rig.bones["SKEL_Pelvis"]["world_pos"][2] - FLOOR_Z) / (rest["Hips"][0][2] - SourceClip.lowest(rest))

    scale = (scale_for(male, RIGS[0]) + scale_for(female, RIGS[1])) / 2.0
    frames = max(male.frames, female.frames)
    print(f"shared scale {scale:.3f}, {frames} frames at {FPS:.0f} fps")
    m_poses = pair_retarget(male, RIGS[0], yaw, origin, scale, frames, args.report)
    f_poses = pair_retarget(female, RIGS[1], yaw, origin, scale, frames, args.report)
    print(f"loop seam before easing: male {loop_seam(m_poses):.1f} deg, female {loop_seam(f_poses):.1f} deg")
    if not args.no_loop and args.seam_frames > 0:
        m_poses, f_poses = close_loop(m_poses, args.seam_frames), close_loop(f_poses, args.seam_frames)
    pm, pf = m_poses[0].fk()[1]["SKEL_Pelvis"], f_poses[0].fk()[1]["SKEL_Pelvis"]
    print(f"pelvis at frame 0: male ({pm[0]:+.2f}, {pm[1]:+.2f}, {pm[2]:+.2f}), female ({pf[0]:+.2f}, {pf[1]:+.2f}, {pf[2]:+.2f})")
    print(f"headings at frame 0: male {math.degrees(m_poses[0].heading()):.0f}, female {math.degrees(f_poses[0].heading()):.0f}")
    print(f"loop seam after (worst bone jump last->first): male {loop_seam(m_poses):.1f} deg, female {loop_seam(f_poses):.1f} deg")

    actors = [
        {"rig_kind": 0, "root_offset": (0.0, 0.0, 0.0), "root_yaw": 0.0, "tracks": tracks_for(m_poses)},
        {"rig_kind": 1, "root_offset": (0.0, 0.0, 0.0), "root_yaw": 0.0, "tracks": tracks_for(f_poses)},
    ]
    for out in args.out:
        os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
        n = write_panim(out, FPS, frames, not args.no_loop, actors)
        print(f"wrote {out}: {frames} frames ({(frames - 1) / FPS:.2f} s), {n} bytes")


if __name__ == "__main__":
    main()

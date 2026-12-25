#!/usr/bin/env python3
"""
build_finish_from_template.py - makes a stage's matched finish clip (`mods/intimacy/climax/
{pack}__{stage}.panim`) by moving an existing finish onto the new stage's first frame.

The published finish clips all start on their stage's frame 0, push in, hold with shakes, pull out
and end back on frame 0 (non-looping, both actors). This takes such a template finish, reads each
bone's motion away from the template's first frame, and applies that motion to the new stage's
frame 0:
    rot(t)   = stage0_local * conj(template0_local) * template_local(t)   (bone's own space)
    ROOT pos = stage0_root + (template_root(t) - template_root(0))        (scene space)
So pick a template whose two actors stand the same way as the new stage (same headings, same
actor roles): e.g. `mandy_bedroom_core__08_doggystyle_slow` for a kneeling doggy.

Usage:
    python tools/intimacy/build_finish_from_template.py \
        --stage packs/billyy_extended/01_doggy.panim \
        --template mods/intimacy/climax/mandy_bedroom_core__08_doggystyle_slow.panim \
        --out mods/intimacy/climax/billyy_extended__01_doggy.panim
"""

import argparse
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from compile_pack import joaat32, q_mul, q_norm, write_panim  # noqa: E402
from build_getup_clip import q_conj, read_panim  # noqa: E402

IDENTITY = (0.0, 0.0, 0.0, 1.0)


def continuous(rots):
    out, prev = [], None
    for q in rots:
        if prev is not None and sum(x * y for x, y in zip(prev, q)) < 0.0:
            q = tuple(-x for x in q)
        out.append(q)
        prev = q
    return out


def build(stage, template):
    if len(stage["actors"]) != 2 or len(template["actors"]) != 2:
        raise SystemExit("stage and template must both have two actors")
    frames = template["frames"]
    actors = []
    for sa, ta in zip(stage["actors"], template["actors"]):
        if sa["rig_kind"] != ta["rig_kind"]:
            raise SystemExit(f"rig mismatch: stage {sa['rig_kind']} vs template {ta['rig_kind']}")
        tracks = []
        for h, (s_rot, s_tr) in sa["tracks"].items():
            t_rot, t_tr = ta["tracks"].get(h, (None, None))
            s0 = s_rot[0] if s_rot else None
            rots = None
            if s0 is not None:
                if t_rot:
                    inv0 = q_conj(t_rot[0])
                    rots = [q_norm(q_mul(s0, q_mul(inv0, t_rot[f]))) for f in range(frames)]
                else:
                    rots = [s0] * frames
                rots = continuous(rots)
            trans = None
            if s_tr:
                p0 = s_tr[0]
                if t_tr:
                    trans = [tuple(p0[k] + t_tr[f][k] - t_tr[0][k] for k in range(3)) for f in range(frames)]
                else:
                    trans = [p0] * frames
            tr = {"bone_hash": h}
            if rots is not None:
                tr["rot"] = rots
            if trans is not None:
                tr["trans"] = trans
            tracks.append(tr)
        actors.append({
            "rig_kind": sa["rig_kind"],
            "root_offset": tuple(sa["offset"]),
            "root_yaw": sa.get("yaw", 0.0),
            "tracks": tracks,
        })
    return actors, frames


def head_peak_deg(actor):
    tr = next(t for t in actor["tracks"] if t["bone_hash"] == joaat32("SKEL_Head"))
    q0 = tr["rot"][0]
    ang = lambda q: math.degrees(2 * math.acos(min(1.0, abs(sum(x * y for x, y in zip(q0, q))))))  # noqa: E731
    return max(ang(q) for q in tr["rot"]), ang(tr["rot"][-1])


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--stage", required=True)
    ap.add_argument("--template", required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    stage, template = read_panim(args.stage), read_panim(args.template)
    fps = template["fps"]
    actors, frames = build(stage, template)
    for i, a in enumerate(actors):
        peak, end = head_peak_deg(a)
        print(f"actor{i}: {len(a['tracks'])} tracks, head moves up to {peak:.1f} deg, ends {end:.2f} deg from start")
    os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
    n = write_panim(args.out, fps, frames, False, actors)
    print(f"wrote {args.out}: {frames} frames ({(frames - 1) / fps:.2f} s), {n} bytes")


if __name__ == "__main__":
    main()

"""Read back candidate PANM files and plot fixed-camera, consecutive rig samples.
Run on an isolated expansion output directory. Requires numpy and Pillow.
For a read-only numeric report, run audit_expansion.py --lucia PATH_TO_PACKS.
"""
import json
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw
import hkx_to_panim as hk
from expand import PACKS, HERE, RADII
from mff_alignment import CONTACTS


def trio_landmarks(frames, bind, rig, rot, origin):
    # Use the same reference points as the pair converter. Do not use wrist
    # spacing as a substitute for the centres of the palms.
    def point(bone, offset):
        name = "SKEL_" + bone
        return np.array([hk.v_add(f[name][0], hk.q_rot(f[name][1], offset)) for f in frames]) @ rot + origin

    result = {"mouth": point("Head", hk.FR1_MOUTH_IN_HEAD if rig else hk.MR1_MOUTH_IN_HEAD),
              "origin": np.asarray(origin),
              "rig": rig, "root_z": origin[2]}
    if rig:
        result["anchor"] = point("Pelvis", hk.FR1_VAGINA_IN_PELVIS)
    else:
        chain = np.array([hk.eval_penis_chain(*f["SKEL_Pelvis"], 0.) for f in frames])
        result["start"] = chain[:, 0] @ rot + origin
        result["end"] = chain[:, 1] @ rot + origin
        result["anchor"] = (.65 * chain[:, 0] + .35 * chain[:, 1]) @ rot + origin
        result["midpoint"] = (.5 * chain[:, 0] + .5 * chain[:, 1]) @ rot + origin
    for side in ("L_", "R_"):
        knuckles = []
        for digit in "1234":
            root = "SKEL_" + side + "Finger" + digit
            base, joint = bind[root + "0"], bind[root + "1"]
            knuckles.append(hk.v_add(base["local_pos"], hk.q_rot(base["local_rot"], joint["local_pos"])))
        result[side+"palm"] = point(side+"Hand", .65 * np.mean(knuckles, axis=0))
    return result


def thigh_distance(point, actor):
    """Distance to the closest point on the right thigh segment, per frame."""
    u = point - actor["R_Thigh"]
    v = actor["R_Calf"] - actor["R_Thigh"]
    t = np.clip((u*v).sum(1) / (v*v).sum(1), 0., 1.)
    return np.linalg.norm(u - v*t[:, None], axis=1)


def support_height(actor):
    return np.min([path[:, 2] - RADII[name.split("_")[-1]] - hk.TARGET_FLOOR_Z
                   for name, path in actor.items() if name.split("_")[-1] in RADII], axis=0)


def check_trio(source, actors, marks):
    # Regression limits on the reference rigs, in metres. Preserve authored
    # movement within the loop. These are read-only checks on the binary output.
    if any(abs(support_height(actor).min()) > .001 for actor in actors):
        raise ValueError(f"{source}: support point is off the floor")
    if source in CONTACTS:
        points = [actor | marker for actor, marker in zip(actors, marks)]

        def point(tag):
            return points[int(tag[0])][tag[1:]]

        for left, right, target in CONTACTS[source]:
            gap_cm = 100 * np.linalg.norm(point(left) - point(right), axis=1)
            error = np.abs(gap_cm - target)
            if error.mean() > 3.2 or error.max() > 5.0:
                raise ValueError(f"{source}: review {left} to {right} contact")
        return
    a, b, c = marks
    if source == "3PLyingTogetherIdleKissF1":
        gaps = [a["mouth"] - b["mouth"]]
    elif source == "3PLyingHandholdingDoubleHJ_S2":
        gaps = [(b["L_palm"] + c["R_palm"]) * .5 - a["anchor"]]
    elif source == "3PMissionaryF1_S3":
        gaps = [a["anchor"] - b["anchor"]]
        if thigh_distance(a["L_palm"], actors[1]).min() < .10:
            raise ValueError(f"{source}: palm intersects the thigh")
    elif source == "3PProneSexF1GropingF2_S3":
        gaps = [a["anchor"] - c["anchor"]]
    elif source == "3PTripleKiss":
        gaps = [m["mouth"] - marks[i-1]["mouth"] for i, m in enumerate(marks)]
    else:
        raise ValueError(f"Missing reference points for {source}")
    distances = np.linalg.norm(gaps, axis=2)
    if distances.mean() > .032 or distances.max() > .05:
        raise ValueError(f"{source}: review reference contact")
    print(f"{source}: mean {distances.mean()*100:.2f} cm, peak {distances.max()*100:.2f} cm")


# File order differs from the MMF pack label. Lucia occupies slot 1 in both.
LUCIA_PACKS = {
    "threesome_mmf": ((0, 1, 0), ("01_kneeling_together", "02_kneeling_turn", "03_low_squat")),
    "threesome_fff": ((1, 1, 1), ("01_entwined", "02_three_together", "03_close_embrace")),
}


def lucia_metrics(stage, actors, marks):
    """Keep contact error separate from clearance. All input distances are metres."""
    a, b, c = marks
    contacts, clearance = {}, {}
    if stage == "01_kneeling_together":
        contacts["left palm"] = b["L_palm"] - a["anchor"]
        contacts["right palm"] = b["R_palm"] - c["anchor"]
    elif stage == "02_kneeling_turn":
        contacts["left palm"] = b["L_palm"] - a["anchor"]
        contacts["face"] = b["mouth"] - c["midpoint"]
    elif stage == "03_low_squat":
        contacts["right palm"] = b["R_palm"] - a["anchor"]
        contacts["left palm"] = b["L_palm"] - c["anchor"]
    elif stage == "01_entwined":
        # Resting pose. A small distance can indicate collision, not good contact.
        clearance["palm/thigh"] = thigh_distance(a["L_palm"], actors[2]), .10
        heads = np.linalg.norm(actors[0]["Head"] - actors[1]["Head"], axis=1)
        clearance["head/head"] = heads, 2 * RADII["Head"]
    elif stage == "02_three_together":
        contacts["slot 0/2"] = a["mouth"] - c["anchor"]
        contacts["slot 1/2"] = b["mouth"] - c["mouth"]
        clearance["palm/head"] = np.linalg.norm(c["R_palm"] - actors[1]["Head"], axis=1), RADII["Head"]
    elif stage == "03_close_embrace":
        contacts["slot 0/1"] = a["mouth"] - b["anchor"]
        contacts["slot 2/0"] = c["mouth"] - a["anchor"]
        clearance["palm/thigh"] = thigh_distance(a["L_palm"], actors[1]), .10
    else:
        raise ValueError(f"Missing reference points for {stage}")
    return contacts, clearance


def check_lucia_stage(pack, row, actors, marks, count):
    stage = row["id"]
    rigs = LUCIA_PACKS[pack][0]
    if tuple(m["rig"] for m in marks) != rigs or not row.get("baked_alignment"):
        raise ValueError(f"{stage}: unexpected rig order or alignment mode")
    contacts, clearance = lucia_metrics(stage, actors, marks)
    print(f"{stage} ({count} frames)")
    # Check the full cycle. A single planted frame can hide a floating pose.
    heights = np.stack([support_height(actor) for actor in actors])
    review = bool(np.abs(heights.min(axis=1)).max() > .001 or heights.max() > .015)
    print(f"  Peak support gap (slots 0/1/2): " + " / ".join(f"{100*h.max():.2f}" for h in heights))
    if pack == "threesome_mmf":
        dz = [100 * (marks[1]["root_z"] - marks[i]["root_z"]) for i in (0, 2)]
        print(f"  Slot 1 root Z relative to 0 and 2: {dz[0]:+.2f}, {dz[1]:+.2f}")
    if "left palm" in contacts and "right palm" in contacts:
        # A shared translation cannot change either span.
        a, b, c = marks
        hands = np.linalg.norm(b["L_palm"] - b["R_palm"], axis=1)
        targets = np.linalg.norm(a["anchor"] - c["anchor"], axis=1)
        print(f"  Mean span: palms {100*hands.mean():.2f}, targets {100*targets.mean():.2f}")
    for label, delta in contacts.items():
        # Use the existing trio review limits independently on each side.
        dist = np.linalg.norm(delta, axis=1)
        over = np.count_nonzero(dist > .05)
        review |= bool(dist.mean() > .032 or over)
        z = 100 * delta[:, 2]
        print(f"  {label}: mean {100*dist.mean():.2f}, peak {100*dist.max():.2f}, "
              f"Z {z.mean():+.2f} [{z.min():+.2f}, {z.max():+.2f}], over 5 cm {over}/{count}")
    for label, (dist, limit) in clearance.items():
        under = np.count_nonzero(dist < limit)
        review |= bool(under)
        print(f"  {label}: minimum {100*dist.min():.2f}, below {100*limit:.1f} cm "
              f"{under}/{count} (approximate clearance)")
    return review


def report_lucia(root):
    """Report every stage, even when the first one needs review. Never write clips."""
    flagged = []
    print("Reference rigs only. Distances in cm. Negative Z means below target.")
    for pack, (_, stages) in LUCIA_PACKS.items():
        meta = json.loads((root / pack / "pack.json").read_bytes())
        rows = meta["stages"]
        if sorted(row["id"] for row in rows) != sorted(stages):
            raise ValueError(f"{pack}: unexpected stage list")
        for row in rows:
            stage = row["id"]
            marks = []
            actors, count, _, _ = read(root / pack / row["file"], marks)
            if check_lucia_stage(pack, row, actors, marks, count):
                flagged.append(stage)
    print(f"Review: {', '.join(flagged) or 'none'}")
    return flagged


def read(path, landmarks=None):
    raw = path.read_bytes()
    magic, version, loop, fps, count, size, _, total, dur, _ = struct.unpack_from("<4sHHfIHHIfI", raw)
    assert magic == b"PANM" and version == loop == 1 and size in (2, 3) and count > 2
    assert abs(dur - (count-1)/fps) < .001
    cursor = 32
    actors = []
    max_turn = 0
    for _ in range(size):
        x, y, z, yaw, tracks, rig = struct.unpack_from("<4fHH", raw, cursor)
        assert rig in (0, 1) and np.isfinite([x, y, z, yaw]).all() and tracks >= 60
        cursor += 32
        role = "mf"[rig]
        bind = json.loads((HERE / "rigs" / f"target_{role}r1_bind.json").read_text())
        hashes = {hk.joaat32(name): name for name in bind}
        actor = {"tracks": []}
        for _ in range(tracks):
            key, mask = struct.unpack_from("<IB", raw, cursor)
            cursor += 8
            track = {"bone_hash": hashes[key]}
            for name, flag, stride in (("rot", 1, 4), ("trans", 2, 3)):
                if mask & flag:
                    samples = np.frombuffer(raw, "<f4", count*stride, cursor).reshape(count, stride)
                    cursor += count*stride*4
                    assert np.isfinite(samples).all()
                    if flag == 1:
                        assert np.max(abs(np.linalg.norm(samples, axis=1)-1)) < .0001
                        dots = abs((samples*np.roll(samples, 1, axis=0)).sum(axis=1))
                        max_turn = max(max_turn, np.degrees(2*np.arccos(min(1, dots.min()))))
                    track[name] = samples.tolist()
            actor["tracks"].append(track)
        total -= tracks
        frames = [hk.eval_target_fk_frame(actor, bind, i) for i in range(count)]
        c, s = np.cos(yaw), np.sin(yaw)
        rot = np.array([[c, s, 0], [-s, c, 0], [0, 0, 1]])
        if landmarks is not None:
            landmarks.append(trio_landmarks(frames, bind, rig, rot, [x, y, z]))
        actors.append({k[5:]: np.array([f[k][0] for f in frames]) @ rot + [x, y, z] for k in frames[0]})
    assert total == 0 and cursor == len(raw)
    return actors, count, fps, max_turn


def plot(out, actors, count, speed):
    chains = [["Pelvis", "Spine2", "Spine4", "Head"]]
    for side in ("L_", "R_"):
        chains.append(["Spine4", side+"UpperArm", side+"Forearm", side+"Hand"])
        chains.append(["Pelvis", side+"Thigh", side+"Calf", side+"Foot", side+"Toe0"])
    projection = np.array([[.65, .30], [.76, -.26], [0, -.92]])
    projected = [{k: v @ projection for k, v in a.items()} for a in actors]
    pts = np.concatenate([x for a in projected for x in a.values()])
    center = (pts.max(0)+pts.min(0))/2
    zoom = min([131, 123]/np.maximum(.2, np.ptp(pts, axis=0)))
    w, h = 147, 150
    canvas = Image.new("RGB", (8*w, h), "#101828")
    pen = ImageDraw.Draw(canvas)
    for col in range(8):
        i = (speed+col-4) % count
        pen.text((col*w+7, 3), str(i), fill="#ffffff")
        for a, color in zip(projected, ("#41dfff", "#ff8d6b", "#aeec69")):
            def pt(name):
                return tuple((a[name][i]-center)*zoom+[col*w+w//2, h//2+5])
            for chain in chains:
                pen.line([pt(k) for k in chain], fill=color, width=2)
            for name in ("Head", "L_Hand", "R_Hand", "R_Toe0", "L_Toe0"):
                pen.ellipse([*(np.array(pt(name))-3), *(np.array(pt(name))+3)], fill=color)
    canvas.save(out)


def main(root, out):
    out.mkdir(parents=True, exist_ok=True)
    for pack in PACKS:
        meta = json.loads((root/pack/"pack.json").read_text())
        for row in meta["stages"]:
            landmarks = [] if pack == "threesome_mff" or pack in LUCIA_PACKS else None
            actors, count, fps, turn = read(root/pack/row["file"], landmarks)
            if pack == "threesome_mff":
                check_trio(row["source"], actors, landmarks)
            elif pack in LUCIA_PACKS and check_lucia_stage(pack, row, actors, landmarks, count):
                raise ValueError(f"{pack}/{row['id']}: review reference alignment")
            xyz = np.stack([v for a in actors for v in a.values()])
            motion = np.linalg.norm(xyz-np.roll(xyz, 1, axis=1), axis=2).max(axis=0)
            peak = int(motion.argmax())
            tag = pack+"_"+row["id"]
            plot(out/(tag+".png"), actors, count, peak)
            if motion[0] > .01 or motion.max() > .065 or turn > 20:
                raise ValueError(f"{tag}: review discontinuity or large movement")
            hands = []
            for i, a in enumerate(actors):
                other = np.stack([v for j, b in enumerate(actors) if i != j for v in b.values()])
                for side in ("L_Hand", "R_Hand"):
                    hands.append(round(100*np.linalg.norm(other-a[side], axis=2).min(axis=0).mean()))
            print(f"{tag:<39} peak {motion.max()*100:4.1f}cm wrap {motion[0]*100:4.1f}cm turn {turn:5.1f}deg hand distances cm {hands}", flush=True)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--lucia":
        sys.exit(int(bool(report_lucia(Path(sys.argv[2])))))
    main(*map(Path, sys.argv[1:]))

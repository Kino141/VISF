"""Read back candidate PANM files and plot fixed-camera, consecutive rig samples.
Run on an isolated expansion output directory. Requires numpy and Pillow.
"""
import json
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw
import hkx_to_panim as hk
from expand import PACKS, HERE, RADII


def trio_landmarks(frames, bind, rig, rot, origin):
    # Use the same reference points as the pair converter. Do not use wrist
    # spacing as a substitute for the centres of the palms.
    def point(bone, offset):
        name = "SKEL_" + bone
        return np.array([hk.v_add(f[name][0], hk.q_rot(f[name][1], offset)) for f in frames]) @ rot + origin

    result = {"mouth": point("Head", hk.FR1_MOUTH_IN_HEAD if rig else hk.MR1_MOUTH_IN_HEAD)}
    if rig:
        result["anchor"] = point("Pelvis", hk.FR1_VAGINA_IN_PELVIS)
    else:
        chain = np.array([hk.eval_penis_chain(*f["SKEL_Pelvis"], 0.) for f in frames])
        result["anchor"] = (.65 * chain[:, 0] + .35 * chain[:, 1]) @ rot + origin
    for side in ("L_", "R_"):
        knuckles = []
        for digit in "1234":
            root = "SKEL_" + side + "Finger" + digit
            base, joint = bind[root + "0"], bind[root + "1"]
            knuckles.append(hk.v_add(base["local_pos"], hk.q_rot(base["local_rot"], joint["local_pos"])))
        result[side+"palm"] = point(side+"Hand", .65 * np.mean(knuckles, axis=0))
    return result


def check_trio(stage, actors, marks):
    # Regression limits on the reference rigs, in metres. Preserve authored
    # movement within the loop. These are read-only checks on the binary output.
    for actor in actors:
        floor = min(path[:, 2].min() - RADII[name.split("_")[-1]]
                    for name, path in actor.items() if name.split("_")[-1] in RADII)
        if abs(floor - hk.TARGET_FLOOR_Z) > .001:
            raise ValueError(f"{stage}: support point is off the floor")
    a, b, c = marks
    if stage == "01_reclining_kiss":
        gaps = [a["mouth"] - b["mouth"]]
    elif stage == "02_holding_hands":
        gaps = [(b["L_palm"] + c["R_palm"]) * .5 - a["anchor"]]
    elif stage == "03_face_to_face":
        gaps = [a["anchor"] - b["anchor"]]
        u = a["L_palm"] - actors[1]["R_Thigh"]
        v = actors[1]["R_Calf"] - actors[1]["R_Thigh"]
        t = np.clip((u*v).sum(1) / (v*v).sum(1), 0., 1.)
        if np.linalg.norm(u - v*t[:, None], axis=1).min() < .10:
            raise ValueError(f"{stage}: palm intersects the thigh")
    elif stage == "04_prone":
        gaps = [a["anchor"] - c["anchor"]]
    elif stage == "05_three_way_kiss":
        gaps = [m["mouth"] - marks[i-1]["mouth"] for i, m in enumerate(marks)]
    else:
        raise ValueError(f"Missing reference points for {stage}")
    distances = np.linalg.norm(gaps, axis=2)
    if distances.mean() > .032 or distances.max() > .05:
        raise ValueError(f"{stage}: review reference contact")
    print(f"{stage}: mean {distances.mean()*100:.2f} cm, peak {distances.max()*100:.2f} cm")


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
            landmarks = [] if pack == "threesome_mff" else None
            actors, count, fps, turn = read(root/pack/row["file"], landmarks)
            if landmarks is not None:
                check_trio(row["id"], actors, landmarks)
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
    main(*map(Path, sys.argv[1:]))

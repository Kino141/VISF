"""Build the local adult pair/trio selection from original OStim archives.
No Skyrim installation, executable FOMOD or extraction to an arbitrary path.
"""
import argparse
import hashlib
import json
import math
import re
import struct
import subprocess
import zipfile
from pathlib import Path

from compile_pack import q_norm as panim_normalize
import hkx_to_panim as hk
import foot_alignment
import mff_alignment

HERE = Path(__file__).resolve().parent
SOURCES = {
    "drago": "*99153*.7z",
    "oa": "*116829*.7z",
    "re": "*98732*.7z",
    "fox": "*163176*.7z",
    "anub": "Anub*101918*.zip",
    "billy": "Billyys_OStim_AllInOne*.zip",
}
# Source roles follow OStim. In VISF the first two slots remain M,F for MMF.
PACKS = {
    "foot_balance": ("Foot Play - Balance", "bed", "mf", [
        ("anub", "AnubsAdultLegupFootjob_3", "Raised Leg"),
        ("fox", "FlufyfoxOstimFeet1_3", "Ankle Hold"),
        ("billy", "BillyyExt_B_B_FJStand_3", "Standing Step"),
        ("billy", "BillyyExt_B_B_FJFaceSit_3", "Seated Balance"),
        ("billy", "BillyyExt_B_B_FJMiss_3", "Reclining Hold"),
        ("re", "_FJ-AceBentOverFootjob_S3", "Forward Lean"),
        ("re", "_FJ-SittingFootjob_S3", "Seated Across"),
        ("re", "_FJ-AceSittingFootjobFromBehind_S3", "Seated Behind"),
        ("anub", "AnubsFemfoot_3", "Kneeling Reach"),
        ("billy", "BillyyExt_B_B_Footfuck_3", "Folded Knees"),
        ("drago", "_Sx-DragoFeetonChest_S3", "Chest Rest"),
        ("drago", "_Sx-DragoFeetonFace_S3", "High Rest"),
        ("re", "_Ho-MountedFemaleTickle", "Playful Touch"),
        ("re", "_HJ-MountedHJFeet_S3", "Shoulder Rest"),
    ]),
    "foot_edge": ("Foot Play - Table", "table", "mf", [
        ("anub", "AnubsAfTableFootjob_3", "Table Edge"),
    ]),
    "foot_tandem": ("Foot Play - Together", "pair_ff", "ff", [
        ("anub", "AnubsLesbianFf_4", "Kneeling Kiss"),
    ]),
    "foot_pleasure": ("Foot Play", "bed", "mf", [
        ("drago", "_FJ-DragoLayingFootjob_S2", "Reclined"),
        ("drago", "_FJ-DragoHoldingFeet_S2", "Holding Feet"),
        ("billy", "BillyyExt_B_B_FJ_3", "Lying Together"),
    ]),
    "foot_worship": ("Foot Worship", "bed", "mf", [
        ("anub", "AnubsDeltafeet_1", "Tickling"),
        ("anub", "AnubsAdultFootjob_3", "Kissing and Caressing"),
        ("drago", "_HJ-DragoFeetonChestHandjob_S2", "Feet on Chest"),
    ]),
    "foot_furniture": ("Couch Foot Play", "couch", "mf", [
        ("drago", "_Ap-BenchFeetonlapIdle", "Feet in Lap"),
    ]),
    "pair_ff": ("Pair FF", "pair_ff", "ff", [
        ("fox", "FlufyfoxOstimGirlscudle_1", "Cuddling"),
        ("fox", "FlufyfoxOstimLesbkiss_3", "Close Kiss"),
    ]),
    "threesome_mff": ("Trio MFF", "trio_mff", "mff", [
        ("anub", "AnubsFfmBed_3", "Reverse Seat"),
        ("anub", "AnubsHge_4", "High Arch"),
        ("billy", "BillyyExt_B_B_3pFFMDog_2", "Kneeling Chain"),
        ("anub", "AnubsFfmfemdom2_2", "Standing Pivot"),
        ("anub", "AnubsHge_5", "Leaning Back"),
        ("billy", "BillyyExt_B_B_3pFFMMisF_3", "Open Hold"),
        ("oa", "_Sx-3PStandingRearSex_S2", "Standing Reach"),
        ("oa", "_Sx-Ace3PCowgirlAndCunnilingus_S2", "Tandem Ride"),
        ("oa", "_Sx-3PCowgirlPlusKissing_S2", "Riding Kiss"),
        ("oa", "3PMissionaryF1_S3", "Face to Face"),
        ("oa", "3PProneSexF1GropingF2_S3", "Prone"),
        ("oa", "3PBentOverGrope_S2", "Kneeling Caress"),
        ("oa", "3PSpreadLegsClitorisRub_S2", "Double Touch"),
        ("oa", "3PStandingHuggingHJ_S2", "Close Caress"),
        ("oa", "3PLyingHandholdingDoubleHJ_S2", "Holding Hands"),
        ("oa", "3PStandingCuddle_Embrace", "Standing Embrace"),
        ("oa", "_Em-3PStandingKissF1", "Kiss and Hold"),
        ("oa", "3PTripleKiss", "Three-Way Kiss"),
        ("oa", "3PLyingTogetherIdleKissF1", "Reclining Kiss"),
        ("oa", "_Em-3PSittingHoldingKiss1", "Seated Kiss Right"),
        ("oa", "3PSittingHoldingKissF2", "Seated Kiss Left"),
        ("oa", "_Em-3PSpooningSleepingEmbrace", "Side Embrace"),
        ("oa", "3PSittingHoldingCuddle", "Resting Together"),
    ]),
    "threesome_mmf": ("Trio MMF", "trio_mmf", "mmf", [
        ("fox", "FlufyfoxOstimDoublebjmmf_1", "Kneeling Together"),
        ("fox", "FlufyfoxOstimDoublebjmmf_3", "Kneeling Turn"),
        ("billy", "BillyyExt_B_B_3pSquatServ_2", "Low Squat"),
    ]),
    "threesome_fff": ("Trio FFF", "trio_fff", "fff", [
        ("fox", "FlufyfoxOstim3girlssleep_1", "Entwined"),
        ("billy", "BillyyExt_B_B_L3pOrgy2_2", "Three Together"),
        ("billy", "BillyyExt_B_B_L3pOrgy1_2", "Close Embrace"),
    ]),
}


def members(path, suffix):
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            for name in archive.namelist():
                if name.lower().endswith(suffix):
                    yield name, archive.read(name)
        return
    # Windows bsdtar lists regular files in archive order. Match sizes before slicing.
    rows = subprocess.check_output(["tar", "-tvf", path]).decode().splitlines()
    sizes = []
    for row in rows:
        if row.startswith("-") and row.lower().endswith(suffix):
            _, _, _, _, size, _, _, _, name = row.split(maxsplit=8)
            sizes.append((name, int(size)))
    data = subprocess.check_output(["tar", "-xOf", path, "*" + suffix])
    if sum(size for _, size in sizes) != len(data):
        raise ValueError(f"Archive member size mismatch in {path}")
    start = 0
    for name, size in sizes:
        yield name, data[start:start + size]
        start += size


def read_selection(src, path, packs=None):
    if packs is None:
        packs = PACKS
    wanted = {key.lower(): roles for _, _, roles, rows in packs.values()
              for source, key, _ in rows if src == source}
    scenes, clips = {}, {}
    for name, blob in members(path, ".json"):
        if "/scenes/" not in name.lower():
            continue
        scene = json.loads(blob.decode("utf-8-sig"))
        for speed in scene.get("speeds", []):
            key = speed["animation"].lower()
            if key not in wanted:
                continue
            actual = "".join(a["intendedSex"][0].lower() for a in scene["actors"])
            if len(actual) != len(wanted[key]) or any(a not in (r, "a") for a, r in zip(actual, wanted[key])):
                raise ValueError(f"{key} role mismatch: {actual}")
            scenes[key] = scene
    for name, blob in members(path, ".hkx"):
        base, _, slot = Path(name).stem.lower().rpartition("_")
        if base in wanted and slot.isdecimal():
            k = base, int(slot)
            if k in clips and clips[k] != blob:
                raise ValueError(f"Ambiguous clip {name}")
            clips[k] = blob
    return {key: (scenes[key], [clips[key, i] for i in range(len(roles))])
            for key, roles in wanted.items()}


# VISF full-FK surface radii. These are distances below the joint in metres.
RADII = {"Pelvis": .105, "Head": .102, "Spine2": .098, "Spine4": .100,
         "Hand": .045, "Foot": .068, "Toe0": .032, "Forearm": .058, "Calf": .068}

# Constant adjustments in the source group frame. The target skeleton has
# different limb lengths. Never choose new translation offsets per frame.
CORRECTIONS = {
    # Trio MFF. Keep the two guests' paired hands together and compensate for
    # the change in arm reach relative to the centre actor, in metres.
    "3PLyingTogetherIdleKissF1": {1: (-.021, .010, 0)},
    "3PLyingHandholdingDoubleHJ_S2": {1: (-.003, -.040, 0), 2: (.003, -.040, 0)},
    "3PMissionaryF1_S3": {0: (.003, .049, 0), 2: (-.040, 0, 0)},
    "3PProneSexF1GropingF2_S3": {0: (.007, .005, 0), 1: (-.045, 0, 0)},
    "3PTripleKiss": {0: (0, -.0138, 0), 1: (.0006, .0065, 0), 2: (-.0007, .0073, 0)},
    # MMF uses M, F, M in the binary. Preserve the space between both guests.
    "FlufyfoxOstimDoublebjmmf_1": {0: (-0.045, 0.004, 0), 2: (0.071, 0.002, 0)},
    "FlufyfoxOstimDoublebjmmf_3": {0: (-0.059, 0.052, 0), 2: (0.019, -0.014, 0)},
    "BillyyExt_B_B_3pSquatServ_2": {0: (-0.004, 0.028, 0), 2: (-0.012, 0.053, 0)},
    # FFF. Entwined uses a -90 degree scene yaw, so corrections are local.
    "FlufyfoxOstim3girlssleep_1": {1: (0.010, 0.032, 0)},
    "BillyyExt_B_B_L3pOrgy2_2": {0: (0.011, 0.005, 0), 1: (-0.024, -0.005, 0)},
    "BillyyExt_B_B_L3pOrgy1_2": {1: (-0.011, -0.041, 0), 2: (0.045, -0.135, 0)},
    "_FJ-DragoHoldingFeet_S2": {1: (0, .042, 0)},
    "BillyyExt_B_B_FJ_3": {1: (0, -.13, .035)},
    "AnubsAdultFootjob_3": {1: (0, .075, 0)},
    "_HJ-DragoFeetonChestHandjob_S2": {1: (0, .085, .025)},
}


# Local rotation vectors in degrees, fitted once on the MR1/FR1 reference
# rigs. Each correction is constant over the full clip. Apply BEFORE solving
# the floor so kneeling height follows the new support points, with no lift
# applied to the reclining actors. Calves counter-rotate to keep foot pitch.
POSE_TRIMS = {
    "3PLyingTogetherIdleKissF1": {
        0: {"Neck0": (-2.39, 4.37, -.44)},
        1: {"Neck0": (-.53, 3.00, .98)},
    },
    "3PLyingHandholdingDoubleHJ_S2": {
        1: {"L_Forearm": (.55, 11.52, 7.57)},
        2: {"R_Forearm": (-.21, -9.13, 6.37)},
    },
    "3PMissionaryF1_S3": {
        0: {"R_Thigh": (0, 5.03, 13.81), "R_Calf": (3.32, 3.36, -13.92),
            "L_Thigh": (0, -4.63, 2.54), "L_Calf": (-3.11, -3.36, -2.64),
            "L_UpperArm": (2.24, -5.93, 2.67), "L_Forearm": (-1.68, -7.99, 8.60),
            "R_Forearm": (.17, -2.13, 7.71)},
        2: {"R_Forearm": (-.05, -6.15, -2.29)},
    },
    "3PProneSexF1GropingF2_S3": {
        0: {"R_Thigh": (0, .29, 3.23), "R_Calf": (.15, .16, -3.23),
            "L_Thigh": (0, .83, 1.82), "L_Calf": (.47, .73, -1.80),
            "R_Forearm": (-.41, 3.49, 3.30)},
    },
    "3PTripleKiss": {
        0: {"Neck0": (-.02, -.15, 17.68), "Head": (.06, .01, 4.81)},
        1: {"Neck0": (6.59, -2.53, .36), "Head": (12.19, 1.88, .91)},
        2: {"Neck0": (-6.29, 1.74, .82), "Head": (-11.39, -1.77, 1.46)},
    },
    # MMF. Balance the kneeling height against knee and foot support.
    "FlufyfoxOstimDoublebjmmf_1": {
        1: {"L_Thigh": (-0.11, -7.35, -15.15), "L_Calf": (0.44, -3.35, 19.00),
            "L_Foot": (0, -0.61, -1.18), "R_Thigh": (0.11, 7.34, -15.10),
            "R_Calf": (-0.49, 3.29, 19.00), "R_Foot": (0, 0.65, -1.26)},
    },
    "FlufyfoxOstimDoublebjmmf_3": {
        1: {"L_Thigh": (-0.05, -2.42, -5.24), "L_Calf": (-0.20, -2.79, 9.16),
            "L_Foot": (0, 0.24, 1.25), "R_Thigh": (0.05, 2.40, -5.19),
            "R_Calf": (0.21, 2.79, 9.13), "R_Foot": (0, -0.25, 1.29)},
    },
    "BillyyExt_B_B_3pSquatServ_2": {
        1: {"L_Thigh": (0.01, -5.98, -9.25), "L_Calf": (-1.36, -6.70, 14.53),
            "L_Foot": (0, 0.54, -1.70), "R_Thigh": (-0.03, 3.39, -10.75),
            "R_Calf": (1.02, 4.15, 16.48), "R_Foot": (0, -0.37, -1.89)},
    },
    # FFF. Allow for the different arm reach and head clearance on FR1.
    "FlufyfoxOstim3girlssleep_1": {
        0: {"L_UpperArm": (-0.87, 6.00, -7.73), "L_Forearm": (0.05, 8.73, 6.12)},
        1: {"L_UpperArm": (-0.55, 2.16, 0.28), "L_Forearm": (-0.02, 4.45, 6.52),
            "R_UpperArm": (0.47, -3.90, -0.96), "R_Forearm": (-0.10, -5.45, -5.87)},
        2: {"R_UpperArm": (0.55, -3.04, -7.78), "R_Forearm": (-0.04, -4.83, 2.52),
            "L_UpperArm": (0.38, -1.84, 2.29), "L_Forearm": (-0.26, -7.68, 16.00)},
    },
    "BillyyExt_B_B_L3pOrgy2_2": {
        1: {"L_UpperArm": (0.58, 11.65, 4.59), "L_Forearm": (0, -4.75, -11.11),
            "R_UpperArm": (0.33, -2.08, -7.90), "R_Forearm": (-0.01, -2.76, 2.51)},
        2: {"R_UpperArm": (0.65, -2.20, -2.96), "R_Forearm": (-0.04, -6.73, -4.31),
            "L_UpperArm": (-0.73, 5.64, 11.03), "L_Forearm": (-0.02, 8.12, -13.22),
            "L_Thigh": (0.61, -6.34, 6.85), "L_Calf": (0.88, 6.35, 7.51),
            "L_Foot": (0, -0.32, -5.87)},
    },
    "BillyyExt_B_B_L3pOrgy1_2": {
        0: {"L_Thigh": (-0.04, -0.43, 4.48), "L_Calf": (0.21, -0.73, 1.24),
            "L_Foot": (0, -0.15, 0.02), "R_Thigh": (0.09, 1.66, 0.52),
            "R_Calf": (0.57, 2.31, -0.53), "R_Foot": (0, -0.43, -0.15),
            "L_UpperArm": (-0.02, 0.55, -9.58), "L_Forearm": (-0.06, 1.73, -13.11),
            "R_UpperArm": (0.65, 5.01, -3.81), "R_Forearm": (0.03, -7.17, -9.56),
            "Neck0": (0.01, -0.17, -5.26), "Head": (0.01, 0, -0.13)},
        1: {"L_Thigh": (0.18, -3.67, 0.51), "L_Calf": (-0.05, 2.29, 6.02),
            "L_Foot": (0, -0.53, 0.31), "R_Thigh": (0.04, 4.33, -1.14),
            "R_Calf": (0.16, 1.36, 2.83), "R_Foot": (0, 0.29, 0.50)},
        2: {"Neck0": (-0.61, 3.08, 8.41), "Head": (-1.17, -0.31, -5.08),
            "L_Thigh": (-0.65, -6.71, 0.22), "L_Calf": (-0.01, -11.27, 1.14),
            "L_Foot": (0, 0.56, -0.26), "R_Thigh": (0.03, 8.85, 4.20),
            "R_Calf": (0.23, 1.34, -0.94), "R_Foot": (0, 0.41, 0.67)},
    },
}


CORRECTIONS.update(mff_alignment.OFFSETS)
POSE_TRIMS.update(mff_alignment.ROTATIONS)
POSE_TRIMS.update(foot_alignment.ROTATIONS)


def match_panim_precision(actors):
    """The Billyy and Anub MFF corrections were fitted on exported float32 keys."""
    quat = struct.Struct("<4f")
    vector = struct.Struct("<3f")
    for actor in actors:
        for track in actor["tracks"]:
            if track.get("rot") is not None:
                track["rot"] = [quat.unpack(quat.pack(*panim_normalize(q))) for q in track["rot"]]
            if track.get("trans") is not None:
                track["trans"] = [vector.unpack(vector.pack(*v)) for v in track["trans"]]


def trim_pose(actors, key):
    for i, edits in POSE_TRIMS.get(key, {}).items():
        tracks = {track["bone_hash"]: track for track in actors[i]["tracks"]}
        for bone, degrees in edits.items():
            track = tracks["SKEL_" + bone]
            change = hk.q_axis_angle(hk.v_norm(degrees), math.radians(math.hypot(*degrees)))
            track["rot"] = [hk.q_norm(hk.q_mul(q, change)) for q in track["rot"]]


def align(actors, poses, anchor, key, metadata):
    # Rotate the entire authored group as one. Its centre is the measured bed
    # centre in VISF, so absolute Skyrim room translations do not carry over.
    rotations = {row.get("offset", {}).get("r", 0) for row in metadata}
    if len(rotations) != 1:
        raise ValueError(f"{key} needs individual orientation mapping")
    yaw = math.radians(rotations.pop())
    c, s = math.cos(yaw), math.sin(yaw)
    offsets = []
    limits = [[], []]
    for i, (frames, meta) in enumerate(zip(poses, metadata)):
        adjustment = meta.get("hkxOffset", {})
        dx, dy, dz = CORRECTIONS.get(key, {}).get(i, (0., 0., 0.))
        dx -= adjustment.get("x", 0) * hk.SKYRIM_SCALE
        dy -= adjustment.get("y", 0) * hk.SKYRIM_SCALE
        samples = [(name.split("_")[-1], pos) for f in frames for name, (pos, _) in f.items()
                   if name.split("_")[-1] in RADII]
        floor = min(pos[2]-RADII[name] for name, pos in samples)
        if anchor == "couch":
            # FurnitureTarget measures from the floor with seat height relative
            # to a 46 cm cushion. A seated guest can have both feet on the lap.
            seat = min(f["SKEL_Pelvis"][0][2] for f in frames) - .105 - .46
            floor = min(floor, seat)
        offsets.append((dx, dy, hk.TARGET_FLOOR_Z - floor + dz))
        for name, (x, y, _) in samples:
            if anchor == "couch" and name != "Pelvis":
                continue
            limits[0].append(x+dx)
            limits[1].append(y+dy)
    cx, cy = [(max(axis)+min(axis))*.5 for axis in limits]
    for actor, (x, y, z) in zip(actors, offsets):
        actor["root_offset"] = ((x-cx)*c-(y-cy)*s, (y-cy)*c+(x-cx)*s, z)
        actor["root_yaw"] = yaw


def build(args):
    archive = {}
    packs = {name: PACKS[name] for name in args.packs} if args.packs else PACKS
    sources = {src for _, _, _, rows in packs.values() for src, _, _ in rows}
    for src in sorted(sources):
        pattern = SOURCES[src]
        candidates = sorted({p for folder in args.sources for p in folder.glob(pattern)})
        if len(candidates) != 1:
            raise ValueError(f"Expected one {pattern}, found {candidates}")
        archive[src] = read_selection(src, candidates[0], packs)
    sky = {s: hk.load_skyrim_skeleton(args.rigs / name)
           for s, name in zip("mf", ["skeleton.hkx", "skeleton_female.hkx"])}
    binds = {s: json.loads((HERE / "rigs" / f"target_{s}r1_bind.json").read_text()) for s in "mf"}
    for pack, (name, anchor, roles, rows) in packs.items():
        folder = args.out / pack
        stages = []
        for index, (src, key, label) in enumerate(rows, 1):
            scene, clips = archive[src][key.lower()]
            if key in foot_alignment.ROOTS:
                digest = hashlib.sha256(b"".join(clips)).hexdigest()
                if digest != foot_alignment.SOURCE_SHA256[key]:
                    raise ValueError(f"{key} source changed. Check the reference alignment.")
            order = [0, 2, 1] if roles == "mmf" else range(len(roles))
            results = [hk.retarget_hkx_to_actor_clip(clips[i], sky[roles[i]], binds[roles[i]],
                                                     int(roles[i] == "f")) for i in order]
            fps, count = results[0]["fps"], results[0]["frame_count"]
            if count < 3 or any(r["frame_count"] != count or abs(r["fps"] - fps) > 0.01 for r in results):
                raise ValueError(f"Unsynchronized tracks in {key}: {[(r['fps'],r['frame_count']) for r in results]}")
            actors = [r["actor"] for r in results]
            if anchor == "trio_mff" and src in ("billy", "anub"):
                # Compute duration from the same rate stored in the original PANM header.
                fps, = struct.unpack("<f", struct.pack("<f", fps))
                match_panim_precision(actors)
            trim_pose(actors, key)
            if key in foot_alignment.ROOTS:
                # Roots are already fitted to the scene, including the table height.
                for actor, root in zip(actors, foot_alignment.ROOTS[key], strict=True):
                    actor["root_offset"] = root
                    actor["root_yaw"] = 0.0
            else:
                poses = [[hk.eval_target_fk_frame(a, binds[roles[i]], frame) for frame in range(count)]
                         for i, a in zip(order, actors)]
                align(actors, poses, anchor, key, [scene["actors"][i] for i in order])
            sid = f"{index:02d}_" + re.sub("[^a-z]+", "_", label.lower())
            stage = dict(id=sid, label=label, file=sid + ".panim", loop=True, strip="full",
                         default_speed=1.0, contact_mode="none", oral_role="none",
                         oral_mouth_open=0.0, baked_alignment=True, source=key)
            # Keep the end key for VISF interpolation over (count - 1) / fps.
            hk.write_panim(folder / stage["file"], fps, count, True, actors)
            stages.append(stage)
            print(pack, key, count, round(fps, 2), "frames/sec", flush=True)
        meta = dict(id=pack, name=name, version=1, anchor_type=anchor, stages=stages)
        (folder / "pack.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sources", type=Path, nargs="+", required=True)
    parser.add_argument("--rigs", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--packs", nargs="+", choices=sorted(PACKS), help="Build only these packs and load only their source archives")
    build(parser.parse_args())

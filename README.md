# VISF — VI Sex Framework (WIP)

> **Work In Progress (WIP):** VISF is under active development. The current release supports **BOTH playable protagonists (Jason & Lucia — including Jason ↔ Lucia mutual intimacy & Character-Swapped Mandy & Vicki)**, the **Native Jack of Hearts Strip Club Job** (clock-in, solid stage unlock, real brass pole snapping with 9 grounded pole moves, off-stage tipping patrons, and fade-to-black 2F VIP booth private dances + VISF happy endings), **Club & Street Flirting ("Rizz")** with native rejection odds, **Real Crib Furniture** across **15 safehouses** (beds, couches, chairs, tables, and kitchen counters), **Public & Alley Walls** anywhere in Leonida, **Parked Car Sex & Open Pickup Truck Beds**, **Pester** (**50 women** for Jason, the same women plus **12 men** for Lucia), **Fappages** (10 female escorts for Jason / 10 male escorts for Lucia), **Contacts & WhatUp!** (Mandy & Lucia for Jason / 6 story males for Lucia), and **196 pair and trio animations across 25 drop-in `.panim` packs**. **More partners, story hooks, animation packs, and customization options will be added in future updates.**
>
> **Compatibility Warning:** While VISF is in WIP, running it alongside other mods may potentially cause bugs or conflicts. If you run into unexpected behavior, test VISF standalone or disable other mods in **Pause Menu → Mod Settings**.

> [!IMPORTANT]
> **No Support for Third-Party Mods or Other Frameworks:** We do **not** provide support or compatibility for other mods or other people's frameworks/loaders. Do **not** ask or open issues requesting support for external mods or frameworks — it will not happen.

**VISF (VI Sex Framework)** is a native pair and trio animation framework for an Xbox title running on **[LarpCity (LARP)](https://github.com/larpcity/larp/releases)** and **[VODKA](https://github.com/skuza-oss/vodka/releases)** — built with 100% native engine integration (zero savegame mutation, zero external overlays, full keyboard, mouse, and controller support).

---

## Current Features (v0.1.31-wip)

The full collection now has **196 positions across 25 packs**. All 180 previous positions are included alongside **16 new positions** in three Foot Play packs.

- **Balance** adds 14 positions for Jason and one woman, from **Raised Leg** through **Shoulder Rest**. Use Quick Start on level ground or use a bed.
- **Table** adds **Table Edge** for the same pair. Use a supported table or kitchen counter.
- **Together** adds **Kneeling Kiss** for Lucia and one invited female guest.

During a compatible scene, use **Next Pack** (**LB + X**) to reach the pack. Hold **LB** and press **D-pad Right** or **D-pad Left** to move between positions. The new packs are included in the main download.

- Jason has **18 new positions** with two female guests. Select **Trio** to cycle through all **23 positions** in one list, starting with **Reverse Seat**.
- Use **Next Stage** or **Previous Stage** to move through the list in either direction. On a controller, hold **LB** and press **D-pad Right** or **D-pad Left**. The list wraps at both ends.

- **Lucia** can receive offers from men on foot in clubs or on the street. Negotiate a rate or wave them off. No car or dancing is required.
- **Jason** can be approached by women in clubs. Both opening lines get a 15 percentage point bonus when she starts the conversation. Follow-up replies use the usual interest system.
- **Ambient NPC Propositions** starts off. Enable it under **Pause → Mod Settings → Intimacy** in free roam. The feature skips mission and script-owned NPCs and stays inactive if the game layout or mission state cannot be verified.
- Pedestrians use short movement commands. Declining an offer, cancelling, or turning off the setting lets those commands expire without assigning the pedestrian a taxi role or changing their group.

Thanks to [mxft](https://github.com/mxft) for [#124](https://github.com/fxceless/bbc-mods/pull/124).

- With two male guests, Lucia now adjusts her reach to each guest in **Kneeling Together**, **Kneeling Turn**, and **Low Squat**. The adjustment follows the guest when the two switch sides.
- With two female guests, **Entwined**, **Three Together**, and **Close Embrace** have revised hand placement, head spacing, and floor contact.

**Multiple guests** — Invite two compatible contacts across phone apps. Use **Spend Time** or **Quick Start** (**F8** or **LB + D-pad Up** by default) to choose **Pair**, **Trio**, or **Cancel**. You can start on clear ground or at a bed.

**Movable cameras** — During a scene, tap **LB + RB** or **F6** to cycle to either POV or Cinematic Close-Up. Release the bumpers, then look around with the **right stick** and zoom with **LT / RT**. On PC, use the mouse and scroll wheel.

**Free Scene Movement** is off by default. Enable it under **Pause → Mod Settings → Intimacy** to move the whole scene through walls, furniture and floors. With **Whole Scene** selected, press **RB + left stick click** or **Numpad 5** to reset.

[See all changes in this update](CHANGELOG.md)

**Partner prompts** — Turn off **Jason & Lucia Prompts** in **Pause → Mod Settings → Intimacy** to hide **Spend Time** and partner prompts at furniture, by walls, and inside or near parked cars. The switch defaults to on. You can still send an invited partner home, use manual shortcuts and interact with other contacts.

- **NEW — Dedicated SFM First-Person POV Pack (`sfm_pov_pack`, 7 Positions) & Whole-Pack Skipping Hotkeys:**
  - Adds a standalone **7-stage First-Person POV pack** (*SFM Doggy POV, Kneeling Blowjob POV, Mating Press POV, Cowgirl Ride POV, Reverse Cowgirl POV, Prone Bone POV, Standing Rear POV*) alongside all **14 existing 3rd-person packs** (untouched).
  - **Scoped Auto-POV Camera:** Entering `sfm_pov_pack` saves your current 3rd-person camera mode, activates pose-aware **SFM First-Person POV** + automatic upper-body & chest-hair hiding (`BODYUPPERS` + chest/body hair hidden cleanly with zero obstruction), stays active while swiping through all 7 POV stages, and immediately restores your 3rd-person camera and upper body upon leaving the pack or exiting the scene.
  - **Instant Whole-Pack Skipping:** Jump whole packs anytime mid-scene with **`\` / `Insert`** (Next Pack) & **`Delete`** (Previous Pack) on keyboard, or **`LB + X` / `L1 + Square`** (Next Pack) & **`LB + A` / `L1 + Cross`** (Previous Pack) on controller (all customizable via `intimacy-keys.ini` & Pause Menu → Mod Settings).

- **Lucia Reversed Escort / Stripper Incall App & Apartment Client Shows (Lucia, Mandy & Vicki):**
  - **Reversed Fappages Listing & Client Requests:** Play as Lucia (or Character-Swapped Mandy/Vicki) and open **Fappages** to manage your own live incall listing (**Row 0:** Standard `$250–$450`, VIP High-Roller `$400–$750`, or Paused) and accept any of **9 paying male clients** via reversed **WhatUp!** chat (with ambient incoming client phone alerts; switch back to legacy `Hire Male Escorts` anytime under **Pause Menu → Mod Settings → Intimacy → Lucia Fappages Mode**).
  - **Apartment Pole Shows + Live 3D Cash Tips:** Approach your Crosstown apartment stripper pole with a paying client (`[Y / E] Dance on Pole for Client`) — he plays `makeitrain`, tosses live 3D `anm_paper` flying dollar bills, tips real Wallet cash (`+$25–$75`), and pays his full booking rate on completion (`>= 8s`).
  - **Private Floor / Twerk & Strip Shows (Works Without a Pole in Any Safehouse):** Press **`[Y / E] Entertain <Name> (Dance / VIP)`** (or **`T`** / **`LB + D-Pad Down`**) in any apartment or house to perform a private twerk & strip show for live 3D cash tips and full payout — no stripper pole required.
  - **Apartment Couch / Chair Lap Dances & Full VIP Upsell:** Use any safehouse couch or chair with a paying client to launch a native paired `1m_1f` **Private Lap Dance** (`[Y / E]` Next Move, `[X / G]` VIP Happy Ending `+$250` / Strip, `[B]` Finish & Collect Cash) or jump straight into a **Full VIP VISF Session** for real persisted Wallet cash (zero deduction on **Send Home**).
- **DualSense Support, Thrust-Impact Haptics & 4-Level Controller Rumble:** Native DualSense input/adaptive triggers/haptics and 4-level Controller Rumble (`Off / Low / Medium / High`) across Xbox & PlayStation controllers.

- **Native Jack of Hearts Strip Club Job (Lucia, Mandy & Vicki):**
  - **Clock-In & Outfit Choice:** Walk inside **Jack of Hearts** as Lucia (including Character-Swapped Mandy & Vicki) to clock in via a native 3-choice modal (**Put on Work Outfit** / **Keep Current Outfit** / **Not Now**), automatically clearing ambient stage pole dancers for your shift and restoring your original outfit cleanly on clock-out.
  - **Solid Standable & Jumpable Stage + Real Brass Pole Snapping:** Unlocks the main Jack of Hearts stage as a solid standable/jumpable surface (`ProcessPedBlockingVolumePushOut`, `IsJumpOrClimbBlocked`, `IsPosInRestrictedClimbZone`, and `VolumeLock` stage jump/climb bits), probes and caches the real physical brass pole cylinders (`<= 0.060 m` radius) and stage deck height, selects an open-deck approach yaw from any starting angle, and runs **9 grounded native flat-stage pole loops** (`[Y / E]` Dance / Next Move, `[X / G]` Strip Top → Strip Naked → Restore, `[B]` Stop) with zero floating or floor clipping.
  - **Off-Stage Patrons & Native 3D Cash Tips:** Nearby male patrons gather around the stage perimeter (staying off the stage deck), cheer, toss native 3D `anm_paper` flying dollar bills, and credit real persisted cash tips straight into Lucia's wallet.
  - **Private Dances & VISF Happy Endings (2F VIP Booths):** Offer a **Private Dance** to any patron on shift for an immersive fade-to-black teleport to a real Jack of Hearts 2F VIP booth with seated patron, native lap-dance loop, optional **Happy Ending** upsell jumping straight into a full VISF paired scene, and a clean **`Leave Private Booth`** fade-back return to where you were last standing.

- **Car Sex Refinements (Front Seat, Backseat & Car Hood):**
  - Fixed **Car Hood** alignment so Lucia positions cleanly on top of the vehicle hood, and re-calibrated seated driver placement and per-vehicle roof/windshield/backseat clearance so heads and limbs stay cleanly inside smaller cabins and backseats.

- **Jason ↔ Lucia Mutual Intimacy (Direct In-Person + WhatUp! Contact):**
  - Walk up to live **Lucia** (as Jason) or **Jason** (as Lucia) anywhere in free-roam — inside safehouses, at furniture, or near parked cars/walls — for immediate native **`Use <Furniture/Car/Wall> with Lucia/Jason`** and **`Spend Time With Lucia/Jason`** prompts.
  - Also adds **Lucia** to Jason's native **Contacts** & **WhatUp!** apps with anti-clone live protagonist adoption and `APPLY_OUTFIT` anti-redress protection so NPC Lucia/Jason stay cleanly stripped with zero flashing clothes and restore their exact original outfit on exit.

- **Club & Street Flirting ("Rizz") with Native Rejection Odds & Outdoor Dismissal (Free-Roam as Jason):**
  - Approach any adult female NPC inside Vice City clubs or out on the streets for a native **`Flirt`** prompt (`[Y / E]`), opening a native 3-choice modal (**Smooth Talk** / **Ask Her Back to Your Place** / **Never Mind**) with native ambient speech lines and realistic acceptance/rejection odds (higher in clubs than on the street).
  - Accepted NPCs join your native `CPedGroup`, auto-match exact skin-tone nipples, areolas, and whitelisted `fr1` genitals via a 613-entry female head skin-tone table, work with all crib furniture, walls, cars, and pickup truck beds, and can be dismissed anywhere (indoors or outdoors) via native **`Send <Name> Home`**.

- **Lucia Street Escort, Stripper Pole Dancing & Street Twerk (Lucia, Mandy & Vicki):**
  - **Native Stripper Pole Dancing:** Walk up to real stripper poles (including Jack of Hearts stage poles on shift and Lucia's apartment pole) for native `CUiPrompt` controls (`[Y / E]` Dance / Next Move, `[X / G]` Strip Top / Strip Naked / Restore, `[B]` Stop) with VI CBBE & jiggle physics.
  - **Street Twerk & Paid Client Pickups (Works on ANY Outdoor Street in Leonida):** Stand **on foot outdoors** as Lucia (or Character-Swapped Mandy/Vicki) with **no active companion** and nearby road traffic or a parked car (`~10–48 m`), then press **`T`** on keyboard *(release `Shift` / `Ctrl` / `Alt`)* or **`LB + D-Pad Down`** on controller *(if also running **VI OBody**, rebind OBody in Mod Settings since it defaults to `LB + D-Pad Down`)*. Note: this is separate from the **Lucia Emotes** wheel (`EMOTES` tab plays solo emotes only — use **`T`** / **`LB + D-Pad Down`** to solicit paid street clients).
  - **Client Flow & Controls:** While twerking, use **`[Y / E]`** *Next Twerk Style*, **`[X / G]`** *Strip Top / Naked / Restore*, or **`[B]`** *Stop Twerking*. When a male driver spots you, he pulls over, gets out, and walks up — press **`[Y / E]`** to negotiate (**`$200`** Keep Outfit / **`$350`** Nude via the game's native choice modal) or **`[X / G]`** to wave him off, then **`[Y / E]`** to board the passenger seat as he drives to a secluded spot (or press **`[X / G]`** *Tell Client to Park Here* anytime).
  - **Secluded-Spot Car, Hood, Wall & Street Sessions + Real Payout:** Once parked at the secluded spot, start inside the car (**`[X / G]`** Front Seat, **`[B]`** Backseat / Truck Bed) **or** step out of the car so he follows you on foot (`CPedGroup`) for paid **Car Hood / Trunk / Truck Bed / Side**, **Wall**, or open **Street** scenes (`[Y / E]`), crediting real persisted cash (`+$200` / `+$350`) on completion.

- **Playable Lucia Protagonist Support (Including Character-Swapped Mandy & Vicki):**
  - Full playable **Lucia** support with automatic protagonist switching: when playing as Lucia, **Contacts & WhatUp!** unlocks 6 story male contacts (*Dre'Quan, Boobie Ike, Brian Heder, Raul Bautista, Cal Hampton, Real Dimez*), **Fappages** switches to the 10-man Men's Edition, and **Pester** switches to the 12-man roster (with `CONTACT_LUCIA` on the Match screen).
  - Skin-tone-matched `mr1` male NPC genitals (Caucasian, Deep Brown/Black, Olive/Latino, Fair/Asian) with 6-bone erection posing, 42-slot full strip, male-to-female cunnilingus/facesitting/69 oral tracking, **5 Lucia packs (46 positions)**, all **15 safehouses** + multi-floor arrival, true native `REL_PLAYER_ALLY` + `CPedGroup` companion AI, and automatic Character-Swapped **Mandy** (`0x1EE1_EFB2` / `0x768F_20FB`) & **Vicki** (`0x0D0F_4C0D` / stage chest) anatomy detection.

- **Customizable KB+M & Controller Keybinds (`intimacy-keys.ini`):**
  - Full live hot-reloading keybinds (~1.5s) editable in **`intimacy-keys.ini`**, inside **Pause Menu → Mod Settings → Intimacy** (organized into **`INTIMACY`**, **`CONTROLLER KEYBINDS`**, and **`KEYBOARD & MOUSE KEYBINDS`** sections), or via **BBC Mod Manager v0.3.20+** (live key/combo/mouse/wheel/controller capture + 1-click presets: `Default`, `TKL / 60%`, `VODKA-Safe`, `VODKA + TKL`, and standard/swapped controller modifiers).
  - Supports single keys, 2-input KB+M combos (`Ctrl+E`, `Alt+WheelUp`), mouse buttons (`LMB`/`RMB`/`MMB`/`Mouse4`/`Mouse5`), scroll wheel (`WheelUp`/`WheelDown`), optional `kb_move_mod` hold-to-move/rotate, and arbitrary 2-button controller combos (`LB+Y`, `LT+X`, `L3+Y`, plus PlayStation aliases).
  - **Device-Aware Native `CUiPrompt` Keycap Icons & Flag 13 Coexistence:** Reads your active `bindings.ini` (VODKA) / `controls.ini` (LARP) so crib prompts render real native keycap icons (`(Ctrl) (E)`, `(Ctrl) (R)`, `(F)`, `(Space)`) with zero fake bracket text, live-switching between KB+M keycaps and controller icons as you switch devices, plus native in-scene gameplay control lock (`CControlMgr::UpdateIdleCheck`).

- **Native Paired Animation Engine (`mods/intimacy`):**
  - Live runtime skeleton pose driver (`crSkeleton::PoseAndUpdateFused`), smooth cross-fade stage transitions, playback speed control, and live actor alignment nudging.
  - Real-time 3D spring-damper **breast & booty jiggle physics** (`SEC_L/R_Full_Breast`, `MH_L/R_Butt`, `BM_pelvisRear`) and **male genital rig posing** (`MH_C_PenisBase..Tip`).
  - Dynamic **FaceEngine facial expressions** (eye-gaze, eyelids, mouth/jaw, oral mouth-lock) and **native in-game VOFX voice audio**.
  - **Scene Orbit & POV Camera** (`Game`, `Free Orbit`, `Jason POV`, `Partner POV`, `Cinematic Close-Up`) with non-invasive raw mouse sharing (compatible with both LARP and VODKA's aiming thread).
  - **Whole-Scene Positioning & Clean HUD:** Move, lift, and rotate both actors together cleanly out of furniture/walls on controller (`RB` + sticks/D-Pad) or keyboard (`Numpad`), automatic `WorldProbe` floor/wall boundary clearance & lying-stage floor lift, stabilized SMH/SecMo hair physics, plus a **Scene Status Notifications** toggle in **Mod Settings → Intimacy** for a clean HUD.
  - **Atomic outfit stripping & restoration** — strips actors cleanly for scenes and restores every worn piece atomically on exit.
  - **Multiple guests**
    - Invite a contact through Fappages, then call someone on Pester. The first guest stays when the second arrives.
    - With two compatible guests nearby, choose **Spend Time** or press **F8** for **Pair**, **Trio**, or **Cancel**. Use clear, level ground indoors or outside. Beds also work.
    - **Pair** cycles through compatible two-person scenes. **Trio** uses only three-person scenes for the selected group.
  - **25 Included Drop-In `.panim` Animation Packs (196 Positions)**
    - `foot_balance` — 14 positions
    - `foot_edge` — 1 position
    - `foot_tandem` — 1 position
    - `foot_furniture` — 1 position
    - `foot_pleasure` — 3 positions
    - `foot_worship` — 3 positions
    - `pair_ff` — 2 positions
    - `threesome_fff` — 3 positions
    - `threesome_mff` — 23 positions
    - `threesome_mmf` — 3 positions
    - `sfm_pov_pack` — 7 dedicated First-Person SFM POV positions (Doggy POV, Kneeling Blowjob POV, Mating Press POV, Cowgirl Ride POV, Reverse Cowgirl POV, Prone Bone POV, Standing Rear POV) with automatic scoped SFM POV camera & upper-body/chest-hair hiding
    - `lucia_pleasure_bed` — 14 female-pleasure bed positions (Kiss & Breast Caress, Clit/Nipple Foreplay, Fingering, Cunnilingus, Facesitting, Cowgirl, Missionary, Spooning, Carry)
    - `lucia_femdom_riding` — 12 femdom & riding bed positions (Facesitting series, Dominant 69, Femdom Cowgirl, Reverse Cowgirl, Amazon)
    - `lucia_furniture_pleasure` — 8 couch & chair pleasure positions (Couch Cunnilingus, Femdom Riding, Reverse Cowgirl, Chair Lap Riding)
    - `lucia_table_pleasure` — 6 table & counter pleasure positions (Table Cunnilingus, Tabletop Riding & Penetration)
    - `lucia_wall_pleasure` — 6 wall pleasure positions (Pinned Carry, Wall Cunnilingus, Wall Penetration)
    - `mandy_bedroom_core` — 11 positions (Standing Kiss & Foreplay, Kneeling Oral, Missionary Slow/Fast, Mating Press, Cowgirl, Reverse Cowgirl, Doggystyle Slow/Fast, Spooning, Standing Face-to-Face)
    - `billyy_extended` — 8 extended positions (Lotus, Side-by-Side, Prone, Standing From Behind, 69, Laying Oral, Cunnilingus, Amazon)
    - `crib_bed_extra` — 10 bed & pickup truck bed positions (Bed Edge Foreplay/Oral/Penetration, Cunnilingus, 69, Titjob, Missionary, Bedtime Mating)
    - `crib_couch` — 10 couch & sofa positions (Sofa Oral, Cowgirl Slow/Fast, Reverse Cowgirl, Leg-Up Ride, Couch From Behind, Sitting, Sideways, Lap Ride)
    - `crib_chair` — 10 chair positions (Seated Oral, Deepthroat, Kneeling Blowjob, Cowgirl, Lean Back, Squatting Ride, Reverse Cowgirl, Bent Over, Missionary, Lap Cowgirl)
    - `crib_table` — 12 table, counter, car hood & trunk positions (Table Edge Oral/Deepthroat, Bent Over, From Behind, Missionary, Leg Up, Leaning Back, Wheelbarrow, Counter Sex, Tabletop Missionary)
    - `public_wall` — 12 public/alley wall & car side positions (Wall Kneeling Oral, Deepthroat, From Behind, Bent Over, Pinned & Lifted, Carrying Leg Up, Standing Leg Up, Kneeling Behind, Face-to-Face, Pressed From Behind, Seduction)
    - `car_front` — 8 seated front-seat cabin positions (Kneeling Oral, Leaning Oral, Handjob & Lick, Seated Ride, Lap Ride, Cowgirl, Lean Back Ride, Reverse CG)
    - `car_rear` — 8 seated backseat bench positions (Oral, Kneeling Oral, Cowgirl, Low Lap Ride, Lean Back Ride, Sitting Close, Sideways, Bench Ride)
- **Real Crib Furniture, Public Walls & Parked Car Sex (All Following Companions):**
  - **Crib Furniture:** Walk up to real beds, couches, chairs, tables, or kitchen counters inside safehouses with any following companion (Mandy, Fappages escorts, or Pester dates) to get native **`Use Bed / Couch / Chair / Table / Counter with <Name>`** prompts (`[Y / E]`), validated via `CObjectPool` + `CBuildingPool` + `WorldProbe`.
  - **Public & Alley Walls:** Press up against any real vertical wall anywhere in Leonida with a following companion for **`Use Wall with <Name>`** (`[Y / E]`).
  - **Parked Car Sex & Open Pickup Truck Beds:** Stop completely in any parked car with your companion for **`[X / G]` Use Front Seat** and **`[B]` Use Backseat** (sedans/SUVs/vans) or **`[B]` Use Truck Bed** (open-bed pickup trucks, using full Bed poses right on top of the truck bed) — keeping **`[Y]`** 100% free to enter/exit vehicles. On foot beside a parked vehicle, press **`[X / G]`** for **`Use Car Hood`**, **`Use Car Trunk`**, **`Use Truck Bed`**, or **`Use Car Side`**.
- **Pester — native in-game Dating App / Tinder Parody (Free-Roam as Jason):**
  - Injects a native **`Pester`** app tile (with custom glossy coral/pink Tinder-flame icon) & home screen banner onto Jason's smartphone alongside **Fappages** and **WhatUp!**, using the game's actual `app_dating` (`UiDatingApp`) DataModel and screens.
  - Swipe through **50 curated unique Vice City women** (17 Gym & Workout + 3 Ocean Beach bikini + **14 Day Release** `bil_fun` + **16 Vice City Club & Nightlife** women, zero duplicates with Fappages) with custom photorealistic `512×1024` Vice City profile photos, bios, and real Vice City pickup locations (*Ajax Gym, Venus Fitness, Zenith Gym, Dynamix Fitness, Ocean Beach, Jack of Hearts, Delights, Vice City nightlife spots*).
  - **Dislike** loops seamlessly through all 50 profiles without ever removing anyone (0% rejections on Pester); **Like** opens the game's native **"IT'S A MATCH!"** screen (`SCRN_App_Dating_Match`) with Jason's avatar alongside her photo and a native **`Message <Name> on WhatUp!`** prompt.
  - **Free (`$0`) WhatUp! meetup handoff** dispatches her real in-game 3D ped (`model_key` + gym/beach `outfit_id`) to meet at her Vice City gym/beach or walk right up to Jason's crib, complete with skin-tone-matched nipples, areolas, and whitelisted `FEM_GENITALS`.
- **Fappages — Native Smartphone Backpages Parody App (Free-Roam as Jason):**
  - Injects a native **`Fappages`** app tile (with custom neon magenta/violet `"FP"` + heart icon) & banner onto Jason's smartphone home screen with full keyboard, mouse, and controller support.
  - Browse **10 Vice City escorts** (*Pricilla Pace, MonaLi$a, Vicki, Lexi, Zaria, Vanessa, Jada, Malena, Nicole, Serena*) with native in-game portraits, classifieds listings, and a native **`Text <Name> to Book ($...)`** prompt that opens a real **WhatUp!** booking chat.
  - Escorts walk up to Jason's crib (or meet at their club for pickup), feature skin-tone-matched nipples, areolas, and female genitals, and deduct their listed rate from Jason's real cash wallet when sent home.
- **Mandy — *Pipework* (`COM_KBOS_NEIGHB`) Mission Hook:**
  - Offers a native in-game choice modal to stay with Mandy after fixing her sink instead of Jason rejecting her, then hands control back cleanly to the mission when finished.
- **Mandy — Native Smartphone Contacts & WhatUp! Bootycall (Post-Pipework Free-Roam):**
  - Automatically unlocks after completing *Pipework* (`COM_KBOS_NEIGHB`) while playing as Jason (stays hidden on pre-Pipework saves).
  - Injects **Mandy** natively into Jason's **Contacts** and **WhatUp!** apps with stock `CONTACT_MANDY` avatar, native typing indicator, reply, and `Text_Alert` chime.
  - **Mode A (Away From Home):** Spawns Mandy outside her Key Lento house with a GPS route; drive over to pick her up — she joins Jason's native `CPedGroup` companion AI, boards and rides in vehicles naturally, and follows you home.
  - **Mode B (At Jason's Crib):** Mandy walks right up the stairs to your deck/house in ~5 seconds via native navmesh.
  - **Native Safehouse Prompts:** On foot at any safehouse near Mandy (or any Pester / Fappages companion), press the displayed native prompt key/button (e.g. **`F` / `E` / `Y`** for *Spend Time With <Name>*, **`B` / `MOUSE3` / `X`** for *Send <Name> Home* — respects any custom `controls.ini`, Xbox, or DualSense layout automatically). Prompts hide inside vehicles so `F`/`Y` exits cars cleanly.

---

## Strangers on Jason’s phone

Strangers is included in the normal mod DLL for stock VODKA and LARP. It needs no separate setup or texture patch. In **Mod Settings → Intimacy**, turn on **Intimacy Framework** and **Strangers (Jason's Phone)**. Strangers is off by default. Leave **Club & Street Flirting (Jason)** on to meet new contacts.

After a successful flirt, open Strangers on Jason's phone. Like a card to message the contact through WhatUp! and invite her back in her saved outfit. Press **Y** or **Delete** twice on a card to remove it. Restart to reuse a deleted slot.

Up to 31 contacts and their portraits stay in the local `strangers` folder beside the runner. A portrait uses one frame from the focused game window only. If Windows blocks capture or the game loses focus, the contact stays saved without a new photo.

## One-Time Texture Patches (1-Click — Zero Game Files Redistributed)

Both texture patches modify **only** specific unused/target chunks inside your own local the Xbox title files, automatically save a `.bbc-orig` backup, and can be restored to 100% stock in 1 click at any time.

### 1. Pester & Fappages UI Art Patch (50 AI Profile Portraits + Custom Phone App Icons)
- stock game `data\ttdb\ui\ttdb_ui.ttpf` does not ship Pester's 50 custom AI profile portraits or the custom circular Pester (flame) and Fappages (`"FP"`) home screen icons.
- Run **`Pester-UI-Patcher.exe`** (`v0.2.0` from **[Releases](../../releases)**) — **or** inside **[BBC Mod Manager](https://github.com/fxceless/bbc-mods/releases)** (`v0.3.42+`), open **Mods → VISF (VI Sex Framework — WIP)** and click **Apply Pester & Fappages UI Art Patch**:
  1. Close the Xbox title / VODKA / LARP first.
  2. Click **Apply** (takes ~0.5 seconds; upgrades cleanly from stock or v1 22-slot installs).
  3. Backs up your original file to `data\ttdb\ui\ttdb_ui.ttpf.bbc-orig`, patches **only** 52 unused slots (50 unused collectible card-back slots + `APP_ICON_CRYPTO` + `APP_ICON_GROUP_MESSENGER`), and verifies the patched output. Click **Restore** anytime to go back to 100% stock.
- *Without this patch, Pester and Fappages still function without crashing, but show stock placeholder card-backs and unused stock app icons.*

### 2. Mandy Complete Body Setup (Areolas + Nipples + Skin-Tone-Matched Vagina — Required for BOTH VISF & VICBBE)
1. **Skin-Tone-Matched Vagina & Nipples (Automatic in BOTH VISF & VICBBE — No Extra Step Required):**
   - Both **VISF** and **VICBBE** standalone automatically stream, whitelist, and equip Mandy's exact **skin-tone-matched `fr1` vagina (`0x1EE1_EFB2`, lower diffuse `0x02c1b0930d8c1f3f`, byte-for-byte match to Mandy's `bodylowers`)** and **Mandy-tone nipples (`0x768F_20FB`)** at runtime.
2. **Matching Rosy-Tan Chest Areolas (1-Click Patcher — Required Once for BOTH VISF & VICBBE):**
   - stock game ships Mandy's chest diffuse texture (`#988` inside `data\ttdb\peds\ttdb_peds_1_3.ttpf`) with smooth, unpainted skin over the chest area.
   - Run **`Mandy-Areola-Patcher.exe`** (from **[Releases](../../releases)**) — **or** click **Apply Mandy Areola Patch** on the VISF tab inside **BBC Mod Manager** (backs up `ttdb_peds_1_3.ttpf.bbc-orig`, takes ~2 seconds, 1-click Restore anytime). Apply it once and **both** VISF and **[VICBBE](https://github.com/fxceless/VICBBE)** automatically use it.

---

## Installation

### Option 1: Via BBC Mod Manager (Recommended)

1. Download **`BBC-Mod-Manager.exe`** (`v0.3.16+`) from **[fxceless/bbc-mods Releases](https://github.com/fxceless/bbc-mods/releases)**.
2. In Step 1, pick **VODKA** or **LARP** (BBC Mod Manager auto-detects both and lets you switch in 1 click) and click **Install** — this installs the universal DLL loader, VISF, and all 22 animation packs into the exact layout for VODKA or LARP automatically.
3. Open the **Mods** tab → **VISF (VI Sex Framework — WIP)** → turn on **Intimacy Framework**, then click **Apply Pester & Fappages UI Art Patch** and **Apply Mandy Areola Patch** right on the same tab (auto-detects your the Xbox title folder from `launcher-config.json` on VODKA or `game-dir.txt` on LARP).
4. Click **Play** (or **Open VODKA** on VODKA to launch `vodka-launcher.exe`).

### Option 2: Standalone Manual Install (VISF Only — Zero Other Mods)

1. Download **`VISF-v0.1.31-wip.zip`** from **[VISF Releases](../../releases)**. The ZIP includes everything needed for Strangers.
2. Extract **`VISF-v0.1.31-wip.zip`** into your compatibility layer folder:
   - **VODKA (flat layout):** place `xinput1_4.dll` and `bbc_mods.dll` next to `vodka.exe` in your VODKA root folder, and keep `mods\intimacy\packs\...` in the VODKA root folder (or use **BBC Mod Manager** to install automatically).
   - **LARP:** extract directly into your LARP root folder (`bin\xinput1_4.dll`, `bin\bbc_mods.dll`, `mods\intimacy\packs\...` — never replaces `bin\larp.exe`).
3. Optional for other features — download and run **`Pester-UI-Patcher.exe`** for Pester portraits and Pester & Fappages icons, or **`Mandy-Areola-Patcher.exe`** for Mandy's skin texture.
4. Launch the Xbox title, open **Pause Menu → Mod Settings → Intimacy**, and toggle **Intimacy Framework** ON (or set `intimacy.enabled=1` in `mods.ini`).

### Option 3: PengVIn (Native Linux — WIP, Untested In-Game)

VISF also builds as a native Linux mod for **[PengVIn](https://git.gtahub.st/Panzanella/PengVIn)** (Native Mod ABI 1.4+, game build 1.0.2.1). No Wine or Proton is needed. On Linux it is the **BBC Mods core** (`bbc-mods/libbbc_mods.so`), so the PengVIn builds of VI-Body, Lucia Emotes, Car Wardrobe and Salon Plus find it and show their switches in the same Mod Settings screen.

1. Build: from Windows, `.\VISF-packager-linux.ps1 -Label <name>` (through WSL Ubuntu), or on Linux `sh pengvin/package.sh /path/to/your/PengVIn/mods`. Either gives `bbc-mods/{mod.toml, libbbc_mods.so, packs/}`.
2. Put `bbc-mods/` in your PengVIn mods folder (`[title] mods = ...` in `~/.config/PengVIn/config.toml`), replacing any other `bbc-mods/` core, and delete an old `visf/` folder. Enable **BBC Mods (VISF)** in the PengVIn launcher.
3. In game, turn on **Intimacy Framework** in **Pause → Mod Settings → Intimacy** or **Settings → PengVIn → Mods**.

Full details, file locations and known gaps: **[pengvin/README.md](pengvin/README.md)**.

---

## In-Game Controls (Fully Customizable via `intimacy-keys.ini`, Pause Menu & BBC Mod Manager)

| Action | Keyboard | Controller |
| --- | --- | --- |
| Jack of Hearts Strip Club Shift (Clock In / Stage Pole / Private Dance / VIP Booth) | Native `CUiPrompt` (`E` / `G` / `B`) & Choice Modal | Native `CUiPrompt` (`Y` / `X` / `B`) & Choice Modal |
| Lucia Street Twerk & Solicitation (Any Outdoor Street) | `T` *(on foot outdoors as Lucia/Mandy/Vicki, no Shift/Ctrl/Alt, no active companion)* | `LB + D-Pad Down` *(rebind VI OBody if using both)* |
| Stripper Pole / Street Client Prompts | Native `CUiPrompt` (`E` / `G` / `B`) | Native `CUiPrompt` (`Y` / `X` / `B`) |
| Open Strangers / Pester / Fappages / WhatUp! | Phone controls (`Up` → select tile) | Phone controls (`D-Pad Up` → select tile) |
| Pester Swipe (Like / Dislike / Back) | Native on-screen hotkeys (`Enter` / `Backspace` / arrows) | Native on-screen buttons (`A` / `X` / `B`) |
| Start with Partner at Safehouse / Crib Furniture / Public Wall | Prompt key (`E` / `F` per `controls.ini`) | `Y` (on foot near partner/furniture/wall) |
| Parked Car — Front Seat / Hood / Trunk / Truck Bed / Side | Prompt key (`G` / `B` per `controls.ini`) | `X` (inside parked car or beside exterior) |
| Parked Car — Backseat / Open Pickup Truck Bed | Prompt key (`R` / `B` per `controls.ini`) | `B` (inside parked car — keeps `Y` free to exit) |
| Send Partner Home | Prompt key (`G` / `B` per `controls.ini`) | `X` (on foot at safehouse away from furniture) |
| Accept Mandy after *Pipework* Sink | Native Choice Modal / `F7` | Native Choice Modal |
| Quick Start (Pair / Trio / Cancel with two compatible guests) | `F8` | `LB + D-Pad Up` |
| Next / Previous Animation Stage | `]` / `[` or `PgUp` / `PgDn` | `LB + D-Pad Right / Left` |
| Next / Previous Whole Animation Pack | `\` or `Insert` (Next) / `Delete` (Prev) | `LB + X` / `L1 + Square` (Next), `LB + A` / `L1 + Cross` (Prev) |
| Speed Up / Slow Down | `+` / `-` | `LB + D-Pad Up / Down` |
| Cycle Scene Camera (Orbit / POV / Close-Up) | `F6` | `LB + RB` |
| Orbit Camera Pitch / Yaw / Zoom | Mouse or `I/J/K/L` + `O/P` | Right Stick + `LT`/`RT` |
| Move / Lift / Rotate Whole Scene | `Numpad 4/6/8/2/7/9`, `/`/`*` (`Numpad 0` target, `5` reset) | Hold `RB` + Left Stick (move), `RB` + Right Stick/D-Pad (height & rotate), `RB` + `L3`/`R3` (reset) |
| Cycle Undress Level | `F9` | `LB + Y` |
| Adjust Erection Angle | `Numpad 1/3` | — |
| Hide Scene Status Notifications | **Mod Settings → Intimacy → Scene Status Notifications** | **Mod Settings → Intimacy → Scene Status Notifications** |
| End Scene Cleanly | `Backspace` (recommended on VODKA) or `F10` | `LB + B` |

> **VODKA note:** VODKA binds `F7` (First Person) and `F10` (Overlay) natively — use the native in-game prompt/modal to start scenes and **`Backspace`** (or controller **`LB + B`**) to exit cleanly on VODKA.
>
> **Street Solicitation note:** Street Twerk & Solicitation works on **any outdoor street across Leonida** (it is not limited to a single street) — stand on foot outdoors near road traffic or a parked car (`~10–48 m`) with no active companion and press **`T`** (KB, without holding `Shift`/`Ctrl`/`Alt`) or **`LB + D-Pad Down`** (Controller). Using the `EMOTES` radial wheel plays solo animations only and does not attract street clients.

---

## Honest Limitations (Current WIP Build)

- **Animation clipping & hand-placement polish is still in progress:** `v0.1.16-wip` heavily refines `mandy_bedroom_core` (plus an initial smooth keyframe pass across all 14 packs), **but not all animation packs or clipping/hand misplacement issues are fixed yet** — several remaining packs (bed, couch, chair, table, car, wall, and Lucia packs) have not yet been individually polished per stage and will be addressed in upcoming updates.

- **One-time UI Art Patch required for custom Pester photos & phone icons:** Because VISF never redistributes copyrighted game archives, you must run **`Pester-UI-Patcher.exe`** (or click **Apply Pester & Fappages UI Art Patch** in BBC Mod Manager) once to patch your local `data\ttdb\ui\ttdb_ui.ttpf`. Without it, both apps still work functionally without crashing, but show stock unused icons and stock card-back placeholders instead of the 20 AI portraits and custom icons.
- **Phone contacts during free roam** — Jason and Lucia have different contact lists. Lucia can invite both men and women through Pester. Phone meetups are unavailable during active missions.
- **No savegame persistence for Pester matches:** Match history and swipe deck position reset on game restart / save reload by design so VISF never mutates or risks corrupting your save files.
- **Shared intimate audio & text-only WhatUp! scheduling:** Pester dates spawn their real in-game the Xbox title 3D gym/beach ped models & outfits with skin-tone-matched nipples, areolas, and genitals, while in-scene moans use VISF's shared native VOFX voice pool and WhatUp! meetups use text-only replies (no custom voice-acted phone calls).
- **Trio requirements** — Both guests must be nearby, on foot, and compatible with the player. Jason can start a trio with two women. Lucia can start one with two men or two women. If you move away before confirming, bring both guests close and reopen the menu.
- **EXTREME WIP — Lucia Street Escort / Stripper Pole / Twerk:** Newly added experimental feature — works end-to-end (pole dance, street twerk, client pull-up, negotiation, passenger ride, secluded car/hood/wall/street scenes, and real Wallet payout), but smaller cars can still clip in front-seat positions and several animations are still being refined. (If using **VI OBody** alongside VISF on controller, both default to `LB + D-Pad Down` — rebind OBody under **Mod Settings → OBody: NPC Switcher**.)
- **WIP multi-mod compatibility:** Running other gameplay mods simultaneously with VISF may occasionally cause conflicts — disable other mods in **Pause Menu → Mod Settings** if you hit unexpected behavior.

---

## Custom Animation Packs

See [`tools/intimacy/README.md`](tools/intimacy/README.md) for converting Blender `.glb` or paired animation packs into drop-in `.panim` files under `mods/intimacy/packs/<pack_id>/`.

---

## Roadmap (Planned Future Updates)

- Additional partners, custom Lucia-edition AI Pester portraits, and same-sex/expanded pairings
- Expanded phone conversations, hangout locations, and safehouse spots
- More animation packs, stages, and customization options
- Tighter active-mission detection and compatibility polish with other BBC mods

---

## License

Licensed under **GPL-3.0-or-later** ([`LICENSE`](LICENSE)). Contains zero copyrighted game files, textures, or executables.

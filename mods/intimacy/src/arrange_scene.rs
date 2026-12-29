//! Arranged NPC scenes: the player sets two nearby NPCs up for a scene.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Mod Settings `intimacy.arrange_watch`: an arranged scene plays as an NPC scene (no scene
/// camera; the player keeps walking around and watches) instead of a scene with the scene
/// camera and stage controls.
static JUST_WATCH: AtomicBool = AtomicBool::new(false);

pub(super) fn just_watch() -> bool {
    JUST_WATCH.load(Ordering::Relaxed)
}

pub(super) fn set_just_watch(on: bool) {
    JUST_WATCH.store(on, Ordering::Relaxed);
}

/// The arranged scene running as an NPC scene: `(kind, actor0, actor1, started_ms)`. NPC scenes
/// pay nothing, so its payout is made here when it ends ([`on_ambient_scene_ended`]).
static WATCHED: Mutex<Option<(rewards::ArrangeKind, usize, usize, u64)>> = Mutex::new(None);

/// `stop_ambient_scene`: an NPC scene between `a0` and `a1` ended (`finished` = it ran its time
/// and the finisher). The arranged one pays as the arranged scene would.
pub(super) fn on_ambient_scene_ended(a0: usize, a1: usize, finished: bool, now: u64) {
    let Some((kind, w0, w1, started)) = WATCHED.lock().ok().and_then(|mut g| g.take()) else { return };
    if (w0, w1) != (a0, a1) {
        return;
    }
    if !finished {
        tracing::info!("intimacy[arrange]: watched {kind:?} scene cut short, no payout");
        return;
    }
    let player_is_jason = !matches!(rva::active_protagonist(), Some(rva::ActiveProtagonist::Lucia));
    rewards::on_scene_completed(
        rewards::Completion {
            scene_ms: rewards::scene_time_ms(started, now),
            player_is_jason,
            paid_or_mission: false,
            jason_and_lucia: false,
            companion: None,
            arranged: Some(kind),
            quick_start: false,
            npc_asked: false,
            partner_trio: false,
        },
        now,
    );
}

/// Just Watch: starts the arranged pair as an NPC scene. `false` when there is no stage, no clear
/// spot or another scene is bound (the caller then starts a normal arranged scene).
pub(super) fn start_watched(actor0: usize, actor1: usize, kind: rewards::ArrangeKind) -> bool {
    let now = now_ms();
    let Some((pack, stage, spot, scene_ms)) = npc_sex::watch_plan(actor0, actor1, now) else { return false };
    if !start_ambient_scene(actor0, actor1, pack, stage, spot, now + scene_ms) {
        return false;
    }
    if let Ok(mut g) = WATCHED.lock() {
        *g = Some((kind, actor0, actor1, now));
    }
    tracing::info!("intimacy[arrange]: {kind:?} scene started to watch ({} s, actor0 {actor0:#x}, actor1 {actor1:#x})", scene_ms / 1000);
    true
}

/// Arrange hotkey: with the other protagonist nearby, starts a scene between them and a third ped
/// while the player watches. Playing Jason: Lucia with the nearest man. Playing Lucia: Jason with
/// the nearest woman. The player is paid after the finished scene (`rewards::scene_money`).
/// With Just Watch on it plays as an NPC scene ([`start_watched`]); without a clear spot there it
/// falls back to the normal scene.
pub(super) fn try_arrange_scene() {
    let toast = |body: &str| undress::request_toast("ARRANGE", body, 3.5);
    let Some(player) = local_player_ped() else { return };
    let Some(ppos) = entity_world_pos(player) else { return };
    let player_is_jason = match rva::active_protagonist() {
        Some(rva::ActiveProtagonist::Jason) => true,
        Some(rva::ActiveProtagonist::Lucia) => false,
        None => {
            toast("Only Jason or Lucia can arrange a scene");
            return;
        }
    };
    let radius = extra_switches::get().arrange_radius_m;
    let usable = |ped: usize| {
        ped != player && is_ped_live(ped) && !rva::is_ped_dead_or_dying(ped) && rva::ped_current_vehicle(ped).is_none()
    };
    let nearest = |origin: Vec3, pick: &dyn Fn(usize) -> bool| {
        let mut best: Option<(usize, Vec3, f32)> = None;
        rva::for_each_live_ped(player, |ped, pos, _| {
            let d = pos.dist(origin);
            if d <= radius && usable(ped) && pick(ped) && best.is_none_or(|b| d < b.2) {
                best = Some((ped, pos, d));
            }
        });
        best.map(|(p, pos, _)| (p, pos))
    };
    let (other_name, client_word) = if player_is_jason { ("Lucia", "man") } else { ("Jason", "woman") };
    let other = if player_is_jason {
        nearest(ppos, &|p| rva::is_lucia_ped(p))
    } else {
        nearest(ppos, &|p| rva::is_jason_ped(p))
    };
    let Some((other, other_pos)) = other else {
        toast(&format!("{other_name} must be within {radius:.0} m"));
        tracing::info!("intimacy[arrange]: no {other_name} within {radius} m");
        return;
    };
    let client = if player_is_jason {
        nearest(other_pos, &|p| p != other && !rva::is_jason_ped(p) && rva::is_ped_male_human(p))
    } else {
        nearest(other_pos, &|p| p != other && !rva::is_lucia_ped(p) && rva::is_ped_female_human(p))
    };
    let Some((client, _)) = client else {
        toast(&format!("No {client_word} near {other_name}"));
        tracing::info!("intimacy[arrange]: no {client_word} within {radius} m of {other_name}");
        return;
    };
    // actor0 is always the male, actor1 the female.
    let (actor0, actor1, kind) = if player_is_jason {
        (client, other, rewards::ArrangeKind::JasonGivesLucia)
    } else {
        (other, client, rewards::ArrangeKind::LuciaOffersGirl)
    };
    if just_watch() {
        if start_watched(actor0, actor1, kind) {
            toast(&format!("{other_name} is busy - watch and get paid"));
            return;
        }
        toast("No clear spot to just watch: using the scene camera");
        tracing::info!("intimacy[arrange]: just watch not possible here, normal scene instead");
    }
    let yaw = entity_yaw(actor1);
    let anchor = rva::adjust_anchor_for_boundaries(entity_world_pos(actor1).unwrap_or(other_pos), yaw);
    // Pack choice follows the female: Lucia's packs when she is in it.
    let lucia_in_it = rva::is_lucia_ped(actor1);
    if start_scene(None, actor0, actor1, lucia_in_it, anchor, yaw, false, OutfitChoice::Auto, None, None, None, None)
        && is_scene_active()
    {
        rewards::mark_arranged(kind, actor0, actor1);
        tracing::info!("intimacy[arrange]: {kind:?} scene started (actor0 {actor0:#x}, actor1 {actor1:#x})");
    }
}

//! Arranged NPC scenes: the player sets two nearby NPCs up for a scene.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Arrange hotkey: with the other protagonist nearby, starts a scene between them and a third ped
/// while the player watches. Playing Jason: Lucia with the nearest man. Playing Lucia: Jason with
/// the nearest woman. The player is paid after the finished scene (`finisher::scene_money`).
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
        (client, other, finisher::ArrangeKind::JasonGivesLucia)
    } else {
        (other, client, finisher::ArrangeKind::LuciaOffersGirl)
    };
    let yaw = entity_yaw(actor1);
    let anchor = rva::adjust_anchor_for_boundaries(entity_world_pos(actor1).unwrap_or(other_pos), yaw);
    // Pack choice follows the female: Lucia's packs when she is in it.
    let lucia_in_it = rva::is_lucia_ped(actor1);
    if start_scene(None, actor0, actor1, lucia_in_it, anchor, yaw, false, OutfitChoice::Auto, None, None, None, None)
        && is_scene_active()
    {
        finisher::mark_arranged(kind, actor0, actor1);
        tracing::info!("intimacy[arrange]: {kind:?} scene started (actor0 {actor0:#x}, actor1 {actor1:#x})");
    }
}

//! Scene end (`lib.rs::stop_scene`): what the scene rewards (`rewards.rs`) need, read before the other
//! modules' `on_scene_stopped` hooks clear it, and given to `rewards` once the scene is over.
//! Also ends ambient NPC scenes on their own path, and keeps a Quick Start woman nude.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

pub(super) struct SceneEnd {
    started_ms: u64,
    player_is_lucia: bool,
    was_ambient: bool,
    completed: bool,
    paid_or_mission: bool,
    companion: Option<bootycall::CompanionSource>,
    arranged: Option<rewards::ArrangeKind>,
    quick_start: bool,
    npc_asked: bool,
    player_is_jason: bool,
    /// A trio with your partner as the second guest (`partner_trio.rs`).
    partner_trio: bool,
}

impl SceneEnd {
    /// Inside `stop_scene`'s session lock: reads the fork's session fields and clears the ambient
    /// scene state.
    pub(super) fn take(s: &mut SceneSession) -> Self {
        let was_ambient = s.ambient_until_ms != 0;
        s.ambient_until_ms = 0;
        AMBIENT_ACTIVE.store(false, Ordering::Release);
        AMBIENT_PEDS[0].store(0, Ordering::Release);
        AMBIENT_PEDS[1].store(0, Ordering::Release);
        Self {
            started_ms: s.started_ms,
            player_is_lucia: s.player_is_actor1,
            was_ambient,
            completed: false,
            paid_or_mission: false,
            companion: None,
            arranged: None,
            quick_start: false,
            npc_asked: false,
            player_is_jason: false,
            partner_trio: s.guests.is_some_and(|g| partner_trio::is_partner_guest(g.second.ped)),
        }
    }

    /// An ambient NPC scene: ends it (`ambient_scene.rs`). Returns `true` when `stop_scene` is done.
    pub(super) fn stop_ambient(&self, a0: usize, a1: usize, reason: &str) -> bool {
        if self.was_ambient {
            stop_ambient_scene(a0, a1, reason);
        }
        self.was_ambient
    }

    /// A player scene is ending: `[sounds] scene_end`, and what the rewards need, asked before
    /// the `on_scene_stopped` hooks clear it.
    pub(super) fn prepare(&mut self, reason: &str, finisher_was_running: bool, was_from_mandy_sink: bool, a0: usize, a1: usize) {
        sounds::fire(sounds::Event::SceneEnd);
        self.completed = reason == "user exit";
        self.paid_or_mission = was_from_mandy_sink
            || bootycall::in_paid_scene()
            || escort::in_paid_scene()
            || strip_club::in_paid_scene();
        self.companion = bootycall::scene_companion_source();
        self.arranged = rewards::take_arranged(a0, a1);
        self.quick_start = rewards::take_quick_start(a0, a1);
        self.npc_asked = rewards::take_npc_asked(a0, a1);
        // Arranged scenes don't include the player, so ask who is playing instead of the actor roles.
        self.player_is_jason = match rva::active_protagonist() {
            Some(rva::ActiveProtagonist::Jason) => true,
            Some(rva::ActiveProtagonist::Lucia) => false,
            None => !self.player_is_lucia,
        };
        if finisher_was_running && !self.completed {
            tracing::info!("intimacy[finisher]: interrupted ({reason})");
        }
    }

    /// After Jason finishes a Quick Start scene she keeps her clothes off (`[quick_start]`); Lucia
    /// always gets hers back. The ped to keep nude, or `0`.
    pub(super) fn keep_nude(&self, a1: usize) -> usize {
        if self.completed
            && self.quick_start
            && self.player_is_jason
            && !rva::is_lucia_ped(a1)
            && extra_switches::get().quick_female_stays_nude
        {
            a1
        } else {
            0
        }
    }

    /// The scene is over: panic after a random partner, and the scene rewards.
    pub(super) fn finish(&self, a0: usize, a1: usize, now: u64) {
        let random_partner = finisher::take_random_partner();
        if self.completed && self.player_is_jason && random_partner != 0 && (random_partner == a0 || random_partner == a1) {
            finisher::queue_panic(now);
        }
        if self.completed {
            rewards::on_scene_completed(
                rewards::Completion {
                    scene_ms: rewards::scene_time_ms(self.started_ms, now),
                    player_is_jason: self.player_is_jason,
                    paid_or_mission: self.paid_or_mission,
                    jason_and_lucia: rva::is_jason_ped(a0) && rva::is_lucia_ped(a1),
                    companion: self.companion,
                    arranged: self.arranged,
                    quick_start: self.quick_start,
                    npc_asked: self.npc_asked,
                    partner_trio: self.partner_trio,
                },
                now,
            );
        }
    }
}

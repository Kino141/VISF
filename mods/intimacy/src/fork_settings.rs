//! Mod Settings rows for the fork's features. `lib.rs::register_switches` calls each function
//! where its rows sit on the screen, so the menu order is unchanged.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use bbc_mods::switches::{Choice, Switch, register, register_choice};

use super::*;

/// Bystanders, crowd, NPC sex and the test strip button.
pub(super) fn register_npc_world() {
    register(Switch {
        group: "Intimacy",
        key: "intimacy.nude_witness",
        label: "Bystanders Notice Nudity",
        help: "People who can see a nude person turn and stare, and some walk away from you (numbers: Mod Settings > Witness).",
        get: witness::enabled,
        set: witness::set_enabled,
    });
    register(Switch {
        group: "Intimacy",
        key: "intimacy.sex_crowd",
        label: "Crowd Cheers at Sex",
        help: "People who can see a scene (yours or an NPC pair's) come over, stand around and cheer until it ends (numbers: Mod Settings > Sex Crowd).",
        get: cheer::enabled,
        set: cheer::set_enabled,
    });
    register(Switch {
        group: "Intimacy",
        key: "intimacy.test_strip",
        label: "Test Strip Button (LT+Y)",
        help: "LT+Y strips the nearest woman within 10 m; press it on her again to dress her. For testing nude NPCs.",
        get: || TEST_STRIP_ENABLED.load(Ordering::Relaxed),
        set: |on| TEST_STRIP_ENABLED.store(on, Ordering::Relaxed),
    });
}

/// NPC Sex master toggle (placed next to `intimacy.ambient_propositions`).
pub(super) fn register_npc_sex() {
    register(Switch {
        group: "Intimacy",
        key: "intimacy.npc_sex",
        label: "NPCs Ask Nude Women",
        help: "Men walk up to a nude woman and ask her for sex; if she says yes they have sex for a few seconds, then he walks away (numbers: Mod Settings > NPC Sex).",
        get: npc_sex::enabled,
        set: npc_sex::set_enabled,
    });
}

/// Finishers and the Jason's Cut reward.
pub(super) fn register_finisher() {
    register(Switch {
        group: "Intimacy",
        key: "intimacy.finishers",
        label: "Scene Finishers",
        help: "End Scene plays a short finish: the rhythm builds, he climaxes, and the pair settle before the scene ends. Press End Scene again to skip. Off = End Scene stops at once.",
        get: finisher::finishers_enabled,
        set: finisher::set_finishers_enabled,
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.jason_pay",
        label: "Jason's Cut",
        help: "Cash Jason makes from a finished free encounter (scenes of 30 s or more; more for longer scenes). Bootycalls, escort jobs, club VIPs and mission scenes keep their own payouts.",
        values: rewards::PayTier::labels,
        get: rewards::pay_tier_idx,
        set: rewards::set_pay_tier_idx,
    });
}

/// Arranged Scenes: Just Watch (placed right after `intimacy.scene_camera`).
pub(super) fn register_arrange_watch() {
    register(Switch {
        group: "Intimacy",
        key: "intimacy.arrange_watch",
        label: "Arranged Scenes: Just Watch (No Scene Camera)",
        help: "On: an arranged scene plays like the NPC scenes - no scene camera, you keep walking around and watch; it runs for the NPC Sex time, then he finishes, and you still get paid. Needs a clear spot by her, else the normal scene. Off: the scene camera and stage controls.",
        get: arrange_scene::just_watch,
        set: arrange_scene::set_just_watch,
    });
}

/// Controller: Arrange Scene.
pub(super) fn register_pad_arrange() {
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_arrange",
        label: "Pad: Arrange Scene",
        help: "Controller combo: playing Jason, give Lucia to the nearest man; playing Lucia, offer the nearest woman to Jason. You watch and get paid (numbers: Mod Settings > Arrange).",
        values: || keybinds::pad_choice_values(keybinds::PadAction::Arrange),
        get: || keybinds::pad_choice_get(keybinds::PadAction::Arrange),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::Arrange, i),
    });
}

/// Controller: Relationship Menu (Cash).
pub(super) fn register_pad_cash_menu() {
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_cash_menu",
        label: "Pad: Relationship Menu (Cash)",
        help: "Controller button for the Relationship menu: with Jason or Lucia close by, give or take cash (RT give, LT take, A give all, B close). Opens only with no LB/RB/LT/RT held (numbers: Mod Settings > Cash Menu).",
        values: || keybinds::pad_choice_values(keybinds::PadAction::CashMenu),
        get: || keybinds::pad_choice_get(keybinds::PadAction::CashMenu),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::CashMenu, i),
    });
}

/// KB+M: Arrange Scene and Relationship Menu (Cash).
pub(super) fn register_kb_arrange_cash() {
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.key_arrange",
        label: "KB+M: Arrange Scene",
        help: "KB+M key: playing Jason, give Lucia to the nearest man; playing Lucia, offer the nearest woman to Jason. You watch and get paid (numbers: Mod Settings > Arrange).",
        values: || keybinds::choice_values(keybinds::Action::Arrange),
        get: || keybinds::choice_get(keybinds::Action::Arrange),
        set: |i| keybinds::choice_set(keybinds::Action::Arrange, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.key_cash_menu",
        label: "KB+M: Relationship Menu (Cash)",
        help: "KB+M key for the Relationship menu: with Jason or Lucia close by, PageUp gives cash, PageDown takes it back, Home gives everything, Backspace closes (numbers: Mod Settings > Cash Menu).",
        values: || keybinds::choice_values(keybinds::Action::CashMenu),
        get: || keybinds::choice_get(keybinds::Action::CashMenu),
        set: |i| keybinds::choice_set(keybinds::Action::CashMenu, i),
    });
}

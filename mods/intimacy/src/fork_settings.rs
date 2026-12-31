//! Mod Settings rows for the fork's features. `lib.rs::register_switches` calls each function
//! where its rows sit on the screen, so the menu order is unchanged.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use bbc_mods::switches::{Choice, Switch, register, register_choice};

use super::*;

// Sex Crowd is `sex_crowd.dll` and Bystanders Notice Nudity `witness.dll` now, each with its own
// Mod Settings tab.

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
        help: "Controller button for the Cash Menu (cash_menu.dll): hold it with Jason or Lucia close by, then give or take cash with the Pad: Cash Menu buttons below; a tap closes it. Opens only with no LB/RB/LT/RT held, never with the phone up or in a story scene (hold time and numbers: Mod Settings > Cash Menu).",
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
        help: "KB+M key for the Cash Menu (cash_menu.dll): with Jason or Lucia close by it opens; the KB+M: Cash Menu keys below give, take, give all and close (numbers: Mod Settings > Cash Menu).",
        values: || keybinds::choice_values(keybinds::Action::CashMenu),
        get: || keybinds::choice_get(keybinds::Action::CashMenu),
        set: |i| keybinds::choice_set(keybinds::Action::CashMenu, i),
    });
}

/// KINOS: pickers for the `intimacy-keys.ini` entries that had none (Mod Settings > Controls).
pub(super) fn register_ini_pickers() {
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.key_look",
        label: "KB+M: Look (Hold)",
        help: "Hold to look at a stage pole, the other lead or a person. Game Aim Key = the game's own aim (right mouse by default). Saved in intimacy-keys.ini.",
        values: || keybinds::choice_values(keybinds::Action::Look),
        get: || keybinds::choice_get(keybinds::Action::Look),
        set: |i| keybinds::choice_set(keybinds::Action::Look, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_look",
        label: "Pad: Look (Hold)",
        help: "Hold to look at a stage pole, the other lead or a person (stage show, Jason & Lucia prompts, Knock Down). Saved in intimacy-keys.ini.",
        values: || keybinds::pad_choice_values(keybinds::PadAction::Look),
        get: || keybinds::pad_choice_get(keybinds::PadAction::Look),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::Look, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_row_primary",
        label: "Pad: Prompt Row Primary",
        help: "The context prompt row's first button (dance, escort, stage show, Knock Down). The prompt shows the button set here.",
        values: || keybinds::pad_choice_values(keybinds::PadAction::RowPrimary),
        get: || keybinds::pad_choice_get(keybinds::PadAction::RowPrimary),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::RowPrimary, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_row_secondary",
        label: "Pad: Prompt Row Secondary",
        help: "The context prompt row's second button (escort, strip-club VIP accept).",
        values: || keybinds::pad_choice_values(keybinds::PadAction::RowSecondary),
        get: || keybinds::pad_choice_get(keybinds::PadAction::RowSecondary),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::RowSecondary, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_row_cancel",
        label: "Pad: Prompt Row Cancel",
        help: "The context prompt row's cancel button.",
        values: || keybinds::pad_choice_values(keybinds::PadAction::RowCancel),
        get: || keybinds::pad_choice_get(keybinds::PadAction::RowCancel),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::RowCancel, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_name_next",
        label: "Pad: Name Box Next Letter",
        help: "Name typing box (Mod Settings > Names): next letter (hold to repeat).",
        values: || keybinds::pad_choice_values(keybinds::PadAction::NameNext),
        get: || keybinds::pad_choice_get(keybinds::PadAction::NameNext),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::NameNext, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_name_prev",
        label: "Pad: Name Box Previous Letter",
        help: "Name typing box: previous letter (hold to repeat).",
        values: || keybinds::pad_choice_values(keybinds::PadAction::NamePrev),
        get: || keybinds::pad_choice_get(keybinds::PadAction::NamePrev),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::NamePrev, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_name_add",
        label: "Pad: Name Box Add Letter",
        help: "Name typing box: add the shown letter.",
        values: || keybinds::pad_choice_values(keybinds::PadAction::NameAdd),
        get: || keybinds::pad_choice_get(keybinds::PadAction::NameAdd),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::NameAdd, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_name_delete",
        label: "Pad: Name Box Delete",
        help: "Name typing box: delete the last letter.",
        values: || keybinds::pad_choice_values(keybinds::PadAction::NameDelete),
        get: || keybinds::pad_choice_get(keybinds::PadAction::NameDelete),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::NameDelete, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_name_save",
        label: "Pad: Name Box Save",
        help: "Name typing box: save the name.",
        values: || keybinds::pad_choice_values(keybinds::PadAction::NameSave),
        get: || keybinds::pad_choice_get(keybinds::PadAction::NameSave),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::NameSave, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_name_cancel",
        label: "Pad: Name Box Cancel",
        help: "Name typing box: close without saving.",
        values: || keybinds::pad_choice_values(keybinds::PadAction::NameCancel),
        get: || keybinds::pad_choice_get(keybinds::PadAction::NameCancel),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::NameCancel, i),
    });
}

/// The Lucia Shift add-on's open bind (`lucia_shift.dll`); its panel uses the Cash Menu panel buttons.
pub(super) fn register_shift_menu() {
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.pad_shift_menu",
        label: "Pad: Lucia Shift Menu",
        help: "Controller button for the Lucia Shift panel (lucia_shift.dll): playing Jason with Lucia close by, hold it to send her to work a strip club shift (pick the club and hours with the Pad: Cash Menu buttons). While she works, hold it anywhere to see her shift or call her back. Opens only with no LB/RB/LT/RT held (numbers: Mod Settings > Lucia Shift).",
        values: || keybinds::pad_choice_values(keybinds::PadAction::ShiftMenu),
        get: || keybinds::pad_choice_get(keybinds::PadAction::ShiftMenu),
        set: |i| keybinds::pad_choice_set(keybinds::PadAction::ShiftMenu, i),
    });
    register_choice(Choice {
        group: "Intimacy",
        key: "intimacy.key_shift_menu",
        label: "KB+M: Lucia Shift Menu",
        help: "KB+M key for the Lucia Shift panel (lucia_shift.dll): send Lucia to work a strip club shift, or see her shift and call her back (numbers: Mod Settings > Lucia Shift).",
        values: || keybinds::choice_values(keybinds::Action::ShiftMenu),
        get: || keybinds::choice_get(keybinds::Action::ShiftMenu),
        set: |i| keybinds::choice_set(keybinds::Action::ShiftMenu, i),
    });
}

/// The Cash Menu add-on's panel buttons (`cash_menu.dll`; read only while its panel is open).
pub(super) fn register_cash_menu_buttons() {
    use keybinds::{Action, PadAction};
    const ROWS: &[(PadAction, Action, &str, &str, &str, &str, &str)] = &[
        (PadAction::CashGive, Action::CashGive, "intimacy.pad_cash_give", "intimacy.key_cash_give",
            "Pad: Cash Menu Give", "KB+M: Cash Menu Give", "Gives the other one a cash step; hold to keep giving."),
        (PadAction::CashTake, Action::CashTake, "intimacy.pad_cash_take", "intimacy.key_cash_take",
            "Pad: Cash Menu Take", "KB+M: Cash Menu Take", "Takes a cash step back; hold to keep taking."),
        (PadAction::CashGiveAll, Action::CashGiveAll, "intimacy.pad_cash_give_all", "intimacy.key_cash_give_all",
            "Pad: Cash Menu Give All", "KB+M: Cash Menu Give All", "Gives the other one your whole wallet."),
        (PadAction::CashClose, Action::CashClose, "intimacy.pad_cash_close", "intimacy.key_cash_close",
            "Pad: Cash Menu Close", "KB+M: Cash Menu Close", "Closes the Cash Menu."),
    ];
    macro_rules! row {
        ($i:literal) => {{
            let (_, _, pk, kk, pl, kl, help) = ROWS[$i];
            register_choice(Choice {
                group: "Intimacy",
                key: pk,
                label: pl,
                help,
                values: || keybinds::pad_choice_values(ROWS[$i].0),
                get: || keybinds::pad_choice_get(ROWS[$i].0),
                set: |i| keybinds::pad_choice_set(ROWS[$i].0, i),
            });
            register_choice(Choice {
                group: "Intimacy",
                key: kk,
                label: kl,
                help,
                values: || keybinds::choice_values(ROWS[$i].1),
                get: || keybinds::choice_get(ROWS[$i].1),
                set: |i| keybinds::choice_set(ROWS[$i].1, i),
            });
        }};
    }
    row!(0);
    row!(1);
    row!(2);
    row!(3);
}

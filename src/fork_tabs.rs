//! Which Mod Settings tab a row lands in, for rows whose mods register them in another tab
//! (the upstream files stay as they are; `switches.rs` asks here once per registered choice).
//!
//! - Intimacy's controller and keyboard pickers (`intimacy.pad_*`, `intimacy.key_*`) and its
//!   input presets go to **Controls**, so the Intimacy tab keeps only its features.
//!
//! (Kino141 fork addition.)

/// The tab for a row registered in `group` with `key`.
pub(crate) fn group_for(group: &'static str, key: &str) -> &'static str {
    let intimacy_control = key.starts_with("intimacy.pad_")
        || key.starts_with("intimacy.key_")
        || matches!(key, "intimacy.device_view" | "intimacy.controller_swap");
    if group == "Intimacy" && intimacy_control { "Controls" } else { group }
}

#[cfg(test)]
mod tests {
    use super::group_for;

    #[test]
    fn intimacy_pickers_and_presets_move_to_controls_only() {
        assert_eq!(group_for("Intimacy", "intimacy.pad_end_scene"), "Controls");
        assert_eq!(group_for("Intimacy", "intimacy.key_cash_menu"), "Controls");
        assert_eq!(group_for("Intimacy", "intimacy.key_preset"), "Controls");
        assert_eq!(group_for("Intimacy", "intimacy.device_view"), "Controls");
        assert_eq!(group_for("Intimacy", "intimacy.finishers"), "Intimacy");
        assert_eq!(group_for("Intimacy", "intimacy.jason_pay"), "Intimacy");
        assert_eq!(group_for("Names", "intimacy.name_jason"), "Names");
        assert_eq!(group_for("Other Mod", "intimacy.pad_x"), "Other Mod", "other tabs are left alone");
    }
}

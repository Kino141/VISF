//! Fappages client texts: a client's reply arrives as a phone text.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

/// Lucia's incoming Fappages client text (one WhatUp! conversation, reused for whoever texted last).
pub(super) const HASH_FIELD_FAPPAGES_CLIENT_CONV: u32 = joaat_cs_const("_fappagesClientConv");
pub const FAPPAGES_CLIENT_OBJ_ID: u32 = 0x4C55_4346; // "LUCF" (Lucia's incoming Fappages client text)
pub(super) const TXT_FAPPAGES_CLIENT_NAME: u32 = 0xBEBE_5522;
pub(super) const TXT_FAPPAGES_CLIENT_PREVIEW: u32 = 0xBEBE_5523;

/// Ad slot of the Fappages client whose text is waiting in Lucia's WhatUp! (-1 = none).
pub(super) static FAPPAGES_CLIENT_TEXT_IDX: AtomicI32 = AtomicI32::new(-1);

/// A Fappages client text is listed in Lucia's WhatUp! conversations.
pub(super) fn fappages_client_text_waiting() -> bool {
    FAPPAGES_CLIENT_TEXT_IDX.load(Ordering::Acquire) >= 0 && crate::fappages::is_lucia_client_mode_active()
}

/// Lucia's incoming Fappages client request arrives as a WhatUp! text: `ad_idx`'s opening message
/// becomes an unread conversation at the top of WhatUp! (replacing any earlier client text), with
/// the `Text_Alert` chime. Selecting it opens the same booking chat as the ad's Reply button.
/// Call with the phone closed (the conversation list is rebuilt when WhatUp! opens).
pub fn post_fappages_client_text(ad_idx: usize) {
    let idx = ad_idx.min(crate::fappages::AD_COUNT - 1);
    let ad = &crate::fappages::active_ads()[idx];
    bbc_mods::pause_entries::set_label(TXT_FAPPAGES_CLIENT_NAME, Some(ad.display_name_cstr));
    bbc_mods::pause_entries::set_label(TXT_FAPPAGES_CLIENT_PREVIEW, Some(ad.chat_opening_cstr));
    unsafe {
        let c = &mut (*ROOT_DATA.get()).fappages_client_conv;
        c.icon_tex_id = ad.portrait_tex_id;
        c.header_raw_text = ad.display_name_cstr.as_ptr();
        c.body_raw_text = ad.chat_opening_cstr.as_ptr();
        c.has_unread = 1;
    }
    FAPPAGES_CLIENT_TEXT_IDX.store(idx as i32, Ordering::Release);
    play_text_alert_sound();
    tracing::info!("intimacy/phone: Fappages client '{}' texted Lucia on WhatUp! (idx={idx})", ad.display_name);
}

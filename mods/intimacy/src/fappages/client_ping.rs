//! Periodic incoming Fappages client pings while Lucia's listing is Online in free-roam: each one
//! arrives as a WhatUp! text from him (`phone/fappages_text.rs`) with a short popup.
//! Upstream VISF removed its ping toasts; the fork keeps them as texts.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

use super::*;

static LAST_CLIENT_PING_MS: AtomicU64 = AtomicU64::new(0);
static NEXT_CLIENT_PING_IDX: AtomicU32 = AtomicU32::new(0);

/// Called from `fappages::tick` every frame.
pub(super) fn tick() {
    if is_lucia_client_mode_active()
        && lucia_listing_tier() != LuciaListingTier::Paused
        && !is_cellphone_active()
        && !crate::is_scene_active()
        && !crate::native_ui::is_modal_open()
        && crate::bootycall::active_companion_ped().is_none()
        && !crate::escort::is_active_dance_or_solicit_fast()
        && !crate::strip_club::is_on_shift()
    {
        let now = crate::now_ms();
        let last = LAST_CLIENT_PING_MS.load(Ordering::Relaxed);
        if last == 0 {
            // Wait ~45s after first entering free-roam before the first ambient ping.
            LAST_CLIENT_PING_MS.store(now.saturating_sub(65_000), Ordering::Relaxed);
        } else if now.saturating_sub(last) >= 110_000 {
            LAST_CLIENT_PING_MS.store(now, Ordering::Release);
            let slot = 1 + ((NEXT_CLIENT_PING_IDX.fetch_add(1, Ordering::Relaxed) as usize) % (AD_COUNT - 1));
            let ad = &FAPPAGES_LUCIA_CLIENT_ADS[slot];
            let kind = FAPPAGES_LUCIA_CLIENT_KINDS[slot];
            let rate = effective_ad_rate(slot);
            // Arrives as a WhatUp! text from him (chime + unread conversation), with a short
            // message popup instead of the old Fappages request toast.
            crate::phone::post_fappages_client_text(slot);
            crate::undress::request_toast(
                &format!("WHATUP! - {}", ad.display_name.to_uppercase()),
                &text_popup_body(ad.chat_opening_cstr.to_str().unwrap_or(""), 110),
                5.0,
            );
            tracing::info!(
                "intimacy/fappages: incoming client alert -> '{}' ({:?}, +${rate})",
                ad.display_name,
                kind
            );
        }
    }
}

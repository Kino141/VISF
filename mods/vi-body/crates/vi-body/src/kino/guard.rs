//! Panic guard for the fork's entry points (hooks, per-frame ticks, install). A panic is logged to
//! `logs\vi-body.log` (once per place, so it never floods) and the call returns its fallback instead of
//! unwinding into game code. No toasts.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

static LOGGED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

pub(crate) fn guard<T>(place: &'static str, fallback: T, f: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(e) => {
            let msg = e
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_owned());
            let first = LOGGED.lock().map(|mut l| {
                let new = !l.contains(&place);
                if new {
                    l.push(place);
                }
                new
            });
            if first.unwrap_or(true) {
                tracing::error!("vi_body [kino]: {place} failed and was skipped: {msg}");
            }
            fallback
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_returns_the_fallback() {
        assert_eq!(guard("test", 7, || -> i32 { panic!("boom") }), 7);
        assert_eq!(guard("test", 7, || 3), 3);
    }
}

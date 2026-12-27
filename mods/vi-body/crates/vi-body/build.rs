//! KINOS (Kino141 fork): keeps the Linux (PengVIn) `libvi_body.so` loadable on glibc older than the
//! build machine's. glibc 2.43 added new symbol versions for `acosf`, `asinf` and `atan2f`; linking on
//! a 2.43 system binds `f32::acos` / `asin` / `atan2` to those, and PengVIn's minimum is 2.39.
//! `--wrap` sends the calls to `__wrap_*` in `pengvin_addon::glibc_compat` (double-precision
//! functions every glibc has). Windows builds are unchanged.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,--wrap=acosf,--wrap=asinf,--wrap=atan2f");
    }
    println!("cargo:rerun-if-changed=build.rs");
}

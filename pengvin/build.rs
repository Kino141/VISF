//! Keeps `libvisf.so` loadable on glibc older than the build machine's.
//!
//! glibc 2.43 added new symbol versions for `acosf`, `asinf` and `atan2f`. Linking on a 2.43 system
//! binds every `f32::acos` / `asin` / `atan2` to those, and the `.so` then refuses to load on any
//! older glibc (PengVIn's minimum is 2.39). `--wrap` sends those calls to `__wrap_*` in
//! `src/glibc_compat.rs`, which use the double-precision functions every glibc has had since 2.2.5.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,--wrap=acosf,--wrap=asinf,--wrap=atan2f");
    }
    println!("cargo:rerun-if-changed=build.rs");
}

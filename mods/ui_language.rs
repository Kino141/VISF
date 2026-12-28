//! Shared bridge for optional host translations. No Rust heap object crosses the DLL boundary.
use std::borrow::Cow;
use std::ffi::c_char;
use std::sync::OnceLock;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleA(name: *const c_char) -> usize;
    fn GetProcAddress(module: usize, name: *const c_char) -> usize;
}
// KINOS: Linux (PengVIn): the same two calls through `pengvin/addon` (the core is `bbc-mods/libbbc_mods.so`).
#[cfg(not(windows))]
#[allow(non_snake_case)]
unsafe fn GetModuleHandleA(name: *const c_char) -> usize {
    unsafe { pengvin_addon::win32::GetModuleHandleA(name.cast()) as usize }
}
#[cfg(not(windows))]
#[allow(non_snake_case)]
unsafe fn GetProcAddress(module: usize, name: *const c_char) -> usize {
    unsafe { pengvin_addon::win32::GetProcAddress(module as _, name.cast()) }.map_or(0, |f| f as usize)
}

type Mode = extern "C" fn() -> u8;
type Translate = unsafe extern "C" fn(*const u8, usize, *mut u8, usize) -> usize;

fn exports() -> Option<(Mode, Translate)> {
    static API: OnceLock<Option<(Mode, Translate)>> = OnceLock::new();
    *API.get_or_init(|| unsafe {
        let module = GetModuleHandleA(c"bbc_mods.dll".as_ptr());
        if module == 0 {
            return None;
        }
        let get = GetProcAddress(module, c"bbc_sdk_ui_language".as_ptr());
        let translate = GetProcAddress(module, c"bbc_sdk_translate_utf8".as_ptr());
        if get == 0 || translate == 0 {
            return None;
        }
        Some((
            std::mem::transmute::<usize, Mode>(get),
            std::mem::transmute::<usize, Translate>(translate),
        ))
    })
}

#[allow(dead_code)]
pub fn mode() -> u8 {
    exports().map_or(0, |(get, _)| get())
}

#[allow(dead_code)]
pub fn tr(text: &str) -> Cow<'_, str> {
    // KINOS: asked in every language, the core also swaps in the chosen protagonist names.
    let Some((_, translate)) = exports() else {
        return Cow::Borrowed(text);
    };
    let mut buf = [0u8; 512];
    let n = unsafe { translate(text.as_ptr(), text.len(), buf.as_mut_ptr(), buf.len()) };
    if n == 0 || n > 64 * 1024 {
        return Cow::Borrowed(text);
    }
    let bytes = if n <= buf.len() {
        buf[..n].to_vec()
    } else {
        let mut large = vec![0u8; n];
        if unsafe { translate(text.as_ptr(), text.len(), large.as_mut_ptr(), n) } != n {
            return Cow::Borrowed(text);
        }
        large
    };
    String::from_utf8(bytes).map(Cow::Owned).unwrap_or(Cow::Borrowed(text))
}

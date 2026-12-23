//! The built EXE must carry the app icon: shortcuts, Explorer and the tray all read it.
#[cfg(windows)]
#[test]
fn executable_contains_every_icon_size() {
    use windows_sys::Win32::{
        Foundation::FreeLibrary,
        System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_AS_DATAFILE},
        UI::WindowsAndMessaging::{DestroyIcon, LoadImageW, IMAGE_ICON},
    };
    let exe: Vec<u16> = env!("CARGO_BIN_EXE_everybackup-native")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        let module = LoadLibraryExW(exe.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE);
        assert!(!module.is_null());
        for size in [16, 20, 24, 32, 48, 256] {
            let icon = LoadImageW(module, 1 as *const u16, IMAGE_ICON, size, size, 0);
            assert!(!icon.is_null(), "{size}px icon is missing");
            DestroyIcon(icon);
        }
        FreeLibrary(module);
    }
}

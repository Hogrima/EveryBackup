//! Windows shell integration lives outside the portable backup engine.
use eframe::egui;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};
#[derive(Clone, Default)]
pub struct Controls {
    pub quit: Arc<AtomicBool>,
    pub cancel: Arc<AtomicBool>,
    pub opens: Arc<AtomicUsize>,
    pub hides: Arc<AtomicUsize>,
    /// The main window is hidden in the tray.
    pub hidden: Arc<AtomicBool>,
    /// The tray icon exists, so a hidden window can be opened again.
    pub tray: Arc<AtomicBool>,
}
#[cfg(windows)]
mod windows {
    use super::*;
    use anyhow::{bail, Result};
    use std::{
        mem::{size_of, zeroed},
        ptr,
        sync::mpsc,
        thread,
    };
    use windows_sys::Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    };
    const CALLBACK: u32 = WM_APP + 41;
    const NOTICE: u32 = WM_APP + 42;
    /// Timer that adds the tray icon again until the taskbar accepts it.
    const RETRY: usize = 2;
    const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
    struct State {
        ctx: egui::Context,
        main_window: usize,
        controls: Controls,
        notices: mpsc::Receiver<(String, String, bool)>,
        taskbar: u32,
    }
    pub struct Desktop {
        hwnd: usize,
        tx: mpsc::SyncSender<(String, String, bool)>,
        thread: Option<thread::JoinHandle<()>>,
        pub controls: Controls,
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    fn class_name(data: &std::path::Path) -> Vec<u16> {
        use sha2::{Digest, Sha256};
        wide(&format!(
            "EveryBackupRustTray-{:x}",
            Sha256::digest(data.to_string_lossy().to_lowercase().as_bytes())
        ))
    }
    pub fn bring_existing(data: &std::path::Path) -> bool {
        unsafe {
            let hwnd = FindWindowW(class_name(data).as_ptr(), ptr::null());
            !hwnd.is_null() && PostMessageW(hwnd, WM_COMMAND, 1, 0) != 0
        }
    }
    fn fill<const N: usize>(out: &mut [u16; N], value: &str) {
        // Truncate at a Unicode scalar boundary, retaining a terminating NUL.
        let mut n = 0;
        for c in value.chars().filter(|c| *c != '\0') {
            let mut buf = [0; 2];
            let units = c.encode_utf16(&mut buf);
            if n + units.len() >= N {
                break;
            }
            out[n..n + units.len()].copy_from_slice(units);
            n += units.len();
        }
    }
    unsafe fn icon(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data
    }
    /// The icon embedded by build.rs, in the exact size so Windows does not rescale it.
    unsafe fn app_icon(size: SYSTEM_METRICS_INDEX) -> HICON {
        let pixels = GetSystemMetrics(size);
        let icon = LoadImageW(
            GetModuleHandleW(ptr::null()),
            1 as *const u16,
            IMAGE_ICON,
            pixels,
            pixels,
            0, // Not LR_SHARED: that would return the first size loaded for every size.
        );
        if icon.is_null() {
            LoadIconW(ptr::null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
    unsafe fn add(hwnd: HWND) -> bool {
        let mut data = icon(hwnd);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = app_icon(SM_CXSMICON);
        fill(&mut data.szTip, "에브리백업 · 예약 백업 실행 중");
        // Explorer may time out although the icon was added; NIM_MODIFY tells.
        let added =
            Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0;
        DestroyIcon(data.hIcon);
        if !added {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
        true
    }
    /// Adds the tray icon now, or keeps trying: right after sign-in the taskbar may not be ready.
    unsafe fn ensure(hwnd: HWND, state: &State) {
        let added = add(hwnd);
        state.controls.tray.store(added, Ordering::SeqCst);
        if added {
            KillTimer(hwnd, RETRY);
            state.ctx.request_repaint();
        } else {
            SetTimer(hwnd, RETRY, 2000, None);
        }
    }
    fn show(state: &State) {
        state.controls.opens.fetch_add(1, Ordering::SeqCst);
        state.controls.hidden.store(false, Ordering::SeqCst);
        // Wake a truly hidden eframe window even when its repaint loop is suspended.
        unsafe {
            ShowWindowAsync(state.main_window as HWND, SW_RESTORE);
            SetForegroundWindow(state.main_window as HWND);
        }
        state
            .ctx
            .send_viewport_cmd(egui::ViewportCommand::Visible(true));
        state
            .ctx
            .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        state.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        state.ctx.request_repaint();
    }
    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == WM_NCCREATE {
            let create = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
        if state.is_null() {
            return DefWindowProcW(hwnd, msg, w, l);
        }
        let state = &*state;
        if msg == state.taskbar {
            ensure(hwnd, state);
            return 0;
        }
        match msg {
            CALLBACK => {
                let event = (l as u32) & 0xffff;
                if event == NIN_SELECT
                    || event == NIN_KEYSELECT
                    || event == WM_LBUTTONDBLCLK
                    || event == NIN_BALLOONUSERCLICK
                {
                    show(state)
                }
                if event == WM_CONTEXTMENU || event == WM_RBUTTONUP {
                    let menu = CreatePopupMenu();
                    if !menu.is_null() {
                        AppendMenuW(menu, MF_STRING, 1, wide("에브리백업 열기").as_ptr());
                        AppendMenuW(menu, MF_STRING, 2, wide("현재 작업 취소").as_ptr());
                        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
                        AppendMenuW(menu, MF_STRING, 3, wide("종료 (예약 중지)").as_ptr());
                        let mut p: POINT = zeroed();
                        GetCursorPos(&mut p);
                        SetForegroundWindow(hwnd);
                        let selected = TrackPopupMenu(
                            menu,
                            TPM_RETURNCMD | TPM_NONOTIFY,
                            p.x,
                            p.y,
                            0,
                            hwnd,
                            ptr::null(),
                        );
                        DestroyMenu(menu);
                        if selected > 0 {
                            PostMessageW(hwnd, WM_COMMAND, selected as usize, 0);
                        }
                        PostMessageW(hwnd, WM_NULL, 0, 0);
                    }
                }
                0
            }
            WM_COMMAND => {
                match w & 0xffff {
                    1 => show(state),
                    2 => {
                        state.controls.cancel.store(true, Ordering::SeqCst);
                        show(state)
                    }
                    3 => {
                        state.controls.quit.store(true, Ordering::SeqCst);
                        show(state)
                    }
                    4 => {
                        state.controls.hides.fetch_add(1, Ordering::SeqCst);
                        state
                            .ctx
                            .send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        SetTimer(hwnd, 1, 250, None);
                    }
                    5 => {
                        // Update: close normally. A hidden window gets no frames, so it must
                        // be shown to process the request, but without taking the focus.
                        state.controls.quit.store(true, Ordering::SeqCst);
                        ShowWindowAsync(state.main_window as HWND, SW_SHOWNOACTIVATE);
                        state
                            .ctx
                            .send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        state.ctx.request_repaint();
                    }
                    _ => {}
                }
                0
            }
            WM_TIMER if w == RETRY => {
                ensure(hwnd, state);
                0
            }
            WM_TIMER => {
                KillTimer(hwnd, 1);
                show(state);
                0
            }
            NOTICE => {
                while let Ok((title, message, success)) = state.notices.try_recv() {
                    let mut data = icon(hwnd);
                    data.uFlags = NIF_INFO | NIF_REALTIME;
                    fill(&mut data.szInfoTitle, &title);
                    fill(&mut data.szInfo, &message);
                    data.dwInfoFlags =
                        if success { NIIF_INFO } else { NIIF_WARNING } | NIIF_RESPECT_QUIET_TIME;
                    Shell_NotifyIconW(NIM_MODIFY, &data);
                }
                0
            }
            WM_CLOSE => {
                Shell_NotifyIconW(NIM_DELETE, &icon(hwnd));
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
    impl Desktop {
        pub fn new(ctx: egui::Context, data: &std::path::Path, main_window: usize) -> Result<Self> {
            if main_window == 0 {
                bail!("Windows 창 핸들을 사용할 수 없습니다.")
            }
            unsafe {
                for (kind, size) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
                    SendMessageW(
                        main_window as HWND,
                        WM_SETICON,
                        kind as usize,
                        app_icon(size) as isize,
                    );
                }
            }
            let class = class_name(data);
            let controls = Controls::default();
            let c = controls.clone();
            let (tx, rx) = mpsc::sync_channel(8);
            let (ready_tx, ready_rx) = mpsc::sync_channel(1);
            let thread = thread::spawn(move || unsafe {
                let instance = GetModuleHandleW(ptr::null());
                let mut wc: WNDCLASSW = zeroed();
                wc.lpfnWndProc = Some(proc);
                wc.hInstance = instance;
                wc.lpszClassName = class.as_ptr();
                if RegisterClassW(&wc) == 0 {
                    let _ = ready_tx.send(Err("트레이 창 등록 실패"));
                    return;
                }
                let mut state = Box::new(State {
                    ctx,
                    main_window,
                    controls: c,
                    notices: rx,
                    taskbar: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
                });
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    instance,
                    (&mut *state as *mut State).cast(),
                );
                if hwnd.is_null() {
                    let _ = ready_tx.send(Err("트레이 창 생성 실패"));
                    UnregisterClassW(class.as_ptr(), instance);
                    return;
                }
                ensure(hwnd, &state);
                let _ = ready_tx.send(Ok(hwnd as usize));
                let mut msg: MSG = zeroed();
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                Shell_NotifyIconW(NIM_DELETE, &icon(hwnd));
                UnregisterClassW(class.as_ptr(), instance);
            });
            match ready_rx.recv()? {
                Ok(hwnd) => Ok(Self {
                    hwnd,
                    tx,
                    thread: Some(thread),
                    controls,
                }),
                Err(message) => {
                    let _ = thread.join();
                    bail!(message)
                }
            }
        }
        pub fn notifier(&self) -> everybackup_native::runtime::Notifier {
            let tx = self.tx.clone();
            let hwnd = self.hwnd;
            Arc::new(move |title, message, success| {
                if tx.try_send((title.into(), message.into(), success)).is_ok() {
                    unsafe {
                        PostMessageW(hwnd as HWND, NOTICE, 0, 0);
                    }
                }
            })
        }
        /// Asks the app to close for an update, from any thread.
        pub fn closer(&self) -> Arc<dyn Fn() + Send + Sync> {
            let hwnd = self.hwnd;
            Arc::new(move || unsafe {
                PostMessageW(hwnd as HWND, WM_COMMAND, 5, 0);
            })
        }
        pub fn smoke_show(&self) {
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_COMMAND, 4, 0);
            }
        }
    }
    /// Opens a page of the project in the default browser.
    pub fn open_page(url: &str) {
        if url.starts_with("https://github.com/Hogrima/EveryBackup/") {
            unsafe {
                ShellExecuteW(
                    ptr::null_mut(),
                    wide("open").as_ptr(),
                    wide(url).as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    SW_SHOWNORMAL,
                );
            }
        }
    }
    impl Drop for Desktop {
        fn drop(&mut self) {
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0);
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
}
#[cfg(windows)]
pub use windows::Desktop;
#[cfg(windows)]
pub use windows::{bring_existing, open_page};

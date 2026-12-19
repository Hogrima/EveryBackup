//! Application updates from the public GitHub releases.
//! check -> download -> SHA-256 -> wait until no backup runs -> helper replaces the app.
//! The helper is a copy of this executable: the installed file cannot be replaced while
//! it runs. Nothing about the user or the profile is sent.
use crate::{runtime::Notifier, store::Store};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
const REPO: &str = "Hogrima/EveryBackup";
const MAX_SETUP: u64 = 200 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 3600);
const RETRY: Duration = Duration::from_secs(3600);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    /// Downloaded and verified; waiting for a moment that interrupts nothing.
    Ready,
    Installing,
    Failed,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    setup: String,
    url: String,
}
#[derive(Clone, Default)]
pub struct State {
    pub phase: Phase,
    pub release: Option<Release>,
    pub message: String,
    pub checked_at: Option<chrono::DateTime<chrono::Local>>,
    pub percent: u8,
}
/// Strict `major.minor.patch`; anything else is never offered as an update.
pub fn version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.strip_prefix('v').unwrap_or(s);
    let parts: Vec<u32> = s
        .split('.')
        .map(|p| {
            (!p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse().ok())
                .flatten()
        })
        .collect::<Option<_>>()?;
    match parts[..] {
        [a, b, c] => Some((a, b, c)),
        _ => None,
    }
}
/// The release described by GitHub's JSON when it is newer than `current`.
/// The download address is built here, not taken from the response.
pub fn newer(json: &[u8], current: &str) -> Result<Option<Release>> {
    let v: serde_json::Value =
        serde_json::from_slice(json).context("릴리스 정보를 읽을 수 없습니다.")?;
    let tag = v["tag_name"].as_str().context("릴리스 버전이 없습니다.")?;
    let found = version(tag).with_context(|| format!("알 수 없는 버전 표기: {tag}"))?;
    if v["draft"] == true || v["prerelease"] == true {
        return Ok(None);
    }
    if found <= version(current).context("현재 버전 표기 오류")? {
        return Ok(None);
    }
    let number = format!("{}.{}.{}", found.0, found.1, found.2);
    let setup = format!("EveryBackup-Rust-Setup-{number}-x64.exe");
    let has = |name: &str| {
        v["assets"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x["name"] == name))
    };
    if !has(&setup) || !has(&format!("{setup}.sha256")) {
        bail!("{number} 릴리스에 설치 파일 또는 SHA-256 파일이 없습니다.")
    }
    Ok(Some(Release {
        notes: v["body"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(4000)
            .collect(),
        page: format!("https://github.com/{REPO}/releases/tag/{tag}"),
        url: format!("https://github.com/{REPO}/releases/download/{tag}/{setup}"),
        version: number,
        setup,
    }))
}
/// Streams a URL: (chunk, total size if known). Replaced by a local one in tests.
pub type Sink<'a> = &'a mut dyn FnMut(&[u8], Option<u64>) -> Result<()>;
pub type Fetch = Arc<dyn Fn(&str, Sink) -> Result<()> + Send + Sync>;
fn fetch_small(fetch: &Fetch, url: &str, limit: usize) -> Result<Vec<u8>> {
    let mut out = vec![];
    fetch(url, &mut |chunk, _| {
        out.extend_from_slice(chunk);
        if out.len() > limit {
            bail!("응답이 너무 큽니다.")
        }
        Ok(())
    })?;
    Ok(out)
}
pub fn check(fetch: &Fetch, current: &str) -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    newer(&fetch_small(fetch, &url, 2 * 1024 * 1024)?, current)
}
/// Downloads into `folder` and returns (setup path, SHA-256). A file whose hash differs
/// is deleted and never becomes runnable.
pub fn download(
    fetch: &Fetch,
    release: &Release,
    folder: &Path,
    progress: &dyn Fn(u8),
    stop: &AtomicBool,
) -> Result<(PathBuf, String)> {
    std::fs::create_dir_all(folder)?;
    let text = String::from_utf8(fetch_small(
        fetch,
        &format!("{}.sha256", release.url),
        1024,
    )?)?;
    let expected = text.split_whitespace().next().unwrap_or("").to_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("SHA-256 파일 형식이 잘못되었습니다.")
    }
    let part = folder.join(format!("{}.part", release.setup));
    let target = folder.join(&release.setup);
    let result = (|| {
        let mut file = std::fs::File::create(&part)?;
        let mut hash = Sha256::new();
        let mut size = 0u64;
        fetch(&release.url, &mut |chunk, total| {
            if stop.load(Ordering::Relaxed) {
                bail!("앱 종료로 내려받기를 중단했습니다.")
            }
            size += chunk.len() as u64;
            if size > MAX_SETUP {
                bail!("설치 파일이 너무 큽니다.")
            }
            hash.update(chunk);
            file.write_all(chunk)?;
            if let Some(total) = total.filter(|t| *t > 0) {
                progress((size * 100 / total).min(100) as u8);
            }
            Ok(())
        })?;
        file.sync_all()?;
        drop(file);
        let actual = format!("{:x}", hash.finalize());
        if actual != expected {
            bail!("내려받은 설치 파일의 SHA-256이 릴리스와 다릅니다. 설치하지 않았습니다.")
        }
        std::fs::rename(&part, &target)?;
        Ok((target.clone(), actual))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}
/// Folder of an installed copy. Portable and development builds return None: they have
/// no installer entry to replace.
pub fn install_dir(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    (exe.file_name()?.eq_ignore_ascii_case("EveryBackup.exe")
        && dir.join("Uninstall.exe").is_file())
    .then(|| dir.to_path_buf())
}

// ---- helper process -------------------------------------------------------------------
/// Written by the helper, read once by the next start of the app.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Outcome {
    pub version: String,
    pub ok: bool,
    pub message: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Plan {
    pub setup: PathBuf,
    pub sha256: String,
    pub install_dir: PathBuf,
    pub version: String,
    /// Start again hidden in the tray.
    pub hidden: bool,
    pub pid: u32,
}
pub const HELPER_FLAG: &str = "--apply-update";
pub const TRAY_FLAG: &str = "--tray";
fn folder(root: &Path) -> PathBuf {
    root.join("updates")
}
fn sha(p: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut std::fs::File::open(p)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}
/// Starts the helper from a copy in the profile. The caller must exit afterwards.
pub fn launch_helper(root: &Path, exe: &Path, plan: &Plan) -> Result<()> {
    let dir = folder(root);
    std::fs::create_dir_all(&dir)?;
    let helper = dir.join("everybackup-update-helper.exe");
    std::fs::copy(exe, &helper).context("업데이트 도우미 준비 실패")?;
    let file = dir.join("plan.json");
    std::fs::write(&file, serde_json::to_vec_pretty(plan)?)?;
    std::process::Command::new(&helper)
        .arg(HELPER_FLAG)
        .arg(&file)
        .current_dir(&dir)
        .spawn()
        .context("업데이트 도우미 실행 실패")?;
    Ok(())
}
/// Helper entry point: waits for the app, runs the installer silently, starts the app.
pub fn apply(plan_file: &Path) -> Result<Outcome> {
    let plan: Plan = serde_json::from_slice(&std::fs::read(plan_file)?)?;
    let dir = plan_file.parent().context("업데이트 폴더 없음")?;
    let app = plan.install_dir.join("EveryBackup.exe");
    let exited = wait_exit(plan.pid, Duration::from_secs(120));
    let result = (|| -> Result<()> {
        if !exited {
            bail!("실행 중인 앱이 종료되지 않아 업데이트하지 않았습니다.")
        }
        let before = sha(&app)?;
        if sha(&plan.setup)? != plan.sha256 {
            bail!("설치 파일이 확인 이후 바뀌어 실행하지 않았습니다.")
        }
        let mut command = std::process::Command::new(&plan.setup);
        command.arg("/S");
        // NSIS takes everything after /D= literally; it must be last and unquoted.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut raw = std::ffi::OsString::from("/D=");
            raw.push(&plan.install_dir);
            command.raw_arg(raw);
        }
        let status = command.status().context("설치 프로그램 실행 실패")?;
        if !status.success() {
            bail!("설치 프로그램이 실패했습니다 ({status}).")
        }
        if sha(&app)? == before {
            bail!("설치 프로그램이 앱 파일을 바꾸지 못했습니다.")
        }
        Ok(())
    })();
    let outcome = Outcome {
        version: plan.version.clone(),
        ok: result.is_ok(),
        message: match result {
            Ok(()) => format!("에브리백업 {}(으)로 업데이트했습니다.", plan.version),
            Err(e) => format!("업데이트 실패: {e:#}"),
        },
    };
    std::fs::write(
        dir.join("result.json"),
        serde_json::to_vec_pretty(&outcome)?,
    )?;
    // Schedules must come back even after a failed update.
    if exited {
        let mut command = std::process::Command::new(&app);
        if plan.hidden {
            command.arg(TRAY_FLAG);
        }
        command.current_dir(&plan.install_dir).spawn()?;
    }
    Ok(outcome)
}
/// Reads and removes the helper's result, then clears the download folder.
pub fn take_outcome(root: &Path) -> Option<Outcome> {
    let dir = folder(root);
    let outcome = std::fs::read(dir.join("result.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        // Only files this module creates; the helper itself may still be closing.
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "result.json"
            || name == "plan.json"
            || name == "everybackup-update-helper.exe"
            || name.starts_with("EveryBackup-Rust-Setup-")
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    outcome
}
#[cfg(windows)]
fn wait_exit(pid: u32, limit: Duration) -> bool {
    use windows_sys::Win32::{Foundation::*, System::Threading::*};
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if process.is_null() {
            return true;
        }
        let done = WaitForSingleObject(process, limit.as_millis() as u32) == WAIT_OBJECT_0;
        CloseHandle(process);
        done
    }
}
#[cfg(not(windows))]
fn wait_exit(_: u32, _: Duration) -> bool {
    false
}

// ---- background worker ----------------------------------------------------------------
/// What the updater needs to know about, and ask from, the running app.
#[derive(Clone)]
pub struct Host {
    pub current: String,
    pub exe: PathBuf,
    pub fetch: Fetch,
    /// Stops new backups; false while one is running or queued.
    pub hold: Arc<dyn Fn() -> bool + Send + Sync>,
    pub release: Arc<dyn Fn() + Send + Sync>,
    /// Asks the app to close normally.
    pub exit: Arc<dyn Fn() + Send + Sync>,
    /// The window is hidden in the tray.
    pub hidden: Arc<AtomicBool>,
    /// The editor has unsaved changes.
    pub dirty: Arc<AtomicBool>,
    pub notify: Notifier,
}
#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    check: AtomicBool,
    install: AtomicBool,
    stop: AtomicBool,
}
#[derive(Clone, Default)]
pub struct Updater(Arc<Shared>);
impl Updater {
    pub fn start(&self, root: PathBuf, host: Host, previous: Option<&Outcome>) {
        let shared = self.0.clone();
        // A version that just failed is offered again but not retried automatically.
        let blocked = previous.filter(|o| !o.ok).map(|o| o.version.clone());
        std::thread::spawn(move || {
            let Ok(store) = Store::open(&root) else {
                shared.set(|s| {
                    s.phase = Phase::Failed;
                    s.message = "업데이트 확인을 시작하지 못했습니다.".into();
                });
                return;
            };
            let mut worker = Worker {
                shared,
                host,
                root,
                blocked,
                notified: String::new(),
                ready: None,
                manual: false,
                // Not in the first seconds after login.
                next: Instant::now() + Duration::from_secs(20),
            };
            while !worker.shared.stop.load(Ordering::Relaxed) {
                let settings = store.settings();
                let (check, auto) = settings
                    .map(|s| (s.update_check, s.auto_update))
                    .unwrap_or((false, false));
                worker.step(check || auto, auto);
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }
    pub fn state(&self) -> State {
        self.0.state.lock().map(|s| s.clone()).unwrap_or_default()
    }
    pub fn check_now(&self) {
        self.0.check.store(true, Ordering::SeqCst);
    }
    pub fn install_now(&self) {
        self.0.install.store(true, Ordering::SeqCst);
    }
    pub fn stop(&self) {
        self.0.stop.store(true, Ordering::SeqCst);
    }
    #[cfg(feature = "ui-audit")]
    pub fn preview(&self, version: &str) {
        self.0.set(|s| {
            s.phase = Phase::Available;
            s.checked_at = Some(chrono::Local::now());
            s.release = Some(Release {
                version: version.into(),
                notes: String::new(),
                page: String::new(),
                setup: String::new(),
                url: String::new(),
            });
        });
    }
}
impl Shared {
    fn set(&self, f: impl FnOnce(&mut State)) {
        if let Ok(mut s) = self.state.lock() {
            f(&mut s)
        }
    }
}
/// One updater iteration at a time, so tests can drive it without waiting.
pub struct Worker {
    shared: Arc<Shared>,
    host: Host,
    root: PathBuf,
    blocked: Option<String>,
    notified: String,
    ready: Option<(PathBuf, String)>,
    manual: bool,
    next: Instant,
}
impl Worker {
    pub fn for_test(updater: &Updater, host: Host, root: PathBuf, blocked: Option<String>) -> Self {
        Self {
            shared: updater.0.clone(),
            host,
            root,
            blocked,
            notified: String::new(),
            ready: None,
            manual: false,
            next: Instant::now(),
        }
    }
    pub fn step(&mut self, scheduled: bool, auto: bool) {
        let asked = self.shared.check.swap(false, Ordering::SeqCst);
        if self.ready.is_none() && (asked || (scheduled && Instant::now() >= self.next)) {
            self.check(asked, auto);
        }
        let Some(release) = self
            .shared
            .state
            .lock()
            .ok()
            .and_then(|s| s.release.clone())
        else {
            self.shared.install.store(false, Ordering::SeqCst);
            return;
        };
        if self.shared.install.swap(false, Ordering::SeqCst) {
            self.manual = true;
        }
        let automatic = auto && self.blocked.as_ref() != Some(&release.version);
        if !self.manual && !automatic {
            return;
        }
        let Some(dir) = install_dir(&self.host.exe) else {
            self.manual = false;
            return;
        };
        if self.ready.is_none() {
            self.fetch(&release);
        }
        if self.ready.is_some() {
            self.install(&release, &dir);
        }
    }
    fn check(&mut self, asked: bool, auto: bool) {
        self.shared.set(|s| s.phase = Phase::Checking);
        let result = check(&self.host.fetch, &self.host.current);
        self.next = Instant::now() + if result.is_ok() { DAY } else { RETRY };
        let found = match result {
            Ok(found) => found,
            Err(e) => {
                self.shared.set(|s| {
                    s.phase = if s.release.is_some() {
                        Phase::Available
                    } else {
                        Phase::Failed
                    };
                    s.message = format!("업데이트를 확인하지 못했습니다: {e:#}");
                });
                return;
            }
        };
        self.shared.set(|s| {
            s.checked_at = Some(chrono::Local::now());
            s.message.clear();
            s.phase = if found.is_some() {
                Phase::Available
            } else {
                Phase::UpToDate
            };
            s.release = found.clone();
        });
        if let Some(r) = found {
            // Once per version and run; the window already shows a manual check.
            if !asked && self.notified != r.version {
                self.notified = r.version.clone();
                let text = if auto && install_dir(&self.host.exe).is_some() {
                    "백업이 없고 창이 닫혀 있을 때 자동으로 설치합니다."
                } else {
                    "에브리백업을 열어 '지금 업데이트'를 누르세요."
                };
                (self.host.notify)(&format!("새 버전 {}", r.version), text, true);
            }
        }
    }
    fn fetch(&mut self, release: &Release) {
        self.shared.set(|s| {
            s.phase = Phase::Downloading;
            s.percent = 0;
            s.message.clear();
        });
        let shared = self.shared.clone();
        match download(
            &self.host.fetch,
            release,
            &folder(&self.root),
            &|p| shared.set(|s| s.percent = p),
            &self.shared.stop,
        ) {
            Ok(v) => {
                self.ready = Some(v);
                self.shared.set(|s| s.phase = Phase::Ready);
            }
            Err(e) => self.failed(release, format!("업데이트를 내려받지 못했습니다: {e:#}")),
        }
    }
    fn failed(&mut self, release: &Release, message: String) {
        // Do not hammer the server or the installer; the user can press the button again.
        self.blocked = Some(release.version.clone());
        self.manual = false;
        self.ready = None;
        self.shared.set(|s| {
            s.phase = Phase::Failed;
            s.message = message;
        });
    }
    fn install(&mut self, release: &Release, dir: &Path) {
        let hidden = self.host.hidden.load(Ordering::SeqCst);
        if self.host.dirty.load(Ordering::SeqCst) || !(self.manual || hidden) {
            return;
        }
        if !(self.host.hold)() {
            return;
        }
        let (setup, sha256) = self.ready.clone().unwrap();
        let plan = Plan {
            setup,
            sha256,
            install_dir: dir.into(),
            version: release.version.clone(),
            hidden: hidden && !self.manual,
            pid: std::process::id(),
        };
        match launch_helper(&self.root, &self.host.exe, &plan) {
            Ok(()) => {
                self.shared.set(|s| s.phase = Phase::Installing);
                self.shared.stop.store(true, Ordering::SeqCst);
                (self.host.exit)();
            }
            Err(e) => {
                (self.host.release)();
                self.failed(release, format!("{e:#}"));
            }
        }
    }
}

// ---- HTTPS (WinHTTP: system TLS, certificates and proxy) --------------------------------
#[cfg(windows)]
pub fn https() -> Fetch {
    Arc::new(|url, sink| winhttp::get(url, sink))
}
#[cfg(windows)]
mod winhttp {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    fn fail(what: &str) -> anyhow::Error {
        let e = std::io::Error::last_os_error();
        anyhow::anyhow!("{what} (오류 {})", e.raw_os_error().unwrap_or(0))
    }
    fn open(h: *mut core::ffi::c_void, what: &str) -> Result<Handle> {
        if h.is_null() {
            return Err(fail(what));
        }
        Ok(Handle(h))
    }
    pub fn get(url: &str, sink: Sink) -> Result<()> {
        let rest = url
            .strip_prefix("https://")
            .context("HTTPS 주소만 사용할 수 있습니다.")?;
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let agent = wide(concat!("EveryBackup-Updater/", env!("CARGO_PKG_VERSION")));
        let (host, path, verb) = (wide(host), wide(path), wide("GET"));
        let net = "인터넷 연결을 확인하세요";
        unsafe {
            let session = open(
                WinHttpOpen(
                    agent.as_ptr(),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    null(),
                    null(),
                    0,
                ),
                "WinHTTP 초기화 실패",
            )?;
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000);
            let connection = open(WinHttpConnect(session.0, host.as_ptr(), 443, 0), net)?;
            // Redirects from HTTPS to HTTP are refused by WinHTTP's default policy.
            let request = open(
                WinHttpOpenRequest(
                    connection.0,
                    verb.as_ptr(),
                    path.as_ptr(),
                    null(),
                    null(),
                    null(),
                    WINHTTP_FLAG_SECURE,
                ),
                net,
            )?;
            if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(request.0, null_mut()) == 0
            {
                return Err(fail(net));
            }
            let number = |what: u32| -> Option<u32> {
                let (mut value, mut size) = (0u32, 4u32);
                (WinHttpQueryHeaders(
                    request.0,
                    what | WINHTTP_QUERY_FLAG_NUMBER,
                    null(),
                    (&mut value as *mut u32).cast(),
                    &mut size,
                    null_mut(),
                ) != 0)
                    .then_some(value)
            };
            match number(WINHTTP_QUERY_STATUS_CODE) {
                Some(200) => {}
                Some(403 | 429) => bail!("GitHub 요청 한도를 넘었습니다. 잠시 뒤 다시 시도하세요."),
                code => bail!("서버 응답 오류 {}", code.unwrap_or(0)),
            }
            let total = number(WINHTTP_QUERY_CONTENT_LENGTH).map(u64::from);
            let mut received = 0u64;
            let mut buffer = vec![0u8; 64 * 1024];
            loop {
                let mut n = 0u32;
                if WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut n,
                ) == 0
                {
                    return Err(fail("내려받기가 끊겼습니다"));
                }
                if n == 0 {
                    break;
                }
                received += n as u64;
                sink(&buffer[..n as usize], total)?;
            }
            if total.is_some_and(|t| t != received) {
                bail!("내려받기가 중간에 끝났습니다.")
            }
        }
        Ok(())
    }
}

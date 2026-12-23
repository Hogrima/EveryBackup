use crate::{
    locate::{self, gone},
    model::*,
    naming::*,
};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant, UNIX_EPOCH},
};
pub type Cancel = Arc<AtomicBool>;
fn checked(c: &Cancel) -> Result<()> {
    if c.load(Ordering::Relaxed) {
        bail!("사용자가 작업을 취소했습니다.")
    }
    Ok(())
}
pub fn plain(p: &Path) -> Result<()> {
    if !p.is_absolute() {
        bail!("절대 경로가 필요합니다.")
    }
    for ancestor in p.ancestors() {
        let m = fs::symlink_metadata(ancestor)?;
        if m.file_type().is_symlink() {
            bail!("링크·정션은 허용되지 않습니다: {}", p.display())
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                bail!("Reparse 경로는 허용되지 않습니다.")
            }
        }
    }
    Ok(())
}
fn within(root: &Path, p: &Path) -> bool {
    fn normalized(p: &Path) -> PathBuf {
        let raw = p.to_string_lossy();
        #[cfg(windows)]
        let raw = raw.replace('/', "\\");
        let text = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{unc}")
        } else {
            raw.trim_start_matches(r"\\?\").to_string()
        };
        PathBuf::from(text.to_lowercase())
    }
    normalized(p).starts_with(normalized(root))
}
fn canonical_future(p: &Path) -> Result<PathBuf> {
    if !p.is_absolute() {
        bail!("절대 경로가 필요합니다.")
    }
    let mut ancestor = p;
    let mut tail = vec![];
    while !ancestor.exists() {
        let name = ancestor
            .file_name()
            .context("복원 경로를 정규화할 수 없습니다.")?;
        safe_component(&name.to_string_lossy())?;
        tail.push(name.to_os_string());
        ancestor = ancestor.parent().context("복원 경로 루트가 없습니다.")?;
    }
    plain(ancestor)?;
    let mut canonical = fs::canonicalize(ancestor)?;
    for name in tail.into_iter().rev() {
        canonical.push(name)
    }
    Ok(canonical)
}
fn key(k: &str) -> Result<()> {
    if k.contains('\\') || k.starts_with('/') || k.split('/').any(|c| safe_component(c).is_err()) {
        bail!("잘못된 백업 상대 경로: {k}")
    }
    Ok(())
}
fn sha(p: &Path, c: &Cancel) -> Result<String> {
    let mut f = File::open(p)?;
    let mut hash = Sha256::new();
    let mut b = vec![0; 1024 * 1024];
    loop {
        checked(c)?;
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        hash.update(&b[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn json_write(p: &Path, v: &impl serde::Serialize) -> Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(p)?;
    serde_json::to_writer_pretty(&mut f, v)?;
    f.sync_all()?;
    Ok(())
}
pub fn load(p: &Path) -> Result<Manifest> {
    plain(p)?;
    let m: Manifest = serde_json::from_reader(File::open(p)?)?;
    if !(1..=3).contains(&m.version) {
        bail!("지원하지 않는 매니페스트 버전입니다.")
    }
    validate(&m)?;
    Ok(m)
}
fn validate(m: &Manifest) -> Result<()> {
    if !["full", "incremental", "differential"].contains(&m.kind.as_str())
        || !["none", "zip", "7z"].contains(&m.format.as_str())
    {
        bail!("매니페스트 유형/압축 형식이 잘못되었습니다.");
    }
    uuid::Uuid::parse_str(&m.run_id)?;
    uuid::Uuid::parse_str(&m.task_id)?;
    uuid::Uuid::parse_str(&m.base_full_id)?;
    if let Some(parent) = &m.parent_id {
        uuid::Uuid::parse_str(parent)?;
    }
    let mut seen = HashSet::new();
    let mut files = HashSet::new();
    for f in &m.files {
        key(&f.key)?;
        if !seen.insert(f.key.to_lowercase()) {
            bail!("파일 경로 충돌")
        }
        if f.sha256.len() != 64 || !f.sha256.bytes().all(|c| c.is_ascii_hexdigit()) {
            bail!("잘못된 파일 해시")
        }
        files.insert(f.key.clone());
    }
    let copied: HashSet<_> = m.copied.iter().collect();
    if copied.len() != m.copied.len() || m.copied.iter().any(|k| !files.contains(k)) {
        bail!("잘못된 복사 목록")
    }
    for k in &m.deleted {
        key(k)?;
        if files.contains(k) {
            bail!("삭제 목록 충돌")
        }
    }
    if m.kind == "full"
        && (m.parent_id.is_some() || m.base_full_id != m.run_id || m.copied.len() != m.files.len())
    {
        bail!("Full 기준점이 잘못되었습니다.")
    }
    if let Some(id) = &m.secret_id {
        uuid::Uuid::parse_str(id)?;
        if m.format == "none" {
            bail!("폴더 세트에는 비밀번호가 없습니다.")
        }
    }
    for k in &m.skipped {
        key(k)?;
    }
    match (&m.payload_roots, m.version) {
        (None, 3) | (Some(_), 1 | 2) => bail!("매니페스트 배치 정보가 버전과 맞지 않습니다."),
        (Some(roots), _) => {
            if roots.len() != m.source_roots.len() {
                bail!("원본 배치 정보 개수가 다릅니다.")
            }
            for prefix in roots.iter().filter(|p| !p.is_empty()) {
                safe_component(prefix)?;
            }
            let mut paths = HashSet::new();
            for f in &m.files {
                let p = payload_rel(m, &f.key)?;
                if p.is_empty() || !paths.insert(p.to_lowercase()) {
                    bail!("압축/폴더 내부 경로 충돌")
                }
                key(&p)?;
            }
        }
        _ => {}
    }
    for d in &m.directories {
        key(&d.key)?;
        let mut p = Path::new(&d.key);
        loop {
            if files.contains(&p.to_string_lossy().replace('\\', "/")) {
                bail!("파일/폴더 충돌")
            }
            match p.parent() {
                Some(a) if !a.as_os_str().is_empty() => p = a,
                _ => break,
            }
        }
    }
    Ok(())
}
/// Ends the messages about paths the user has to correct; the dashboard offers the button.
pub const FIX_PATHS: &str = "작업 편집 2단계에서 다시 지정하세요.";
type Chain = Vec<(Manifest, PathBuf)>;
/// The sets needed to restore `id`, oldest first, with their current data location.
pub fn chain(id: &str, runs: &[Run]) -> Result<Chain> {
    match find_chain(id, runs)? {
        Ok(chain) => Ok(chain),
        Err(missing) => bail!(
            "백업 세트를 찾을 수 없습니다: {}. 백업 폴더를 옮겼다면 복원 화면의 '옮긴 백업 찾기'로 새 위치를 지정하세요.",
            missing.display()
        ),
    }
}
/// One set with its current data location, or the path that no longer exists.
pub fn find_set(r: &Run) -> Result<std::result::Result<(Manifest, PathBuf), PathBuf>> {
    let p = PathBuf::from(r.manifest_path.as_ref().context("매니페스트 경로 없음")?);
    if gone(&p)? {
        return Ok(Err(p));
    }
    let mut m = load(&p)?;
    if m.run_id != r.id || m.task_id != r.task_id {
        bail!("백업 ID 불일치")
    }
    if let Some(payload) = locate::payload(r, &m, &p) {
        if gone(&payload)? {
            return Ok(Err(payload));
        }
        m.payload_path = Some(payload.to_string_lossy().into());
    }
    Ok(Ok((m, p)))
}
/// Inner Err = a manifest or its data is no longer at that path. Damaged or inconsistent
/// sets are an outer error.
pub fn find_chain(id: &str, runs: &[Run]) -> Result<std::result::Result<Chain, PathBuf>> {
    let mut seen = HashSet::new();
    let mut current = id.to_string();
    let mut out: Vec<(Manifest, PathBuf)> = vec![];
    loop {
        if !seen.insert(current.clone()) {
            bail!("백업 체인 순환")
        }
        let r = runs
            .iter()
            .find(|r| r.id == current)
            .context("부모 이력이 없습니다.")?;
        let (m, p) = match find_set(r)? {
            Ok(set) => set,
            Err(missing) => return Ok(Err(missing)),
        };
        if let Some((target, _)) = out.first() {
            if target.task_id != m.task_id
                || target.base_full_id != m.base_full_id
                || target.fingerprint != m.fingerprint
            {
                bail!("혼합된 작업/기준점")
            }
        }
        let full = m.kind == "full";
        let next = m.parent_id.clone();
        out.push((m, p));
        if full {
            break;
        }
        current = next.context("부모 ID 누락")?;
    }
    out.reverse();
    Ok(Ok(out))
}
/// Modification times are f64 milliseconds (about 0.25µs precision at current dates).
/// Compare within 1µs so a JSON round trip never turns an unchanged file into a change.
fn same_time(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}
fn mtime(m: &fs::Metadata) -> f64 {
    m.modified()
        .unwrap_or(UNIX_EPOCH)
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}
thread_local! {
    static GLOBS: std::cell::RefCell<HashMap<String, globset::GlobMatcher>> = std::cell::RefCell::new(HashMap::new());
    static REGEXES: std::cell::RefCell<HashMap<String, regex::Regex>> = std::cell::RefCell::new(HashMap::new());
}
fn glob_match(pattern: &str, path: &Path) -> Result<bool> {
    GLOBS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(pattern) {
            cache.insert(
                pattern.into(),
                globset::GlobBuilder::new(pattern)
                    .literal_separator(false)
                    .case_insensitive(true)
                    .build()?
                    .compile_matcher(),
            );
        }
        Ok(cache[pattern].is_match(path))
    })
}
fn regex_match(pattern: &str, path: &str) -> Result<bool> {
    REGEXES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(pattern) {
            cache.insert(
                pattern.into(),
                regex::RegexBuilder::new(pattern)
                    .case_insensitive(true)
                    .size_limit(2 * 1024 * 1024)
                    .build()?,
            );
        }
        Ok(cache[pattern].is_match(path))
    })
}
fn included(t: &Task, relative: &str, size: u64, ms: f64) -> Result<bool> {
    let mut any = false;
    let mut hit = false;
    for rule in &t.filters {
        let yes = match rule["kind"].as_str().unwrap_or("") {
            "glob" => glob_match(rule["pattern"].as_str().unwrap_or(""), Path::new(relative))?,
            "regex" => regex_match(rule["pattern"].as_str().unwrap_or(""), relative)?,
            "size" => {
                rule["minSize"].as_u64().is_none_or(|n| size >= n)
                    && rule["maxSize"].as_u64().is_none_or(|n| size <= n)
            }
            "date" => {
                let bound = |name: &str| -> Result<Option<f64>> {
                    match rule[name].as_str().filter(|s| !s.is_empty()) {
                        Some(value) => Ok(Some(
                            chrono::DateTime::parse_from_rfc3339(value)?.timestamp_millis() as f64,
                        )),
                        None => Ok(None),
                    }
                };
                let min = bound("minDate")?;
                let max = bound("maxDate")?;
                if min.zip(max).is_some_and(|(a, b)| a > b) {
                    bail!("날짜 필터 범위가 잘못되었습니다.");
                }
                min.is_none_or(|n| ms >= n) && max.is_none_or(|n| ms <= n)
            }
            _ => bail!("지원하지 않는 필터"),
        };
        if rule["type"] == "include" {
            any = true;
            hit |= yes;
        } else if yes {
            return Ok(false);
        }
    }
    Ok(!any || hit)
}
/// Cached (size, mtime, sha) from earlier manifests: unchanged files are not re-read.
type HashCache<'a> = HashMap<&'a str, &'a Entry>;
struct Scan<'a> {
    files: Vec<Entry>,
    dirs: Vec<Directory>,
    warnings: Vec<String>,
    /// Keys (files) or key prefixes (unreadable folders) that were not scanned this run.
    skipped: Vec<String>,
    /// Files compared by content (hashed during the scan), e.g. open Access backends.
    content_checked: HashSet<String>,
    cache: &'a HashCache<'a>,
    skip_errors: bool,
    /// Exclusions compiled for the source being walked.
    rules: crate::exclude::Rules,
}
impl Scan<'_> {
    fn problem(&mut self, key: &str, path: &Path, e: anyhow::Error) -> Result<()> {
        if !self.skip_errors {
            return Err(e.context(format!("원본 읽기 실패: {}", path.display())));
        }
        self.warnings
            .push(format!("건너뜀 {}: {e}", path.display()));
        self.skipped.push(key.to_string());
        Ok(())
    }
}
fn walk(
    t: &Task,
    root: &Path,
    p: &Path,
    ns: &str,
    scan: &mut Scan,
    c: &Cancel,
    progress: &dyn Fn(String),
) -> Result<()> {
    checked(c)?;
    let rel = if root.is_file() {
        p.file_name().unwrap().to_string_lossy().into_owned()
    } else {
        p.strip_prefix(root)?.to_string_lossy().replace('\\', "/")
    };
    // Before `plain`: an excluded junction or unreadable folder must not stop the backup.
    if scan.rules.matches(&rel, p) {
        return Ok(());
    }
    plain(p)?;
    let k = if rel.is_empty() {
        ns.into()
    } else {
        format!("{ns}/{rel}")
    };
    let meta = match fs::metadata(p) {
        Ok(m) => m,
        Err(e) if p != root => return scan.problem(&k, p, e.into()),
        Err(e) => return Err(e.into()),
    };
    if meta.is_dir() {
        let items = match fs::read_dir(p) {
            Ok(items) => items,
            Err(e) if p != root => return scan.problem(&k, p, e.into()),
            Err(e) => return Err(e.into()),
        };
        scan.dirs.push(Directory {
            key: k,
            mtime_ms: mtime(&meta),
        });
        progress(format!("원본 검사: {}", p.display()));
        for item in items {
            let path = item?.path();
            if !t.recursive && path.is_dir() {
                continue;
            }
            walk(t, root, &path, ns, scan, c, progress)?;
        }
    } else if meta.is_file() && included(t, &rel, meta.len(), mtime(&meta))? {
        key(&k)?;
        let ms = mtime(&meta);
        let name = Path::new(p.file_name().unwrap_or_default());
        let mut by_content = false;
        for pattern in &t.content_check {
            by_content |= glob_match(pattern, name)?;
        }
        let sha = if by_content {
            // Kept open all day (Access backend): the modified time may lag behind the
            // content, so compare the bytes themselves.
            progress(format!("사용 중 파일 내용 비교: {}", p.display()));
            match source_sha(p, c)? {
                Ok(sha) => {
                    scan.content_checked.insert(k.clone());
                    sha
                }
                Err(e) => return scan.problem(&k, p, anyhow::anyhow!(e)),
            }
        } else {
            // Same size and modification time as the last scan: reuse the hash instead
            // of re-reading the whole source every hour. Changed/new files are hashed
            // while copying, so each changed byte is read once.
            scan.cache
                .get(k.as_str())
                .filter(|e| e.size == meta.len() && same_time(e.mtime_ms, ms))
                .map(|e| e.sha256.clone())
                .unwrap_or_default()
        };
        scan.files.push(Entry {
            key: k,
            source: p.to_string_lossy().into(),
            relative_path: rel,
            size: meta.len(),
            mtime_ms: ms,
            sha256: sha,
        });
    }
    Ok(())
}
fn copy(
    source: &Path,
    target: &Path,
    expected: &Entry,
    c: &Cancel,
    progress: &dyn Fn(String),
) -> Result<()> {
    plain(source)?;
    plain(target.parent().unwrap())?;
    let mut input = File::open(source)?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let mut buffer = vec![0; 1024 * 1024];
    let mut size = 0;
    loop {
        checked(c)?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        output.write_all(&buffer[..n])?;
        size += n as u64;
        progress(format!(
            "파일 복사: {} · {} / {} 바이트",
            expected.key, size, expected.size
        ));
    }
    output.sync_all()?;
    drop(output);
    if size != expected.size || sha(target, c)? != expected.sha256 {
        bail!("저장 바이트 검증 실패: {}", expected.key)
    }
    filetime::set_file_mtime(
        target,
        filetime::FileTime::from_unix_time(
            (expected.mtime_ms / 1000.0) as i64,
            ((expected.mtime_ms % 1000.0) * 1_000_000.0) as u32,
        ),
    )?;
    Ok(())
}
/// Reads a source chunk, retrying briefly: a program that keeps the file open (Access
/// backend, Excel) may hold a short byte-range lock while it writes.
fn read_retry(input: &mut File, buffer: &mut [u8], pos: u64, c: &Cancel) -> std::io::Result<usize> {
    use std::io::{Seek, SeekFrom};
    let mut attempt = 0;
    loop {
        match input.read(buffer) {
            Ok(n) => return Ok(n),
            Err(e) if attempt < 5 && !c.load(Ordering::Relaxed) => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(300));
                input.seek(SeekFrom::Start(pos))?;
                let _ = e;
            }
            Err(e) => return Err(e),
        }
    }
}
/// Hashes a source file that may be open in another program (shared read/write).
/// Inner Err = source problem the file policy may skip.
fn source_sha(p: &Path, c: &Cancel) -> Result<std::result::Result<String, String>> {
    let mut f = match File::open(p) {
        Ok(f) => f,
        Err(e) => return Ok(Err(format!("열 수 없음 ({e})"))),
    };
    let mut hash = Sha256::new();
    let mut b = vec![0; 1024 * 1024];
    let mut pos = 0;
    loop {
        checked(c)?;
        let n = match read_retry(&mut f, &mut b, pos, c) {
            Ok(n) => n,
            Err(e) => return Ok(Err(format!("읽기 실패 ({e})"))),
        };
        if n == 0 {
            break;
        }
        hash.update(&b[..n]);
        pos += n as u64;
    }
    Ok(Ok(format!("{:x}", hash.finalize())))
}
/// Copies a source file into staging while hashing the source stream, then re-reads the
/// staged bytes. Files kept open by other programs (Access backends) are copied in their
/// current state: a change during the copy is accepted, the entry records the bytes that
/// were actually stored, and the scan-time modification time is kept so the next run
/// copies the file again. Outer error = fatal (target/cancel); inner Err = the source
/// could not be opened/read at all (e.g. exclusive lock), which the file policy may skip.
/// Ok(true) = the file changed while it was being copied.
fn copy_source(
    entry: &mut Entry,
    target: &Path,
    c: &Cancel,
    progress: &dyn Fn(String),
) -> Result<std::result::Result<bool, String>> {
    let source = Path::new(&entry.source);
    plain(target.parent().unwrap())?;
    // std opens with FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE and read-only
    // access, so a backend open for writing in Access stays usable during the backup.
    let mut input = match File::open(source) {
        Ok(f) => f,
        Err(e) => return Ok(Err(format!("열 수 없음 ({e})"))),
    };
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let mut buffer = vec![0; 1024 * 1024];
    let mut size = 0;
    let mut hash = Sha256::new();
    loop {
        checked(c)?;
        let n = match read_retry(&mut input, &mut buffer, size, c) {
            Ok(n) => n,
            Err(e) => return Ok(Err(format!("읽기 실패 ({e})"))),
        };
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        output.write_all(&buffer[..n])?;
        size += n as u64;
        progress(format!(
            "파일 복사: {} · {} / {} 바이트",
            entry.key, size, entry.size
        ));
    }
    output.sync_all()?;
    drop(output);
    let changed = match fs::metadata(source) {
        Ok(after) => {
            size != entry.size || after.len() != size || !same_time(mtime(&after), entry.mtime_ms)
        }
        Err(_) => true,
    };
    let digest = format!("{:x}", hash.finalize());
    if sha(target, c)? != digest {
        bail!("저장 바이트 검증 실패: {}", entry.key)
    }
    entry.size = size;
    entry.sha256 = digest;
    filetime::set_file_mtime(
        target,
        filetime::FileTime::from_unix_time(
            (entry.mtime_ms / 1000.0) as i64,
            ((entry.mtime_ms % 1000.0) * 1_000_000.0) as u32,
        ),
    )?;
    Ok(Ok(changed))
}
/// Resolved payload layout for a task.
pub fn resolved_layout(t: &Task) -> &str {
    match t.payload_layout.as_str() {
        "auto" | "" => {
            if t.compression.format == "none" {
                "contents"
            } else {
                "rootFolder"
            }
        }
        other => other,
    }
}
/// Maps an internal key (`sNNN/relative`) to its path inside the payload.
fn map_path(roots: Option<&[String]>, k: &str) -> Result<String> {
    let Some(roots) = roots else {
        return Ok(format!("data/{k}"));
    };
    let (ns, rest) = match k.split_once('/') {
        Some((a, b)) => (a, Some(b)),
        None => (k, None),
    };
    let index: usize = ns
        .strip_prefix('s')
        .filter(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok())
        .context("잘못된 원본 번호")?;
    let prefix = roots.get(index).context("원본 배치 정보 없음")?;
    Ok(match (prefix.is_empty(), rest) {
        (true, Some(r)) => r.to_string(),
        (true, None) => String::new(),
        (false, Some(r)) => format!("{prefix}/{r}"),
        (false, None) => prefix.clone(),
    })
}
fn payload_rel(m: &Manifest, k: &str) -> Result<String> {
    map_path(m.payload_roots.as_deref(), k)
}
#[cfg(windows)]
fn hide(p: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let a = GetFileAttributesW(wide.as_ptr());
        if a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_HIDDEN == 0 {
            SetFileAttributesW(wide.as_ptr(), a | FILE_ATTRIBUTE_HIDDEN);
        }
    }
}
#[cfg(not(windows))]
fn hide(_p: &Path) {}
/// Runs 7-Zip/other tools with shell:false semantics. `password` goes to stdin only
/// (never argv). Without a password stdin is closed, so an unexpected password prompt
/// fails immediately instead of waiting until the timeout.
fn process(
    exe: &str,
    args: &[String],
    cwd: &Path,
    c: &Cancel,
    timeout: u64,
    password: Option<&str>,
) -> Result<String> {
    let log = cwd.join(format!(".process-{}.log", uuid::Uuid::new_v4()));
    let capture = args.first().is_some_and(|a| a == "l") && args.iter().any(|a| a == "-slt");
    let mut command = Command::new(exe);
    command.args(args).current_dir(cwd);
    if capture {
        let f = OpenOptions::new().write(true).create_new(true).open(&log)?;
        command
            .stdout(Stdio::from(f.try_clone()?))
            .stderr(Stdio::from(f));
    } else {
        command.stdout(Stdio::null()).stderr(Stdio::null());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command.stdin(if password.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    let mut child = command.spawn().context("외부 실행 파일 시작 실패")?;
    if let (Some(pw), Some(mut input)) = (password, child.stdin.take()) {
        // A broken pipe means 7-Zip did not ask; the exit code decides the outcome.
        let _ = input.write_all(format!("{pw}\n").as_bytes());
    }
    let started = Instant::now();
    let outcome = loop {
        let oversized = capture && fs::metadata(&log).is_ok_and(|m| m.len() > 64 * 1024 * 1024);
        if c.load(Ordering::Relaxed)
            || started.elapsed() > Duration::from_millis(timeout)
            || oversized
        {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let exe = PathBuf::from(
                    std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
                )
                .join("System32/taskkill.exe");
                let _ = Command::new(exe)
                    .args(["/PID", &child.id().to_string(), "/T", "/F"])
                    .creation_flags(0x08000000)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = child.kill();
            let _ = child.wait();
            break Err(anyhow::anyhow!(if oversized {
                "압축 목록 크기 한도 초과"
            } else {
                "작업 취소 또는 외부 실행 시간 초과"
            }));
        }
        if let Some(status) = child.try_wait()? {
            break if status.success() {
                Ok(())
            } else {
                Err(anyhow::anyhow!("외부 실행 종료 코드: {status}"))
            };
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let text = if capture && fs::metadata(&log).is_ok_and(|m| m.len() <= 64 * 1024 * 1024) {
        fs::read_to_string(&log).unwrap_or_default()
    } else {
        String::new()
    };
    let _ = fs::remove_file(log);
    outcome?;
    Ok(text)
}
fn events(t: &Task, stage: &str, c: &Cancel, working: &Path) -> Result<Vec<String>> {
    let mut warnings = vec![];
    for e in &t.events {
        if e["stage"] != stage {
            continue;
        }
        let mut exe = e["executable"].as_str().unwrap_or("").to_owned();
        let mut args: Vec<String> = e["args"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|x| x.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        match e["kind"].as_str().unwrap_or("") {
            "execute" => {}
            "service-start" | "service-stop" => {
                exe = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into())
                    + r"\System32\sc.exe";
                args.insert(
                    0,
                    if e["kind"] == "service-start" {
                        "start"
                    } else {
                        "stop"
                    }
                    .into(),
                );
            }
            _ => bail!("지원하지 않는 이벤트"),
        };
        if !Path::new(&exe).is_absolute() {
            bail!("이벤트 실행 파일은 절대 경로여야 합니다.")
        }
        if let Err(err) = process(
            &exe,
            &args,
            working,
            c,
            e["timeoutMs"].as_u64().unwrap_or(30000),
            None,
        ) {
            if e["onFailure"] == "continue" {
                warnings.push(format!("{stage} 이벤트 실패: {err}"))
            } else {
                return Err(err);
            }
        }
    }
    Ok(warnings)
}
/// Password lookup by secret id (DPAPI store). Callers without a store use `no_secrets`.
pub type Secrets<'a> = &'a dyn Fn(&str) -> Result<String>;
pub fn no_secrets(_: &str) -> Result<String> {
    bail!("비밀번호 저장소를 사용할 수 없습니다.")
}
fn summarize(warnings: &[String]) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    let shown: Vec<_> = warnings.iter().take(10).cloned().collect();
    let more = warnings.len().saturating_sub(10);
    format!(
        " · 경고 {}건: {}{}",
        warnings.len(),
        shown.join(" · "),
        if more > 0 {
            format!(" · 외 {more}건")
        } else {
            String::new()
        }
    )
}
fn under(k: &str, prefix: &str) -> bool {
    k == prefix
        || k.len() > prefix.len() && k.starts_with(prefix) && k.as_bytes()[prefix.len()] == b'/'
}
pub fn backup(
    t: &Task,
    r: &mut Run,
    history: &[Run],
    settings: &Settings,
    c: &Cancel,
    progress: &dyn Fn(String),
    work: &Path,
) -> Result<()> {
    backup_with(t, r, history, settings, c, progress, work, &no_secrets)
}
#[allow(clippy::too_many_arguments)]
pub fn backup_with(
    t: &Task,
    r: &mut Run,
    history: &[Run],
    settings: &Settings,
    c: &Cancel,
    progress: &dyn Fn(String),
    work: &Path,
    secrets: Secrets,
) -> Result<()> {
    crate::validation::task(t)?;
    uuid::Uuid::parse_str(&r.id)?;
    if r.task_id != t.id {
        bail!("실행과 작업 ID가 다릅니다.");
    }
    fs::create_dir_all(work)?;
    let mut finished = false;
    let outcome = (|| -> Result<()> {
        checked(c)?;
        let mut warnings = events(t, "pre", c, work)?;
        if t.kind == "dummy" {
            warnings.extend(events(t, "post", c, work)?);
            finished = true;
            warnings.extend(events(t, "finally", c, work)?);
            r.warnings = warnings.len() as u64;
            r.message = if warnings.is_empty() {
                t.dummy_message.clone()
            } else {
                format!("{} · {}", t.dummy_message, warnings.join(" · "))
            };
            return Ok(());
        }
        let password = t
            .encryption
            .as_ref()
            .map(|e| secrets(&e.secret_id))
            .transpose()?;
        if let Some(pw) = &password {
            crate::secret::validate(pw, &t.compression.format)?;
        }
        if gone(Path::new(&t.destination))? {
            bail!(
                "저장 폴더를 찾을 수 없습니다: {}. 옮겼거나 이름을 바꿨다면 {FIX_PATHS}",
                t.destination
            )
        }
        let destination = fs::canonicalize(&t.destination)?;
        plain(&destination)?;
        let owner = t.folder(&destination)?;
        let mut roots: Vec<PathBuf> = vec![];
        for s in &t.sources {
            if gone(Path::new(s))? {
                bail!("원본을 찾을 수 없습니다: {s}. 옮겼거나 이름을 바꿨다면 {FIX_PATHS}")
            }
            plain(Path::new(s))?;
            let source = fs::canonicalize(s)?;
            plain(&source)?;
            if within(&source, &destination)
                || within(&destination, &source)
                || roots
                    .iter()
                    .any(|p: &PathBuf| within(p, &source) || within(&source, p))
            {
                bail!("원본과 저장소가 겹치거나 원본이 중복됩니다.")
            }
            roots.push(source);
        }
        let payload_roots: Option<Vec<String>> = match resolved_layout(t) {
            "everybackup" => None,
            "contents" => Some(vec![String::new(); roots.len()]),
            "rootFolder" => Some(
                roots
                    .iter()
                    .map(|p| {
                        if p.is_file() {
                            return Ok(String::new());
                        }
                        let name = p.file_name().context(
                            "드라이브 루트는 '원본 폴더 안의 내용부터' 배치를 선택하세요.",
                        )?;
                        safe_component(&name.to_string_lossy())
                    })
                    .collect::<Result<_>>()?,
            ),
            _ => bail!("지원하지 않는 보관 배치입니다."),
        };
        // Unchanged layout fields keep the v2 fingerprint so existing chains continue.
        let fingerprint_for = |group: &str| -> Result<String> {
            Ok(format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(
                    &serde_json::json!({"layout":2,"sources":t.sources,"destination":t.destination,"storageGroup":group,"excludes":t.excludes,"filters":t.filters,"recursive":t.recursive,"compression":t.compression})
                )?)
            ))
        };
        let successes: Vec<_> = history
            .iter()
            .filter(|x| {
                x.task_id == t.id
                    && x.status == "succeeded"
                    && x.effective_type != "dummy"
                    && x.manifest_path.is_some()
                    && x.storage_state.as_deref().is_none_or(|s| s == "active")
            })
            .collect();
        let last = successes.last();
        let full = successes.iter().rev().find(|x| x.effective_type == "full");
        // Only sets in the current folder can be continued. Sets that were stored elsewhere,
        // or that the user moved away, must never stop a new Full.
        let here = |r: &Run| {
            r.manifest_path
                .as_deref()
                .and_then(|p| locate::owner(Path::new(p)))
                .is_some_and(|p| within(p, &owner) && within(&owner, p))
        };
        let (mut previous, mut base) = (None, None);
        if let (Some(last), Some(full)) = (last, full) {
            if t.kind != "full" && here(last) && here(full) {
                match (
                    find_chain(&last.id, history)?,
                    find_chain(&full.id, history)?,
                ) {
                    (Ok(mut a), Ok(mut b)) => {
                        previous = a.pop().map(|v| v.0);
                        base = b.pop().map(|v| v.0);
                    }
                    (Err(p), _) | (_, Err(p)) => warnings.push(format!(
                        "이전 백업 세트를 찾을 수 없어 Full로 새로 시작했습니다 ({})",
                        p.display()
                    )),
                }
            }
        }
        // Until 2.1.1 an empty group meant the task name; the same folder is now written out
        // in the task, so those chains continue with the fingerprint they started with.
        let legacy = fingerprint_for("")?;
        let fingerprint = if base.as_ref().is_some_and(|b| b.fingerprint == legacy) {
            legacy
        } else {
            fingerprint_for(&t.storage_group)?
        };
        let since = full
            .and_then(|f| successes.iter().position(|r| r.id == f.id))
            .map(|n| successes.len() - 1 - n)
            .unwrap_or(0);
        let local_day = |at: &str| {
            chrono::DateTime::parse_from_rfc3339(at)
                .ok()
                .map(|d| d.with_timezone(&chrono::Local).date_naive())
        };
        let new_day = t.daily_first_full
            && full.is_some_and(|f| local_day(&f.started_at) != local_day(&r.started_at));
        let kind = if t.kind == "full"
            || previous
                .as_ref()
                .is_none_or(|p| p.fingerprint != fingerprint)
            || base.as_ref().is_none_or(|p| p.fingerprint != fingerprint)
            || (t.full_every > 0 && since >= t.full_every - 1)
            || new_day
        {
            "full"
        } else {
            &t.kind
        };
        r.effective_type = kind.into();
        let baseline = if kind == "full" {
            None
        } else if kind == "differential" {
            base.as_ref()
        } else {
            previous.as_ref()
        };
        let mut cache: HashCache = HashMap::new();
        if kind != "full" {
            for m in [base.as_ref(), previous.as_ref()].into_iter().flatten() {
                for f in &m.files {
                    cache.insert(f.key.as_str(), f);
                }
            }
        }
        let mut scan = Scan {
            files: vec![],
            dirs: vec![],
            warnings: vec![],
            skipped: vec![],
            content_checked: HashSet::new(),
            cache: &cache,
            skip_errors: t.file_errors != "fail",
            rules: crate::exclude::Rules::new(&[], Path::new(""), Path::new(""))?,
        };
        for (n, source) in roots.iter().enumerate() {
            scan.rules = crate::exclude::Rules::new(&t.excludes, Path::new(&t.sources[n]), source)?;
            walk(
                t,
                source,
                source,
                &format!("s{n:03}"),
                &mut scan,
                c,
                progress,
            )?;
        }
        let Scan {
            mut files,
            mut dirs,
            warnings: scan_warnings,
            mut skipped,
            content_checked,
            ..
        } = scan;
        warnings.extend(scan_warnings);
        let mut unique = HashSet::new();
        for f in &files {
            if !unique.insert(f.key.to_lowercase()) {
                bail!("파일명 충돌")
            }
        }
        let old: HashMap<&str, &Entry> = baseline
            .map(|m| m.files.iter().map(|f| (f.key.as_str(), f)).collect())
            .unwrap_or_default();
        // Unreadable files/folders keep their last backed-up version instead of becoming
        // deletions, so a locked file never disappears from the restore point.
        let mut carried = HashSet::new();
        if let Some(b) = baseline {
            let present: HashSet<String> = files.iter().map(|f| f.key.clone()).collect();
            for f in &b.files {
                if !present.contains(&f.key) && skipped.iter().any(|s| under(&f.key, s)) {
                    carried.insert(f.key.clone());
                    files.push(f.clone());
                }
            }
            let dir_keys: HashSet<String> = dirs.iter().map(|d| d.key.clone()).collect();
            for d in &b.directories {
                if !dir_keys.contains(&d.key) && skipped.iter().any(|s| under(&d.key, s)) {
                    dirs.push(d.clone());
                }
            }
        }
        let mut copy_set: HashSet<String> = files
            .iter()
            .filter(|f| {
                !carried.contains(&f.key)
                    && old.get(f.key.as_str()).is_none_or(|v| {
                        if content_checked.contains(&f.key) {
                            return v.size != f.size || v.sha256 != f.sha256;
                        }
                        v.size != f.size
                            || !same_time(v.mtime_ms, f.mtime_ms)
                            || (!f.sha256.is_empty() && v.sha256 != f.sha256)
                    })
            })
            .map(|f| f.key.clone())
            .collect();
        for f in files.iter_mut() {
            if f.sha256.is_empty() && !copy_set.contains(&f.key) {
                f.sha256 = old
                    .get(f.key.as_str())
                    .map(|v| v.sha256.clone())
                    .context("해시 기준점 누락")?;
            }
        }
        let keys: HashSet<_> = files.iter().map(|f| f.key.clone()).collect();
        let deleted: Vec<String> = old
            .keys()
            .filter(|k| !keys.contains(**k))
            .map(|k| (*k).to_string())
            .collect();
        let dirs_changed = baseline.is_some_and(|b| {
            let a: HashSet<_> = b.directories.iter().map(|d| d.key.as_str()).collect();
            let n: HashSet<_> = dirs.iter().map(|d| d.key.as_str()).collect();
            a != n
        });
        if kind != "full"
            && t.skip_unchanged
            && copy_set.is_empty()
            && deleted.is_empty()
            && !dirs_changed
        {
            warnings.extend(events(t, "post", c, work)?);
            finished = true;
            warnings.extend(events(t, "finally", c, work)?);
            checked(c)?;
            r.status = "skipped".into();
            r.warnings = warnings.len() as u64;
            r.message = format!(
                "변경된 파일이 없어 백업 세트를 만들지 않았습니다.{}",
                summarize(&warnings)
            );
            return Ok(());
        }
        space(
            &destination,
            files
                .iter()
                .filter(|f| copy_set.contains(&f.key))
                .map(|f| f.size)
                .sum::<u64>()
                .saturating_mul(2),
        )?;
        fs::create_dir_all(&owner)?;
        plain(&owner)?;
        let metadata = owner.join(".everybackup");
        fs::create_dir_all(&metadata)?;
        plain(&metadata)?;
        hide(&metadata);
        let name = format_name(&t.name, &r.started_at, kind, &t.compression.format)?;
        let target = owner.join(&name);
        if target.exists() {
            bail!("같은 초의 동일한 이름이 존재합니다. 기존 백업을 보존하고 실행을 중단합니다.")
        }
        let claim = metadata.join(format!("{name}.claim"));
        let _claim = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&claim)
            .context("동일 이름 백업이 실행 중이거나 복구 대기 중입니다.")?;
        let stage = metadata.join(format!("staging-{}", r.id));
        fs::create_dir(&stage)?;
        let payload_dir = if payload_roots.is_some() {
            stage.join("payload")
        } else {
            fs::create_dir(stage.join("data"))?;
            stage.clone()
        };
        fs::create_dir_all(&payload_dir)?;
        let result = (|| -> Result<()> {
            if kind == "full" && payload_roots.is_some() {
                // Full sets keep empty folders, like the existing Cobian sets.
                for d in &dirs {
                    let rel = map_path(payload_roots.as_deref(), &d.key)?;
                    if !rel.is_empty() {
                        fs::create_dir_all(payload_dir.join(&rel))?;
                    }
                }
            }
            let mut failed = vec![];
            let mut in_use = 0usize;
            for i in 0..files.len() {
                if !copy_set.contains(&files[i].key) {
                    continue;
                }
                checked(c)?;
                let out = payload_dir.join(map_path(payload_roots.as_deref(), &files[i].key)?);
                fs::create_dir_all(out.parent().unwrap())?;
                match copy_source(&mut files[i], &out, c, progress)? {
                    Ok(changed) => {
                        r.files += 1;
                        r.bytes += files[i].size;
                        if changed {
                            in_use += 1;
                        }
                    }
                    Err(reason) => {
                        if out.exists() {
                            fs::remove_file(&out)?;
                        }
                        if t.file_errors == "fail" {
                            bail!("{}: {reason}", files[i].source)
                        }
                        warnings.push(format!("건너뜀 {}: {reason}", files[i].source));
                        failed.push(i);
                    }
                }
            }
            for i in failed.into_iter().rev() {
                let k = files[i].key.clone();
                copy_set.remove(&k);
                skipped.push(k.clone());
                match old.get(k.as_str()) {
                    Some(v) => files[i] = (*v).clone(),
                    None => {
                        files.remove(i);
                    }
                }
            }
            let copied: Vec<String> = files
                .iter()
                .filter(|f| copy_set.contains(&f.key))
                .map(|f| f.key.clone())
                .collect();
            let m = Manifest {
                version: if payload_roots.is_some() { 3 } else { 2 },
                run_id: r.id.clone(),
                task_id: t.id.clone(),
                kind: kind.into(),
                fingerprint,
                created_at: r.started_at.clone(),
                base_full_id: if kind == "full" {
                    r.id.clone()
                } else {
                    base.as_ref().unwrap().run_id.clone()
                },
                parent_id: baseline.map(|m| m.run_id.clone()),
                files,
                directories: dirs,
                copied,
                deleted,
                format: t.compression.format.clone(),
                archive_name: (t.compression.format != "none").then(|| name.clone()),
                payload_path: Some(target.to_string_lossy().into()),
                source_roots: roots
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                payload_roots: payload_roots.clone(),
                secret_id: t.encryption.as_ref().map(|e| e.secret_id.clone()),
                skipped: skipped.clone(),
            };
            validate(&m)?;
            if payload_roots.is_none() {
                json_write(&stage.join("manifest.json"), &m)?;
            }
            if t.compression.format != "none" {
                progress("압축 생성 및 검사".into());
                let archive = stage.join(&name);
                let mut args: Vec<String> = vec![
                    "a".into(),
                    format!("-t{}", t.compression.format),
                    format!("-mx={}", t.compression.level),
                    "-y".into(),
                ];
                if password.is_some() {
                    args.push("-p".into());
                    if t.compression.format == "zip" {
                        args.push("-mem=AES256".into());
                    } else if t.encryption.as_ref().is_some_and(|e| e.encrypt_names) {
                        args.push("-mhe=on".into());
                    }
                }
                args.push("--".into());
                let cwd = if payload_roots.is_some() {
                    args.push(archive.to_string_lossy().into());
                    if kind == "full" || m.copied.is_empty() {
                        // Full: whole tree including empty folders.
                        args.push("*".into());
                    } else {
                        // Incremental/Differential: only the copied files, without
                        // separate folder entries, as in the existing Cobian sets.
                        let list = stage.join("files.lst");
                        let mut text = String::new();
                        for k in &m.copied {
                            text.push_str(&payload_rel(&m, k)?.replace('/', "\\"));
                            text.push_str("\r\n");
                        }
                        let mut f = OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(&list)?;
                        f.write_all(text.as_bytes())?;
                        f.sync_all()?;
                        // 7-Zip does not expand @listfiles after "--". The archive path is
                        // absolute (drive or UNC), so it cannot be read as a switch.
                        args.retain(|a| a != "--");
                        args.insert(args.len() - 1, "-scsUTF-8".into());
                        args.push(format!("@{}", list.display()));
                    }
                    &payload_dir
                } else {
                    args.extend([name.clone(), "data".into(), "manifest.json".into()]);
                    &stage
                };
                process(
                    &settings.seven_zip_path,
                    &args,
                    cwd,
                    c,
                    24 * 3600000,
                    password.as_deref(),
                )?;
                process(
                    &settings.seven_zip_path,
                    &vec!["t".into(), "--".into(), name.clone()],
                    &stage,
                    c,
                    24 * 3600000,
                    password.as_deref(),
                )?;
                OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&archive)?
                    .sync_all()?;
            }
            warnings.extend(events(t, "post", c, work)?);
            finished = true;
            warnings.extend(events(t, "finally", c, work)?);
            checked(c)?;
            if target.exists() {
                bail!("백업 이름 충돌")
            }
            plain(&owner)?;
            let journal = metadata.join(format!("{}.json", r.id));
            json_write(&journal, &m)?;
            if t.compression.format != "none" {
                fs::rename(stage.join(&name), &target)?
            } else if payload_roots.is_some() {
                fs::rename(&payload_dir, &target)?
            } else {
                fs::rename(&stage, &target)?
            }
            r.manifest_path = Some(journal.to_string_lossy().into());
            r.warnings = warnings.len() as u64;
            r.message = format!(
                "{}개 파일 검증 완료{}{}",
                r.files,
                if in_use > 0 {
                    format!(" · 사용 중 변경 {in_use}개는 복사 시점 상태로 보관")
                } else {
                    String::new()
                },
                summarize(&warnings)
            );
            Ok(())
        })();
        if stage.exists() {
            plain(&stage)?;
            if stage.parent() == Some(metadata.as_path()) {
                fs::remove_dir_all(&stage)?;
            }
        }
        drop(_claim);
        let _ = fs::remove_file(claim);
        result
    })();
    if outcome.is_err() {
        let cleanup = Arc::new(AtomicBool::new(false));
        let _ = events(t, "failure", &cleanup, work);
        if !finished {
            let _ = events(t, "finally", &cleanup, work);
        }
    }
    outcome
}
pub fn restore(
    id: &str,
    runs: &[Run],
    target: &Path,
    settings: &Settings,
    c: &Cancel,
    progress: &dyn Fn(String),
) -> Result<()> {
    restore_with(id, runs, target, settings, c, progress, &no_secrets)
}
pub fn restore_with(
    id: &str,
    runs: &[Run],
    target: &Path,
    settings: &Settings,
    c: &Cancel,
    progress: &dyn Fn(String),
    secrets: Secrets,
) -> Result<()> {
    if !target.is_absolute() {
        bail!("복원 대상은 절대 경로여야 합니다.")
    }
    let canonical = canonical_future(target)?;
    let target = canonical.as_path();
    let chain = chain(id, runs)?;
    let mut ancestor = target;
    while !ancestor.exists() {
        ancestor = ancestor.parent().context("복원 경로 오류")?;
    }
    plain(ancestor)?;
    for (m, p) in &chain {
        let payload = m
            .payload_path
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| p.parent().unwrap().into());
        if within(&payload, target) || within(target, &payload) {
            bail!("백업 내부에는 복원할 수 없습니다.")
        }
        for root in &m.source_roots {
            if within(Path::new(root), target) || within(target, Path::new(root)) {
                bail!("원본과 복원 대상이 겹칩니다.")
            }
        }
        if m.source_roots.is_empty() {
            for f in &m.files {
                let mut root = PathBuf::from(&f.source);
                for _ in Path::new(&f.relative_path).components() {
                    root.pop();
                }
                if within(&root, target) || within(target, &root) {
                    bail!("구형 원본 경로와 겹치는 복원 대상입니다.")
                }
            }
        }
    }
    let expected = chain
        .last()
        .unwrap()
        .0
        .files
        .iter()
        .map(|f| f.size)
        .sum::<u64>();
    let extra = chain
        .iter()
        .filter(|(m, _)| m.format != "none")
        .map(|(m, _)| {
            let copied: HashSet<_> = m.copied.iter().collect();
            m.files
                .iter()
                .filter(|f| copied.contains(&f.key))
                .map(|f| f.size)
                .sum::<u64>()
        })
        .sum::<u64>();
    space(ancestor, expected.saturating_add(extra))?;
    fs::create_dir_all(target)?;
    plain(target)?;
    if fs::read_dir(target)?.next().is_some() {
        bail!("복원은 빈 폴더에만 가능합니다.")
    }
    let stage = target.join(format!(".restore-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage)?;
    let outcome = (|| -> Result<()> {
        let mut sources = HashMap::new();
        let mut extracted = HashMap::new();
        for (m, meta) in &chain {
            for k in &m.deleted {
                sources.remove(k);
            }
            for k in &m.copied {
                sources.insert(k.clone(), m.run_id.clone());
            }
            let payload = m
                .payload_path
                .as_ref()
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    meta.parent()
                        .unwrap()
                        .join(m.archive_name.as_deref().unwrap_or(if m.format == "zip" {
                            "payload.zip"
                        } else {
                            "payload.7z"
                        }))
                });
            if m.format == "none" {
                extracted.insert(
                    m.run_id.clone(),
                    m.payload_path
                        .as_ref()
                        .map(PathBuf::from)
                        .unwrap_or_else(|| meta.parent().unwrap().into()),
                );
            } else {
                let password = m.secret_id.as_deref().map(secrets).transpose()?;
                plain(&payload)?;
                let extract = stage.join(&m.run_id);
                fs::create_dir(&extract)?;
                let listing = process(
                    &settings.seven_zip_path,
                    &vec![
                        "l".into(),
                        "-slt".into(),
                        "-ba".into(),
                        "-sccUTF-8".into(),
                        "--".into(),
                        payload.to_string_lossy().into(),
                    ],
                    &extract,
                    c,
                    3600000,
                    password.as_deref(),
                )?;
                let link_mode = regex::Regex::new(r"(?:^|\s)l[rwxstST-]{9}(?:\s|$)")?;
                let payload_keys: HashSet<&str> = m.copied.iter().map(String::as_str).collect();
                let mut expected: HashMap<String, u64> = HashMap::new();
                for f in m
                    .files
                    .iter()
                    .filter(|f| payload_keys.contains(f.key.as_str()))
                {
                    expected.insert(payload_rel(m, &f.key)?, f.size);
                }
                // Folder entries may only be ancestors of expected files or recorded folders.
                let mut allowed_dirs: HashSet<String> = HashSet::new();
                let mut add_ancestors = |p: &str, include_self: bool| {
                    let mut path = p.to_string();
                    if include_self && !path.is_empty() {
                        allowed_dirs.insert(path.to_lowercase());
                    }
                    while let Some((parent, _)) = path.rsplit_once('/') {
                        allowed_dirs.insert(parent.to_lowercase());
                        path = parent.to_string();
                    }
                };
                for p in expected.keys() {
                    add_ancestors(p, false);
                }
                for d in &m.directories {
                    add_ancestors(&payload_rel(m, &d.key)?, true);
                }
                let mut found = HashSet::new();
                for record in listing
                    .replace("\r\n", "\n")
                    .split("\n\n")
                    .filter(|s| !s.trim().is_empty())
                {
                    let fields: HashMap<_, _> = record
                        .lines()
                        .filter_map(|line| line.split_once(" = "))
                        .collect();
                    let entry = fields
                        .get("Path")
                        .context("압축 엔트리 경로가 없습니다.")?
                        .replace('\\', "/");
                    key(&entry)?;
                    if !found.insert(entry.to_lowercase()) {
                        bail!("압축 엔트리 경로 충돌");
                    }
                    let is_directory = fields.get("Folder") == Some(&"+")
                        || fields.get("Attributes").is_some_and(|a| a.starts_with('D'));
                    let legacy = m.payload_roots.is_none();
                    if legacy {
                        if entry != "data"
                            && entry != "manifest.json"
                            && !entry.starts_with("data/")
                        {
                            bail!("백업 외의 압축 경로");
                        }
                    } else if is_directory && !allowed_dirs.contains(&entry.to_lowercase()) {
                        bail!("백업 외의 압축 경로");
                    }
                    if !is_directory
                        && !(legacy && entry == "manifest.json")
                        && (!expected.contains_key(&entry)
                            || expected.get(&entry).copied()
                                != fields.get("Size").and_then(|s| s.parse::<u64>().ok()))
                    {
                        bail!("압축 엔트리 크기/목록 불일치");
                    }
                    for line in record.lines() {
                        if let Some(p) = line.trim_end_matches('\r').strip_prefix("Path = ") {
                            key(&p.replace('\\', "/"))?;
                        }
                        if line.starts_with("Symbolic Link =")
                            || line.starts_with("Hard Link =")
                            || ((line.starts_with("Attributes =") || line.starts_with("Mode ="))
                                && link_mode.is_match(line))
                        {
                            bail!("압축 파일의 링크 거부")
                        }
                    }
                }
                if expected.keys().any(|k| !found.contains(&k.to_lowercase())) {
                    bail!("필요한 압축 데이터가 누락됐습니다.");
                }
                process(
                    &settings.seven_zip_path,
                    &vec![
                        "x".into(),
                        format!("-o{}", extract.display()),
                        "-y".into(),
                        "--".into(),
                        payload.to_string_lossy().into(),
                    ],
                    &extract,
                    c,
                    24 * 3600000,
                    password.as_deref(),
                )?;
                extracted.insert(m.run_id.clone(), extract.clone());
            }
        }
        let result = stage.join("result");
        fs::create_dir(&result)?;
        let final_manifest = &chain.last().unwrap().0;
        let manifests: HashMap<&str, &Manifest> =
            chain.iter().map(|(m, _)| (m.run_id.as_str(), m)).collect();
        // v3 restores into the same layout as the backup payload; legacy keeps sNNN keys.
        let output = |k: &str| -> Result<String> {
            if final_manifest.payload_roots.is_some() {
                payload_rel(final_manifest, k)
            } else {
                Ok(k.to_string())
            }
        };
        for f in &final_manifest.files {
            let source_id = sources.get(&f.key).context("파일 payload 누락")?;
            let owner = manifests
                .get(source_id.as_str())
                .context("체인 매니페스트 누락")?;
            let source = extracted
                .get(source_id)
                .context("압축 데이터 누락")?
                .join(payload_rel(owner, &f.key)?);
            let out = result.join(output(&f.key)?);
            fs::create_dir_all(out.parent().unwrap())?;
            copy(&source, &out, f, c, progress)?;
        }
        let mut directories: Vec<_> = final_manifest.directories.iter().collect();
        directories.sort_by_key(|d| std::cmp::Reverse(d.key.len()));
        for d in directories {
            key(&d.key)?;
            let rel = output(&d.key)?;
            if rel.is_empty() {
                continue;
            }
            let directory = result.join(rel);
            fs::create_dir_all(&directory)?;
            filetime::set_file_mtime(
                &directory,
                filetime::FileTime::from_unix_time(
                    (d.mtime_ms / 1000.0) as i64,
                    ((d.mtime_ms % 1000.0) * 1_000_000.0) as u32,
                ),
            )?;
        }
        checked(c)?;
        plain(target)?;
        if fs::read_dir(target)?.count() != 1 {
            bail!("복원 중 대상 변경")
        }
        for entry in fs::read_dir(&result)? {
            let e = entry?;
            fs::rename(e.path(), target.join(e.file_name()))?;
        }
        Ok(())
    })();
    if stage.exists() {
        plain(&stage)?;
        if stage.parent() == Some(target) {
            let _ = fs::remove_dir_all(stage);
        }
    }
    outcome
}

#[cfg(windows)]
fn space(folder: &Path, required: u64) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    if available < required.saturating_add(32 * 1024 * 1024) {
        bail!(
            "저장 공간 부족: 필요 {} MB, 가용 {} MB",
            required / 1024 / 1024,
            available / 1024 / 1024
        )
    }
    Ok(())
}
#[cfg(not(windows))]
fn space(_folder: &Path, _required: u64) -> Result<()> {
    Ok(())
}

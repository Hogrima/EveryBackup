//! Task exclusions. One entry per line, three forms:
//!   `C:\자료\임시`      absolute path: that file, or that folder and everything below it
//!                     (`*` and `?` are allowed: `C:\자료\*.bak`)
//!   `node_modules\`   trailing separator: every folder with this name, at any depth
//!   `*.tmp`           glob: file name anywhere, or path relative to the source root
//! Exclusion only ever leaves files out of new sets; sources are never touched.
use anyhow::{bail, Context, Result};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Path(String),
    /// Absolute path with wildcards, '/' separated.
    PathGlob(String),
    FolderName(String),
    Glob(String),
}
/// `\\?\` prefixes removed, backslashes, no trailing separator, lower case.
fn normalize(p: &str) -> String {
    let p = p.replace('/', "\\");
    let p = if let Some(unc) = p.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        p.strip_prefix(r"\\?\").unwrap_or(&p).to_string()
    };
    p.trim_end_matches('\\').to_lowercase()
}
fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with(r"\\")
        || p.starts_with("//")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'\\' | b'/'))
}
pub fn parse(entry: &str) -> Result<Kind> {
    let entry = entry.trim();
    if entry.is_empty() {
        bail!("빈 제외 항목입니다.")
    }
    if is_absolute(entry) {
        if entry.split(['\\', '/']).any(|c| c == "." || c == "..") {
            bail!("제외 경로에 . 또는 .. 를 쓸 수 없습니다: {entry}")
        }
        let path = normalize(entry);
        if path.contains(['*', '?']) {
            // Brackets are ordinary characters in Windows names.
            let mut pattern = String::new();
            for c in path.chars() {
                match c {
                    '\\' => pattern.push('/'),
                    '[' | ']' | '{' | '}' => pattern.extend(['[', c, ']']),
                    c => pattern.push(c),
                }
            }
            glob(&pattern)?;
            return Ok(Kind::PathGlob(pattern));
        }
        return Ok(Kind::Path(path));
    }
    let body = entry.trim_end_matches(['\\', '/']);
    if body.len() != entry.len() && !body.contains(['\\', '/']) {
        if body.is_empty() {
            bail!("제외할 폴더 이름이 없습니다.")
        }
        glob(body).with_context(|| format!("제외 폴더 이름 오류: {entry}"))?;
        return Ok(Kind::FolderName(body.into()));
    }
    glob(entry).with_context(|| format!("제외 패턴 오류: {entry}"))?;
    Ok(Kind::Glob(entry.into()))
}
fn glob(pattern: &str) -> Result<globset::GlobMatcher> {
    Ok(globset::GlobBuilder::new(pattern)
        .literal_separator(false)
        .case_insensitive(true)
        .build()?
        .compile_matcher())
}
/// Short explanation shown beside each entry in the editor.
pub fn describe(entry: &str) -> &'static str {
    match parse(entry) {
        Ok(Kind::Path(_)) => "이 파일 또는 폴더 전체",
        Ok(Kind::PathGlob(_)) => "전체 경로 패턴",
        Ok(Kind::FolderName(_)) => "이름이 같은 모든 폴더",
        Ok(Kind::Glob(g)) if g.contains(['\\', '/']) => "원본 폴더 기준 경로 패턴",
        Ok(Kind::Glob(_)) => "이름이 맞는 모든 파일",
        Err(_) => "잘못된 항목",
    }
}
enum Place {
    /// The entry covers the whole source.
    Everything,
    /// Path below the source, normalized.
    Below(String),
    Elsewhere,
}
fn place(entry: &str, source: &str) -> Place {
    if source == entry || source.starts_with(&format!("{entry}\\")) {
        Place::Everything
    } else if let Some(rel) = entry.strip_prefix(&format!("{source}\\")) {
        Place::Below(rel.into())
    } else {
        Place::Elsewhere
    }
}
/// Why an entry cannot or will not work with these sources: (blocks saving, message).
pub fn problem(entry: &str, sources: &[&str]) -> Option<(bool, String)> {
    let path = match parse(entry) {
        Ok(Kind::Path(p)) => p,
        Ok(_) => return None,
        Err(e) => return Some((true, e.to_string())),
    };
    let mut used = false;
    for s in sources {
        match place(&path, &normalize(s.trim())) {
            Place::Everything => {
                return Some((true, format!("제외 항목이 원본 전체를 포함합니다: {s}")))
            }
            Place::Below(_) => used = true,
            Place::Elsewhere => {}
        }
    }
    (!used).then(|| {
        (
            false,
            format!("원본 안에 있지 않아 효과가 없는 제외 경로: {entry}"),
        )
    })
}
/// Compiled exclusions for one source root.
pub struct Rules {
    paths: Vec<String>,
    /// Absolute patterns, matched against `sources` + relative path.
    path_globs: Vec<globset::GlobMatcher>,
    sources: Vec<String>,
    folders: Vec<globset::GlobMatcher>,
    globs: Vec<globset::GlobMatcher>,
}
impl Rules {
    /// `typed` is the source as configured, `root` its canonical form: a mapped drive and
    /// its UNC path are the same place, so entries are resolved against both.
    pub fn new(entries: &[String], typed: &Path, root: &Path) -> Result<Self> {
        let mut rules = Rules {
            paths: vec![],
            path_globs: vec![],
            sources: vec![],
            folders: vec![],
            globs: vec![],
        };
        let sources = [
            normalize(&typed.to_string_lossy()),
            normalize(&root.to_string_lossy()),
        ];
        for entry in entries {
            match parse(entry)? {
                Kind::Path(p) => {
                    let mut forms = vec![p];
                    if let Ok(c) = std::fs::canonicalize(entry.trim()) {
                        forms.push(normalize(&c.to_string_lossy()));
                    }
                    for form in &forms {
                        for source in &sources {
                            match place(form, source) {
                                Place::Everything => {
                                    bail!("제외 항목이 원본 전체를 포함합니다: {entry}")
                                }
                                Place::Below(rel) if !rules.paths.contains(&rel) => {
                                    rules.paths.push(rel)
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Kind::PathGlob(g) => rules.path_globs.push(glob(&g)?),
                Kind::FolderName(n) => rules.folders.push(glob(&n)?),
                Kind::Glob(g) => rules.globs.push(glob(&g)?),
            }
        }
        rules.sources = sources.iter().map(|s| s.replace('\\', "/")).collect();
        rules.sources.dedup();
        Ok(rules)
    }
    /// `rel` is the path below the source root ('/' separated); `p` the real path.
    /// A matching folder is skipped with everything in it, without being opened.
    pub fn matches(&self, rel: &str, p: &Path) -> bool {
        if rel.is_empty() {
            return false;
        }
        if !self.paths.is_empty() && self.paths.contains(&normalize(rel)) {
            return true;
        }
        if !self.path_globs.is_empty()
            && self.sources.iter().any(|s| {
                let full = format!("{s}/{}", rel.to_lowercase());
                self.path_globs.iter().any(|g| g.is_match(&full))
            })
        {
            return true;
        }
        if self.globs.iter().any(|g| g.is_match(rel)) {
            return true;
        }
        let Some(name) = Path::new(rel).file_name() else {
            return false;
        };
        let folder = self.folders.iter().any(|g| g.is_match(name));
        let file = self.globs.iter().any(|g| g.is_match(name));
        // The type is looked up only when a name matched: one less call per network file.
        (folder || file)
            && if std::fs::metadata(p).is_ok_and(|m| m.is_dir()) {
                folder
            } else {
                file
            }
    }
}

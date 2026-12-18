use anyhow::{bail, Result};
use chrono::{DateTime, Local, NaiveDateTime};

pub fn safe_component(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty()
        || name.encode_utf16().count() > 255
        || name.ends_with(['.', ' '])
        || name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
        || name == "."
        || name == ".."
    {
        bail!("작업명/저장 그룹에 사용할 수 없는 이름입니다.");
    }
    let stem = name.split('.').next().unwrap().to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.chars().count() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.chars().nth(3), Some('0'..='9' | '¹' | '²' | '³')))
    {
        bail!("Windows 장치 이름은 사용할 수 없습니다.");
    }
    Ok(name.to_owned())
}
pub fn label(kind: &str) -> Result<&'static str> {
    Ok(match kind {
        "full" => "Full",
        "incremental" => "Incremental",
        "differential" => "Differential",
        _ => bail!("파일 백업 유형이 잘못되었습니다."),
    })
}
pub fn format_name(job: &str, at: &str, kind: &str, format: &str) -> Result<String> {
    let at = DateTime::parse_from_rfc3339(at)?.with_timezone(&Local);
    let extension = match format {
        "none" => "",
        "zip" => ".zip",
        "7z" => ".7z",
        _ => bail!("압축 형식이 잘못되었습니다."),
    };
    let name = format!(
        "{} {} ({}){}",
        safe_component(job)?,
        at.format("%Y-%m-%d %H-%M-%S"),
        label(kind)?,
        extension
    );
    if name.encode_utf16().count() > 240 {
        bail!("날짜·유형을 포함한 백업 이름이 너무 깁니다. 작업명을 줄이세요.");
    }
    Ok(name)
}
#[derive(Debug, PartialEq)]
pub struct RecognizedName {
    pub job: String,
    pub time: NaiveDateTime,
    pub kind: String,
    pub format: String,
}
pub fn recognize(name: &str) -> Option<RecognizedName> {
    static PATTERN: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re=PATTERN.get_or_init(||regex::Regex::new(r"^(.+) (\d{4}-\d{2}-\d{2}) (\d{2})[-;](\d{2})[-;](\d{2}) \((Full|Incremental|Differential)\)(\.7z|\.zip)?$").expect("constant naming regex"));
    let c = re.captures(name)?;
    let time = NaiveDateTime::parse_from_str(
        &format!("{} {}:{}:{}", &c[2], &c[3], &c[4], &c[5]),
        "%Y-%m-%d %H:%M:%S",
    )
    .ok()?;
    Some(RecognizedName {
        job: c[1].into(),
        time,
        kind: c[6].to_lowercase(),
        format: c
            .get(7)
            .map(|m| m.as_str()[1..].into())
            .unwrap_or("none".into()),
    })
}

use crate::{model::Task, naming, schedule};
use anyhow::{bail, Result};
pub fn task(t: &Task) -> Result<()> {
    uuid::Uuid::parse_str(&t.id)?;
    naming::safe_component(&t.name)?;
    if !t.storage_group.is_empty() {
        naming::safe_component(&t.storage_group)?;
    }
    if !["full", "incremental", "differential", "dummy"].contains(&t.kind.as_str())
        || !["none", "zip", "7z"].contains(&t.compression.format.as_str())
        || t.compression.level > 9
    {
        bail!("백업 유형 또는 압축 설정이 잘못되었습니다.")
    }
    if t.sources.len() > 64
        || t.filters.len() > 100
        || t.events.len() > 20
        || t.excludes.len() > 1000
    {
        bail!("작업 설정의 항목 수 한도를 초과했습니다.")
    }
    if t.kind != "dummy" && (t.sources.is_empty() || t.destination.is_empty()) {
        bail!("원본과 저장 폴더가 필요합니다.")
    }
    schedule::next(&t.schedule, chrono::Utc::now())?;
    for pattern in &t.excludes {
        globset::Glob::new(pattern)?;
    }
    if t.content_check.len() > 100 {
        bail!("내용 비교 패턴은 100개까지 지정할 수 있습니다.")
    }
    for pattern in &t.content_check {
        globset::Glob::new(pattern)?;
    }
    if !["skip", "fail"].contains(&t.file_errors.as_str()) {
        bail!("읽기 실패 파일 처리 방법이 잘못되었습니다.")
    }
    for rule in &t.filters {
        if !["include", "exclude"].contains(&rule["type"].as_str().unwrap_or("")) {
            bail!("필터 동작이 잘못되었습니다.")
        }
        match rule["kind"].as_str().unwrap_or("") {
            "glob" => {
                globset::Glob::new(rule["pattern"].as_str().unwrap_or(""))?;
            }
            "regex" => {
                regex::RegexBuilder::new(rule["pattern"].as_str().unwrap_or(""))
                    .size_limit(2_000_000)
                    .build()?;
            }
            "size" => {
                let min = rule["minSize"].as_u64().unwrap_or(0);
                let max = rule["maxSize"].as_u64().unwrap_or(u64::MAX);
                if min > max {
                    bail!("크기 필터 범위가 거꾸로입니다.")
                }
            }
            "date" => {
                let mut values = vec![];
                for key in ["minDate", "maxDate"] {
                    values.push(
                        rule[key]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(chrono::DateTime::parse_from_rfc3339)
                            .transpose()?,
                    );
                }
                if values[0].zip(values[1]).is_some_and(|(a, b)| a > b) {
                    bail!("날짜 필터 범위가 거꾸로입니다.")
                }
            }
            _ => bail!("지원하지 않는 필터입니다."),
        }
    }
    for e in &t.events {
        let kind = e["kind"].as_str().unwrap_or("");
        if !["execute", "service-start", "service-stop"].contains(&kind)
            || !["pre", "post", "failure", "finally"].contains(&e["stage"].as_str().unwrap_or(""))
            || !["abort", "continue"].contains(&e["onFailure"].as_str().unwrap_or("abort"))
        {
            bail!("지원하지 않는 이벤트 설정입니다.")
        }
        let args = e["args"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("이벤트 인자는 문자열 배열이어야 합니다."))?;
        if args.len() > 256
            || args.iter().any(|v| {
                v.as_str()
                    .is_none_or(|s| s.contains('\0') || s.len() > 32768)
            })
        {
            bail!("이벤트 인자가 잘못되었습니다.")
        }
        if kind == "execute"
            && !std::path::Path::new(e["executable"].as_str().unwrap_or("")).is_absolute()
        {
            bail!("이벤트 실행 파일은 절대 경로여야 합니다.")
        }
        if kind != "execute"
            && (args.len() != 1
                || args[0]
                    .as_str()
                    .is_none_or(|s| s.trim().is_empty() || s.starts_with('/')))
        {
            bail!("서비스 이벤트에는 서비스 이름 하나가 필요합니다.")
        }
        if !(100..=86_400_000).contains(&e["timeoutMs"].as_u64().unwrap_or(30000)) {
            bail!("이벤트 제한 시간은 100ms~24시간이어야 합니다.")
        }
    }
    Ok(())
}

use anyhow::{bail, Result};
use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone, Timelike, Utc};
use serde_json::Value;
pub fn next(s: &Value, after: DateTime<Utc>) -> Result<Option<String>> {
    let kind = s["kind"].as_str().unwrap_or("manual");
    if ![
        "manual", "once", "interval", "daily", "weekly", "monthly", "yearly",
    ]
    .contains(&kind)
    {
        bail!("지원하지 않는 예약 종류입니다.")
    }
    if kind == "weekly"
        && !s["days"]
            .as_array()
            .is_some_and(|d| !d.is_empty() && d.iter().all(|n| n.as_u64().is_some_and(|v| v <= 6)))
    {
        bail!("매주 예약 요일을 선택하세요.")
    }
    if ["monthly", "yearly"].contains(&kind)
        && !s["day"].as_u64().is_some_and(|v| (1..=31).contains(&v))
    {
        bail!("예약 날짜가 잘못되었습니다.")
    }
    if kind == "yearly" && !s["month"].as_u64().is_some_and(|v| (1..=12).contains(&v)) {
        bail!("예약 월이 잘못되었습니다.")
    }
    // Optional weekday limit for daily and time-window interval schedules (0=Sun..6=Sat).
    let weekdays: Option<Vec<u64>> = match s.get("days") {
        Some(v) if kind == "daily" || kind == "interval" => {
            let a = v
                .as_array()
                .ok_or_else(|| anyhow::anyhow!("요일 설정이 잘못되었습니다."))?;
            let days: Vec<u64> = a.iter().filter_map(|n| n.as_u64()).collect();
            if days.len() != a.len() || days.iter().any(|d| *d > 6) {
                bail!("요일 설정이 잘못되었습니다.")
            }
            if a.is_empty() {
                bail!("실행할 요일을 하나 이상 선택하세요.")
            }
            Some(days)
        }
        _ => None,
    };
    let mut skip_dates = vec![];
    if let Some(v) = s.get("skipDates") {
        let a = v
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("제외 날짜 설정이 잘못되었습니다."))?;
        if a.len() > 1000 {
            bail!("제외 날짜는 1000개까지 지정할 수 있습니다.")
        }
        for d in a {
            skip_dates.push(
                chrono::NaiveDate::parse_from_str(d.as_str().unwrap_or(""), "%Y-%m-%d")
                    .map_err(|_| anyhow::anyhow!("제외 날짜는 YYYY-MM-DD 형식이어야 합니다."))?,
            );
        }
    }
    if !["run", "skip"].contains(&s["missed"].as_str().unwrap_or("run")) {
        bail!("놓친 예약 정책이 잘못되었습니다.")
    }
    if kind == "manual" {
        return Ok(None);
    }
    if kind == "once" {
        let t = DateTime::parse_from_rfc3339(s["at"].as_str().unwrap_or(""))?.with_timezone(&Utc);
        return Ok((t > after).then(|| t.to_rfc3339()));
    }
    if kind == "interval" && s.get("startTime").is_none() {
        let m = s["minutes"].as_i64().unwrap_or(0);
        if !(1..=525600).contains(&m) {
            bail!("실행 간격이 잘못되었습니다.")
        }
        return Ok(Some((after + Duration::minutes(m)).to_rfc3339()));
    }
    let local = after.with_timezone(&Local);
    for offset in 0..2928 {
        let day = local.date_naive() + Duration::days(offset);
        if skip_dates.contains(&day) {
            continue;
        }
        if weekdays
            .as_ref()
            .is_some_and(|w| !w.contains(&(day.weekday().num_days_from_sunday() as u64)))
        {
            continue;
        }
        if kind == "weekly"
            && !s["days"].as_array().is_some_and(|a| {
                a.iter()
                    .any(|v| v.as_u64() == Some(day.weekday().num_days_from_sunday() as u64))
            })
        {
            continue;
        }
        if kind == "monthly" && Some(day.day() as u64) != s["day"].as_u64() {
            continue;
        }
        if kind == "yearly"
            && (Some(day.month() as u64) != s["month"].as_u64()
                || Some(day.day() as u64) != s["day"].as_u64())
        {
            continue;
        }
        let slots: Vec<NaiveTime> = if kind == "interval" {
            let start =
                NaiveTime::parse_from_str(s["startTime"].as_str().unwrap_or("00:00"), "%H:%M")?;
            let end = NaiveTime::parse_from_str(s["endTime"].as_str().unwrap_or("23:59"), "%H:%M")?;
            let step = s["minutes"].as_u64().unwrap_or(0);
            if !(1..=525600).contains(&step) || start >= end {
                bail!("시간대/간격을 확인하세요.")
            }
            let mut a = vec![];
            let mut n = (start.hour() * 60 + start.minute()) as u64;
            let last = (end.hour() * 60 + end.minute()) as u64;
            while n <= last {
                a.push(NaiveTime::from_hms_opt((n / 60) as u32, (n % 60) as u32, 0).unwrap());
                n += step;
            }
            a
        } else {
            vec![NaiveTime::parse_from_str(
                s["time"].as_str().unwrap_or("21:00"),
                "%H:%M",
            )?]
        };
        for time in slots {
            if let Some(t) = Local.from_local_datetime(&day.and_time(time)).earliest() {
                if t.with_timezone(&Utc) > after {
                    return Ok(Some(t.with_timezone(&Utc).to_rfc3339()));
                }
            }
        }
    }
    bail!("다음 예약을 계산할 수 없습니다.")
}

/// Late start after which a "skip" missed-run policy drops the slot (PC off/asleep or a
/// long previous job).
pub const MISSED_GRACE_MINUTES: i64 = 10;
/// True when a due slot should be dropped instead of run late.
pub fn skip_missed(s: &Value, due: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    s["missed"].as_str() == Some("skip") && now - due > Duration::minutes(MISSED_GRACE_MINUTES)
}

fn weekday_text(days: &[u64]) -> String {
    let mut d: Vec<u64> = days.to_vec();
    d.sort_unstable();
    d.dedup();
    match d.as_slice() {
        [] | [0, 1, 2, 3, 4, 5, 6] => "매일".into(),
        [1, 2, 3, 4, 5] => "평일".into(),
        [0, 6] => "주말".into(),
        _ => d
            .iter()
            .filter_map(|n| ["일", "월", "화", "수", "목", "금", "토"].get(*n as usize))
            .copied()
            .collect::<Vec<_>>()
            .join("·"),
    }
}
/// Plain-language summary of a schedule for lists and previews, e.g.
/// "평일 09:18~18:18 · 60분마다".
pub fn describe(s: &Value) -> String {
    let days: Option<Vec<u64>> = s["days"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_u64()).collect());
    let time = s["time"].as_str().unwrap_or("21:00");
    let minutes = s["minutes"].as_u64().unwrap_or(0);
    let every = if minutes > 0 && minutes % 1440 == 0 {
        format!("{}일마다", minutes / 1440)
    } else if minutes >= 60 && minutes % 60 == 0 {
        if minutes == 60 {
            "1시간마다".into()
        } else {
            format!("{}시간마다", minutes / 60)
        }
    } else {
        format!("{minutes}분마다")
    };
    let mut text = match s["kind"].as_str().unwrap_or("manual") {
        "manual" => return "수동 실행".into(),
        "once" => match DateTime::parse_from_rfc3339(s["at"].as_str().unwrap_or("")) {
            Ok(at) => format!(
                "한 번 · {}",
                at.with_timezone(&Local).format("%Y-%m-%d %H:%M")
            ),
            Err(_) => "한 번 · 일시 미지정".into(),
        },
        "interval" => match (s["startTime"].as_str(), s["endTime"].as_str()) {
            (Some(a), Some(b)) => format!(
                "{} {a}~{b} · {every}",
                weekday_text(days.as_deref().unwrap_or(&[]))
            ),
            _ => format!("{every} (직전 실행 기준)"),
        },
        "daily" => format!("{} {time}", weekday_text(days.as_deref().unwrap_or(&[]))),
        "weekly" => format!(
            "매주 {} {time}",
            match days.as_deref() {
                Some(d) if !d.is_empty() => weekday_text(d),
                _ => "요일 미지정".into(),
            }
        ),
        "monthly" => format!("매월 {}일 {time}", s["day"].as_u64().unwrap_or(1)),
        "yearly" => format!(
            "매년 {}월 {}일 {time}",
            s["month"].as_u64().unwrap_or(1),
            s["day"].as_u64().unwrap_or(1)
        ),
        other => other.to_string(),
    };
    if let Some(n) = s["skipDates"]
        .as_array()
        .map(|a| a.len())
        .filter(|n| *n > 0)
    {
        text.push_str(&format!(" · 제외일 {n}개"));
    }
    if s["missed"].as_str() == Some("skip") {
        text.push_str(" · 놓치면 건너뜀");
    }
    text
}
/// The next `count` run times after `after` (empty for manual/finished schedules).
pub fn upcoming(s: &Value, after: DateTime<Utc>, count: usize) -> Result<Vec<DateTime<Utc>>> {
    let mut out = vec![];
    let mut at = after;
    for _ in 0..count {
        match next(s, at)? {
            Some(n) => {
                let t = DateTime::parse_from_rfc3339(&n)?.with_timezone(&Utc);
                out.push(t);
                at = t;
            }
            None => break,
        }
        if s["kind"] == "interval" && s.get("startTime").is_none() {
            break;
        }
    }
    Ok(out)
}

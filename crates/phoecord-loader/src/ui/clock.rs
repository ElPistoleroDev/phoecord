//! Discord's ISO 8601 times as the short local times a message row shows (task 2.4.9).

/// Seconds since the Unix epoch of `2026-12-02T10:31:00.123000+00:00` (or `…Z`); `None` when the
/// text is not one.
pub fn parse(iso: &str) -> Option<i64> {
    let b = iso.as_bytes();
    let num = |from: usize, len: usize| -> Option<i64> {
        let part = iso.get(from..from + len)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b' ') {
        return None;
    }
    let (year, month, day) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (hour, minute, second) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    let mut rest = &iso[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        rest = frac.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest {
        "" | "Z" => 0,
        _ => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let hh = rest.get(1..3)?.parse::<i64>().ok()?;
            let mm = rest.get(4..6)?.parse::<i64>().ok()?;
            sign * (hh * 3600 + mm * 60)
        }
    };
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `HH:MM` of `secs` shifted by `offset` seconds; with the day and month (`02.12 14:32`) when that
/// day is not the day of `now`.
pub fn short(secs: i64, now: i64, offset: i64) -> String {
    let (t, n) = (secs + offset, now + offset);
    let (day, today) = (t.div_euclid(86_400), n.div_euclid(86_400));
    let in_day = t.rem_euclid(86_400);
    let hm = format!("{:02}:{:02}", in_day / 3600, in_day % 3600 / 60);
    if day == today {
        return hm;
    }
    let (_, m, d) = civil_from_days(day);
    format!("{d:02}.{m:02} {hm}")
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Now, in seconds since the Unix epoch.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// How far into the current second it is, in milliseconds.
pub fn subsec_ms() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_millis())
}

/// The local time's offset from UTC, in seconds, rounded to a quarter hour; 0 when unknown.
pub fn local_offset() -> i64 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
        let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
        let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
        // SAFETY: both write one SYSTEMTIME each into memory of this frame.
        unsafe {
            GetLocalTime(&mut local);
            GetSystemTime(&mut utc);
        }
        let secs = |t: &SYSTEMTIME| {
            days_from_civil(t.wYear.into(), t.wMonth.into(), t.wDay.into()) * 86_400
                + i64::from(t.wHour) * 3600
                + i64::from(t.wMinute) * 60
        };
        let quarter = 900;
        ((secs(&local) - secs(&utc)) as f64 / quarter as f64).round() as i64 * quarter
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// `iso` as a short local time; `None` when it is not a time.
pub fn local_short(iso: &str) -> Option<String> {
    Some(short(parse(iso)?, now(), local_offset()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discord_times_parse_with_and_without_fractions_and_offsets() {
        let t = parse("2026-12-02T10:31:00.123000+00:00").unwrap();
        assert_eq!(parse("2026-12-02T10:31:00Z"), Some(t));
        assert_eq!(parse("2026-12-02T13:31:00+03:00"), Some(t));
        assert_eq!(parse("2026-12-02T10:31:00"), Some(t));
        assert_eq!(t % 86_400, 10 * 3600 + 31 * 60);
        assert_eq!(parse("1970-01-01T00:00:00Z"), Some(0));
        for bad in [
            "",
            "yesterday",
            "2026-13-02T10:31:00Z",
            "2026-12-02T10:31:00+0x:00",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_short_time_has_the_date_only_on_another_day() {
        let t = parse("2026-12-02T10:31:00Z").unwrap();
        assert_eq!(short(t, t + 600, 0), "10:31");
        assert_eq!(short(t, t + 600, 5 * 3600), "15:31");
        assert_eq!(short(t, t + 86_400, 0), "02.12 10:31");
        // Late in the evening in UTC+5 is already the next day.
        let late = parse("2026-12-02T20:00:00Z").unwrap();
        assert_eq!(short(late, late, 5 * 3600), "01:00");
    }

    #[test]
    fn days_round_trip() {
        for day in [-1000, 0, 19_000, 20_424, 50_000] {
            let (y, m, d) = civil_from_days(day);
            assert_eq!(days_from_civil(y, m, d), day);
        }
    }
}

//! Days, counted from 1 January 1970. No time zones, no clock.

/// Days since 1970 for `2024`, `2024-05` or `2024-05-17`.
pub fn parse_day(s: &str) -> Option<i64> {
    let mut parts = s.split(['-', '/']);
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next().map_or(Some(1), |m| m.parse().ok())?;
    let day: i64 = parts.next().map_or(Some(1), |d| d.parse().ok())?;
    if parts.next().is_some() || !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let length = match month {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=length).contains(&day) {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// The first day found at the start of text such as `2024-05-17T08:00:00Z`.
pub fn from_timestamp(s: &str) -> Option<i64> {
    parse_day(s.trim().get(..10)?)
}

/// Year, month and day.
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}

/// `17 May 2024`
pub fn show(days: i64) -> String {
    const MONTHS: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (y, m, d) = civil(days);
    format!("{d} {} {y}", MONTHS[m as usize - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days() {
        assert_eq!(parse_day("1970-01-01"), Some(0));
        assert_eq!(parse_day("2000-03-01"), Some(11_017));
        assert_eq!(parse_day("2024"), parse_day("2024-01-01"));
        assert_eq!(parse_day("2023-02-29"), None);
        assert!(parse_day("2024-02-29").is_some());
        assert_eq!(from_timestamp("2024-05-17T08:00:00Z"), parse_day("2024-05-17"));
        assert_eq!(from_timestamp("soon"), None);
    }

    #[test]
    fn there_and_back() {
        for d in (-20_000..60_000).step_by(37) {
            let (y, m, day) = civil(d);
            assert_eq!(parse_day(&format!("{y}-{m}-{day}")), Some(d));
        }
        assert_eq!(show(parse_day("2024-05-17").unwrap()), "17 May 2024");
    }
}

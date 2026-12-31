use chrono::{DateTime, Datelike, Local, Offset, Timelike, Utc};

use crate::i18n::{Language, Localizer};

pub fn local_offset_seconds() -> i32 {
    Local::now().offset().fix().local_minus_utc()
}

fn clock_local(local: DateTime<Local>) -> String {
    format!("{:02}:{:02}", local.hour(), local.minute())
}

fn full_date_local(local: DateTime<Local>, l10n: &Localizer) -> String {
    match l10n.language() {
        Language::En => local.format("%-d %B %Y").to_string(),
        Language::Zh | Language::Ja => local.format("%Y年%-m月%-d日").to_string(),
    }
}

pub fn clock(at: DateTime<Utc>) -> String {
    clock_local(at.with_timezone(&Local))
}

pub fn list_time_at(at: DateTime<Utc>, now: &DateTime<Local>, l10n: &Localizer) -> String {
    let local = at.with_timezone(&Local);
    let today = now.date_naive();
    let day = local.date_naive();
    if day == today {
        return clock_local(local);
    }
    if (today - day).num_days() == 1 {
        return l10n.text("time-yesterday");
    }
    if (today - day).num_days() < 7 {
        return weekday_short(local.weekday(), l10n);
    }
    if local.year() == now.year() {
        match l10n.language() {
            Language::En => local.format("%-d %b").to_string(),
            Language::Zh | Language::Ja => local.format("%-m月%-d日").to_string(),
        }
    } else {
        full_date_local(local, l10n)
    }
}

pub fn list_time(at: DateTime<Utc>, l10n: &Localizer) -> String {
    list_time_at(at, &Local::now(), l10n)
}

pub fn day_label(at: DateTime<Utc>, l10n: &Localizer) -> String {
    let local = at.with_timezone(&Local);
    let now = Local::now();
    let today = now.date_naive();
    let day = local.date_naive();
    if day == today {
        l10n.text("day-today")
    } else if (today - day).num_days() == 1 {
        l10n.text("time-yesterday")
    } else {
        full_date_local(local, l10n)
    }
}

pub fn day_key(at: DateTime<Utc>) -> (i32, u32, u32) {
    let local = at.with_timezone(&Local);
    (local.year(), local.month(), local.day())
}

pub fn ago(at: DateTime<Utc>, l10n: &Localizer) -> String {
    let seconds = (Utc::now() - at).num_seconds().max(0);
    if seconds < 60 {
        l10n.text("time-just-now")
    } else if seconds < 3600 {
        l10n.text_count("time-minutes", (seconds / 60) as u64)
    } else if seconds < 86_400 {
        l10n.text_count("time-hours", (seconds / 3600) as u64)
    } else if seconds < 604_800 {
        l10n.text_count("time-days", (seconds / 86_400) as u64)
    } else if seconds < 2_592_000 {
        l10n.text_count("time-weeks", (seconds / 604_800) as u64)
    } else if seconds < 31_536_000 {
        l10n.text_count("time-months", (seconds / 2_592_000) as u64)
    } else {
        l10n.text_count("time-years", (seconds / 31_536_000) as u64)
    }
}

pub fn full_date(at: DateTime<Utc>, l10n: &Localizer) -> String {
    full_date_local(at.with_timezone(&Local), l10n)
}

fn weekday_short(weekday: chrono::Weekday, l10n: &Localizer) -> String {
    let key = match weekday {
        chrono::Weekday::Mon => "weekday-mon",
        chrono::Weekday::Tue => "weekday-tue",
        chrono::Weekday::Wed => "weekday-wed",
        chrono::Weekday::Thu => "weekday-thu",
        chrono::Weekday::Fri => "weekday-fri",
        chrono::Weekday::Sat => "weekday-sat",
        chrono::Weekday::Sun => "weekday-sun",
    };
    l10n.text(key)
}

// Kept as the shared count formatter; views/worlds.rs currently formats visit counts with its own helper.
#[allow(dead_code)]
pub fn number(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.0}k", n as f64 / 1_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// Human-readable binary file size, using the same small set of units the
/// inventory and storage bar need.
pub fn bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Datelike, Duration, TimeZone};

    use super::*;

    #[test]
    fn list_time_at_uses_the_provided_now() {
        let l10n = Localizer::new(Language::En);
        let now_local = Local
            .with_ymd_and_hms(2026, 6, 15, 12, 0, 0)
            .single()
            .expect("fixed local time");
        let today = now_local.with_timezone(&Utc);
        assert_eq!(list_time_at(today, &now_local, &l10n), "12:00");

        let yesterday = (now_local - Duration::days(1)).with_timezone(&Utc);
        assert_eq!(
            list_time_at(yesterday, &now_local, &l10n),
            l10n.text("time-yesterday")
        );

        let three_days = (now_local - Duration::days(3)).with_timezone(&Utc);
        let local = three_days.with_timezone(&Local);
        assert_eq!(
            list_time_at(three_days, &now_local, &l10n),
            weekday_short(local.weekday(), &l10n)
        );

        let earlier_this_year = (now_local - Duration::days(40)).with_timezone(&Utc);
        assert_eq!(list_time_at(earlier_this_year, &now_local, &l10n), "6 May");

        let last_year = (now_local - Duration::days(400)).with_timezone(&Utc);
        assert_eq!(list_time_at(last_year, &now_local, &l10n), "11 May 2025");
    }
}

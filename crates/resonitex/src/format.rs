use chrono::{DateTime, Datelike, Local, Offset, Timelike, Utc};

use crate::i18n::{Language, Localizer};

pub fn local_offset_seconds() -> i32 {
    Local::now().offset().fix().local_minus_utc()
}

pub fn clock(at: DateTime<Utc>) -> String {
    let local = at.with_timezone(&Local);
    format!("{:02}:{:02}", local.hour(), local.minute())
}

pub fn list_time(at: DateTime<Utc>, l10n: &Localizer) -> String {
    let local = at.with_timezone(&Local);
    let now = Local::now();
    let today = now.date_naive();
    let day = local.date_naive();
    if day == today {
        return clock(at);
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
        full_date(at, l10n)
    }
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
        full_date(at, l10n)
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
    let local = at.with_timezone(&Local);
    match l10n.language() {
        Language::En => local.format("%-d %B %Y").to_string(),
        Language::Zh | Language::Ja => local.format("%Y年%-m月%-d日").to_string(),
    }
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

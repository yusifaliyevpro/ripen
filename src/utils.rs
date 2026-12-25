use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

/// Open a web page in the default browser.
pub fn open_in_browser(url: &str) {
    // None of these go through a shell, which would run commands hidden in a URL.
    let mut command = if cfg!(windows) {
        let mut command = quiet("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        quiet(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
    };
    if url.starts_with("https://") || url.starts_with("http://") {
        let _ = command.arg(url).spawn();
    }
}

/// Copy text to the clipboard. Returns whether that worked, because Linux often has no program for it.
pub fn copy_to_clipboard(text: &str) -> bool {
    let copy = |program: &str, arguments: &[&str]| -> io::Result<()> {
        let mut child = quiet(program).args(arguments).stdin(Stdio::piped()).spawn()?;
        child.stdin.take().map_or(Ok(()), |mut stdin| stdin.write_all(text.as_bytes()))?;
        if child.wait()?.success() { Ok(()) } else { Err(io::ErrorKind::Other.into()) }
    };
    let result = if cfg!(windows) {
        copy("clip", &[])
    } else if cfg!(target_os = "macos") {
        copy("pbcopy", &[])
    } else {
        copy("xclip", &["-selection", "clipboard"])
            .or_else(|_| copy("xsel", &["--clipboard", "--input"]))
            .or_else(|_| copy("wl-copy", &[]))
    };
    result.is_ok()
}

/// The time of an ISO date in UTC, such as `2025-01-31T12:00:00.000Z`.
fn parse_date(date: &str) -> Option<SystemTime> {
    let (day, time) = date.strip_suffix('Z')?.split_once('T')?;
    let mut day = day.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (day.next()??, day.next()??, day.next()??);
    let mut time = time.splitn(3, ':');
    let hours: u64 = time.next()?.parse().ok()?;
    let minutes: u64 = time.next()?.parse().ok()?;
    let seconds: f64 = time.next()?.parse().ok()?;

    // Days since 1970, counting years from March so that leap days come last.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day - 719_469;
    let seconds = Duration::try_from_secs_f64(seconds).ok()?;
    let minutes = u64::try_from(days).ok()? * 24 * 60 + hours * 60 + minutes;
    UNIX_EPOCH.checked_add(Duration::from_secs(minutes * 60) + seconds)
}

/// The ISO date of a time in milliseconds since 1970.
pub fn iso_date(milliseconds: u64) -> String {
    let (days, rest) = (milliseconds / 86_400_000, milliseconds % 86_400_000);
    // The reverse of `parse_date`. An era has 400 years, and years start in March.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (year, month) = if month < 10 { (year, month + 3) } else { (year + 1, month - 9) };
    let (hours, minutes, seconds) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60);
    format!("{:04}-{month:02}-{day:02}T{hours:02}:{minutes:02}:{seconds:02}.{:03}Z", year + era * 400, rest % 1000)
}

/// How long ago a date was. `None` for dates that are missing or in the future.
pub fn age(date: &str, now: SystemTime) -> Option<Duration> {
    now.duration_since(parse_date(date)?).ok()
}

pub fn is_from_today(date: &str, now: SystemTime) -> bool {
    age(date, now).is_some_and(|age| age.as_secs() < 24 * 60 * 60)
}

/// A short age such as `21h`, `3d`, `1mo` or `2y`.
pub fn format_age(date: &str, now: SystemTime) -> String {
    let Some(age) = age(date, now) else { return String::new() };
    let minutes = age.as_secs() / 60;
    let (hours, days) = (minutes / 60, minutes / 60 / 24);
    match days {
        0 if hours == 0 => format!("{minutes}m"),
        0 => format!("{hours}h"),
        1..30 => format!("{days}d"),
        30..365 => format!("{}mo", days / 30),
        _ => format!("{}y", days / 365),
    }
}

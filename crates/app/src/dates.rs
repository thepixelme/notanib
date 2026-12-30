//! The day a note was last changed, as the list writes it, and today's date, as
//! the writer would.

use crate::formats::DateFormat;
use notanib_core::templates::Now;
use std::time::{SystemTime, UNIX_EPOCH};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const LONG_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// "Dec 26", and the year with it when that isn't this one.
pub fn day(then: SystemTime, this_year: i64, format: DateFormat) -> String {
    written(local(then), &MONTHS, this_year, format)
}

/// "Today", "Yesterday", "December 26".
pub fn day_in_words(then: SystemTime, format: DateFormat) -> String {
    let (day, today) = (local(then), local(SystemTime::now()));
    match count(today) - count(day) {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ => written(day, &LONG_MONTHS, today.0, format),
    }
}

/// "8:40 AM", or "08:40" where a day has 24 hours.
pub fn time(then: SystemTime) -> String {
    #[cfg(target_os = "macos")]
    if let Some(time) = system::time(seconds(then)) {
        return time;
    }
    clock(then)
}

/// Days, counted from some day long ago.
fn count((year, month, day): Day) -> i64 {
    // With March as the first month, so that a leap day comes last.
    let (year, month) = if month < 2 {
        (year - 1, month as i64 + 10)
    } else {
        (year, month as i64 - 2)
    };
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    365 * year + leaps + (153 * month + 2) / 5 + i64::from(day)
}

pub fn this_year() -> i64 {
    local(SystemTime::now()).0
}

/// The date and the time in the writer's language: the date with the part first
/// that they chose, and the time as their region has it.
#[cfg(target_os = "macos")]
pub fn now(format: DateFormat) -> Now {
    let now = SystemTime::now();
    let (date, time) = system::date_and_time(seconds(now), format, None).unwrap_or_default();
    if date.is_empty() || time.is_empty() {
        return plain(format);
    }
    Now { date, time }
}

#[cfg(not(target_os = "macos"))]
pub fn now(format: DateFormat) -> Now {
    plain(format)
}

/// Without the system to ask.
fn plain(format: DateFormat) -> Now {
    let now = SystemTime::now();
    Now {
        date: whole(local(now), format),
        time: clock(now),
    }
}

/// "Tuesday, December 29, 2026".
fn whole((year, month, day): Day, format: DateFormat) -> String {
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    // Counted with March as the first month, so that a leap day comes last.
    const BEFORE: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let month = month.min(11);
    let from = if month < 2 { year - 1 } else { year };
    let days = from + from.div_euclid(4) - from.div_euclid(100) + from.div_euclid(400);
    let weekday = DAYS[(days + BEFORE[month] + i64::from(day)).rem_euclid(7) as usize];
    let month = LONG_MONTHS[month];
    match format {
        DateFormat::Month => format!("{weekday}, {month} {day}, {year}"),
        DateFormat::Day => format!("{weekday}, {day} {month} {year}"),
        DateFormat::Year => format!("{year} {month} {day}, {weekday}"),
    }
}

/// How macOS writes a date. GPUI doesn't say, and a crate that does would bring
/// every language with it, when the Mac has them already.
#[cfg(target_os = "macos")]
#[expect(unsafe_code)]
mod system {
    use super::DateFormat;
    use std::ffi::{c_char, c_double, c_long, c_void};
    use std::ptr::null;

    type Ref = *const c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFLocaleLanguageCode: Ref;
        fn CFRelease(it: Ref);
        fn CFEqual(a: Ref, b: Ref) -> u8;
        fn CFLocaleCopyCurrent() -> Ref;
        fn CFLocaleCopyPreferredLanguages() -> Ref;
        fn CFLocaleCreate(allocator: Ref, name: Ref) -> Ref;
        fn CFLocaleGetValue(locale: Ref, key: Ref) -> Ref;
        fn CFArrayGetCount(array: Ref) -> c_long;
        fn CFArrayGetValueAtIndex(array: Ref, ix: c_long) -> Ref;
        fn CFDateFormatterCreate(allocator: Ref, locale: Ref, date: c_long, time: c_long) -> Ref;
        fn CFDateFormatterCreateStringWithAbsoluteTime(
            allocator: Ref,
            formatter: Ref,
            at: c_double,
        ) -> Ref;
        /// The pattern stays the formatter's own.
        fn CFDateFormatterGetFormat(formatter: Ref) -> Ref;
        fn CFDateFormatterSetFormat(formatter: Ref, pattern: Ref);
        fn CFStringCreateWithBytes(
            allocator: Ref,
            bytes: *const u8,
            len: c_long,
            encoding: u32,
            external: u8,
        ) -> Ref;
        fn CFStringGetCString(it: Ref, into: *mut c_char, size: c_long, encoding: u32) -> u8;
    }
    const UTF8: u32 = 0x0800_0100;
    const NONE: c_long = 0;
    const SHORT: c_long = 1;
    const FULL: c_long = 4;
    /// From 1970 to 2001, where Core Foundation starts counting.
    const TO_2001: i64 = 978_307_200;

    /// Something that is ours to let go of.
    struct Owned(Ref);

    impl Owned {
        fn new(it: Ref) -> Option<Self> {
            // Not then_some, which would make one of nothing and let go of it.
            (!it.is_null()).then(|| Self(it))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: it isn't null, and came from a function that says Create or
            // Copy, so it is released once, here.
            unsafe { CFRelease(self.0) }
        }
    }

    /// The date with its weekday, and the time without seconds. `language` is
    /// one to use instead of the writer's, as in "vi-VN".
    ///
    /// A language that has the chosen part first keeps its own way to write a
    /// date. In any other, the parts are put in that order.
    pub fn date_and_time(
        unix: i64,
        format: DateFormat,
        language: Option<&str>,
    ) -> Option<(String, String)> {
        let locale = match language {
            Some(name) => named(name)?,
            None => writers()?,
        };
        let written = |date, time| {
            let at = (unix - TO_2001) as c_double;
            // SAFETY: the locale is alive, the styles are ones it knows, and each
            // result is owned.
            let text = unsafe {
                let made = Owned::new(CFDateFormatterCreate(null(), locale.0, date, time))?;
                if date != NONE {
                    let own = read(CFDateFormatterGetFormat(made.0));
                    if own.is_none_or(|own| first_of(&own) != Some(format)) {
                        CFDateFormatterSetFormat(made.0, made_of(pattern(format))?.0);
                    }
                }
                Owned::new(CFDateFormatterCreateStringWithAbsoluteTime(
                    null(),
                    made.0,
                    at,
                ))?
            };
            read(text.0)
        };
        Some((written(FULL, NONE)?, written(NONE, SHORT)?))
    }

    /// The time as the rest of the window is written, which is in English, with
    /// the writer's own clock.
    pub fn time(unix: i64) -> Option<String> {
        let at = (unix - TO_2001) as c_double;
        // SAFETY: the locale is alive, the styles are ones it knows, and each
        // result is owned.
        let text = unsafe {
            let locale = Owned::new(CFLocaleCopyCurrent())?;
            let made = Owned::new(CFDateFormatterCreate(null(), locale.0, NONE, SHORT))?;
            let text = CFDateFormatterCreateStringWithAbsoluteTime(null(), made.0, at);
            Owned::new(text)?
        };
        read(text.0)
    }

    #[cfg(test)]
    pub fn is_nothing_nothing() -> bool {
        Owned::new(null()).is_none()
    }

    fn pattern(format: DateFormat) -> &'static str {
        match format {
            DateFormat::Month => "EEEE, MMMM d, y",
            DateFormat::Day => "EEEE, d MMMM y",
            DateFormat::Year => "y MMMM d, EEEE",
        }
    }

    /// What a pattern like "EEEE, MMMM d, y" starts with, after the weekday.
    /// Words of the language stand between apostrophes.
    fn first_of(pattern: &str) -> Option<DateFormat> {
        let mut quoted = false;
        pattern.chars().find_map(|letter| {
            quoted ^= letter == '\'';
            match letter {
                _ if quoted => None,
                'M' | 'L' => Some(DateFormat::Month),
                'd' => Some(DateFormat::Day),
                'y' => Some(DateFormat::Year),
                _ => None,
            }
        })
    }

    fn made_of(text: &str) -> Option<Owned> {
        let len = text.len() as c_long;
        // SAFETY: the bytes are UTF-8 and as many as it is told, and are copied.
        Owned::new(unsafe { CFStringCreateWithBytes(null(), text.as_ptr(), len, UTF8, 0) })
    }

    fn named(name: &str) -> Option<Owned> {
        let name = made_of(name)?;
        // SAFETY: the name is alive, and what is made is ours.
        Owned::new(unsafe { CFLocaleCreate(null(), name.0) })
    }

    /// The system tells a program without a translation that it is in English.
    /// What is written into a note is in the language its writer reads first.
    /// When that is the same one, the system's own answer has their other wishes
    /// in it, such as a clock of 24 hours.
    fn writers() -> Option<Owned> {
        // SAFETY: what is got from an array or a locale is only used while that
        // is alive, and the index is inside the array.
        unsafe {
            let current = Owned::new(CFLocaleCopyCurrent())?;
            let Some(languages) = Owned::new(CFLocaleCopyPreferredLanguages()) else {
                return Some(current);
            };
            if CFArrayGetCount(languages.0) == 0 {
                return Some(current);
            }
            let first = CFArrayGetValueAtIndex(languages.0, 0);
            let Some(first) = Owned::new(CFLocaleCreate(null(), first)) else {
                return Some(current);
            };
            let theirs = CFLocaleGetValue(first.0, kCFLocaleLanguageCode);
            let ours = CFLocaleGetValue(current.0, kCFLocaleLanguageCode);
            let same = theirs.is_null() || ours.is_null() || CFEqual(theirs, ours) != 0;
            Some(if same { current } else { first })
        }
    }

    /// The words of a string that is alive while this runs.
    fn read(it: Ref) -> Option<String> {
        if it.is_null() {
            return None;
        }
        let mut into = [0_u8; 256];
        // SAFETY: it is a string, and no more is written than there is room for,
        // with a nought at the end.
        let fits =
            unsafe { CFStringGetCString(it, into.as_mut_ptr().cast(), into.len() as c_long, UTF8) };
        if fits == 0 {
            return None;
        }
        let text = std::ffi::CStr::from_bytes_until_nul(&into).ok()?;
        Some(text.to_str().ok()?.to_owned())
    }
}

fn written(
    (year, month, day): Day,
    months: &[&str; 12],
    this_year: i64,
    format: DateFormat,
) -> String {
    let month = months[month.min(11)];
    let short = match format {
        DateFormat::Day => format!("{day} {month}"),
        DateFormat::Month | DateFormat::Year => format!("{month} {day}"),
    };
    match format {
        _ if year == this_year => short,
        DateFormat::Month => format!("{short}, {year}"),
        DateFormat::Day => format!("{short} {year}"),
        DateFormat::Year => format!("{year} {short}"),
    }
}

/// Today in full, and short with its year.
pub fn examples(format: DateFormat) -> (String, String) {
    let today = local(SystemTime::now());
    (
        now(format).date,
        written(today, &MONTHS, today.0 - 1, format),
    )
}

fn seconds(then: SystemTime) -> i64 {
    match then.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    }
}

/// Year, month from nought, and day, where the writer is.
fn local(then: SystemTime) -> (i64, usize, u32) {
    local_and_clock(then).0
}

fn clock(then: SystemTime) -> String {
    let (_, (hour, minute)) = local_and_clock(then);
    format!("{hour:02}:{minute:02}")
}

type Day = (i64, usize, u32);

#[cfg(unix)]
#[expect(unsafe_code)]
fn local_and_clock(then: SystemTime) -> (Day, (u32, u32)) {
    use std::ffi::{c_char, c_int, c_long};

    /// struct tm, as macOS, the BSDs, glibc and musl all have it.
    #[repr(C)]
    struct Tm {
        sec: c_int,
        min: c_int,
        hour: c_int,
        mday: c_int,
        mon: c_int,
        year: c_int,
        wday: c_int,
        yday: c_int,
        isdst: c_int,
        gmtoff: c_long,
        zone: *const c_char,
    }
    unsafe extern "C" {
        fn localtime_r(time: *const i64, into: *mut Tm) -> *mut Tm;
    }

    let time = seconds(then);
    let mut into = std::mem::MaybeUninit::<Tm>::uninit();
    // SAFETY: both pointers are to live values of the types the C library has on
    // a 64-bit Unix, the only kind notanib builds for. It fills the second one
    // whenever it doesn't answer null, and it is only read then.
    let tm = unsafe {
        if localtime_r(&raw const time, into.as_mut_ptr()).is_null() {
            return (utc(time), utc_clock(time));
        }
        into.assume_init()
    };
    let day = (
        i64::from(tm.year) + 1900,
        tm.mon.max(0) as usize,
        tm.mday.max(1) as u32,
    );
    (day, (tm.hour.max(0) as u32, tm.min.max(0) as u32))
}

#[cfg(windows)]
#[expect(unsafe_code)]
fn local_and_clock(then: SystemTime) -> (Day, (u32, u32)) {
    /// SYSTEMTIME: year, month from one, weekday, day, hour, minute, second and
    /// thousandth.
    type Parts = [u16; 8];
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToSystemTime(time: *const [u32; 2], into: *mut Parts) -> i32;
        fn SystemTimeToTzSpecificLocalTimeEx(
            zone: *const std::ffi::c_void,
            utc: *const Parts,
            into: *mut Parts,
        ) -> i32;
    }

    let time = seconds(then);
    // Counted from 1601, in ten millionths of a second, low half first.
    let ticks = time
        .checked_add(11_644_473_600)
        .and_then(|it| u64::try_from(it).ok()?.checked_mul(10_000_000));
    let there = ticks.and_then(|ticks| {
        let halves = [ticks as u32, (ticks >> 32) as u32];
        let (mut utc, mut here) = (Parts::default(), Parts::default());
        // SAFETY: every pointer is to a live value laid out as the system has it.
        // No zone means the one the computer is in, with the summer time that
        // was the rule in that year.
        let known = unsafe {
            FileTimeToSystemTime(&raw const halves, &raw mut utc) != 0
                && SystemTimeToTzSpecificLocalTimeEx(
                    std::ptr::null(),
                    &raw const utc,
                    &raw mut here,
                ) != 0
        };
        known.then_some(here)
    });
    let Some([year, month, _, day, hour, minute, ..]) = there else {
        return (utc(time), utc_clock(time));
    };
    let day = (
        i64::from(year),
        usize::from(month.max(1)) - 1,
        u32::from(day.max(1)),
    );
    (day, (u32::from(hour), u32::from(minute)))
}

#[cfg(not(any(unix, windows)))]
fn local_and_clock(then: SystemTime) -> (Day, (u32, u32)) {
    let time = seconds(then);
    (utc(time), utc_clock(time))
}

fn utc_clock(seconds: i64) -> (u32, u32) {
    let minutes = seconds.rem_euclid(86400) / 60;
    ((minutes / 60) as u32, (minutes % 60) as u32)
}

/// The date at Greenwich, counted from 1 March so that a leap day comes last.
fn utc(seconds: i64) -> (i64, usize, u32) {
    let days = seconds.div_euclid(86400) + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 2, 0)
    } else {
        (month - 10, 1)
    };
    (year + era * 400 + next, month as usize, date as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn days_are_counted_over_months_and_years() {
        for (day, next) in [
            ((2026, 11, 31), (2027, 0, 1)),
            ((2024, 1, 28), (2024, 1, 29)),
            ((2024, 1, 29), (2024, 2, 1)),
            ((2026, 1, 28), (2026, 2, 1)),
            ((2026, 6, 31), (2026, 7, 1)),
        ] {
            assert_eq!(count(next) - count(day), 1, "{day:?}");
        }
        let now = SystemTime::now();
        let hour = std::time::Duration::from_secs(3600);
        assert_eq!(day_in_words(now, DateFormat::Month), "Today");
        assert!(["Today", "Yesterday"].contains(&&*day_in_words(now - 23 * hour, DateFormat::Day)));
        assert!(!time(now).is_empty());
    }

    #[test]
    fn dates_are_counted_right() {
        assert_eq!(utc(0), (1970, 0, 1));
        assert_eq!(utc_clock(-60), (23, 59));
        assert_eq!(utc(-1), (1969, 11, 31));
        assert_eq!(utc(951_782_400), (2000, 1, 29));
        assert_eq!(utc(951_868_800), (2000, 2, 1));
        assert_eq!(utc(1_798_243_199), (2026, 11, 25));
        assert_eq!(utc(1_798_243_200), (2026, 11, 26));
    }

    #[test]
    fn the_system_agrees_to_a_day() {
        // No place is more than 14 hours from Greenwich.
        for days in 0..800 {
            let then = UNIX_EPOCH + Duration::from_secs(days * 86400 * 25 + 43200);
            let at = seconds(then);
            let near = [at - 86400, at, at + 86400].map(utc);
            assert!(near.contains(&local(then)), "{:?}", local(then));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_date_is_written_as_its_reader_would() {
        // Noon at Greenwich is the same day nearly everywhere.
        use DateFormat::{Day, Month, Year};
        let date = |language, format| {
            system::date_and_time(1_798_545_600, format, Some(language))
                .unwrap()
                .0
        };
        for language in ["en-US", "en-GB"] {
            assert_eq!(date(language, Month), "Tuesday, December 29, 2026");
            assert_eq!(date(language, Day), "Tuesday, 29 December 2026");
            assert_eq!(date(language, Year), "2026 December 29, Tuesday");
        }
        // A language that has it that way already writes it as it always does.
        let vi = date("vi-VN", Day);
        assert!(vi.contains("29 tháng 12"), "{vi}");
        let ja = date("ja-JP", Year);
        assert!(ja.contains("2026年12月29日"), "{ja}");
        let now = now(Month);
        assert!(!now.date.is_empty() && !now.time.is_empty());
    }

    #[test]
    fn a_year_is_written_when_it_is_another() {
        use DateFormat::{Day, Month, Year};
        for (format, this, other) in [
            (Month, "Dec 26", "Jan 6, 2025"),
            (Day, "26 Dec", "6 Jan 2025"),
            (Year, "Dec 26", "2025 Jan 6"),
        ] {
            assert_eq!(written((2026, 11, 26), &MONTHS, 2026, format), this);
            assert_eq!(written((2025, 0, 6), &MONTHS, 2026, format), other);
        }
    }

    #[test]
    fn a_date_without_the_system_has_its_weekday() {
        let whole = |date| whole(date, DateFormat::Month);
        assert_eq!(whole((2026, 11, 29)), "Tuesday, December 29, 2026");
        assert_eq!(whole((2024, 1, 29)), "Thursday, February 29, 2024");
        assert_eq!(whole((2000, 0, 1)), "Saturday, January 1, 2000");
        let year_first = super::whole((2026, 11, 29), DateFormat::Year);
        assert_eq!(year_first, "2026 December 29, Tuesday");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn nothing_is_never_let_go_of() {
        // The system ends the app if it is.
        assert!(system::is_nothing_nothing());
    }
}

//! The day a note was last changed, as the list writes it, and today's date, as
//! the writer would.

use notanib_core::templates::Now;
use std::time::{SystemTime, UNIX_EPOCH};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "26 Dec", and the year with it when that isn't this one.
pub fn day(then: SystemTime, this_year: i64) -> String {
    written(local(then), this_year)
}

pub fn this_year() -> i64 {
    local(SystemTime::now()).0
}

/// Today as a file name, which sorts by day in any language: "2026-12-29".
pub fn file_name() -> String {
    let (year, month, day) = local(SystemTime::now());
    format!("{year:04}-{:02}-{day:02}", month + 1)
}

/// The date and the time in the writer's language, as their region has them.
#[cfg(target_os = "macos")]
pub fn now() -> Now {
    let now = SystemTime::now();
    let (date, time) = system::date_and_time(seconds(now), None).unwrap_or_default();
    if date.is_empty() || time.is_empty() {
        return plain();
    }
    Now { date, time }
}

#[cfg(not(target_os = "macos"))]
pub fn now() -> Now {
    plain()
}

/// Without the system to ask.
fn plain() -> Now {
    Now {
        date: file_name(),
        time: clock(SystemTime::now()),
    }
}

/// How macOS writes a date. GPUI doesn't say, and a crate that does would bring
/// every language with it, when the Mac has them already.
#[cfg(target_os = "macos")]
#[expect(unsafe_code)]
mod system {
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
            (!it.is_null()).then_some(Self(it))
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
    pub fn date_and_time(unix: i64, language: Option<&str>) -> Option<(String, String)> {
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
                Owned::new(CFDateFormatterCreateStringWithAbsoluteTime(
                    null(),
                    made.0,
                    at,
                ))?
            };
            string(&text)
        };
        Some((written(FULL, NONE)?, written(NONE, SHORT)?))
    }

    fn named(name: &str) -> Option<Owned> {
        // SAFETY: the bytes are UTF-8 and as many as it is told, and are copied.
        unsafe {
            let len = name.len() as c_long;
            let name = CFStringCreateWithBytes(null(), name.as_ptr(), len, UTF8, 0);
            let name = Owned::new(name)?;
            Owned::new(CFLocaleCreate(null(), name.0))
        }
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

    fn string(it: &Owned) -> Option<String> {
        let mut into = [0_u8; 256];
        // SAFETY: it is a string, and no more is written than there is room for,
        // with a nought at the end.
        let fits = unsafe {
            CFStringGetCString(it.0, into.as_mut_ptr().cast(), into.len() as c_long, UTF8)
        };
        if fits == 0 {
            return None;
        }
        let text = std::ffi::CStr::from_bytes_until_nul(&into).ok()?;
        Some(text.to_str().ok()?.to_owned())
    }
}

fn written((year, month, day): (i64, usize, u32), this_year: i64) -> String {
    let month = MONTHS[month.min(11)];
    if year == this_year {
        format!("{day} {month}")
    } else {
        format!("{day} {month} {year}")
    }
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

#[cfg(not(unix))]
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
        let date = |language| {
            system::date_and_time(1_798_545_600, Some(language))
                .unwrap()
                .0
        };
        assert_eq!(date("en-GB"), "Tuesday, 29 December 2026");
        assert_eq!(date("en-US"), "Tuesday, December 29, 2026");
        assert!(date("vi-VN").contains("29 tháng 12"), "{}", date("vi-VN"));
        assert!(date("ja-JP").contains("12月29日"), "{}", date("ja-JP"));
        let now = now();
        assert!(!now.date.is_empty() && !now.time.is_empty());
    }

    #[test]
    fn days_sort_by_their_names() {
        let name = file_name();
        assert_eq!(name.len(), 10);
        assert!(name.starts_with(&this_year().to_string()));
    }

    #[test]
    fn a_year_is_written_when_it_is_another() {
        assert_eq!(written((2026, 11, 26), 2026), "26 Dec");
        assert_eq!(written((2025, 0, 6), 2026), "6 Jan 2025");
    }
}

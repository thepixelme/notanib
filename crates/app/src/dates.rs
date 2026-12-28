//! The day a note was last changed, as the list writes it.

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
#[cfg(unix)]
#[expect(unsafe_code)]
fn local(then: SystemTime) -> (i64, usize, u32) {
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
            return utc(time);
        }
        into.assume_init()
    };
    (
        i64::from(tm.year) + 1900,
        tm.mon.max(0) as usize,
        tm.mday.max(1) as u32,
    )
}

#[cfg(not(unix))]
fn local(then: SystemTime) -> (i64, usize, u32) {
    utc(seconds(then))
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

    #[test]
    fn a_year_is_written_when_it_is_another() {
        assert_eq!(written((2026, 11, 26), 2026), "26 Dec");
        assert_eq!(written((2025, 0, 6), 2026), "6 Jan 2025");
    }
}

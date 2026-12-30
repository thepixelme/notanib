//! How dates and numbers are written wherever the app shows one or puts one
//! into a note. Files are named after days in a way of their own, which sorts.

use gpui::{App, Global};
use serde::Deserialize;

/// Which part of a date comes first.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
pub enum DateFormat {
    /// "December 29, 2026", as in America.
    #[default]
    #[serde(rename = "month-first")]
    Month,
    /// "29 December 2026".
    #[serde(rename = "day-first")]
    Day,
    /// "2026 December 29".
    #[serde(rename = "year-first")]
    Year,
}

impl DateFormat {
    pub fn key(self) -> &'static str {
        match self {
            Self::Month => "month-first",
            Self::Day => "day-first",
            Self::Year => "year-first",
        }
    }
}

/// What parts the thousands of a number, and its decimals. In the settings file
/// it is an example of itself.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
pub enum NumberFormat {
    #[default]
    #[serde(rename = "1,234.5")]
    CommaThenDot,
    #[serde(rename = "1.234,5")]
    DotThenComma,
}

impl NumberFormat {
    pub const fn key(self) -> &'static str {
        match self {
            Self::CommaThenDot => "1,234.5",
            Self::DotThenComma => "1.234,5",
        }
    }

    /// "12,345".
    pub fn write(self, number: usize) -> String {
        let between = match self {
            Self::CommaThenDot => ',',
            Self::DotThenComma => '.',
        };
        let digits = number.to_string();
        let mut out = String::new();
        for (ix, digit) in digits.chars().enumerate() {
            if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
                out.push(between);
            }
            out.push(digit);
        }
        out
    }

    /// "4.2 MB", as a Mac counts them.
    pub fn size(self, bytes: u64) -> String {
        const UNITS: [&str; 3] = ["KB", "MB", "GB"];
        let mut size = bytes as f64 / 1000.;
        let mut unit = 0;
        while size >= 999.5 && unit + 1 < UNITS.len() {
            size /= 1000.;
            unit += 1;
        }
        let whole = unit == 0 || size >= 99.95;
        let says = format!("{size:.*}", usize::from(!whole));
        let point = match self {
            Self::CommaThenDot => ".",
            Self::DotThenComma => ",",
        };
        let says = match says.as_str() {
            // Never nothing for something.
            "0" => "1".to_owned(),
            _ => says.trim_end_matches(".0").replace('.', point),
        };
        format!("{says} {}", UNITS[unit])
    }
}

/// Both, as they are chosen now, for every window.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Formats {
    pub dates: DateFormat,
    pub numbers: NumberFormat,
}

impl Global for Formats {}

impl Formats {
    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_are_parted() {
        let (us, eu) = (NumberFormat::CommaThenDot, NumberFormat::DotThenComma);
        let all = [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (1234567, "1,234,567"),
        ];
        for (number, says) in all {
            assert_eq!(us.write(number), says);
            assert_eq!(eu.write(number), says.replace(',', "."));
        }
    }

    #[test]
    fn sizes_are_short() {
        let us = NumberFormat::CommaThenDot;
        for (bytes, says) in [
            (0, "1 KB"),
            (512_400, "512 KB"),
            (999_700, "1 MB"),
            (4_230_000, "4.2 MB"),
            (312_000_000, "312 MB"),
            (2_000_000_000, "2 GB"),
        ] {
            assert_eq!(us.size(bytes), says);
        }
        assert_eq!(NumberFormat::DotThenComma.size(4_230_000), "4,2 MB");
    }
}

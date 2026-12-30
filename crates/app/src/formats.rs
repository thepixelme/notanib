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
}

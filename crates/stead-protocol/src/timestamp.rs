//! Wire timestamps: RFC 3339 in UTC with milliseconds, such as `2026-12-18T09:30:00.250Z`.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;
use std::str::FromStr;

/// A point in time with millisecond precision, written on the wire as RFC 3339 in UTC with
/// exactly three fractional digits and a `Z` suffix. Years 0000 to 9999 are representable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp {
    unix_millis: i64,
}

/// The first millisecond of year 0000 and the last of year 9999, as Unix milliseconds.
const MIN_MILLIS: i64 = -62_167_219_200_000;
const MAX_MILLIS: i64 = 253_402_300_799_999;

const MILLIS_PER_DAY: i64 = 86_400_000;

impl Timestamp {
    /// The timestamp `unix_millis` milliseconds after 1970-01-01T00:00:00.000Z, or `None`
    /// when it falls outside years 0000 to 9999.
    pub fn from_unix_millis(unix_millis: i64) -> Option<Self> {
        (MIN_MILLIS..=MAX_MILLIS)
            .contains(&unix_millis)
            .then_some(Self { unix_millis })
    }

    /// Milliseconds since 1970-01-01T00:00:00.000Z.
    pub fn unix_millis(self) -> i64 {
        self.unix_millis
    }
}

/// Why a string isn't a wire timestamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimestampParseError;

impl fmt::Display for TimestampParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "expected an RFC 3339 UTC timestamp with milliseconds, like 2026-12-18T09:30:00.250Z",
        )
    }
}

impl std::error::Error for TimestampParseError {}

impl FromStr for Timestamp {
    type Err = TimestampParseError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bytes = text.as_bytes();
        if bytes.len() != 24 {
            return Err(TimestampParseError);
        }
        for (at, separator) in [
            (4, b'-'),
            (7, b'-'),
            (10, b'T'),
            (13, b':'),
            (16, b':'),
            (19, b'.'),
            (23, b'Z'),
        ] {
            if bytes[at] != separator {
                return Err(TimestampParseError);
            }
        }
        let number = |from: usize, to: usize| -> Result<i64, TimestampParseError> {
            bytes[from..to].iter().try_fold(0, |value, &byte| {
                if byte.is_ascii_digit() {
                    Ok(value * 10 + i64::from(byte - b'0'))
                } else {
                    Err(TimestampParseError)
                }
            })
        };
        let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
        let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
        let millis = number(20, 23)?;
        if !(1..=12).contains(&month)
            || !(1..=days_in_month(year, month)).contains(&day)
            || hour > 23
            || minute > 59
            || second > 59
        {
            return Err(TimestampParseError);
        }
        let day_millis = ((hour * 60 + minute) * 60 + second) * 1000 + millis;
        Ok(Self {
            unix_millis: days_from_civil(year, month, day) * MILLIS_PER_DAY + day_millis,
        })
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let days = self.unix_millis.div_euclid(MILLIS_PER_DAY);
        let day_millis = self.unix_millis.rem_euclid(MILLIS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let (seconds, millis) = (day_millis / 1000, day_millis % 1000);
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60,
        )
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
        text.parse().map_err(de::Error::custom)
    }
}

fn is_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The proleptic Gregorian date `days` after 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::Timestamp;
    use proptest::prelude::*;

    fn at(text: &str) -> Result<i64, super::TimestampParseError> {
        text.parse::<Timestamp>().map(Timestamp::unix_millis)
    }

    #[test]
    fn known_instants_parse_to_their_unix_millis() {
        assert_eq!(at("1970-01-01T00:00:00.000Z"), Ok(0));
        // `date -u -d 2026-12-18T09:30:00Z +%s` is 1797586200.
        assert_eq!(at("2026-12-18T09:30:00.250Z"), Ok(1_797_586_200_250));
        assert_eq!(at("2024-02-29T23:59:59.999Z"), Ok(1_709_251_199_999));
        assert_eq!(at("1969-12-31T23:59:59.999Z"), Ok(-1));
        assert_eq!(at("0000-01-01T00:00:00.000Z"), Ok(-62_167_219_200_000));
        assert_eq!(at("9999-12-31T23:59:59.999Z"), Ok(253_402_300_799_999));
    }

    #[test]
    fn only_the_canonical_utc_millisecond_form_parses() {
        for text in [
            "2026-12-18T09:30:00Z",
            "2026-12-18T09:30:00.25Z",
            "2026-12-18T09:30:00.250+00:00",
            "2026-12-18t09:30:00.250z",
            "2026-12-18 09:30:00.250Z",
            "2025-02-29T00:00:00.000Z",
            "2026-13-01T00:00:00.000Z",
            "2026-04-31T00:00:00.000Z",
            "2026-12-18T24:00:00.000Z",
            "2026-12-18T23:60:00.000Z",
            "2026-12-18T23:59:60.000Z",
            "+026-12-18T09:30:00.250Z",
        ] {
            assert!(text.parse::<Timestamp>().is_err(), "{text} parsed");
        }
    }

    #[test]
    fn serializes_as_a_json_string() {
        let timestamp: Timestamp = "2026-12-18T09:30:00.250Z".parse().unwrap();
        let json = serde_json::to_string(&timestamp).unwrap();
        assert_eq!(json, "\"2026-12-18T09:30:00.250Z\"");
        assert_eq!(serde_json::from_str::<Timestamp>(&json).unwrap(), timestamp);
    }

    #[test]
    fn out_of_range_millis_are_refused() {
        assert_eq!(Timestamp::from_unix_millis(-62_167_219_200_001), None);
        assert_eq!(Timestamp::from_unix_millis(253_402_300_800_000), None);
    }

    proptest! {
        #[test]
        fn every_representable_instant_round_trips(millis in -62_167_219_200_000_i64..=253_402_300_799_999) {
            let timestamp = Timestamp::from_unix_millis(millis).unwrap();
            prop_assert_eq!(timestamp.to_string().parse::<Timestamp>(), Ok(timestamp));
        }
    }
}

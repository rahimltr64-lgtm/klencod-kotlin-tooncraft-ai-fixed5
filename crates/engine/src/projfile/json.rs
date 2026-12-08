//! The project file's JSON as we read it (leniently: whole numbers where fractions go and the
//! other way round, missing keys and nulls) and write it (dates in ISO 8601 UTC, whole numbers
//! without a fraction).

use serde_json::{Map, Value};

/// The value under `key`, if `v` is an object holding a non-null one.
pub fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|x| !x.is_null())
}

/// A number (whole or not), if finite.
pub fn f64_at(v: &Value, key: &str) -> Option<f64> {
    number(get(v, key)?)
}

pub fn number(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// A whole number (or a fraction rounded toward zero).
pub fn i64_at(v: &Value, key: &str) -> Option<i64> {
    int(get(v, key)?)
}

pub fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_u64().map(|u| i64::try_from(u).unwrap_or(i64::MAX))).or_else(|| {
        let f = number(v)?;
        (f.abs() < 9.0e18).then_some(f as i64)
    })
}

pub fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    get(v, key)?.as_str()
}

pub fn bool_at(v: &Value, key: &str) -> Option<bool> {
    get(v, key)?.as_bool()
}

pub fn array_at<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    get(v, key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// A keyframed property's value at its first keyframe (the lowest frame), or a plain value where
/// a property isn't keyframed.
pub fn first_key(v: &Value) -> Option<&Value> {
    match get(v, "k").and_then(Value::as_array) {
        Some(keys) => {
            let frame = |k: &Value| i64_at(k, "f").unwrap_or(0);
            keys.iter().min_by_key(|k| frame(k)).and_then(|k| get(k, "vl"))
        }
        None if v.is_object() && v.get("k").is_some() => None,
        None => Some(v),
    }
}

/// `first_key` read as a number; a position value (`{"vl": x, …}`) reads as its coordinate.
pub fn first_number(v: &Value) -> Option<f64> {
    let k = first_key(v)?;
    number(k).or_else(|| f64_at(k, "vl"))
}

/// A float as the file writes it: whole numbers without a fraction, others as the shortest
/// decimal that reads back as the same `f32` (the app writes 0.7, never 0.699999988079071).
pub fn num(x: f32) -> Value {
    let x = if x.is_finite() { x } else { 0.0 };
    if x.fract() == 0.0 && x.abs() < 1.0e15 {
        return Value::from(x as i64);
    }
    format!("{x}").parse::<f64>().map_or_else(|_| Value::from(f64::from(x)), Value::from)
}

/// An object from pairs.
pub fn object<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_owned(), v);
    }
    Value::Object(m)
}

/// A UTC date and time broken into parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Civil {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The UTC date and time of `unix_seconds` (from 1970 on; earlier counts as 1970).
pub fn civil(unix_seconds: i64) -> Civil {
    let secs = unix_seconds.clamp(0, 253_402_300_799); // to the end of year 9999
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // days since 1970-01-01 to a date, by eras of 400 years from 0000-03-01
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Civil {
        year: year as u32,
        month: month as u32,
        day: day as u32,
        hour: (rest / 3600) as u32,
        minute: (rest % 3600 / 60) as u32,
        second: (rest % 60) as u32,
    }
}

/// `unix_seconds` as the file writes dates: `2026-11-13T10:00:00Z`.
pub fn date(unix_seconds: i64) -> String {
    let c = civil(unix_seconds);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", c.year, c.month, c.day, c.hour, c.minute, c.second)
}

/// A date as the project database's own date columns hold it: `2026-11-19 10:20:30.457` (UTC,
/// to the millisecond) from milliseconds since 1970.
pub fn database_date(unix_ms: i64) -> String {
    let ms = unix_ms.clamp(0, 253_402_300_799_999);
    let c = civil(ms.div_euclid(1000));
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        c.year,
        c.month,
        c.day,
        c.hour,
        c.minute,
        c.second,
        ms.rem_euclid(1000)
    )
}

/// The milliseconds since 1970 (UTC) of a date in a database's date column: `YYYY-MM-DD`, with
/// ` HH:MM`, `:SS` and `.SSS` after it if there (a `T` in place of the space, a `Z` or an offset
/// at the end, are read too); none for anything else.
pub fn parse_database_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let full = match s.len() {
        10 => format!("{s} 00:00:00"),
        16 => format!("{s}:00"),
        _ => s.to_owned(),
    };
    let seconds = parse_date(&full)?;
    // the fraction's first three digits, if any
    let fraction = full.get(19..).and_then(|r| r.strip_prefix('.')).map_or(0, |r| {
        let digits: String = r.chars().take_while(char::is_ascii_digit).chain("000".chars()).take(3).collect();
        digits.parse::<i64>().unwrap_or(0)
    });
    Some(seconds * 1000 + fraction)
}

/// The seconds since 1970 (UTC) of a date as files write them (`2026-11-13T10:00:00Z`; fractions
/// of a second and an offset such as `+01:00` are read too); none for anything else.
pub fn parse_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let num = |from: usize, to: usize| -> Option<i64> {
        let part = s.get(from..to)?;
        if part.bytes().all(|b| b.is_ascii_digit()) { part.parse().ok() } else { None }
    };
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    if s.get(4..5)? != "-" || s.get(7..8)? != "-" || !matches!(s.get(10..11)?, "T" | "t" | " ") {
        return None;
    }
    let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if s.get(13..14)? != ":" || s.get(16..17)? != ":" {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // what follows: fractions, then Z or an offset
    let mut rest = s.get(19..)?;
    if let Some(r) = rest.strip_prefix('.') {
        rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.get(..1)? {
                "+" => 1,
                "-" => -1,
                _ => return None,
            };
            let digits: String = rest.get(1..)?.chars().filter(|c| *c != ':').collect();
            if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let (h, m) = (digits.get(..2)?.parse::<i64>().ok()?, digits.get(2..)?.parse::<i64>().ok()?);
            sign * (h * 3600 + m * 60)
        }
    };
    // days from 1970-01-01, by eras of 400 years from 0000-03-01
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_iso_8601_utc() {
        assert_eq!(date(0), "1970-01-01T00:00:00Z");
        assert_eq!(date(1_651_394_536), "2022-05-01T08:42:16Z");
        assert_eq!(date(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(date(-5), "1970-01-01T00:00:00Z");
        assert_eq!(date(i64::MAX), "9999-12-31T23:59:59Z");
    }

    #[test]
    fn numbers_read_leniently_and_write_as_the_file_does() {
        let v: Value = serde_json::from_str(r#"{"a":1,"b":0.3529999852180481,"c":null,"d":"x","e":2.9}"#).unwrap();
        assert_eq!(f64_at(&v, "a"), Some(1.0));
        assert_eq!(i64_at(&v, "e"), Some(2));
        assert_eq!(f64_at(&v, "c"), None);
        assert_eq!(f64_at(&v, "d"), None);
        assert_eq!(num(24.0).to_string(), "24");
        // older files widened their floats (0.3529999852180481); the app now writes the shortest
        // form (its exports: "op": 0.6196581, "s": [0.7, 0.7], "d": 0.508547), read back the same
        for (x, text) in [
            (0.353f32, "0.353"),
            (0.6196581, "0.6196581"),
            (0.7, "0.7"),
            (0.508547, "0.508547"),
            (24.96, "24.96"),
            (-0.25, "-0.25"),
        ] {
            assert_eq!(num(x).to_string(), text);
            assert_eq!(num(x).as_f64().map(|v| v as f32), Some(x));
        }
        assert_eq!(num(f32::NAN).to_string(), "0");
    }

    #[test]
    fn keyframed_values_read_at_their_first_key() {
        let v: Value = serde_json::from_str(
            r#"{"v":1,"k":[{"v":1,"f":5,"vl":0.2},{"v":1,"f":0,"vl":{"v":1,"vl":179,"i":0,"o":0}}]}"#,
        )
        .unwrap();
        assert_eq!(first_number(&v), Some(179.0));
        assert_eq!(first_number(&serde_json::json!(0.5)), Some(0.5));
        assert_eq!(first_number(&serde_json::json!({"v":1,"k":[]})), None);
    }

    #[test]
    fn dates_read_back_to_their_seconds() {
        for t in [0, 1_651_394_536, 951_782_400, 1_763_030_400, 4_102_444_799] {
            assert_eq!(parse_date(&date(t)), Some(t));
        }
        assert_eq!(parse_date("2022-05-01T08:42:16.123Z"), Some(1_651_394_536));
        assert_eq!(parse_date("2022-05-01T10:42:16+02:00"), Some(1_651_394_536));
        assert_eq!(parse_date("2022-05-01T08:42:16"), Some(1_651_394_536));
        for bad in ["", "yesterday", "2022-13-01T00:00:00Z", "2022-05-01X08:42:16Z", "2022-05-01T08:42:16+2"] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
    }

    #[test]
    fn database_dates_keep_milliseconds_and_read_every_form() {
        assert_eq!(database_date(1_763_547_630_457), "2025-11-19 10:20:30.457");
        assert_eq!(database_date(0), "1970-01-01 00:00:00.000");
        for t in [0, 1_763_547_630_457, 951_782_400_001] {
            assert_eq!(parse_database_date(&database_date(t)), Some(t));
        }
        assert_eq!(parse_database_date("2025-11-19"), Some(1_763_510_400_000));
        assert_eq!(parse_database_date("2025-11-19 10:20"), Some(1_763_547_600_000));
        assert_eq!(parse_database_date("2025-11-19T10:20:30.4Z"), Some(1_763_547_630_400));
        assert_eq!(parse_database_date("2025-11-19 10:20:30"), Some(1_763_547_630_000));
        assert_eq!(parse_database_date("soon"), None);
    }
}

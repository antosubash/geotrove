//! Reads the times of a NetCDF file, as the CF conventions count them.
//!
//! Times stay texts, because some climate models use years of 360 days, which no date type holds.

/// The first day of the Gregorian calendar, as a Julian day number.
const FIRST_GREGORIAN_DAY: i64 = 2_299_161;

#[derive(Clone, Copy)]
enum Calendar {
    /// Julian up to 4 October 1582, and Gregorian from the day after, which counts as 15 October.
    Mixed,
    Gregorian,
    Julian,
    /// Every year has these days in each month.
    Fixed([i64; 12]),
}

impl Calendar {
    fn named(name: Option<&str>) -> Option<Self> {
        const NO_LEAP: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        const ALL_LEAP: [i64; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        Some(match name.unwrap_or("standard").to_ascii_lowercase().as_str() {
            "standard" | "gregorian" => Self::Mixed,
            "proleptic_gregorian" => Self::Gregorian,
            "julian" => Self::Julian,
            "noleap" | "365_day" => Self::Fixed(NO_LEAP),
            "all_leap" | "366_day" => Self::Fixed(ALL_LEAP),
            "360_day" => Self::Fixed([30; 12]),
            _ => return None,
        })
    }

    /// The number of a day, counted from a start that depends on the calendar only.
    fn day(self, year: i64, month: i64, day: i64) -> Option<i64> {
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(-9999..=99_999).contains(&year) {
            return None;
        }
        Some(match self {
            Self::Fixed(months) => {
                let before: i64 = months[..(month - 1) as usize].iter().sum();
                year * months.iter().sum::<i64>() + before + day - 1
            }
            Self::Gregorian => julian_day(year, month, day, true),
            Self::Julian => julian_day(year, month, day, false),
            Self::Mixed => julian_day(year, month, day, (year, month, day) >= (1582, 10, 15)),
        })
    }

    fn date(self, number: i64) -> (i64, i64, i64) {
        match self {
            Self::Fixed(months) => {
                let length: i64 = months.iter().sum();
                let (year, mut left) = (number.div_euclid(length), number.rem_euclid(length));
                let mut month = 0;
                while left >= months[month] {
                    left -= months[month];
                    month += 1;
                }
                (year, month as i64 + 1, left + 1)
            }
            Self::Gregorian => date_of_julian_day(number, true),
            Self::Julian => date_of_julian_day(number, false),
            Self::Mixed => date_of_julian_day(number, number >= FIRST_GREGORIAN_DAY),
        }
    }
}

fn julian_day(year: i64, month: i64, day: i64, gregorian: bool) -> i64 {
    let shift = (14 - month) / 12;
    let (y, m) = (year + 4800 - shift, month + 12 * shift - 3);
    let days = day + (153 * m + 2) / 5 + 365 * y + y.div_euclid(4);
    match gregorian {
        true => days - y.div_euclid(100) + y.div_euclid(400) - 32045,
        false => days - 32083,
    }
}

fn date_of_julian_day(number: i64, gregorian: bool) -> (i64, i64, i64) {
    let (centuries, rest) = match gregorian {
        true => {
            let a = number + 32044;
            let b = (4 * a + 3).div_euclid(146_097);
            (b, a - (146_097 * b).div_euclid(4))
        }
        false => (0, number + 32082),
    };
    let years = (4 * rest + 3).div_euclid(1461);
    let in_year = rest - (1461 * years).div_euclid(4);
    let month = (5 * in_year + 2) / 153;
    (
        100 * centuries + years - 4800 + month / 10,
        month + 3 - 12 * (month / 10),
        in_year - (153 * month + 2) / 5 + 1,
    )
}

/// Turns numbers such as "hours since 1900-01-01" into texts such as `2020-01-01T12:00:00`.
pub struct Clock {
    calendar: Calendar,
    /// In seconds.
    unit: f64,
    start: f64,
}

impl Clock {
    /// Nothing for units and calendars that have no one meaning, such as months.
    pub fn new(units: &str, calendar: Option<&str>) -> Option<Self> {
        let calendar = Calendar::named(calendar)?;
        let (unit, start) = units.split_once(" since ")?;
        let unit = match unit.trim().to_ascii_lowercase().as_str() {
            "seconds" | "second" | "secs" | "sec" | "s" => 1.0,
            "minutes" | "minute" | "mins" | "min" => 60.0,
            "hours" | "hour" | "hrs" | "hr" | "h" => 3600.0,
            "days" | "day" | "d" => 86400.0,
            _ => return None,
        };

        // A date, then perhaps a time of day, then perhaps how far the zone is from UTC.
        let start = start
            .trim()
            .trim_end_matches(['Z', 'z'])
            .trim_end_matches("UTC")
            .replace('T', " ");
        let mut words = start.split_whitespace();
        let date = words.next()?;
        let (sign, date) = date.strip_prefix('-').map_or((1, date), |date| (-1, date));
        let mut parts = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
        let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
        let day = calendar.day(sign * year, month, day)?;
        let mut seconds = day as f64 * 86400.0;
        let mut zone = None;
        if let Some(time) = words.next() {
            if time.starts_with(['+', '-']) {
                zone = Some(time);
            } else {
                let (time, offset) = match time.find(['+', '-']) {
                    Some(at) => (&time[..at], Some(&time[at..])),
                    None => (time, words.next()),
                };
                seconds += of_day(time)?;
                zone = offset;
            }
        }
        if let Some(zone) = zone {
            let (sign, zone) = zone.strip_prefix('-').map_or((1.0, zone), |zone| (-1.0, zone));
            seconds -= sign * of_zone(zone.trim_start_matches('+'))?;
        }
        Some(Self {
            calendar,
            unit,
            start: seconds,
        })
    }

    pub fn text(&self, value: f64) -> Option<String> {
        let seconds = (self.start + value * self.unit).round();
        // Far beyond any year that `day` takes, and well within what an `i64` holds.
        if seconds.is_nan() || seconds.abs() >= 1e13 {
            return None;
        }
        let seconds = seconds as i64;
        let (year, month, day) = self.calendar.date(seconds.div_euclid(86400));
        let time = seconds.rem_euclid(86400);
        let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
        Some(format!(
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
        ))
    }
}

/// The seconds in `1`, `01:30` or `0130`.
fn of_zone(zone: &str) -> Option<f64> {
    match zone.len() {
        3 | 4 if zone.bytes().all(|digit| digit.is_ascii_digit()) => {
            let (hours, minutes) = zone.split_at(zone.len() - 2);
            of_day(&format!("{hours}:{minutes}"))
        }
        _ => of_day(zone),
    }
}

/// The seconds in `12`, `12:30` or `12:30:15.5`.
fn of_day(time: &str) -> Option<f64> {
    let mut seconds = 0.0;
    let mut unit = 3600.0;
    for part in time.split(':').take(3) {
        seconds += part.parse::<f64>().ok()? * unit;
        unit /= 60.0;
    }
    Some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(units: &str, calendar: Option<&str>, value: f64) -> String {
        Clock::new(units, calendar).unwrap().text(value).unwrap()
    }

    #[test]
    fn times_are_counted_in_the_calendar_of_the_file() {
        assert_eq!(
            at("days since 1978-01-01 12:00:00", None, 15340.0),
            "2020-01-01T12:00:00"
        );
        assert_eq!(at("hours since 2020-02-28", None, 24.0), "2020-02-29T00:00:00");
        for calendar in ["noleap", "365_day"] {
            assert_eq!(
                at("hours since 2020-02-28", Some(calendar), 24.0),
                "2020-03-01T00:00:00"
            );
        }
        assert_eq!(
            at("days since 2021-02-28", Some("all_leap"), 1.0),
            "2021-02-29T00:00:00"
        );
        assert_eq!(
            at("days since 2000-01-01", Some("360_day"), 59.0),
            "2000-02-30T00:00:00"
        );
        assert_eq!(
            at("days since 2000-01-01", Some("360_day"), -1.0),
            "1999-12-30T00:00:00"
        );
        assert_eq!(
            at("minutes since 2020-01-01T00:00:00Z", None, 1.5),
            "2020-01-01T00:01:30"
        );
        assert_eq!(
            at("seconds since 2020-01-01 00:00 +01:00", None, 0.0),
            "2019-12-31T23:00:00"
        );
        for zone in ["+0530", "+530", "+05:30", "+5:30"] {
            let units = format!("hours since 2020-01-01 00:00:00 {zone}");
            assert_eq!(at(&units, None, 0.0), "2019-12-31T18:30:00", "{zone}");
        }
        assert_eq!(
            at("hours since 2020-01-01 00:00:00 -0600", None, 0.0),
            "2020-01-01T06:00:00"
        );
        assert_eq!(
            at("hours since 2020-01-01T00:00:00+09", None, 0.0),
            "2019-12-31T15:00:00"
        );
        assert_eq!(at("days since 1-1-1 00:00:0.0", None, 737_426.0), "2020-01-01T00:00:00");
        assert_eq!(at("days since 1582-10-04", None, 1.0), "1582-10-15T00:00:00");
        assert_eq!(
            at("days since 1582-10-04", Some("proleptic_gregorian"), 1.0),
            "1582-10-05T00:00:00"
        );
        assert_eq!(at("days since 1900-02-28", Some("julian"), 1.0), "1900-02-29T00:00:00");
    }

    #[test]
    fn what_has_no_one_meaning_is_not_read() {
        for (units, calendar) in [
            ("months since 2000-01-01", None),
            ("days since 2000-01-01", Some("none")),
            ("days since yesterday", None),
            ("days", None),
        ] {
            assert!(Clock::new(units, calendar).is_none(), "{units}");
        }
        assert!(
            Clock::new("days since 2000-01-01", None)
                .unwrap()
                .text(f64::NAN)
                .is_none()
        );
        assert!(Clock::new("days since 2000-01-01", None).unwrap().text(1e30).is_none());
    }
}

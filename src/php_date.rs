//! A small subset of PHP's `DateTime::format`, enough for the `datetime:` field formatter.

/// A calendar date and wall-clock time with a UTC offset, as read from a database value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DateTime {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    micro: u32,
    /// Offset from UTC in seconds.
    offset: i32,
}

const DAYS_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DAYS_LONG: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS_LONG: [&str; 12] = [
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

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (proleptic Gregorian).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

    era * 146_097 + day_of_era - 719_468
}

fn number(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    text.parse().ok()
}

impl DateTime {
    /// Parse `Y-m-d`, `Y-m-d H:i:s`, `Y-m-d H:i`, the same with a `T`, with fractional seconds and with a `Z` or
    /// `+hh:mm` offset. The wall clock is kept as written, like `new DateTime($value)` does.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        let (date, rest) = match value.find([' ', 'T']) {
            Some(index) => (&value[..index], Some(&value[index + 1..])),
            None => (value, None),
        };
        let mut parts = date.splitn(3, '-');
        let year: i64 = parts.next()?.parse().ok()?;
        let month = number(parts.next()?)?;
        let day = number(parts.next()?)?;

        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }

        let mut parsed = Self {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
            micro: 0,
            offset: 0,
        };

        if let Some(rest) = rest {
            parsed.parse_time(rest.trim())?;
        }

        Some(parsed)
    }

    fn parse_time(&mut self, rest: &str) -> Option<()> {
        let (clock, offset) = match rest.find(['Z', 'z', '+']) {
            Some(index) => (&rest[..index], &rest[index..]),
            None => match rest.rfind('-') {
                Some(index) => (&rest[..index], &rest[index..]),
                None => (rest, ""),
            },
        };
        let mut parts = clock.splitn(3, ':');

        self.hour = number(parts.next()?)?;
        self.minute = number(parts.next().unwrap_or("0"))?;

        if let Some(seconds) = parts.next() {
            let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));

            self.second = number(whole)?;

            if !fraction.is_empty() {
                let digits: String = fraction.chars().take(6).collect();
                let padded = format!("{digits:0<6}");

                self.micro = number(&padded)?;
            }
        }

        if self.hour > 23 || self.minute > 59 || self.second > 59 {
            return None;
        }

        self.offset = match offset {
            "" | "Z" | "z" => 0,
            _ => {
                let sign = if offset.starts_with('-') { -1 } else { 1 };
                let digits = offset[1..].replace(':', "");

                if digits.len() != 2 && digits.len() != 4 {
                    return None;
                }

                let hours = number(&digits[..2])?;
                let minutes = if digits.len() == 4 { number(&digits[2..])? } else { 0 };

                sign * i32::try_from(hours * 3600 + minutes * 60).ok()?
            }
        };

        Some(())
    }

    /// Monday is 0, Sunday is 6.
    fn weekday(&self) -> usize {
        // 1970-01-01 was a Thursday.
        usize::try_from((days_from_civil(self.year, self.month, self.day) + 3).rem_euclid(7)).unwrap_or(0)
    }

    fn day_of_year(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day) - days_from_civil(self.year, 1, 1)
    }

    fn hour12(&self) -> u32 {
        match self.hour % 12 {
            0 => 12,
            hour => hour,
        }
    }

    fn offset_text(&self, colon: bool) -> String {
        let sign = if self.offset < 0 { '-' } else { '+' };
        let minutes = self.offset.abs() / 60;
        let separator = if colon { ":" } else { "" };

        format!("{sign}{:02}{separator}{:02}", minutes / 60, minutes % 60)
    }

    fn timestamp(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day) * 86_400
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
            - i64::from(self.offset)
    }

    fn ordinal_suffix(&self) -> &'static str {
        match (self.day % 10, self.day) {
            (_, 11..=13) => "th",
            (1, _) => "st",
            (2, _) => "nd",
            (3, _) => "rd",
            _ => "th",
        }
    }

    /// Format like PHP's `DateTime::format`. Supported: `d D j l N S w z F m M n t L Y y a A g G h H i s u v e T P
    /// p O Z c r U`, `\` escapes the next character. Other characters are copied.
    pub(crate) fn format(&self, pattern: &str) -> String {
        let mut out = String::new();
        let mut chars = pattern.chars();

        while let Some(symbol) = chars.next() {
            match symbol {
                '\\' => {
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                }
                'd' => out.push_str(&format!("{:02}", self.day)),
                'D' => out.push_str(DAYS_SHORT[self.weekday()]),
                'j' => out.push_str(&self.day.to_string()),
                'l' => out.push_str(DAYS_LONG[self.weekday()]),
                'N' => out.push_str(&(self.weekday() + 1).to_string()),
                'S' => out.push_str(self.ordinal_suffix()),
                'w' => out.push_str(&((self.weekday() + 1) % 7).to_string()),
                'z' => out.push_str(&self.day_of_year().to_string()),
                'F' => out.push_str(MONTHS_LONG[self.month as usize - 1]),
                'm' => out.push_str(&format!("{:02}", self.month)),
                'M' => out.push_str(&MONTHS_LONG[self.month as usize - 1][..3]),
                'n' => out.push_str(&self.month.to_string()),
                't' => out.push_str(&days_in_month(self.year, self.month).to_string()),
                'L' => out.push(if is_leap(self.year) { '1' } else { '0' }),
                'Y' => out.push_str(&self.year.to_string()),
                'y' => out.push_str(&format!("{:02}", self.year.rem_euclid(100))),
                'a' => out.push_str(if self.hour < 12 { "am" } else { "pm" }),
                'A' => out.push_str(if self.hour < 12 { "AM" } else { "PM" }),
                'g' => out.push_str(&self.hour12().to_string()),
                'G' => out.push_str(&self.hour.to_string()),
                'h' => out.push_str(&format!("{:02}", self.hour12())),
                'H' => out.push_str(&format!("{:02}", self.hour)),
                'i' => out.push_str(&format!("{:02}", self.minute)),
                's' => out.push_str(&format!("{:02}", self.second)),
                'u' => out.push_str(&format!("{:06}", self.micro)),
                'v' => out.push_str(&format!("{:03}", self.micro / 1000)),
                'e' | 'T' if self.offset == 0 => out.push_str("UTC"),
                'p' if self.offset == 0 => out.push('Z'),
                'e' | 'T' | 'P' | 'p' => out.push_str(&self.offset_text(true)),
                'O' => out.push_str(&self.offset_text(false)),
                'Z' => out.push_str(&self.offset.to_string()),
                'c' => out.push_str(&self.format("Y-m-d\\TH:i:sP")),
                'r' => out.push_str(&self.format("D, d M Y H:i:s O")),
                'U' => out.push_str(&self.timestamp().to_string()),
                other => out.push(other),
            }
        }

        out
    }
}

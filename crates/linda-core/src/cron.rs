//! Cron expressions: the calendar `@Scheduled(cron = "0 0 3 * * *")` speaks.
//!
//! A fixed rate runs every *period*, which cannot express "every weekday at
//! 09:30" or "on the last day of the month". A cron expression names instants on
//! the calendar instead, and this module owns the parsing and the search for the
//! next one — no dependency beyond `std` and `thiserror`, so the scheduler, the
//! actuator payload, and the macros all read the same rules.
//!
//! ```no_run
//! use linda_core::cron::CronExpression;
//! use std::time::SystemTime;
//!
//! # fn example() {
//! let nightly = CronExpression::parse("0 0 3 * * *").expect("valid");
//! assert!(nightly.expression() == "0 0 3 * * *");
//! let next = nightly.next_after(SystemTime::now()).expect("an occurrence");
//! # let _ = next;
//! # }
//! ```
//!
//! # Fields
//!
//! Six fields are `second minute hour day-of-month month day-of-week`; five drop
//! the seconds (`minute hour day-of-month month day-of-week`, seconds `0`), which
//! is what a Unix crontab writes. Every field accepts:
//!
//! | Form | Meaning |
//! | --- | --- |
//! | `*` | Every value of the field. |
//! | `?` | "No specific value" (day-of-month and day-of-week only). |
//! | `n` | One value. |
//! | `a-b` | A range, inclusive. |
//! | `a/n`, `*/n`, `a-b/n` | From `a` (or the field's minimum) every `n`. |
//! | `a,b,c` | A list; every form above is a list item. |
//! | `L` | The last day of the month (day-of-month only). |
//!
//! A zone travels beside the expression, never inside it: `0 30 8 * * MON-FRI`
//! plus `+02:00` is the same fields read on a Madrid wall clock, and
//! [`CronExpression::expression`] still returns exactly what was written.
//!
//! Months accept `JAN`–`DEC` and weekdays `SUN`–`SAT` (three letters, any case)
//! beside their numbers; in the day-of-week both `0` and `7` are Sunday.
//!
//! Quartz and Spring syntax that this module does **not** model is rejected with
//! the offending value instead of being read as something else: `W` (nearest
//! weekday), `#` (nth weekday of the month), and `L` outside day-of-month.
//!
//! # Semantics
//!
//! - **Day rules add up.** When both day-of-month and day-of-week are restricted,
//!   a day matches if *either* does, which is what cron has always done and what
//!   makes `0 0 0 1 * MON` mean "the 1st of the month, and every Monday". If only
//!   one is restricted, only that one decides.
//! - **The clock is UTC unless a zone says otherwise.** No time zone database is
//!   vendored, so an expression is evaluated against the civil calendar at UTC;
//!   [`CronExpression::parse_in`] takes a [`CronZone`] — a fixed offset such as
//!   `+02:00` — when the calendar a person wrote belongs to another clock. Named
//!   zones are rejected rather than guessed: a fixed offset is honoured all year,
//!   and a rule that moves with summer time is the application's to change.
//! - **Search is bounded.** [`CronExpression::next_after`] looks up to
//!   [`SEARCH_HORIZON_DAYS`] days ahead and returns `None` when nothing matches,
//!   which is also the answer for an expression that can never fire (`0 0 0 30 2 *`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// How far [`CronExpression::next_after`] looks before giving up, in days.
///
/// Eight years covers every gap a calendar expression can have: the rarest
/// recurring date is February 29th, and two leap years are never more than eight
/// years apart.
pub const SEARCH_HORIZON_DAYS: i64 = 366 * 8;

/// Seconds in a day; the unit the day loop advances in.
const SECONDS_PER_DAY: i64 = 86_400;

/// Failures reported while reading a cron expression.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CronError {
    /// A cron expression has five or six fields, no more and no fewer.
    #[error(
        "a cron expression has five or six fields (`minute hour day month weekday` or \
         `second minute hour day month weekday`); found {found}"
    )]
    FieldCount { found: usize },
    /// A field was written but the value in it cannot be read.
    #[error("`{value}` is not valid in `{field}`: {reason}")]
    InvalidValue {
        field: String,
        value: String,
        reason: String,
    },
    /// A zone was written but it is not a fixed offset from UTC.
    #[error("`{zone}` is not a UTC offset: {reason}")]
    InvalidZone { zone: String, reason: String },
}

/// The zone a cron expression is evaluated in: a fixed offset from UTC.
///
/// The module carries no time zone database, so a named zone (`Europe/Madrid`)
/// cannot be resolved and is rejected with that reason. A fixed offset is what
/// the platform can honour exactly: the same numbers all year, no DST rule to
/// guess, and no dependency to vendor. An application that must follow summer
/// time changes the offset — in configuration, with `scheduling.jobs.<name>.zone`,
/// or by re-registering the job — when the offset changes.
///
/// ```rust
/// use linda_core::cron::CronZone;
///
/// let madrid = CronZone::parse("+02:00").expect("an offset");
/// assert_eq!(madrid.offset_seconds(), 7_200);
/// assert_eq!(madrid.offset().as_deref(), Some("+02:00"));
/// assert!(CronZone::parse("UTC").expect("UTC").is_utc());
/// assert!(CronZone::parse("Europe/Madrid").is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CronZone {
    /// Offset from UTC in seconds; positive east of Greenwich.
    offset_seconds: i32,
}

/// An offset may not exceed this, which is the largest one in use (`+14:00`).
const MAX_ZONE_OFFSET_SECONDS: i32 = 14 * 3_600;

impl CronZone {
    /// The default zone: UTC, the offset a bare expression is read in.
    pub const UTC: Self = Self { offset_seconds: 0 };

    /// Reads a fixed offset: `UTC`, `Z`, `+02:00`, `-0330`, or `+5`.
    ///
    /// A bare offset without a sign (`02:00`) is rejected rather than read as
    /// positive, because a missing sign is far more often a typo than an intent.
    pub fn parse(zone: impl AsRef<str>) -> Result<Self, CronError> {
        let text = zone.as_ref().trim();
        let rejected = |reason: &str| CronError::InvalidZone {
            zone: zone.as_ref().trim().to_owned(),
            reason: reason.to_owned(),
        };
        if text.is_empty() {
            return Err(rejected("write an offset such as `+02:00`, or `UTC`"));
        }
        if text.eq_ignore_ascii_case("utc") || text.eq_ignore_ascii_case("z") {
            return Ok(Self::UTC);
        }
        let (sign, digits) = match text.as_bytes()[0] {
            b'+' => (1, &text[1..]),
            b'-' => (-1, &text[1..]),
            _ => {
                return Err(CronError::InvalidZone {
                    zone: text.to_owned(),
                    reason: "a fixed offset starts with `+` or `-` (`+02:00`, `-03:30`);                              named zones are not supported"
                        .to_owned(),
                })
            }
        };
        let (hours_text, minutes_text) = match digits.split_once(':') {
            Some((hours, minutes)) => (hours, minutes),
            // `+0230` and `+02` are the same offset with fewer separators. The
            // length is in bytes, so the split only happens when byte two starts
            // a character: a multibyte one (a typo, `-日;`) has to fall through to
            // the rejection instead of slicing through the middle of it.
            None if digits.len() <= 2 => (digits, ""),
            None if digits.len() == 4 && digits.is_char_boundary(2) => (&digits[..2], &digits[2..]),
            None => (digits, ""),
        };
        let hours = parse_zone_part(hours_text)
            .ok_or_else(|| rejected("the hours must be a number such as `02`"))?;
        let minutes = if minutes_text.is_empty() {
            0
        } else {
            parse_zone_part(minutes_text)
                .ok_or_else(|| rejected("the minutes must be a number such as `30`"))?
        };
        if minutes > 59 {
            return Err(rejected("the minutes must be below 60"));
        }
        let offset = sign * (hours * 3_600 + minutes * 60);
        if offset.abs() > MAX_ZONE_OFFSET_SECONDS {
            return Err(rejected("the largest offset is `+14:00`"));
        }
        Ok(Self {
            offset_seconds: offset,
        })
    }

    /// Offset from UTC in seconds; negative west of Greenwich.
    pub fn offset_seconds(&self) -> i32 {
        self.offset_seconds
    }

    /// Whether this is UTC, the zone of an expression written without `zone`.
    pub fn is_utc(&self) -> bool {
        self.offset_seconds == 0
    }

    /// The offset as `+HH:MM` / `-HH:MM`, or `None` for UTC.
    ///
    /// This is the spelling `/actuator/jobs` publishes: canonical, so two
    /// equivalent configurations render the same, and absent for UTC, so a
    /// reader knows an expression follows the same clock as its `nextRun`.
    pub fn offset(&self) -> Option<String> {
        if self.is_utc() {
            return None;
        }
        let sign = if self.offset_seconds < 0 { '-' } else { '+' };
        let absolute = self.offset_seconds.unsigned_abs();
        Some(format!(
            "{sign}{:02}:{:02}",
            absolute / 3_600,
            (absolute % 3_600) / 60
        ))
    }

    /// The offset in milliseconds, the unit the search shifts instants by.
    fn offset_millis(&self) -> i64 {
        i64::from(self.offset_seconds) * 1_000
    }
}

impl std::fmt::Display for CronZone {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.offset() {
            Some(offset) => formatter.write_str(&offset),
            None => formatter.write_str("UTC"),
        }
    }
}

/// Reads the hours or the minutes of an offset; digits only, no sign.
fn parse_zone_part(text: &str) -> Option<i32> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// One parsed field: the values it accepts, sorted and without duplicates.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Field {
    values: Vec<u32>,
}

impl Field {
    fn contains(&self, value: u32) -> bool {
        self.values.binary_search(&value).is_ok()
    }
}

/// The calendar bounds and spellings of one field.
struct FieldSpec {
    /// Name used in error messages ("minute", "day-of-month", …).
    name: &'static str,
    min: u32,
    max: u32,
    /// Month or weekday names this field accepts.
    names: &'static [(&'static str, u32)],
    /// Whether `?` (no specific value) is allowed here.
    question: bool,
    /// Whether `L` (last day of the month) is allowed here.
    last_day: bool,
}

const NO_NAMES: &[(&str, u32)] = &[];
const MONTHS: &[(&str, u32)] = &[
    ("JAN", 1),
    ("FEB", 2),
    ("MAR", 3),
    ("APR", 4),
    ("MAY", 5),
    ("JUN", 6),
    ("JUL", 7),
    ("AUG", 8),
    ("SEP", 9),
    ("OCT", 10),
    ("NOV", 11),
    ("DEC", 12),
];
const WEEKDAYS: &[(&str, u32)] = &[
    ("SUN", 0),
    ("MON", 1),
    ("TUE", 2),
    ("WED", 3),
    ("THU", 4),
    ("FRI", 5),
    ("SAT", 6),
];

/// A parsed cron expression that can say whether an instant matches and which
/// instant comes next.
///
/// The original text is kept beside the parsed fields: `/actuator/jobs` publishes
/// the expression the application wrote, exactly as it was written, because that
/// is the string a reader can compare with their own configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronExpression {
    source: String,
    seconds: Field,
    minutes: Field,
    hours: Field,
    days_of_month: Field,
    months: Field,
    days_of_week: Field,
    /// Whether day-of-month was written as something other than `*` or `?`.
    day_of_month_restricted: bool,
    /// Whether day-of-week was written as something other than `*` or `?`.
    day_of_week_restricted: bool,
    /// Whether `L` appears in the day-of-month field.
    last_day_of_month: bool,
    /// The clock the calendar is read in.
    zone: CronZone,
}

impl CronExpression {
    /// Reads `expression` in UTC, in five-field or six-field form.
    pub fn parse(expression: &str) -> Result<Self, CronError> {
        Self::parse_in(expression, CronZone::UTC)
    }

    /// [`CronExpression::parse`] in `zone`.
    ///
    /// The fields are read exactly as in UTC; what changes is which civil date
    /// and which time of day an instant is on, so `0 30 8 * * MON-FRI` in
    /// `+02:00` matches 06:30 UTC on a weekday.
    pub fn parse_in(expression: &str, zone: CronZone) -> Result<Self, CronError> {
        let source = expression.trim().to_owned();
        let fields: Vec<&str> = source.split_whitespace().collect();
        let (seconds, minutes, hours, days_of_month, months, days_of_week) = match fields.len() {
            // A five-field expression is a crontab line: seconds are zero.
            5 => ("0", fields[0], fields[1], fields[2], fields[3], fields[4]),
            6 => (
                fields[0], fields[1], fields[2], fields[3], fields[4], fields[5],
            ),
            found => return Err(CronError::FieldCount { found }),
        };

        let day_of_month_restricted = is_restricted(days_of_month);
        let day_of_week_restricted = is_restricted(days_of_week);
        let last_day_of_month = contains_last_day(days_of_month);

        let seconds = parse_field(seconds, &SECONDS, &source)?;
        let minutes = parse_field(minutes, &MINUTES, &source)?;
        let hours = parse_field(hours, &HOURS, &source)?;
        let days_of_month = parse_field(days_of_month, &DAYS_OF_MONTH, &source)?;
        let months = parse_field(months, &MONTHS_FIELD, &source)?;
        let days_of_week = parse_field(days_of_week, &DAYS_OF_WEEK, &source)?;

        Ok(Self {
            source,
            seconds,
            minutes,
            hours,
            days_of_month,
            months,
            days_of_week,
            day_of_month_restricted,
            day_of_week_restricted,
            last_day_of_month,
            zone,
        })
    }

    /// The expression as it was written, trimmed.
    pub fn expression(&self) -> &str {
        &self.source
    }

    /// The clock this expression is evaluated in.
    pub fn zone(&self) -> CronZone {
        self.zone
    }

    /// Whether `moment` matches, ignoring its sub-second fraction.
    ///
    /// A moment matches when every field accepts it: seconds, minutes, hours, and
    /// the day rules described in the [module documentation](self).
    pub fn matches(&self, moment: SystemTime) -> bool {
        self.matches_millis(millis_of(moment))
    }

    /// [`CronExpression::matches`] for milliseconds since the Unix epoch.
    ///
    /// The instant is moved into the expression's zone first, so the fields are
    /// always compared against the civil calendar a person wrote them for.
    pub fn matches_millis(&self, millis: i64) -> bool {
        let seconds = millis
            .saturating_add(self.zone.offset_millis())
            .div_euclid(1_000);
        let day = seconds.div_euclid(SECONDS_PER_DAY);
        let second_of_day = seconds.rem_euclid(SECONDS_PER_DAY);
        let (year, month, day_of_month) = civil_from_days(day);
        self.months.contains(month)
            && self.day_matches(day, year, month, day_of_month)
            && self.hours.contains((second_of_day / 3_600) as u32)
            && self.minutes.contains(((second_of_day % 3_600) / 60) as u32)
            && self.seconds.contains((second_of_day % 60) as u32)
    }

    /// The first instant strictly after `after` that matches, if there is one
    /// within [`SEARCH_HORIZON_DAYS`] days.
    pub fn next_after(&self, after: SystemTime) -> Option<SystemTime> {
        let millis = millis_of(after);
        let next = self.next_after_millis(millis)?;
        let delta = next - millis;
        Some(if delta >= 0 {
            after.checked_add(Duration::from_millis(delta as u64))?
        } else {
            after.checked_sub(Duration::from_millis((-delta) as u64))?
        })
    }

    /// [`CronExpression::next_after`] for milliseconds since the Unix epoch.
    ///
    /// The search runs on the local clock and the result is moved back to UTC,
    /// so the instant returned is always an absolute one.
    pub fn next_after_millis(&self, after_millis: i64) -> Option<i64> {
        let local = after_millis.saturating_add(self.zone.offset_millis());
        self.next_after_local_millis(local)
            .map(|found| found.saturating_sub(self.zone.offset_millis()))
    }

    /// [`CronExpression::next_after_millis`] on the expression's own clock.
    fn next_after_local_millis(&self, after_millis: i64) -> Option<i64> {
        // The search starts one second later: `next_after` is strictly after, so
        // an instant that matches is not its own next occurrence.
        let after_seconds = after_millis.div_euclid(1_000);
        let mut day = after_seconds.div_euclid(SECONDS_PER_DAY);
        let mut second_of_day = after_seconds.rem_euclid(SECONDS_PER_DAY) + 1;
        if second_of_day >= SECONDS_PER_DAY {
            day += 1;
            second_of_day = 0;
        }
        for _ in 0..SEARCH_HORIZON_DAYS {
            let (year, month, day_of_month) = civil_from_days(day);
            if self.months.contains(month) && self.day_matches(day, year, month, day_of_month) {
                if let Some(found) = self.first_second_of_day_at_or_after(second_of_day) {
                    // The candidate lands on a second boundary, so scaling up to
                    // milliseconds is exact.
                    return Some((day * SECONDS_PER_DAY + found) * 1_000);
                }
            }
            day += 1;
            second_of_day = 0;
        }
        None
    }

    /// Whether the day rules accept this date.
    ///
    /// Both day fields restricted means either one matches; a single restricted
    /// field decides alone; neither restricted matches every day.
    fn day_matches(&self, days: i64, year: i64, month: u32, day_of_month: u32) -> bool {
        let by_month_day = self.days_of_month.contains(day_of_month)
            || (self.last_day_of_month && day_of_month == days_in_month(year, month));
        let by_weekday = self.days_of_week.contains(day_of_week(days));
        match (self.day_of_month_restricted, self.day_of_week_restricted) {
            (true, true) => by_month_day || by_weekday,
            (true, false) => by_month_day,
            (false, true) => by_weekday,
            (false, false) => true,
        }
    }

    /// The first second of the day at or after `second_of_day` accepted by the
    /// time fields, if any.
    ///
    /// The three loops walk the values in ascending order and skip a whole hour or
    /// minute whose last second is still behind, so the first candidate found is
    /// the earliest one.
    fn first_second_of_day_at_or_after(&self, second_of_day: i64) -> Option<i64> {
        for &hour in &self.hours.values {
            let hour_start = i64::from(hour) * 3_600;
            if hour_start + 3_599 < second_of_day {
                continue;
            }
            for &minute in &self.minutes.values {
                let minute_start = hour_start + i64::from(minute) * 60;
                if minute_start + 59 < second_of_day {
                    continue;
                }
                for &second in &self.seconds.values {
                    let total = minute_start + i64::from(second);
                    if total >= second_of_day {
                        return Some(total);
                    }
                }
            }
        }
        None
    }
}

const SECONDS: FieldSpec = FieldSpec {
    name: "second",
    min: 0,
    max: 59,
    names: NO_NAMES,
    question: false,
    last_day: false,
};
const MINUTES: FieldSpec = FieldSpec {
    name: "minute",
    min: 0,
    max: 59,
    names: NO_NAMES,
    question: false,
    last_day: false,
};
const HOURS: FieldSpec = FieldSpec {
    name: "hour",
    min: 0,
    max: 23,
    names: NO_NAMES,
    question: false,
    last_day: false,
};
const DAYS_OF_MONTH: FieldSpec = FieldSpec {
    name: "day-of-month",
    min: 1,
    max: 31,
    names: NO_NAMES,
    question: true,
    last_day: true,
};
const MONTHS_FIELD: FieldSpec = FieldSpec {
    name: "month",
    min: 1,
    max: 12,
    names: MONTHS,
    question: false,
    last_day: false,
};
const DAYS_OF_WEEK: FieldSpec = FieldSpec {
    name: "day-of-week",
    min: 0,
    max: 7,
    names: WEEKDAYS,
    question: true,
    last_day: false,
};

/// A field built from the values it accepts, sorted and deduplicated.
fn field_of(mut values: Vec<u32>) -> Field {
    values.sort_unstable();
    values.dedup();
    Field { values }
}

/// Reads one field: a list of values, ranges, and steps.
fn parse_field(text: &str, spec: &FieldSpec, expression: &str) -> Result<Field, CronError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(CronError::InvalidValue {
            field: spec.name.to_owned(),
            value: expression.to_owned(),
            reason: "the field is empty".to_owned(),
        });
    }
    // `*` and `?` mean the whole field, and a field that contains one of them is
    // not restricted: `*,5` is every value, written oddly.
    if text == "*" || (spec.question && text == "?") {
        return Ok(field_of(values_in(spec.min, spec.max, 1)));
    }
    let mut values: Vec<u32> = Vec::new();
    for item in text.split(',') {
        let item = item.trim();
        if item.is_empty() {
            return Err(CronError::InvalidValue {
                field: spec.name.to_owned(),
                value: text.to_owned(),
                reason: "an empty entry between commas".to_owned(),
            });
        }
        if item == "*" || (spec.question && item == "?") {
            values.extend(values_in(spec.min, spec.max, 1));
            continue;
        }
        if item.eq_ignore_ascii_case("L") {
            if !spec.last_day {
                return Err(CronError::InvalidValue {
                    field: spec.name.to_owned(),
                    value: item.to_owned(),
                    reason: "`L` (last day of the month) is only valid in day-of-month".to_owned(),
                });
            }
            // Recorded by the caller: `L` is a day rule, not a value.
            continue;
        }
        if item.trim().to_ascii_uppercase().ends_with('W') || item.contains('#') {
            return Err(CronError::InvalidValue {
                field: spec.name.to_owned(),
                value: item.to_owned(),
                reason: "`W` (nearest weekday) and `#` (nth weekday) are not supported".to_owned(),
            });
        }
        // `<base>` or `<base>/<step>`
        let (base, step) = match item.split_once('/') {
            Some((base, step)) => {
                let text = step.trim();
                let step = text.parse::<u32>().map_err(|_| CronError::InvalidValue {
                    field: spec.name.to_owned(),
                    value: item.to_owned(),
                    reason: format!("`{text}` is not a positive step"),
                })?;
                if step == 0 {
                    return Err(CronError::InvalidValue {
                        field: spec.name.to_owned(),
                        value: item.to_owned(),
                        reason: "the step must be greater than zero".to_owned(),
                    });
                }
                (base.trim(), Some(step))
            }
            None => (item, None),
        };
        let (start, end) = if base == "*" {
            (spec.min, spec.max)
        } else if let Some((start, end)) = base.split_once('-') {
            let start = value_of(start, spec, item)?;
            let end = value_of(end, spec, item)?;
            if start > end {
                return Err(CronError::InvalidValue {
                    field: spec.name.to_owned(),
                    value: item.to_owned(),
                    reason: format!("the range starts at {start} and ends at {end}, before it"),
                });
            }
            (start, end)
        } else {
            let value = value_of(base, spec, item)?;
            // A bare value is one value. A bare value **with a step** runs from it
            // to the end of the field, which is what `5/20` means in a crontab:
            // `5,25,45` in minutes, not just `5`.
            match step {
                Some(_) => (value, spec.max),
                None => (value, value),
            }
        };
        values.extend(values_in(start, end, step.unwrap_or(1)));
    }
    // The day-of-week field accepts 7 as Sunday beside 0, so both spellings land
    // on the same value.
    if spec.name == "day-of-week" {
        for value in &mut values {
            if *value == 7 {
                *value = 0;
            }
        }
    }
    Ok(field_of(values))
}

/// Reads one value: a number, or a name this field knows.
fn value_of(text: &str, spec: &FieldSpec, item: &str) -> Result<u32, CronError> {
    let text = text.trim();
    if let Some(value) = named_value(text, spec) {
        return Ok(value);
    }
    let value = text.parse::<u32>().map_err(|_| CronError::InvalidValue {
        field: spec.name.to_owned(),
        value: item.to_owned(),
        reason: format!("`{text}` is not a number or a name of this field"),
    })?;
    if value < spec.min || value > spec.max {
        return Err(CronError::InvalidValue {
            field: spec.name.to_owned(),
            value: item.to_owned(),
            reason: format!("{} is outside {}..={}", value, spec.min, spec.max),
        });
    }
    Ok(value)
}

/// Resolves `JAN`/`MON`-style names, case-insensitively.
fn named_value(text: &str, spec: &FieldSpec) -> Option<u32> {
    if text.len() != 3 {
        return None;
    }
    let text = text.to_ascii_uppercase();
    spec.names
        .iter()
        .find(|(name, _)| *name == text)
        .map(|(_, value)| *value)
}

/// The values `start..=end` taken every `step`.
fn values_in(start: u32, end: u32, step: u32) -> Vec<u32> {
    let mut values = Vec::new();
    let mut value = start;
    while value <= end {
        values.push(value);
        // A step that overflows the field simply stops after the first value.
        match value.checked_add(step) {
            Some(next) => value = next,
            None => break,
        }
    }
    values
}

/// Whether the field text restricts the day, as opposed to matching every day.
///
/// A field that names `*` or `?` anywhere in its list is not restricted, which is
/// the same reading [`parse_field`] applies to its values.
fn is_restricted(text: &str) -> bool {
    !text
        .split(',')
        .any(|item| item.trim() == "*" || item.trim() == "?")
}

/// Whether the day-of-month text asks for the last day of the month.
fn contains_last_day(text: &str) -> bool {
    text.split(',')
        .any(|item| item.trim().eq_ignore_ascii_case("L"))
}

/// Milliseconds since the Unix epoch; negative before it.
fn millis_of(moment: SystemTime) -> i64 {
    match moment.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => elapsed.as_millis().min(i64::MAX as u128) as i64,
        Err(error) => -(error.duration().as_millis().min(i64::MAX as u128) as i64),
    }
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's `days_from_civil`).
#[allow(dead_code)]
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Civil date for days since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    let year = year_of_era as i64 + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Sunday is 0; 1970-01-01 was a Thursday.
fn day_of_week(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

/// Whether `year` is a leap year in the Gregorian calendar.
fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// How many days the month has, leap years included.
fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        other => unreachable!("month {other} is not in 1..=12"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Milliseconds since the epoch for `YYYY-MM-DDTHH:MM:SSZ`, computed with the
    /// module's own date arithmetic and checked against known instants below.
    fn at(year: i64, month: u32, day: u32, hour: i64, minute: i64, second: i64) -> i64 {
        (days_from_civil(year, month, day) * SECONDS_PER_DAY + hour * 3_600 + minute * 60 + second)
            * 1_000
    }

    fn moment(millis: i64) -> SystemTime {
        if millis >= 0 {
            UNIX_EPOCH + Duration::from_millis(millis as u64)
        } else {
            UNIX_EPOCH - Duration::from_millis((-millis) as u64)
        }
    }

    fn parsed(expression: &str) -> CronExpression {
        CronExpression::parse(expression).unwrap_or_else(|error| panic!("{expression}: {error}"))
    }

    /// The error message of a rejected expression.
    fn rejection(expression: &str) -> String {
        CronExpression::parse(expression)
            .expect_err(&format!("{expression} should not parse"))
            .to_string()
    }

    #[test]
    fn the_date_arithmetic_agrees_with_known_instants() {
        // The epoch, a leap day, and a century that is not a leap year.
        assert_eq!(at(1970, 1, 1, 0, 0, 0), 0);
        assert_eq!(at(2000, 2, 29, 0, 0, 0), 951_782_400_000);
        assert_eq!(at(2024, 2, 29, 0, 0, 0), 1_709_164_800_000);
        assert_eq!(at(1900, 1, 1, 0, 0, 0), -2_208_988_800_000);
        assert_eq!(at(2026, 10, 8, 7, 31, 40), 1_791_444_700_000);
        assert_eq!(civil_from_days(days_from_civil(2026, 10, 8)), (2026, 10, 8));
        assert_eq!(day_of_week(days_from_civil(1970, 1, 1)), 4, "a Thursday");
    }

    #[test]
    fn five_fields_are_minute_first_and_six_are_second_first() {
        let crontab = parsed("0 3 * * *");
        assert!(crontab.matches(moment(at(2026, 10, 8, 3, 0, 0))));
        assert!(!crontab.matches(moment(at(2026, 10, 8, 3, 0, 1))));
        assert!(!crontab.matches(moment(at(2026, 10, 8, 3, 1, 0))));

        let quartz = parsed("30 0 3 * * *");
        assert!(quartz.matches(moment(at(2026, 10, 8, 3, 0, 30))));
        assert!(!quartz.matches(moment(at(2026, 10, 8, 3, 0, 0))));
    }

    #[test]
    fn the_field_count_is_enforced() {
        assert!(rejection("").contains("found 0"));
        assert!(rejection("* * * *").contains("found 4"));
        assert!(rejection("* * * * * * *").contains("found 7"));
    }

    #[test]
    fn out_of_range_values_name_the_field_and_the_bounds() {
        let seconds = rejection("60 * * * * *");
        assert!(seconds.contains("second"), "{seconds}");
        assert!(seconds.contains("60"), "{seconds}");
        assert!(seconds.contains("0..=59"), "{seconds}");
        assert!(rejection("* 60 * * * *").contains("minute"));
        assert!(rejection("* * 24 * * *").contains("0..=23"));
        let day = rejection("* * * 0 * *");
        assert!(
            day.contains("day-of-month") && day.contains("1..=31"),
            "{day}"
        );
        assert!(rejection("* * * * 13 *").contains("1..=12"));
        assert!(rejection("* * * * * 8").contains("0..=7"));
    }

    #[test]
    fn names_are_read_in_any_case() {
        let weekdays = parsed("0 30 8 * * mon-fri");
        // 2026-10-08 is a Thursday; 2026-10-11 is a Sunday.
        assert!(weekdays.matches(moment(at(2026, 10, 8, 8, 30, 0))));
        assert!(!weekdays.matches(moment(at(2026, 10, 11, 8, 30, 0))));

        let january = parsed("0 0 0 15 JAN *");
        assert!(january.matches(moment(at(2026, 1, 15, 0, 0, 0))));
        assert!(!january.matches(moment(at(2026, 12, 15, 0, 0, 0))));
        assert!(CronExpression::parse("0 0 0 15 January *")
            .expect_err("full names are not accepted")
            .to_string()
            .contains("January"));
    }

    #[test]
    fn ranges_steps_and_lists_build_their_value_sets() {
        let quarter = parsed("*/15 * * * *");
        assert!(quarter.matches(moment(at(2026, 10, 8, 0, 45, 0))));
        assert!(!quarter.matches(moment(at(2026, 10, 8, 0, 50, 0))));

        let window = parsed("0-30/10 9 * * *");
        assert!(window.matches(moment(at(2026, 10, 8, 9, 30, 0))));
        assert!(!window.matches(moment(at(2026, 10, 8, 9, 31, 0))));

        // A bare value with a step runs to the end of the field.
        let from_five = parsed("5/20 * * * *");
        for minute in [5, 25, 45] {
            assert!(
                from_five.matches(moment(at(2026, 10, 8, 10, minute, 0))),
                "{minute}"
            );
        }
        assert!(!from_five.matches(moment(at(2026, 10, 8, 10, 6, 0))));

        let listed = parsed("0 0 0 1,3,5 * *");
        for day in [1, 3, 5] {
            assert!(listed.matches(moment(at(2026, 10, day, 0, 0, 0))), "{day}");
        }
        assert!(!listed.matches(moment(at(2026, 10, 4, 0, 0, 0))));
    }

    #[test]
    fn malformed_items_are_rejected_with_the_offending_value() {
        assert!(rejection("* * * * * 5-1").contains("before it"));
        assert!(rejection("*/0 * * * * *").contains("greater than zero"));
        assert!(rejection("*/x * * * * *").contains("not a positive step"));
        assert!(rejection("1,,2 * * * * *").contains("empty entry"));
        assert!(rejection("* * * * * MONDAY").contains("MONDAY"));
        assert!(rejection("0 0 * * * ?+").contains("not a number"));
    }

    #[test]
    fn unsupported_syntax_says_so_instead_of_guessing() {
        let nearest = rejection("0 0 0 15W * *");
        assert!(
            nearest.contains('W') && nearest.contains("not supported"),
            "{nearest}"
        );
        let nth = rejection("0 0 0 * * 2#3");
        assert!(nth.contains('#') && nth.contains("not supported"), "{nth}");
        let last = rejection("0 0 0 * * L");
        assert!(last.contains("only valid in day-of-month"), "{last}");
        let question = rejection("? * * * * *");
        assert!(question.contains("second"), "{question}");
    }

    #[test]
    fn question_marks_leave_a_day_field_unrestricted() {
        // `?` in day-of-month leaves day-of-week in charge.
        let mondays = parsed("0 0 0 ? * MON");
        assert!(
            mondays.matches(moment(at(2026, 10, 12, 0, 0, 0))),
            "a Monday"
        );
        assert!(
            !mondays.matches(moment(at(2026, 10, 13, 0, 0, 0))),
            "a Tuesday"
        );
    }

    #[test]
    fn the_last_day_of_the_month_knows_the_calendar() {
        let last = parsed("0 0 0 L * *");
        assert!(last.matches(moment(at(2026, 2, 28, 0, 0, 0))));
        assert!(!last.matches(moment(at(2026, 2, 27, 0, 0, 0))));
        assert!(
            last.matches(moment(at(2024, 2, 29, 0, 0, 0))),
            "a leap February"
        );
        assert!(last.matches(moment(at(2026, 4, 30, 0, 0, 0))));
        assert!(last.matches(moment(at(2026, 12, 31, 0, 0, 0))));

        // `L` combines with the rest of the list it appears in.
        let first_and_last = parsed("0 0 0 1,L * *");
        assert!(first_and_last.matches(moment(at(2026, 10, 1, 0, 0, 0))));
        assert!(first_and_last.matches(moment(at(2026, 10, 31, 0, 0, 0))));
        assert!(!first_and_last.matches(moment(at(2026, 10, 15, 0, 0, 0))));
    }

    #[test]
    fn both_day_fields_restricted_means_either_one_matches() {
        // "the 1st of the month, and every Monday"
        let first_or_monday = parsed("0 0 0 1 * MON");
        // 2026-10-01 is a Thursday: it matches by day of month.
        assert!(first_or_monday.matches(moment(at(2026, 10, 1, 0, 0, 0))));
        // 2026-10-05 is a Monday: it matches by weekday.
        assert!(first_or_monday.matches(moment(at(2026, 10, 5, 0, 0, 0))));
        // 2026-10-06 is a Tuesday that is not the 1st.
        assert!(!first_or_monday.matches(moment(at(2026, 10, 6, 0, 0, 0))));
    }

    #[test]
    fn sunday_is_both_zero_and_seven() {
        let zero = parsed("0 0 0 * * 0");
        let seven = parsed("0 0 0 * * 7");
        // 2026-10-11 is a Sunday.
        assert!(zero.matches(moment(at(2026, 10, 11, 0, 0, 0))));
        assert!(seven.matches(moment(at(2026, 10, 11, 0, 0, 0))));
        assert!(!zero.matches(moment(at(2026, 10, 12, 0, 0, 0))));
    }

    #[test]
    fn the_next_occurrence_is_strictly_after() {
        let nightly = parsed("0 0 3 * * *");
        let exact = moment(at(2026, 10, 8, 3, 0, 0));
        assert_eq!(
            nightly.next_after(exact),
            Some(moment(at(2026, 10, 9, 3, 0, 0))),
            "an instant that matches is not its own next occurrence"
        );
        assert_eq!(
            nightly.next_after(moment(at(2026, 10, 8, 2, 59, 59))),
            Some(moment(at(2026, 10, 8, 3, 0, 0)))
        );
        // A fraction of a second after the second rolls over to the next day.
        assert_eq!(
            nightly.next_after(moment(at(2026, 10, 8, 3, 0, 0) + 500)),
            Some(moment(at(2026, 10, 9, 3, 0, 0)))
        );
    }

    #[test]
    fn the_next_occurrence_respects_the_calendar() {
        // Every weekday at 08:30: Friday's next run is Monday.
        let morning = parsed("0 30 8 * * MON-FRI");
        assert_eq!(
            morning.next_after(moment(at(2026, 10, 9, 9, 0, 0))),
            Some(moment(at(2026, 10, 12, 8, 30, 0))),
            "Friday 09:00 waits for Monday 08:30"
        );
        // Monthly on the 1st: October 8th looks to November 1st.
        let monthly = parsed("0 0 0 1 * *");
        assert_eq!(
            monthly.next_after(moment(at(2026, 10, 8, 7, 31, 40))),
            Some(moment(at(2026, 11, 1, 0, 0, 0)))
        );
        // February 29th: the next one is a leap year away.
        let leap = parsed("0 0 0 29 2 *");
        assert_eq!(
            leap.next_after(moment(at(2026, 3, 1, 0, 0, 0))),
            Some(moment(at(2028, 2, 29, 0, 0, 0)))
        );
    }

    #[test]
    fn the_next_occurrence_is_none_when_nothing_can_match() {
        // April has 30 days and February never has 30.
        let impossible = parsed("0 0 0 30 2 *");
        assert_eq!(
            impossible.next_after(moment(at(2026, 10, 8, 0, 0, 0))),
            None
        );
        assert_eq!(impossible.next_after_millis(at(2026, 10, 8, 0, 0, 0)), None);
        // The search is bounded, so an impossible date cannot spin: it gives up
        // after the horizon instead of walking the calendar forever.
        assert_eq!(SEARCH_HORIZON_DAYS, 2_928);
    }

    #[test]
    fn the_next_occurrence_works_in_milliseconds_too() {
        let hourly = parsed("0 0 * * * *");
        let from = at(2026, 10, 8, 7, 31, 40);
        assert_eq!(
            hourly.next_after_millis(from),
            Some(at(2026, 10, 8, 8, 0, 0))
        );
        assert_eq!(
            hourly.next_after_millis(from).map(moment),
            hourly.next_after(moment(from))
        );
    }

    #[test]
    fn an_expression_that_matches_every_second_is_found_immediately() {
        let every_second = parsed("* * * * * *");
        let from = at(2026, 10, 8, 7, 31, 40);
        assert_eq!(every_second.next_after_millis(from), Some(from + 1_000));
        let every_minute = parsed("* * * * *");
        assert_eq!(
            every_minute.next_after_millis(from),
            Some(at(2026, 10, 8, 7, 32, 0)),
            "a five-field expression fires at second zero"
        );
    }

    #[test]
    fn the_sequence_the_scheduler_walks_skips_what_a_long_run_missed() {
        // This is the loop `JobScheduler` runs for a cron timing: after each run it
        // asks for the next instant strictly after *now*, so the sequence below is
        // what a job actually fires on.
        let weekdays = parsed("0 30 8 * * MON-FRI");
        let mut cursor = moment(at(2026, 10, 9, 8, 30, 0));
        let mut fired = Vec::new();
        for _ in 0..5 {
            cursor = weekdays.next_after(cursor).expect("an occurrence");
            fired.push(cursor);
        }
        assert_eq!(
            fired,
            vec![
                // Friday's run is followed by Monday, not by Saturday.
                moment(at(2026, 10, 12, 8, 30, 0)),
                moment(at(2026, 10, 13, 8, 30, 0)),
                moment(at(2026, 10, 14, 8, 30, 0)),
                moment(at(2026, 10, 15, 8, 30, 0)),
                moment(at(2026, 10, 16, 8, 30, 0)),
            ]
        );

        // A run that took longer than the cadence does not fire the missed
        // occurrences back to back: the next one after 10:03:30 is 10:04.
        let every_minute = parsed("0 * * * * *");
        assert_eq!(
            every_minute.next_after(moment(at(2026, 10, 8, 10, 3, 30))),
            Some(moment(at(2026, 10, 8, 10, 4, 0)))
        );
    }

    #[test]
    fn the_expression_is_echoed_as_written() {
        let expression = parsed("  0 0 3 * * *  ");
        assert_eq!(expression.expression(), "0 0 3 * * *");
        assert_eq!(expression, parsed("0 0 3 * * *"));
        assert_ne!(expression, parsed("0 0 4 * * *"));
        // `*` and `?` differ in the day fields: one is restricted, the other is
        // not, so an expression that mixes them is not the same expression.
        assert_ne!(parsed("0 0 0 1 * *"), parsed("0 0 0 ? * *"));
    }

    #[test]
    fn a_zone_moves_the_calendar_to_another_clock() {
        let madrid = CronZone::parse("+02:00").expect("an offset");
        let morning = CronExpression::parse_in("0 30 8 * * MON-FRI", madrid).expect("valid");
        assert_eq!(morning.expression(), "0 30 8 * * MON-FRI");
        assert_eq!(morning.zone().offset().as_deref(), Some("+02:00"));

        // 2026-10-08 is a Thursday: 08:30 in Madrid is 06:30 UTC.
        assert!(morning.matches(moment(at(2026, 10, 8, 6, 30, 0))));
        assert!(!morning.matches(moment(at(2026, 10, 8, 8, 30, 0))));
        // The next weekday morning is Friday, still 06:30 UTC.
        let next = morning
            .next_after(moment(at(2026, 10, 8, 9, 0, 0)))
            .expect("an occurrence");
        assert_eq!(next, moment(at(2026, 10, 9, 6, 30, 0)));
        assert_eq!(
            morning.next_after_millis(at(2026, 10, 8, 9, 0, 0)),
            Some(at(2026, 10, 9, 6, 30, 0))
        );

        // The same fields in UTC are a different pair of instants, which is the
        // point of the zone being honoured rather than ignored.
        let utc = CronExpression::parse("0 30 8 * * MON-FRI").expect("valid");
        assert!(utc.matches(moment(at(2026, 10, 8, 8, 30, 0))));
        assert!(!utc.matches(moment(at(2026, 10, 8, 6, 30, 0))));
    }

    #[test]
    fn an_offset_can_move_the_date_as_well_as_the_time() {
        // Half-hour and quarter-hour offsets exist, and a far-east one turns a
        // midnight job into the previous afternoon in UTC.
        let kathmandu = CronZone::parse("+05:45").expect("an offset");
        let midnight = CronExpression::parse_in("0 0 0 * * *", kathmandu).expect("valid");
        assert!(midnight.matches(moment(at(2026, 10, 7, 18, 15, 0))));
        assert!(!midnight.matches(moment(at(2026, 10, 8, 0, 0, 0))));
        assert_eq!(
            midnight.next_after(moment(at(2026, 10, 8, 0, 0, 0))),
            Some(moment(at(2026, 10, 8, 18, 15, 0)))
        );

        // A negative offset moves the other way: 03:00 in Montevideo is 06:00 UTC.
        let west = CronZone::parse("-03:00").expect("an offset");
        let early = CronExpression::parse_in("0 0 3 * * *", west).expect("valid");
        assert!(early.matches(moment(at(2026, 10, 8, 6, 0, 0))));
        assert_eq!(early.zone().offset_seconds(), -10_800);
        assert_eq!(early.zone().to_string(), "-03:00");
        assert_eq!(CronZone::UTC.to_string(), "UTC");
    }

    #[test]
    fn zone_spellings_agree_and_bad_ones_are_named() {
        for spelling in ["UTC", "utc", "Z", "+00:00", "-00:00", "+0", "+0000"] {
            let zone =
                CronZone::parse(spelling).unwrap_or_else(|error| panic!("{spelling}: {error}"));
            assert!(zone.is_utc(), "{spelling}");
            assert_eq!(zone.offset(), None, "{spelling}");
        }
        for spelling in ["+02:00", "+0200", "+2"] {
            let zone =
                CronZone::parse(spelling).unwrap_or_else(|error| panic!("{spelling}: {error}"));
            assert_eq!(zone.offset_seconds(), 7_200, "{spelling}");
        }
        assert_eq!(
            CronZone::parse("-03:30")
                .expect("an offset")
                .offset_seconds(),
            -12_600
        );
        assert_eq!(
            CronZone::parse("+14:00")
                .expect("the largest")
                .offset_seconds(),
            50_400
        );

        // Every rejection names what was written and what was expected.
        let no_sign = CronZone::parse("02:00").expect_err("a sign is required");
        assert!(no_sign.to_string().contains("02:00"), "{no_sign}");
        assert!(no_sign.to_string().contains("starts with `+`"), "{no_sign}");
        let named = CronZone::parse("Europe/Madrid").expect_err("no database");
        assert!(named.to_string().contains("Europe/Madrid"), "{named}");
        assert!(named.to_string().contains("named zones"), "{named}");
        // Byte lengths are not character lengths: `-日;` is four bytes long, and
        // splitting it in the middle used to panic instead of rejecting the text.
        for spelling in ["-日;", "+日;", "-月", "+１２３４", "-0中4"] {
            let error = CronZone::parse(spelling).expect_err(spelling);
            assert!(!error.to_string().is_empty(), "{spelling}");
        }

        for (spelling, expected) in [
            ("+15:00", "largest offset"),
            ("+02:60", "below 60"),
            ("+ab:00", "must be a number"),
            ("", "write an offset"),
        ] {
            let error = CronZone::parse(spelling).expect_err(spelling);
            assert!(
                error.to_string().contains(expected),
                "{spelling}: {error} should mention {expected}"
            );
        }
    }

    #[test]
    fn a_zoned_expression_still_refuses_impossible_dates() {
        let zone = CronZone::parse("+02:00").expect("an offset");
        let impossible = CronExpression::parse_in("0 0 0 30 2 *", zone).expect("the fields parse");
        assert_eq!(
            impossible.next_after(moment(at(2026, 10, 8, 0, 0, 0))),
            None
        );
        // A leap day is reachable from both sides of the offset.
        let leap = CronExpression::parse_in("0 0 12 29 2 *", zone).expect("valid");
        let next = leap
            .next_after(moment(at(2026, 10, 8, 0, 0, 0)))
            .expect("2028 is a leap year");
        assert_eq!(next, moment(at(2028, 2, 29, 10, 0, 0)));
    }

    #[test]
    fn instants_before_the_epoch_are_read_too() {
        let nightly = parsed("0 0 3 * * *");
        // 1969-12-31 is behind the epoch and its weekday arithmetic still works.
        assert_eq!(
            nightly.next_after(moment(at(1969, 12, 31, 12, 0, 0))),
            Some(moment(at(1970, 1, 1, 3, 0, 0)))
        );
        assert!(nightly.matches(moment(at(1969, 12, 31, 3, 0, 0))));
    }
}

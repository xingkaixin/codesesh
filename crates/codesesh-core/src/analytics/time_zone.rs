//! The embedded name map freezes Node 24.21.0 / ICU 78.3 canonicalization.

use chrono::{
    DateTime, Datelike, Days, FixedOffset, NaiveDate, NaiveDateTime, Offset, TimeZone, Timelike,
};
use chrono_tz::Tz;
use std::{collections::HashMap, str::FromStr, sync::OnceLock};

#[derive(Clone, Debug)]
enum Zone {
    Named(Tz),
    Offset(FixedOffset),
}

#[derive(Clone, Debug)]
pub struct DashboardTimeZone {
    name: String,
    zone: Zone,
}

impl FromStr for DashboardTimeZone {
    type Err = &'static str;
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        const ERROR: &str = "timeZone must be a valid IANA time zone";
        if input.starts_with(['+', '-', '−']) {
            let normalized = input.replace('−', "-");
            let bytes = normalized.as_bytes();
            let digits = match bytes.len() {
                3 => normalized[1..].to_owned() + "00",
                5 => normalized[1..].to_owned(),
                6 if bytes[3] == b':' => format!("{}{}", &normalized[1..3], &normalized[4..]),
                _ => return Err(ERROR),
            };
            if !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(ERROR);
            }
            let hours = digits[..2].parse::<i32>().map_err(|_| ERROR)?;
            let minutes = digits[2..].parse::<i32>().map_err(|_| ERROR)?;
            if hours > 23 || minutes > 59 {
                return Err(ERROR);
            }
            let sign = if bytes[0] == b'-' && (hours > 0 || minutes > 0) {
                '-'
            } else {
                '+'
            };
            let seconds = (hours * 3600 + minutes * 60) * if sign == '-' { -1 } else { 1 };
            return Ok(Self {
                name: format!("{sign}{hours:02}:{minutes:02}"),
                zone: Zone::Offset(FixedOffset::east_opt(seconds).ok_or(ERROR)?),
            });
        }
        static NAMES: OnceLock<HashMap<String, Option<String>>> = OnceLock::new();
        let names = NAMES.get_or_init(|| {
            serde_json::from_str(include_str!("time-zones.json"))
                .expect("embedded Node reference time zones")
        });
        let name = names
            .get(&input.to_ascii_lowercase())
            .and_then(Option::as_ref)
            .ok_or(ERROR)?;
        let zone = name.parse::<Tz>().map_err(|_| ERROR)?;
        Ok(Self {
            name: name.clone(),
            zone: Zone::Named(zone),
        })
    }
}

impl DashboardTimeZone {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn date(&self, time: f64) -> NaiveDate {
        let time = crate::time::date_time_clip(time)
            .and_then(DateTime::from_timestamp_millis)
            .unwrap_or(DateTime::UNIX_EPOCH);
        match self.zone {
            Zone::Named(zone) => time.with_timezone(&zone).date_naive(),
            Zone::Offset(zone) => time.with_timezone(&zone).date_naive(),
        }
    }
    pub fn start_of_day(&self, time: f64) -> f64 {
        match self.zone {
            Zone::Named(zone) => start_of_day(&zone, time),
            Zone::Offset(zone) => start_of_day(&zone, time),
        }
    }
    pub fn add_days(&self, time: f64, days: i64) -> Option<f64> {
        match self.zone {
            Zone::Named(zone) => add_days(&zone, time, days),
            Zone::Offset(zone) => add_days(&zone, time, days),
        }
    }
    pub fn local_datetime_ms(&self, dt: NaiveDateTime) -> Option<f64> {
        match self.zone {
            Zone::Named(zone) => zone
                .from_local_datetime(&dt)
                .earliest()
                .map(|t| t.timestamp_millis() as f64),
            Zone::Offset(zone) => zone
                .from_local_datetime(&dt)
                .earliest()
                .map(|t| t.timestamp_millis() as f64),
        }
    }
    pub fn format_local_datetime(&self, time: f64) -> Option<String> {
        let ms = crate::time::date_time_clip(time)?;
        let dt = DateTime::from_timestamp_millis(ms)?;
        Some(match self.zone {
            Zone::Named(zone) => dt.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string(),
            Zone::Offset(zone) => dt.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string(),
        })
    }
}

#[derive(Default)]
pub(crate) struct SlotCache {
    range: Option<(i64, i64, usize)>,
}

impl SlotCache {
    pub(crate) fn slot(&mut self, tz: &DashboardTimeZone, ms: i64) -> Option<usize> {
        if let Some((start, end, slot)) = self.range
            && ms >= start
            && ms < end
        {
            return Some(slot);
        }
        const TWO_HOURS_MS: i64 = 7_200_000;
        let dt = DateTime::from_timestamp_millis(ms)?;
        let (slot, offset_secs, ms_into_slot) = match tz.zone {
            Zone::Named(zone) => {
                let local = dt.with_timezone(&zone);
                let slot = local.weekday().num_days_from_sunday() as usize * 12
                    + local.hour() as usize / 2;
                let ms_into = ((local.hour() % 2) as i64) * 3_600_000
                    + (local.minute() as i64) * 60_000
                    + (local.second() as i64) * 1_000
                    + (local.timestamp_subsec_millis() as i64);
                (slot, local.offset().fix().local_minus_utc(), ms_into)
            }
            Zone::Offset(zone) => {
                let local = dt.with_timezone(&zone);
                let slot = local.weekday().num_days_from_sunday() as usize * 12
                    + local.hour() as usize / 2;
                let ms_into = ((local.hour() % 2) as i64) * 3_600_000
                    + (local.minute() as i64) * 60_000
                    + (local.second() as i64) * 1_000
                    + (local.timestamp_subsec_millis() as i64);
                (slot, zone.local_minus_utc(), ms_into)
            }
        };
        let start = ms.checked_sub(ms_into_slot);
        let end = start.and_then(|s| s.checked_add(TWO_HOURS_MS));
        if let (Some(start), Some(end)) = (start, end) {
            let uniform = match tz.zone {
                Zone::Offset(_) => true,
                Zone::Named(zone) => {
                    let start_ok = DateTime::from_timestamp_millis(start).is_some_and(|d| {
                        let l = d.with_timezone(&zone);
                        l.offset().fix().local_minus_utc() == offset_secs
                            && l.weekday().num_days_from_sunday() as usize * 12
                                + l.hour() as usize / 2
                                == slot
                    });
                    let end_ok = DateTime::from_timestamp_millis(end - 1).is_some_and(|d| {
                        let l = d.with_timezone(&zone);
                        l.offset().fix().local_minus_utc() == offset_secs
                            && l.weekday().num_days_from_sunday() as usize * 12
                                + l.hour() as usize / 2
                                == slot
                    });
                    start_ok && end_ok
                }
            };
            if uniform {
                self.range = Some((start, end, slot));
            }
        }
        Some(slot)
    }
}

#[derive(Default)]
pub(crate) struct DateCache {
    range: Option<(i64, i64, NaiveDate)>,
}

impl DateCache {
    pub(crate) fn date(&mut self, tz: &DashboardTimeZone, time: f64) -> NaiveDate {
        if let Some(ms) = crate::time::date_time_clip(time) {
            if let Some((start, end, date)) = self.range
                && ms >= start
                && ms < end
            {
                return date;
            }
            if let Some(dt) = DateTime::from_timestamp_millis(ms) {
                let date = match tz.zone {
                    Zone::Named(zone) => dt.with_timezone(&zone).date_naive(),
                    Zone::Offset(zone) => dt.with_timezone(&zone).date_naive(),
                };
                if let Some((start, end)) = day_bounds_ms(&tz.zone, date) {
                    self.range = Some((start, end, date));
                }
                return date;
            }
        }
        tz.date(time)
    }
}

fn day_bounds_ms(zone: &Zone, date: NaiveDate) -> Option<(i64, i64)> {
    let next = date.succ_opt()?;
    let start_naive = date.and_hms_opt(0, 0, 0)?;
    let end_naive = next.and_hms_opt(0, 0, 0)?;
    match zone {
        Zone::Named(tz) => {
            let start = tz
                .from_local_datetime(&start_naive)
                .earliest()?
                .timestamp_millis();
            let end = tz
                .from_local_datetime(&end_naive)
                .earliest()?
                .timestamp_millis();
            (end > start).then_some((start, end))
        }
        Zone::Offset(tz) => {
            let start = tz
                .from_local_datetime(&start_naive)
                .earliest()?
                .timestamp_millis();
            let end = tz
                .from_local_datetime(&end_naive)
                .earliest()?
                .timestamp_millis();
            (end > start).then_some((start, end))
        }
    }
}

fn start_of_day<Z: TimeZone>(zone: &Z, time: f64) -> f64 {
    zone.timestamp_millis_opt(time as i64)
        .single()
        .and_then(|d| {
            zone.from_local_datetime(&d.date_naive().and_hms_opt(0, 0, 0)?)
                .earliest()
        })
        .map(|d| d.timestamp_millis() as f64)
        .unwrap_or(time)
}

fn add_days<Z: TimeZone>(zone: &Z, time: f64, days: i64) -> Option<f64> {
    let date = zone.timestamp_millis_opt(time as i64).single()?;
    let date = if days >= 0 {
        date.checked_add_days(Days::new(days as u64))?
    } else {
        date.checked_sub_days(Days::new(days.unsigned_abs()))?
    };
    Some(date.timestamp_millis() as f64)
}

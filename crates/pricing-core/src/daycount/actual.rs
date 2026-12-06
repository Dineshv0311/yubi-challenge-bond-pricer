use chrono::{Datelike, NaiveDate};

use crate::error::PricingError;
use crate::types::Frequency;

#[inline]
pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

#[inline]
pub fn days_in_year(year: i32) -> i64 {
    if is_leap_year(year) { 366 } else { 365 }
}

/// ISDA Actual/Actual splits the interval by calendar year, dividing each sub-interval
/// by 366 if it falls in a leap year or 365 otherwise.
pub fn act_act_isda(start: NaiveDate, end: NaiveDate) -> f64 {
    let y1 = start.year();
    let y2 = end.year();
    if y1 == y2 {
        return (end - start).num_days() as f64 / days_in_year(y1) as f64;
    }

    let mut total = 0.0;
    let first_year_end = NaiveDate::from_ymd_opt(y1 + 1, 1, 1).expect("valid Jan 1");
    total += (first_year_end - start).num_days() as f64 / days_in_year(y1) as f64;

    if y2 > y1 + 1 {
        total += (y2 - y1 - 1) as f64;
    }

    let last_year_start = NaiveDate::from_ymd_opt(y2, 1, 1).expect("valid Jan 1");
    total += (end - last_year_start).num_days() as f64 / days_in_year(y2) as f64;
    total
}

pub fn act_act_icma(
    start: NaiveDate,
    end: NaiveDate,
    days: f64,
    ref_start: Option<NaiveDate>,
    ref_end: Option<NaiveDate>,
    frequency: Frequency,
) -> Result<f64, PricingError> {
    let p_start = ref_start.unwrap_or(start);
    let p_end = ref_end.unwrap_or(end);
    let period_days = (p_end - p_start).num_days() as f64;
    if period_days <= 0.0 {
        return Err(PricingError::InvalidDateRange {
            start: p_start.to_string(),
            end: p_end.to_string(),
        });
    }
    let freq = frequency.periods_per_year().max(1) as f64;
    Ok(days / (freq * period_days))
}

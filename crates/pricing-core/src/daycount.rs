use chrono::{Datelike, NaiveDate};

use crate::error::PricingError;
use crate::types::{DayCountConvention, Frequency};

/// Returns true if `year` is a Gregorian leap year.
#[inline]
pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Returns the number of days in `year` (365 or 366).
#[inline]
pub fn days_in_year(year: i32) -> i64 {
    if is_leap_year(year) {
        366
    } else {
        365
    }
}

/// Returns true if `date` is the last day of its month.
#[inline]
pub fn is_end_of_month(date: NaiveDate) -> bool {
    let next_day = date + chrono::Duration::days(1);
    next_day.month() != date.month()
}

/// Computes the exact year fraction between `start` and `end` under `convention`.
///
/// For `ActActIcma`, `ref_start`, `ref_end`, and `frequency` define the reference
/// coupon period; if omitted, `(start, end)` is used as the reference period.
pub fn year_fraction(
    start: NaiveDate,
    end: NaiveDate,
    convention: DayCountConvention,
    ref_start: Option<NaiveDate>,
    ref_end: Option<NaiveDate>,
    frequency: Frequency,
) -> Result<f64, PricingError> {
    if start == end {
        return Ok(0.0);
    }
    if start > end {
        return Err(PricingError::InvalidDateRange {
            start: start.to_string(),
            end: end.to_string(),
        });
    }

    let days = (end - start).num_days() as f64;

    match convention {
        DayCountConvention::Act360 => Ok(days / 360.0),
        DayCountConvention::Act365F => Ok(days / 365.0),
        DayCountConvention::ActActIsda => Ok(act_act_isda(start, end)),
        DayCountConvention::ActActIcma => {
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
        DayCountConvention::Thirty360Us => Ok(thirty_360_us(start, end)),
        DayCountConvention::ThirtyE360 => Ok(thirty_e_360(start, end)),
    }
}

/// ISDA Actual/Actual splits the interval by calendar year, dividing each sub-interval
/// by 366 if it falls in a leap year or 365 otherwise.
fn act_act_isda(start: NaiveDate, end: NaiveDate) -> f64 {
    let y1 = start.year();
    let y2 = end.year();
    if y1 == y2 {
        return (end - start).num_days() as f64 / days_in_year(y1) as f64;
    }

    let mut total = 0.0;
    let first_year_end = NaiveDate::from_ymd_opt(y1 + 1, 1, 1).expect("valid Jan 1");
    total += (first_year_end - start).num_days() as f64 / days_in_year(y1) as f64;

    for y in (y1 + 1)..y2 {
        // Full year contributes 1.0 exactly.
        let _ = y;
        total += 1.0;
    }

    let last_year_start = NaiveDate::from_ymd_opt(y2, 1, 1).expect("valid Jan 1");
    total += (end - last_year_start).num_days() as f64 / days_in_year(y2) as f64;
    total
}

/// US 30/360 (Bond Basis / ISDA 2006 Section 4.16(f)) with end-of-February adjustments.
fn thirty_360_us(start: NaiveDate, end: NaiveDate) -> f64 {
    let y1 = start.year();
    let m1 = start.month() as i32;
    let mut d1 = start.day() as i32;

    let y2 = end.year();
    let m2 = end.month() as i32;
    let mut d2 = end.day() as i32;

    let feb_eom_1 = m1 == 2 && is_end_of_month(start);
    let feb_eom_2 = m2 == 2 && is_end_of_month(end);

    if feb_eom_1 && feb_eom_2 {
        d2 = 30;
    }
    if feb_eom_1 || d1 == 31 {
        d1 = 30;
    }
    if d2 == 31 && (d1 == 30 || d1 == 31) {
        d2 = 30;
    }

    let day_diff = 360 * (y2 - y1) + 30 * (m2 - m1) + (d2 - d1);
    day_diff as f64 / 360.0
}

/// Eurobond 30E/360: any day 31 is clamped to 30 independently.
fn thirty_e_360(start: NaiveDate, end: NaiveDate) -> f64 {
    let y1 = start.year();
    let m1 = start.month() as i32;
    let d1 = (start.day() as i32).min(30);

    let y2 = end.year();
    let m2 = end.month() as i32;
    let d2 = (end.day() as i32).min(30);

    let day_diff = 360 * (y2 - y1) + 30 * (m2 - m1) + (d2 - d1);
    day_diff as f64 / 360.0
}

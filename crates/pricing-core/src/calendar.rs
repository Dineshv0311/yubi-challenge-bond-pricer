use std::collections::HashSet;

use chrono::{Datelike, Duration, NaiveDate, Weekday};

use crate::types::BusinessDayConvention;

/// Fast holiday & weekend calendar for deterministic business-day adjustments.
#[derive(Debug, Clone, Default)]
pub struct HolidayCalendar {
    holidays: HashSet<NaiveDate>,
}

impl HolidayCalendar {
    pub fn new(holidays: impl IntoIterator<Item = NaiveDate>) -> Self {
        Self {
            holidays: holidays.into_iter().collect(),
        }
    }

    /// Returns true if `date` is a Saturday, Sunday, or registered holiday.
    #[inline]
    pub fn is_business_day(&self, date: NaiveDate) -> bool {
        !matches!(date.weekday(), Weekday::Sat | Weekday::Sun) && !self.holidays.contains(&date)
    }

    /// Adjusts `date` according to `convention`.
    pub fn adjust(&self, date: NaiveDate, convention: BusinessDayConvention) -> NaiveDate {
        match convention {
            BusinessDayConvention::Unadjusted => date,
            BusinessDayConvention::Following => self.next_business_day(date),
            BusinessDayConvention::Preceding => self.prev_business_day(date),
            BusinessDayConvention::ModifiedFollowing => {
                let adj = self.next_business_day(date);
                if adj.month() != date.month() {
                    self.prev_business_day(date)
                } else {
                    adj
                }
            }
        }
    }

    /// Advances `n` business days forward from `date` (for T+N settlement).
    pub fn add_business_days(&self, mut date: NaiveDate, n: u32) -> NaiveDate {
        let mut remaining = n;
        while remaining > 0 {
            date += Duration::days(1);
            if self.is_business_day(date) {
                remaining -= 1;
            }
        }
        date
    }

    #[inline]
    fn next_business_day(&self, mut date: NaiveDate) -> NaiveDate {
        while !self.is_business_day(date) {
            date += Duration::days(1);
        }
        date
    }

    #[inline]
    fn prev_business_day(&self, mut date: NaiveDate) -> NaiveDate {
        while !self.is_business_day(date) {
            date -= Duration::days(1);
        }
        date
    }
}

/// Adds `months` calendar months to `date`, clamping to the end of the target month
/// (e.g. Jan 31 + 1 month -> Feb 28/29).
pub fn add_months_clamped(date: NaiveDate, months: i32) -> NaiveDate {
    let total_months = date.year() * 12 + (date.month() as i32 - 1) + months;
    let target_year = total_months.div_euclid(12);
    let target_month = (total_months.rem_euclid(12) + 1) as u32;
    let max_day = days_in_month(target_year, target_month);
    let target_day = date.day().min(max_day);
    NaiveDate::from_ymd_opt(target_year, target_month, target_day).expect("valid clamped date")
}

/// Returns the number of days in `(year, month)`.
#[inline]
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => unreachable!("invalid month {month}"),
    }
}

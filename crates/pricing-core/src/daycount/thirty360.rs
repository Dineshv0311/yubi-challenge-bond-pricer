use chrono::{Datelike, Duration, NaiveDate};

#[inline]
fn is_end_of_month(date: NaiveDate) -> bool {
    (date + Duration::days(1)).month() != date.month()
}

/// US 30/360 (Bond Basis / ISDA 2006 Section 4.16(f)) with end-of-February adjustments.
pub fn thirty_360_us(start: NaiveDate, end: NaiveDate) -> f64 {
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
pub fn thirty_e_360(start: NaiveDate, end: NaiveDate) -> f64 {
    let y1 = start.year();
    let m1 = start.month() as i32;
    let d1 = (start.day() as i32).min(30);

    let y2 = end.year();
    let m2 = end.month() as i32;
    let d2 = (end.day() as i32).min(30);

    let day_diff = 360 * (y2 - y1) + 30 * (m2 - m1) + (d2 - d1);
    day_diff as f64 / 360.0
}

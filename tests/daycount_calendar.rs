use chrono::NaiveDate;
use pricing_core::calendar::{add_months_clamped, HolidayCalendar};
use pricing_core::daycount::year_fraction;
use pricing_core::types::{BusinessDayConvention, DayCountConvention, Frequency};

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
}

#[test]
fn day_count_leap_year_and_thirty_360_edge_cases() {
    let yf_isda = year_fraction(
        d(2024, 7, 1),
        d(2025, 7, 1),
        DayCountConvention::ActActIsda,
        None,
        None,
        Frequency::Annual,
    )
    .unwrap();
    let expected = 184.0 / 366.0 + 181.0 / 365.0;
    assert!((yf_isda - expected).abs() < 1e-12);

    let yf_30_360 = year_fraction(
        d(2024, 2, 29),
        d(2025, 2, 28),
        DayCountConvention::Thirty360Us,
        None,
        None,
        Frequency::Annual,
    )
    .unwrap();
    assert!((yf_30_360 - 1.0).abs() < 1e-12);

    let yf_30e = year_fraction(
        d(2026, 1, 31),
        d(2026, 3, 31),
        DayCountConvention::ThirtyE360,
        None,
        None,
        Frequency::Annual,
    )
    .unwrap();
    assert!((yf_30e - (60.0 / 360.0)).abs() < 1e-12);
}

#[test]
fn calendar_modified_following_month_end_roll() {
    let cal = HolidayCalendar::new([]);
    let adj = cal.adjust(d(2026, 5, 31), BusinessDayConvention::ModifiedFollowing);
    assert_eq!(adj, d(2026, 5, 29));
    assert_eq!(add_months_clamped(d(2026, 1, 31), 1), d(2026, 2, 28));
    assert_eq!(add_months_clamped(d(2024, 1, 31), 1), d(2024, 2, 29));
}

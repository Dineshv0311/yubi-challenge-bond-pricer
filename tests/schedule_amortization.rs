use chrono::NaiveDate;
use pricing_core::calendar::HolidayCalendar;
use pricing_core::schedule::generate_schedule;
use pricing_core::types::{
    AmortizationSpec, BondTermSheet, BusinessDayConvention, CouponSpec, CouponStep,
    DayCountConvention, Frequency,
};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
}

#[test]
fn schedule_stubs_amortization_and_stepup() {
    let cal = HolidayCalendar::new([]);
    let bond = BondTermSheet {
        id: "AMORT-STEP".into(),
        currency: "INR".into(),
        face_value: dec!(100000),
        issue_date: d(2025, 1, 15),
        maturity_date: d(2028, 1, 15),
        first_coupon_date: Some(d(2025, 4, 15)),
        penultimate_coupon_date: None,
        frequency: Frequency::Annual,
        day_count: DayCountConvention::Act365F,
        business_day: BusinessDayConvention::Unadjusted,
        coupon: CouponSpec::StepUp {
            steps: vec![
                CouponStep { effective_date: d(2025, 1, 15), rate: dec!(0.07) },
                CouponStep { effective_date: d(2026, 4, 15), rate: dec!(0.09) },
            ],
        },
        amortization: AmortizationSpec::Linear { installments: 2 },
        embedded_options: vec![],
        market_clean_price: None,
        quoted_yield: None,
        elasticity: None,
    };

    let flows = generate_schedule(&bond, &cal).unwrap();
    let total_principal: Decimal = flows.iter().map(|f| f.principal_amount).sum();
    assert_eq!(total_principal, bond.face_value);
    assert_eq!(flows[0].coupon_rate, dec!(0.07));
    assert_eq!(flows.last().unwrap().coupon_rate, dec!(0.09));
}

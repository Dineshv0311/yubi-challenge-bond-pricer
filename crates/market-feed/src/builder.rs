use chrono::{Duration as ChronoDuration, NaiveDate};
use pricing_core::types::{
    AmortizationSpec, BondTermSheet, BusinessDayConvention, CouponSpec, CurvePoint,
    DayCountConvention, Frequency, MarketSnapshot,
};
use rust_decimal::Decimal;

pub fn build_treasury_snapshot(
    valuation_date: NaiveDate,
    date_label: &str,
    r_bill: f64,
    r_note: f64,
    r_bond: f64,
) -> MarketSnapshot {
    MarketSnapshot {
        valuation_date,
        settlement_days: 1,
        curve_name: format!("US_TREASURY_LIVE_{date_label}"),
        curve_points: vec![
            CurvePoint { tenor_years: 0.25, zero_rate: r_bill },
            CurvePoint { tenor_years: 1.00, zero_rate: (r_bill + r_note) * 0.5 },
            CurvePoint { tenor_years: 5.00, zero_rate: r_note },
            CurvePoint { tenor_years: 10.0, zero_rate: (r_note + r_bond) * 0.5 },
            CurvePoint { tenor_years: 30.0, zero_rate: r_bond },
        ],
        holidays: vec![],
    }
}

pub fn build_treasury_bonds(
    val_date: NaiveDate,
    date_label: &str,
    r_bill: f64,
    r_note: f64,
    r_bond: f64,
    r_frn: f64,
) -> Vec<BondTermSheet> {
    let to_dec = |v: f64| Decimal::from_f64_retain(v).unwrap_or_default().round_dp(6);
    vec![
        ust_bond(format!("UST-BILL-1Y-{date_label}"), val_date - ChronoDuration::days(30), val_date + ChronoDuration::days(335), Frequency::Zero, DayCountConvention::Act360, BusinessDayConvention::Following, CouponSpec::Zero, Some(to_dec(r_bill))),
        ust_bond(format!("UST-NOTE-5Y-{date_label}"), val_date - ChronoDuration::days(180), val_date + ChronoDuration::days(365 * 5), Frequency::SemiAnnual, DayCountConvention::ActActIcma, BusinessDayConvention::Following, CouponSpec::Fixed { rate: to_dec(r_note) }, Some(to_dec(r_note))),
        ust_bond(format!("UST-BOND-20Y-{date_label}"), val_date - ChronoDuration::days(180), val_date + ChronoDuration::days(365 * 20), Frequency::SemiAnnual, DayCountConvention::ActActIcma, BusinessDayConvention::Following, CouponSpec::Fixed { rate: to_dec(r_bond) }, Some(to_dec(r_bond))),
        ust_bond(format!("UST-FRN-2Y-{date_label}"), val_date - ChronoDuration::days(90), val_date + ChronoDuration::days(365 * 2), Frequency::Quarterly, DayCountConvention::Act360, BusinessDayConvention::ModifiedFollowing, CouponSpec::Floating { spread: to_dec(0.0015), reference_rate: to_dec(r_frn), floor: Some(Decimal::ZERO), cap: None }, None),
    ]
}

#[allow(clippy::too_many_arguments)]
fn ust_bond(
    id: String,
    issue_date: NaiveDate,
    maturity_date: NaiveDate,
    frequency: Frequency,
    day_count: DayCountConvention,
    business_day: BusinessDayConvention,
    coupon: CouponSpec,
    quoted_yield: Option<Decimal>,
) -> BondTermSheet {
    BondTermSheet {
        id,
        currency: "USD".into(),
        face_value: Decimal::from(1000),
        issue_date,
        maturity_date,
        first_coupon_date: None,
        penultimate_coupon_date: None,
        frequency,
        day_count,
        business_day,
        coupon,
        amortization: AmortizationSpec::Bullet,
        embedded_options: vec![],
        market_clean_price: None,
        quoted_yield,
        elasticity: None,
    }
}

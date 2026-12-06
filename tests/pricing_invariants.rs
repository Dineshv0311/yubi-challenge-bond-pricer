use chrono::NaiveDate;
use pricing_core::engine::PricingEngine;
use pricing_core::error::PricingError;
use pricing_core::pricer::pv_from_yield;
use pricing_core::types::{
    AmortizationSpec, BondTermSheet, BusinessDayConvention, CouponSpec, CurvePoint,
    DayCountConvention, Frequency, MarketSnapshot,
};
use rand::rngs::SmallRng;
use rand::{Rng, SeedableRng};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
}

fn sample_market(val_date: NaiveDate, settlement_days: u32) -> MarketSnapshot {
    MarketSnapshot {
        valuation_date: val_date,
        settlement_days,
        curve_name: "TEST_CURVE".into(),
        curve_points: vec![
            CurvePoint { tenor_years: 0.5, zero_rate: 0.060 },
            CurvePoint { tenor_years: 1.0, zero_rate: 0.065 },
            CurvePoint { tenor_years: 3.0, zero_rate: 0.070 },
            CurvePoint { tenor_years: 5.0, zero_rate: 0.072 },
            CurvePoint { tenor_years: 10.0, zero_rate: 0.075 },
        ],
        holidays: vec![d(2026, 1, 26), d(2026, 8, 15)],
    }
}

fn fixed_bond(id: &str, mat_year: i32, freq: Frequency, dc: DayCountConvention, cpn: Decimal, y: Option<Decimal>) -> BondTermSheet {
    BondTermSheet {
        id: id.into(), currency: "INR".into(), face_value: dec!(10000),
        issue_date: d(2024, 3, 15), maturity_date: d(mat_year, 3, 15),
        first_coupon_date: None, penultimate_coupon_date: None,
        frequency: freq, day_count: dc, business_day: BusinessDayConvention::ModifiedFollowing,
        coupon: CouponSpec::Fixed { rate: cpn }, amortization: AmortizationSpec::Bullet,
        embedded_options: vec![], market_clean_price: None, quoted_yield: y, elasticity: None,
    }
}

#[test]
fn invariant_par_bond_on_coupon_date() {
    let engine = PricingEngine::new(sample_market(d(2026, 1, 15), 0)).unwrap();
    let mut bond = fixed_bond("PAR-BOND", 2030, Frequency::SemiAnnual, DayCountConvention::Thirty360Us, dec!(0.08), Some(dec!(0.08)));
    bond.issue_date = d(2025, 1, 15);
    bond.maturity_date = d(2030, 1, 15);
    bond.business_day = BusinessDayConvention::Unadjusted;
    let res = engine.price_one(&bond).unwrap();
    assert_eq!(res.accrued_interest, dec!(0));
    assert!((res.clean_price - dec!(100)).abs() <= dec!(0.000002));
    assert_eq!(res.dirty_price, res.clean_price + res.accrued_interest);
}

#[test]
fn invariant_dirty_clean_accrued_parity_and_determinism_over_1000_bonds() {
    let engine = PricingEngine::new(sample_market(d(2026, 6, 15), 1)).unwrap();
    let mut rng = SmallRng::seed_from_u64(42);
    let dcs = [DayCountConvention::Act360, DayCountConvention::Act365F, DayCountConvention::ActActIsda, DayCountConvention::Thirty360Us, DayCountConvention::ThirtyE360];
    let freqs = [Frequency::Annual, Frequency::SemiAnnual, Frequency::Quarterly];

    let bonds: Vec<_> = (0..1000)
        .map(|i| fixed_bond(&format!("RAND-{i}"), 2026 + rng.gen_range(2..15), freqs[i % 3], dcs[i % 5], Decimal::new(rng.gen_range(400..1200), 4), Some(Decimal::new(rng.gen_range(350..1300), 4))))
        .collect();

    let (par, _) = engine.price_batch(&bonds);
    let seq = engine.price_batch_sequential(&bonds);
    for (p_res, s_res) in par.iter().zip(seq.iter()) {
        let (p, s) = (p_res.as_ref().unwrap(), s_res.as_ref().unwrap());
        assert_eq!(p, s);
        assert_eq!(p.dirty_price, (p.clean_price + p.accrued_interest).round_dp(6));
        assert!(p.macaulay_duration > 0.0 && p.modified_duration > 0.0 && p.convexity > 0.0 && p.dv01 > 0.0);
    }
}

#[test]
fn invariant_price_yield_strict_monotonicity_and_maturity_rejection() {
    let (amounts, times) = ([4.0, 4.0, 4.0, 104.0], [0.5, 1.0, 1.5, 2.0]);
    let mut prev_pv = f64::INFINITY;
    for bps in (100..2000).step_by(50) {
        let pv = pv_from_yield(&amounts, &times, bps as f64 / 10_000.0, 2.0);
        assert!(pv < prev_pv);
        prev_pv = pv;
    }
    let engine = PricingEngine::new(sample_market(d(2030, 1, 15), 1)).unwrap();
    let mut bond = fixed_bond("MATURED", 2030, Frequency::Annual, DayCountConvention::Act365F, dec!(0.07), None);
    bond.maturity_date = d(2030, 1, 15);
    assert!(matches!(engine.price_one(&bond), Err(PricingError::SettlementAfterMaturity { .. })));
}

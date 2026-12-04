use chrono::NaiveDate;
use rand::rngs::SmallRng;
use rand::{Rng, SeedableRng};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use pricing_core::calendar::{add_months_clamped, HolidayCalendar};
use pricing_core::daycount::year_fraction;
use pricing_core::elasticity::evaluate_elasticity;
use pricing_core::engine::PricingEngine;
use pricing_core::error::PricingError;
use pricing_core::pricer::pv_from_yield;
use pricing_core::schedule::generate_schedule;
use pricing_core::types::{
    AmortizationSpec, BondTermSheet, BusinessDayConvention, CouponSpec, CouponStep, CurvePoint,
    DayCountConvention, ElasticitySpec, Frequency, MarketSnapshot,
};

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

#[test]
fn day_count_leap_year_and_thirty_360_edge_cases() {
    // ACT/ACT ISDA across leap year boundary: 2024 (leap, 366) -> 2025 (non-leap, 365)
    let yf_isda = year_fraction(
        d(2024, 7, 1),
        d(2025, 7, 1),
        DayCountConvention::ActActIsda,
        None,
        None,
        Frequency::Annual,
    )
    .unwrap();
    // 184 days in 2024 / 366 + 181 days in 2025 / 365
    let expected = 184.0 / 366.0 + 181.0 / 365.0;
    assert!((yf_isda - expected).abs() < 1e-12);

    // 30/360 US end-of-Feb rule: Feb 29, 2024 -> Feb 28, 2025 should be exactly 1.0 year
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

    // 30E/360: Jan 31 -> Mar 31 = 60 / 360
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
    // May 31, 2026 is a Sunday -> Following is June 1 (next month), so ModifiedFollowing rolls back to Friday May 29
    let adj = cal.adjust(d(2026, 5, 31), BusinessDayConvention::ModifiedFollowing);
    assert_eq!(adj, d(2026, 5, 29));

    // Month clamping: Jan 31 + 1 month = Feb 28 (2026) or Feb 29 (2024)
    assert_eq!(add_months_clamped(d(2026, 1, 31), 1), d(2026, 2, 28));
    assert_eq!(add_months_clamped(d(2024, 1, 31), 1), d(2024, 2, 29));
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
        first_coupon_date: Some(d(2025, 4, 15)), // 3-month short first stub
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
    // Invariant: total amortized principal must equal face_value exactly.
    assert_eq!(total_principal, bond.face_value);
    assert_eq!(flows[0].coupon_rate, dec!(0.07));
    assert_eq!(flows.last().unwrap().coupon_rate, dec!(0.09));
}

#[test]
fn invariant_par_bond_on_coupon_date() {
    // On a coupon date (zero accrued), if Coupon Rate == YTM under 30/360 SemiAnnual,
    // Clean Price must equal 100.000000.
    let market = sample_market(d(2026, 1, 15), 0);
    let engine = PricingEngine::new(market).unwrap();
    let bond = BondTermSheet {
        id: "PAR-BOND".into(),
        currency: "INR".into(),
        face_value: dec!(1000),
        issue_date: d(2025, 1, 15),
        maturity_date: d(2030, 1, 15),
        first_coupon_date: None,
        penultimate_coupon_date: None,
        frequency: Frequency::SemiAnnual,
        day_count: DayCountConvention::Thirty360Us,
        business_day: BusinessDayConvention::Unadjusted,
        coupon: CouponSpec::Fixed { rate: dec!(0.08) },
        amortization: AmortizationSpec::Bullet,
        embedded_options: vec![],
        market_clean_price: None,
        quoted_yield: Some(dec!(0.08)),
        elasticity: None,
    };

    let res = engine.price_one(&bond).unwrap();
    assert_eq!(res.accrued_interest, dec!(0));
    assert!((res.clean_price - dec!(100)).abs() <= dec!(0.000002));
    assert_eq!(res.dirty_price, res.clean_price + res.accrued_interest);
}

#[test]
fn invariant_dirty_clean_accrued_parity_and_determinism_over_1000_bonds() {
    let market = sample_market(d(2026, 6, 15), 1);
    let engine = PricingEngine::new(market).unwrap();
    let mut rng = SmallRng::seed_from_u64(42);

    let day_counts = [
        DayCountConvention::Act360,
        DayCountConvention::Act365F,
        DayCountConvention::ActActIsda,
        DayCountConvention::Thirty360Us,
        DayCountConvention::ThirtyE360,
    ];
    let freqs = [Frequency::Annual, Frequency::SemiAnnual, Frequency::Quarterly];

    let mut bonds = Vec::with_capacity(1000);
    for i in 0..1000 {
        let coupon_bps = rng.gen_range(400..1200);
        let yield_bps = rng.gen_range(350..1300);
        let years = rng.gen_range(2..15);
        let dc = day_counts[i % day_counts.len()];
        let freq = freqs[i % freqs.len()];

        bonds.push(BondTermSheet {
            id: format!("RAND-{i}"),
            currency: "INR".into(),
            face_value: dec!(10000),
            issue_date: d(2024, 3, 15),
            maturity_date: d(2026 + years, 3, 15),
            first_coupon_date: None,
            penultimate_coupon_date: None,
            frequency: freq,
            day_count: dc,
            business_day: BusinessDayConvention::ModifiedFollowing,
            coupon: CouponSpec::Fixed {
                rate: Decimal::new(coupon_bps, 4),
            },
            amortization: AmortizationSpec::Bullet,
            embedded_options: vec![],
            market_clean_price: None,
            quoted_yield: Some(Decimal::new(yield_bps, 4)),
            elasticity: None,
        });
    }

    let (par_results, _) = engine.price_batch(&bonds);
    let seq_results = engine.price_batch_sequential(&bonds);

    for (p_res, s_res) in par_results.iter().zip(seq_results.iter()) {
        let p = p_res.as_ref().expect("valid bond");
        let s = s_res.as_ref().expect("valid bond");

        // Invariant 1: Exact parallel vs sequential determinism
        assert_eq!(p, s);

        // Invariant 2: Exact Dirty == Clean + Accrued Decimal parity
        assert_eq!(p.dirty_price, (p.clean_price + p.accrued_interest).round_dp(6));

        // Invariant 3: Positive duration and convexity for positive cash-flow bonds
        assert!(p.macaulay_duration > 0.0);
        assert!(p.modified_duration > 0.0);
        assert!(p.convexity > 0.0);
        assert!(p.dv01 > 0.0);
    }
}

#[test]
fn invariant_price_yield_strict_monotonicity() {
    let amounts = [4.0, 4.0, 4.0, 104.0];
    let times = [0.5, 1.0, 1.5, 2.0];
    let mut prev_pv = f64::INFINITY;
    for bps in (100..2000).step_by(50) {
        let y = bps as f64 / 10_000.0;
        let pv = pv_from_yield(&amounts, &times, y, 2.0);
        assert!(pv < prev_pv, "PV must strictly decrease as yield increases");
        prev_pv = pv;
    }
}

#[test]
fn invariant_elasticity_downward_sloping_and_zero_order() {
    let zero_order = ElasticitySpec {
        base_price: dec!(100.0),
        base_demand: dec!(1000000),
        price_elasticity: -2.5,
        order_quantity: dec!(0),
        liquidity_impact_bps: 10.0,
    };
    let zero_res = evaluate_elasticity(&zero_order, 4.5, 0.07).unwrap();
    assert_eq!(zero_res.clearing_price, dec!(100.0));
    assert_eq!(zero_res.price_impact_bps, 0.0);

    let large_order = ElasticitySpec {
        order_quantity: dec!(2000000),
        ..zero_order.clone()
    };
    let large_res = evaluate_elasticity(&large_order, 4.5, 0.07).unwrap();
    assert!(large_res.clearing_price < zero_order.base_price);
    assert!(large_res.clearing_yield > 0.07);

    // Invalid non-negative elasticity must be rejected
    let invalid = ElasticitySpec {
        price_elasticity: 1.5,
        ..zero_order
    };
    assert!(matches!(
        evaluate_elasticity(&invalid, 4.5, 0.07),
        Err(PricingError::InvalidElasticityParams(_))
    ));
}

#[test]
fn reject_settlement_on_or_after_maturity() {
    let market = sample_market(d(2030, 1, 15), 1);
    let engine = PricingEngine::new(market).unwrap();
    let bond = BondTermSheet {
        id: "MATURED".into(),
        currency: "INR".into(),
        face_value: dec!(100),
        issue_date: d(2025, 1, 15),
        maturity_date: d(2030, 1, 15),
        first_coupon_date: None,
        penultimate_coupon_date: None,
        frequency: Frequency::Annual,
        day_count: DayCountConvention::Act365F,
        business_day: BusinessDayConvention::Following,
        coupon: CouponSpec::Fixed { rate: dec!(0.07) },
        amortization: AmortizationSpec::Bullet,
        embedded_options: vec![],
        market_clean_price: None,
        quoted_yield: None,
        elasticity: None,
    };
    assert!(matches!(
        engine.price_one(&bond),
        Err(PricingError::SettlementAfterMaturity { .. })
    ));
}

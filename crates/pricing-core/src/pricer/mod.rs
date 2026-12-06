mod accrued;
mod risk;
pub mod solvers;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::calendar::HolidayCalendar;
use crate::curve::ZeroCurve;
use crate::daycount::year_fraction;
use crate::elasticity::evaluate_elasticity;
use crate::error::PricingError;
use crate::schedule::generate_schedule;
use crate::types::{BondTermSheet, CashFlow, MarketSnapshot, PricingResult};

pub use accrued::compute_accrued_interest;
pub use risk::{compute_risk_metrics, compute_ytw};
pub use solvers::{pv_from_curve, pv_from_yield, solve_ytm, solve_z_spread};

/// Prices a single bond deterministically against `market`.
pub fn price_bond(
    bond: &BondTermSheet,
    market: &MarketSnapshot,
    curve: &ZeroCurve,
    calendar: &HolidayCalendar,
) -> Result<PricingResult, PricingError> {
    let settlement_date = calendar.add_business_days(market.valuation_date, market.settlement_days);
    if settlement_date >= bond.maturity_date {
        return Err(PricingError::SettlementAfterMaturity {
            settlement: settlement_date.to_string(),
            maturity: bond.maturity_date.to_string(),
        });
    }
    let schedule = generate_schedule(bond, calendar)?;
    let accrued_interest = compute_accrued_interest(bond, &schedule, settlement_date)?;
    let future_flows: Vec<&CashFlow> = schedule.iter().filter(|cf| cf.payment_date > settlement_date).collect();
    if future_flows.is_empty() {
        return Err(PricingError::SettlementAfterMaturity {
            settlement: settlement_date.to_string(),
            maturity: bond.maturity_date.to_string(),
        });
    }

    let face_f64 = bond.face_value.to_f64().unwrap_or(100.0);
    let freq_f64 = bond.frequency.periods_per_year().max(1) as f64;
    let accrued_per_100 = (accrued_interest / bond.face_value) * dec!(100);
    let times: Vec<f64> = future_flows
        .iter()
        .map(|cf| year_fraction(settlement_date, cf.payment_date, bond.day_count, Some(cf.accrual_start), Some(cf.accrual_end), bond.frequency))
        .collect::<Result<Vec<f64>, _>>()?;
    let amounts: Vec<f64> = future_flows.iter().map(|cf| (cf.total_amount.to_f64().unwrap_or(0.0) / face_f64) * 100.0).collect();

    let (dirty_100, clean_100, ytm, z_spread) = if let Some(q_yield) = bond.quoted_yield {
        let y = q_yield.to_f64().unwrap_or(0.0);
        let d_f64 = pv_from_yield(&amounts, &times, y, freq_f64);
        let d_dec = Decimal::from_f64_retain(d_f64).unwrap_or(dec!(0)).round_dp(6);
        (d_dec, (d_dec - accrued_per_100).round_dp(6), y, solve_z_spread(&amounts, &times, curve, d_f64)?)
    } else if let Some(mkt_clean) = bond.market_clean_price {
        let c_dec = mkt_clean.round_dp(6);
        let d_dec = (c_dec + accrued_per_100).round_dp(6);
        let d_f64 = d_dec.to_f64().unwrap_or(100.0);
        (d_dec, c_dec, solve_ytm(&amounts, &times, freq_f64, d_f64)?, solve_z_spread(&amounts, &times, curve, d_f64)?)
    } else {
        let d_f64 = pv_from_curve(&amounts, &times, curve, 0.0);
        let d_dec = Decimal::from_f64_retain(d_f64).unwrap_or(dec!(0)).round_dp(6);
        (d_dec, (d_dec - accrued_per_100).round_dp(6), solve_ytm(&amounts, &times, freq_f64, d_f64)?, 0.0)
    };

    let (mac_dur, mod_dur, dv01, convexity) = compute_risk_metrics(&amounts, &times, ytm, freq_f64);
    let ytw = compute_ytw(bond, &schedule, settlement_date, dirty_100.to_f64().unwrap_or(100.0), ytm, freq_f64)?;
    let elasticity_impact = bond.elasticity.as_ref().map(|e| evaluate_elasticity(e, mod_dur, ytm)).transpose()?;

    Ok(PricingResult {
        bond_id: bond.id.clone(),
        settlement_date,
        clean_price: clean_100,
        dirty_price: dirty_100,
        accrued_interest: accrued_per_100.round_dp(6),
        ytm,
        ytw,
        z_spread_bps: z_spread * 10_000.0,
        macaulay_duration: mac_dur,
        modified_duration: mod_dur,
        dv01,
        convexity,
        cash_flow_count: future_flows.len(),
        elasticity_impact,
    })
}

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Output of the elasticity-of-demand clearing model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElasticityImpact {
    pub price_elasticity: f64,
    pub yield_semi_elasticity: f64,
    pub clearing_price: Decimal,
    pub price_impact_bps: f64,
    pub clearing_yield: f64,
    pub clearing_proceeds: Decimal,
}

/// A single scheduled cash flow event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CashFlow {
    pub accrual_start: NaiveDate,
    pub accrual_end: NaiveDate,
    pub payment_date: NaiveDate,
    pub coupon_rate: Decimal,
    pub coupon_amount: Decimal,
    pub principal_amount: Decimal,
    pub total_amount: Decimal,
    pub remaining_notional: Decimal,
    pub year_fraction: f64,
}

/// Deterministic pricing and risk analytics output for a single bond.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PricingResult {
    pub bond_id: String,
    pub settlement_date: NaiveDate,
    pub clean_price: Decimal,
    pub dirty_price: Decimal,
    pub accrued_interest: Decimal,
    pub ytm: f64,
    pub ytw: f64,
    pub z_spread_bps: f64,
    pub macaulay_duration: f64,
    pub modified_duration: f64,
    pub dv01: f64,
    pub convexity: f64,
    pub cash_flow_count: usize,
    pub elasticity_impact: Option<ElasticityImpact>,
}

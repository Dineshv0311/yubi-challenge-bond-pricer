use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Point on a benchmark zero/discount yield curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub tenor_years: f64,
    pub zero_rate: f64,
}

/// Benchmark market curve and holiday calendar snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketSnapshot {
    pub valuation_date: NaiveDate,
    pub settlement_days: u32,
    pub curve_name: String,
    pub curve_points: Vec<CurvePoint>,
    #[serde(default)]
    pub holidays: Vec<NaiveDate>,
}

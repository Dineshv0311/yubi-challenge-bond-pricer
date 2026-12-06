use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::conventions::{BusinessDayConvention, DayCountConvention, Frequency};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CouponSpec {
    Fixed { rate: Decimal },
    Zero,
    Floating {
        spread: Decimal,
        reference_rate: Decimal,
        floor: Option<Decimal>,
        cap: Option<Decimal>,
    },
    StepUp { steps: Vec<CouponStep> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CouponStep {
    pub effective_date: NaiveDate,
    pub rate: Decimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AmortizationSpec {
    Bullet,
    Linear { installments: u32 },
    Custom { schedule: Vec<AmortizationTranche> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AmortizationTranche {
    pub date: NaiveDate,
    pub fraction: Decimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptionExercise {
    pub date: NaiveDate,
    pub price_pct: Decimal,
    pub kind: OptionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OptionKind {
    Call,
    Put,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElasticitySpec {
    pub base_price: Decimal,
    pub base_demand: Decimal,
    pub price_elasticity: f64,
    pub order_quantity: Decimal,
    pub liquidity_impact_bps: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BondTermSheet {
    pub id: String,
    pub currency: String,
    pub face_value: Decimal,
    pub issue_date: NaiveDate,
    pub maturity_date: NaiveDate,
    pub first_coupon_date: Option<NaiveDate>,
    pub penultimate_coupon_date: Option<NaiveDate>,
    pub frequency: Frequency,
    pub day_count: DayCountConvention,
    pub business_day: BusinessDayConvention,
    pub coupon: CouponSpec,
    #[serde(default = "default_bullet")]
    pub amortization: AmortizationSpec,
    #[serde(default)]
    pub embedded_options: Vec<OptionExercise>,
    pub market_clean_price: Option<Decimal>,
    pub quoted_yield: Option<Decimal>,
    pub elasticity: Option<ElasticitySpec>,
}

fn default_bullet() -> AmortizationSpec {
    AmortizationSpec::Bullet
}

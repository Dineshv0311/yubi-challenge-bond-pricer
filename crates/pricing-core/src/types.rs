use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Supported day-count conventions for fixed-income accrual and discounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DayCountConvention {
    Act360,
    Act365F,
    ActActIsda,
    ActActIcma,
    Thirty360Us,
    ThirtyE360,
}

/// Business day adjustment conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BusinessDayConvention {
    Unadjusted,
    Following,
    ModifiedFollowing,
    Preceding,
}

/// Coupon payment frequency per year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Frequency {
    Annual,
    SemiAnnual,
    Quarterly,
    Monthly,
    Zero,
}

impl Frequency {
    /// Returns the number of coupon periods per year (0 for Zero).
    #[inline]
    pub fn periods_per_year(self) -> u32 {
        match self {
            Frequency::Annual => 1,
            Frequency::SemiAnnual => 2,
            Frequency::Quarterly => 4,
            Frequency::Monthly => 12,
            Frequency::Zero => 0,
        }
    }

    /// Returns the number of months per coupon period (0 for Zero).
    #[inline]
    pub fn months_per_period(self) -> u32 {
        match self {
            Frequency::Annual => 12,
            Frequency::SemiAnnual => 6,
            Frequency::Quarterly => 3,
            Frequency::Monthly => 1,
            Frequency::Zero => 0,
        }
    }
}

/// Coupon rate specification supporting fixed, floating, zero, and step-up/down bonds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CouponSpec {
    Fixed {
        rate: Decimal,
    },
    Zero,
    Floating {
        spread: Decimal,
        reference_rate: Decimal,
        floor: Option<Decimal>,
        cap: Option<Decimal>,
    },
    StepUp {
        /// Sorted list of (effective_date, coupon_rate) steps.
        steps: Vec<CouponStep>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CouponStep {
    pub effective_date: NaiveDate,
    pub rate: Decimal,
}

/// Principal redemption / amortization structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AmortizationSpec {
    Bullet,
    Linear {
        /// Number of equal principal repayments at the end of the bond's life (or across all periods).
        installments: u32,
    },
    Custom {
        /// Explicit principal redemption fractions (summing to 1.0) keyed by payment date.
        schedule: Vec<AmortizationTranche>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AmortizationTranche {
    pub date: NaiveDate,
    pub fraction: Decimal,
}

/// Optional embedded call/put schedule entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptionExercise {
    pub date: NaiveDate,
    /// Clean redemption price as percentage of remaining par (e.g. 100.0, 102.5).
    pub price_pct: Decimal,
    pub kind: OptionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OptionKind {
    Call,
    Put,
}

/// Complete term-sheet definition for a fixed-income bond.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BondTermSheet {
    pub id: String,
    pub currency: String,
    pub face_value: Decimal,
    pub issue_date: NaiveDate,
    pub maturity_date: NaiveDate,
    /// Optional explicit first coupon date (creates short or long first stub).
    pub first_coupon_date: Option<NaiveDate>,
    /// Optional penultimate coupon date (creates short or long final stub).
    pub penultimate_coupon_date: Option<NaiveDate>,
    pub frequency: Frequency,
    pub day_count: DayCountConvention,
    pub business_day: BusinessDayConvention,
    pub coupon: CouponSpec,
    #[serde(default = "default_bullet")]
    pub amortization: AmortizationSpec,
    #[serde(default)]
    pub embedded_options: Vec<OptionExercise>,
    /// Optional market clean price (per 100 face) for YTM/Z-spread solving.
    pub market_clean_price: Option<Decimal>,
    /// Optional quoted YTM (e.g. 0.0725 for 7.25%) when pricing from yield.
    pub quoted_yield: Option<Decimal>,
    /// Optional demand-elasticity parameters for institutional block execution.
    pub elasticity: Option<ElasticitySpec>,
}

fn default_bullet() -> AmortizationSpec {
    AmortizationSpec::Bullet
}

/// Price elasticity of demand specification for a bond issuance or secondary block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElasticitySpec {
    /// Baseline price per 100 par (P0).
    pub base_price: Decimal,
    /// Baseline demanded notional/quantity (Q0) at P0.
    pub base_demand: Decimal,
    /// Price elasticity of demand coefficient (typically negative, e.g. -2.5).
    pub price_elasticity: f64,
    /// Order / issuance block size to evaluate clearing impact.
    pub order_quantity: Decimal,
    /// Market depth / liquidity impact factor (bps per unit of normalized excess demand).
    pub liquidity_impact_bps: f64,
}

/// Output of the elasticity-of-demand clearing model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElasticityImpact {
    /// Point price elasticity at baseline: (%ΔQ / %ΔP).
    pub price_elasticity: f64,
    /// Semi-elasticity of demand with respect to yield (DV01-linked).
    pub yield_semi_elasticity: f64,
    /// Clearing price per 100 par required to absorb `order_quantity`.
    pub clearing_price: Decimal,
    /// Price concession in bps relative to `base_price`.
    pub price_impact_bps: f64,
    /// Estimated clearing yield given the clearing price.
    pub clearing_yield: f64,
    /// Total notional revenue/proceeds at clearing price.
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

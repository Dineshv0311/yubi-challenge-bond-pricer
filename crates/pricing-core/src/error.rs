use thiserror::Error;

/// Errors produced by the bond pricing and analytics engine.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PricingError {
    #[error("invalid term sheet: {0}")]
    InvalidTermSheet(String),

    #[error("invalid date range: start {start} must be before end {end}")]
    InvalidDateRange { start: String, end: String },

    #[error("settlement date {settlement} is on or after maturity {maturity}")]
    SettlementAfterMaturity { settlement: String, maturity: String },

    #[error("empty market curve")]
    EmptyMarketCurve,

    #[error("invalid market quote: {0}")]
    InvalidMarketQuote(String),

    #[error("numerical solver failed to converge: {0}")]
    SolverConvergenceFailed(String),

    #[error("invalid elasticity parameters: {0}")]
    InvalidElasticityParams(String),
}

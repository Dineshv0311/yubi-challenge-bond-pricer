mod builder;
mod client;

use pricing_core::types::{BondTermSheet, MarketSnapshot};
use serde::Deserialize;
use thiserror::Error;

pub use client::{fetch_live_treasury_bundle, parse_fiscal_json};

#[derive(Debug, Error)]
pub enum FeedError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("live feed returned empty dataset")]
    EmptyFeed,
    #[error("failed to parse live feed record: {0}")]
    Parse(String),
}

#[derive(Debug, Deserialize)]
pub(crate) struct FiscalResponse {
    pub data: Vec<FiscalRecord>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct FiscalRecord {
    pub record_date: String,
    pub security_desc: String,
    pub avg_interest_rate_amt: String,
}

pub struct LiveMarketBundle {
    pub source: String,
    pub snapshot: MarketSnapshot,
    pub bonds: Vec<BondTermSheet>,
}

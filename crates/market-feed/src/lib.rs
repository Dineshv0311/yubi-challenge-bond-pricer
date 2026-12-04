use std::time::Duration;

use chrono::{Duration as ChronoDuration, NaiveDate};
use pricing_core::types::{
    AmortizationSpec, BondTermSheet, BusinessDayConvention, CouponSpec, CurvePoint,
    DayCountConvention, Frequency, MarketSnapshot,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use thiserror::Error;

const FISCAL_DATA_URL: &str =
    "https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v2/accounting/od/avg_interest_rates?sort=-record_date&page[size]=25";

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
struct FiscalResponse {
    data: Vec<FiscalRecord>,
}

#[derive(Debug, Deserialize)]
struct FiscalRecord {
    record_date: String,
    security_desc: String,
    avg_interest_rate_amt: String,
}

pub struct LiveMarketBundle {
    pub source: String,
    pub snapshot: MarketSnapshot,
    pub bonds: Vec<BondTermSheet>,
}

/// Fetches live US Treasury rates and constructs a dynamic `MarketSnapshot`
/// and `BondTermSheet` instruments without hardcoded rates.
pub async fn fetch_live_treasury_bundle() -> Result<LiveMarketBundle, FeedError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("yubi-bond-pricer/0.1")
        .build()?;

    let resp: FiscalResponse = client.get(FISCAL_DATA_URL).send().await?.json().await?;
    parse_fiscal_response(resp)
}

pub fn parse_fiscal_json(raw: &str) -> Result<LiveMarketBundle, FeedError> {
    let resp: FiscalResponse =
        serde_json::from_str(raw).map_err(|e| FeedError::Parse(e.to_string()))?;
    parse_fiscal_response(resp)
}

fn parse_fiscal_response(resp: FiscalResponse) -> Result<LiveMarketBundle, FeedError> {
    let latest_date_str = resp
        .data
        .first()
        .map(|r| r.record_date.as_str())
        .ok_or(FeedError::EmptyFeed)?;

    let valuation_date = NaiveDate::parse_from_str(latest_date_str, "%Y-%m-%d")
        .map_err(|e| FeedError::Parse(format!("invalid record_date {latest_date_str}: {e}")))?;

    let mut bill_rate = None;
    let mut note_rate = None;
    let mut bond_rate = None;
    let mut frn_rate = None;

    for rec in resp.data.iter().filter(|r| r.record_date == latest_date_str) {
        let pct: f64 = rec
            .avg_interest_rate_amt
            .parse()
            .map_err(|_| FeedError::Parse(format!("invalid rate {}", rec.avg_interest_rate_amt)))?;
        let rate = pct / 100.0;
        let desc = rec.security_desc.as_str();
        if desc.contains("Treasury Bills") {
            bill_rate = Some(rate);
        } else if desc.contains("Treasury Notes") {
            note_rate = Some(rate);
        } else if desc.contains("Treasury Bonds") {
            bond_rate = Some(rate);
        } else if desc.contains("Floating Rate Notes") {
            frn_rate = Some(rate);
        }
    }

    let r_bill = bill_rate.or(frn_rate).or(note_rate).ok_or(FeedError::EmptyFeed)?;
    let r_note = note_rate.unwrap_or(r_bill);
    let r_bond = bond_rate.unwrap_or(r_note);
    let r_frn = frn_rate.unwrap_or(r_bill);

    let curve_points = vec![
        CurvePoint { tenor_years: 0.25, zero_rate: r_bill },
        CurvePoint { tenor_years: 1.00, zero_rate: (r_bill + r_note) * 0.5 },
        CurvePoint { tenor_years: 5.00, zero_rate: r_note },
        CurvePoint { tenor_years: 10.0, zero_rate: (r_note + r_bond) * 0.5 },
        CurvePoint { tenor_years: 30.0, zero_rate: r_bond },
    ];

    let snapshot = MarketSnapshot {
        valuation_date,
        settlement_days: 1,
        curve_name: format!("US_TREASURY_LIVE_{latest_date_str}"),
        curve_points,
        holidays: vec![],
    };

    let to_dec = |v: f64| {
        Decimal::from_f64_retain(v)
            .unwrap_or_default()
            .round_dp(6)
    };

    let bonds = vec![
        BondTermSheet {
            id: format!("UST-BILL-1Y-{latest_date_str}"),
            currency: "USD".into(),
            face_value: Decimal::from(1000),
            issue_date: valuation_date - ChronoDuration::days(30),
            maturity_date: valuation_date + ChronoDuration::days(335),
            first_coupon_date: None,
            penultimate_coupon_date: None,
            frequency: Frequency::Zero,
            day_count: DayCountConvention::Act360,
            business_day: BusinessDayConvention::Following,
            coupon: CouponSpec::Zero,
            amortization: AmortizationSpec::Bullet,
            embedded_options: vec![],
            market_clean_price: None,
            quoted_yield: Some(to_dec(r_bill)),
            elasticity: None,
        },
        BondTermSheet {
            id: format!("UST-NOTE-5Y-{latest_date_str}"),
            currency: "USD".into(),
            face_value: Decimal::from(1000),
            issue_date: valuation_date - ChronoDuration::days(180),
            maturity_date: valuation_date + ChronoDuration::days(365 * 5),
            first_coupon_date: None,
            penultimate_coupon_date: None,
            frequency: Frequency::SemiAnnual,
            day_count: DayCountConvention::ActActIcma,
            business_day: BusinessDayConvention::Following,
            coupon: CouponSpec::Fixed { rate: to_dec(r_note) },
            amortization: AmortizationSpec::Bullet,
            embedded_options: vec![],
            market_clean_price: None,
            quoted_yield: Some(to_dec(r_note)),
            elasticity: None,
        },
        BondTermSheet {
            id: format!("UST-BOND-20Y-{latest_date_str}"),
            currency: "USD".into(),
            face_value: Decimal::from(1000),
            issue_date: valuation_date - ChronoDuration::days(180),
            maturity_date: valuation_date + ChronoDuration::days(365 * 20),
            first_coupon_date: None,
            penultimate_coupon_date: None,
            frequency: Frequency::SemiAnnual,
            day_count: DayCountConvention::ActActIcma,
            business_day: BusinessDayConvention::Following,
            coupon: CouponSpec::Fixed { rate: to_dec(r_bond) },
            amortization: AmortizationSpec::Bullet,
            embedded_options: vec![],
            market_clean_price: None,
            quoted_yield: Some(to_dec(r_bond)),
            elasticity: None,
        },
        BondTermSheet {
            id: format!("UST-FRN-2Y-{latest_date_str}"),
            currency: "USD".into(),
            face_value: Decimal::from(1000),
            issue_date: valuation_date - ChronoDuration::days(90),
            maturity_date: valuation_date + ChronoDuration::days(365 * 2),
            first_coupon_date: None,
            penultimate_coupon_date: None,
            frequency: Frequency::Quarterly,
            day_count: DayCountConvention::Act360,
            business_day: BusinessDayConvention::ModifiedFollowing,
            coupon: CouponSpec::Floating {
                spread: to_dec(0.0015),
                reference_rate: to_dec(r_frn),
                floor: Some(Decimal::ZERO),
                cap: None,
            },
            amortization: AmortizationSpec::Bullet,
            embedded_options: vec![],
            market_clean_price: None,
            quoted_yield: None,
            elasticity: None,
        },
    ];

    Ok(LiveMarketBundle {
        source: "treasury_fiscaldata".into(),
        snapshot,
        bonds,
    })
}

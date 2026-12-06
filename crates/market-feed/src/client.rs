use std::time::Duration;

use chrono::NaiveDate;

use crate::builder::{build_treasury_bonds, build_treasury_snapshot};
use crate::{FeedError, FiscalResponse, LiveMarketBundle};

const FISCAL_DATA_URL: &str =
    "https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v2/accounting/od/avg_interest_rates?sort=-record_date&page[size]=25";

/// Fetches live US Treasury rates and constructs a dynamic `MarketSnapshot` and `BondTermSheet`s.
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

    let (mut bill_rate, mut note_rate, mut bond_rate, mut frn_rate) = (None, None, None, None);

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

    Ok(LiveMarketBundle {
        source: "treasury_fiscaldata".into(),
        snapshot: build_treasury_snapshot(valuation_date, latest_date_str, r_bill, r_note, r_bond),
        bonds: build_treasury_bonds(valuation_date, latest_date_str, r_bill, r_note, r_bond, r_frn),
    })
}

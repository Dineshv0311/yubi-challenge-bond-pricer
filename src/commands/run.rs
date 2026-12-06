use std::fs;
use std::path::PathBuf;

use market_feed::fetch_live_treasury_bundle;
use pricing_core::engine::PricingEngine;
use pricing_core::types::{BondTermSheet, MarketSnapshot};
use serde_json::json;

pub async fn exec_run(
    market: Option<PathBuf>,
    bonds: Option<PathBuf>,
    bench_count: usize,
    offline: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let (source_label, market_data, bond_list) = load_market_and_bonds(market, bonds, offline).await?;
    let engine = PricingEngine::new(market_data.clone())?;
    let (results, sample_metrics) = engine.price_batch(&bond_list);

    println!("=== Yubi High-Precision Bond Pricing Engine ({source_label}) ===");
    println!(
        "Valuation Date: {} | Curve: {} | Settlement: T+{}",
        market_data.valuation_date, market_data.curve_name, market_data.settlement_days
    );
    println!("-----------------------------------------------------------------------------------------------------");
    println!(
        "{:<24} {:>10} {:>10} {:>9} {:>8} {:>8} {:>9} {:>8} {:>9}",
        "Bond ID", "Clean", "Dirty", "Accrued", "YTM(%)", "YTW(%)", "Z-Spd(bp)", "ModDur", "DV01"
    );
    println!("-----------------------------------------------------------------------------------------------------");

    for res in &results {
        match res {
            Ok(r) => println!(
                "{:<24} {:>10} {:>10} {:>9} {:>8.4} {:>8.4} {:>9.2} {:>8.4} {:>9.5}",
                r.bond_id, r.clean_price, r.dirty_price, r.accrued_interest,
                r.ytm * 100.0, r.ytw * 100.0, r.z_spread_bps, r.modified_duration, r.dv01
            ),
            Err(e) => eprintln!("ERROR pricing bond: {e}"),
        }
    }

    println!("\n=== Sample Batch Summary ===");
    println!("{}", serde_json::to_string_pretty(&sample_metrics)?);

    let stress_bonds = expand_portfolio(&bond_list, bench_count);
    let (_, bench_metrics) = engine.price_batch(&stress_bonds);
    println!("\n=== Stress Benchmark ({bench_count} bonds) ===");
    println!("{}", serde_json::to_string_pretty(&json!(bench_metrics))?);
    Ok(())
}

async fn load_market_and_bonds(
    market: Option<PathBuf>,
    bonds: Option<PathBuf>,
    offline: bool,
) -> Result<(String, MarketSnapshot, Vec<BondTermSheet>), Box<dyn std::error::Error>> {
    if let (Some(m_path), Some(b_path)) = (market, bonds) {
        let m: MarketSnapshot = serde_json::from_str(&fs::read_to_string(m_path)?)?;
        let b: Vec<BondTermSheet> = serde_json::from_str(&fs::read_to_string(b_path)?)?;
        return Ok(("FILE".into(), m, b));
    }

    if !offline {
        match fetch_live_treasury_bundle().await {
            Ok(bundle) => return Ok((format!("LIVE:{}", bundle.source), bundle.snapshot, bundle.bonds)),
            Err(e) => eprintln!("Live market fetch unavailable ({e}), falling back to sample JSON"),
        }
    }

    let m: MarketSnapshot = serde_json::from_str(&fs::read_to_string("data/sample_market.json")?)?;
    let b: Vec<BondTermSheet> = serde_json::from_str(&fs::read_to_string("data/sample_bonds.json")?)?;
    Ok(("SAMPLE_FALLBACK".into(), m, b))
}

pub fn expand_portfolio(base: &[BondTermSheet], count: usize) -> Vec<BondTermSheet> {
    if base.is_empty() {
        return Vec::new();
    }
    (0..count)
        .map(|i| {
            let mut b = base[i % base.len()].clone();
            b.id = format!("{}-{i}", b.id);
            b
        })
        .collect()
}

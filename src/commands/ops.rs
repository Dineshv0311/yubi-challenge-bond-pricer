use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use api::{run_queue_worker, serve, AppState};
use cache::RedisStore;
use db::Repository;
use market_feed::fetch_live_treasury_bundle;
use pricing_core::engine::PricingEngine;
use pricing_core::types::{BondTermSheet, MarketSnapshot};
use serde_json::json;
use tracing::info;
use uuid::Uuid;

use super::run::expand_portfolio;

pub async fn exec_sync_market() -> Result<(), Box<dyn std::error::Error>> {
    let bundle = fetch_live_treasury_bundle().await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "source": bundle.source,
            "snapshot": bundle.snapshot,
            "bonds": bundle.bonds,
        }))?
    );
    Ok(())
}

pub fn exec_bench(
    market: PathBuf,
    bonds: PathBuf,
    count: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let market_data: MarketSnapshot = serde_json::from_str(&fs::read_to_string(&market)?)?;
    let bond_list: Vec<BondTermSheet> = serde_json::from_str(&fs::read_to_string(&bonds)?)?;

    let engine = PricingEngine::new(market_data)?;
    let stress_bonds = expand_portfolio(&bond_list, count);
    let (_, metrics) = engine.price_batch(&stress_bonds);
    println!("{}", serde_json::to_string_pretty(&metrics)?);
    Ok(())
}

pub async fn exec_migrate(database_url: String) -> Result<(), Box<dyn std::error::Error>> {
    let db = Repository::connect(&database_url).await?;
    db.migrate().await?;
    info!("PostgreSQL migrations applied successfully");
    Ok(())
}

pub async fn exec_serve(
    database_url: String,
    redis_url: String,
    bind: SocketAddr,
) -> Result<(), Box<dyn std::error::Error>> {
    let db = Repository::connect(&database_url).await?;
    db.migrate().await?;
    let cache = RedisStore::connect(&redis_url).await?;
    let default_tenant = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;

    let state = Arc::new(AppState {
        db,
        cache,
        default_tenant,
    });
    tokio::spawn(run_queue_worker(state.clone()));

    let listener = tokio::net::TcpListener::bind(bind).await?;
    info!("Axum server listening on http://{bind}");
    serve(listener, state).await?;
    Ok(())
}

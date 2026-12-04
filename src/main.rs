use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use api::{run_queue_worker, serve, AppState};
use cache::RedisStore;
use clap::{Parser, Subcommand};
use db::Repository;
use market_feed::fetch_live_treasury_bundle;
use pricing_core::engine::PricingEngine;
use pricing_core::types::{BondTermSheet, MarketSnapshot};
use serde_json::json;
use tracing::info;
use uuid::Uuid;

#[derive(Parser)]
#[command(
    name = "yubi-bond-pricer",
    version,
    about = "Deterministic, high-throughput fixed-income bond pricing, market-feed & demand-elasticity platform"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Run end-to-end pricing (live US Treasury feed by default, or --market/--bonds files) + stress benchmark.
    Run {
        #[arg(long)]
        market: Option<PathBuf>,
        #[arg(long)]
        bonds: Option<PathBuf>,
        #[arg(long, default_value_t = 10_000)]
        bench_count: usize,
        #[arg(long, default_value_t = false)]
        offline: bool,
    },
    /// Fetch live US Treasury rates & instruments via tokio + reqwest and print JSON.
    SyncMarket,
    /// Run a pure high-throughput stress benchmark over N bonds.
    Bench {
        #[arg(long, default_value = "data/sample_market.json")]
        market: PathBuf,
        #[arg(long, default_value = "data/sample_bonds.json")]
        bonds: PathBuf,
        #[arg(long, default_value_t = 50_000)]
        count: usize,
    },
    /// Run PostgreSQL SQLx migrations (tables, partitions, indexes, RLS policies).
    Migrate {
        #[arg(long, env = "DATABASE_URL")]
        database_url: String,
    },
    /// Start the Axum REST API server and Redis Streams background worker.
    Serve {
        #[arg(long, env = "DATABASE_URL")]
        database_url: String,
        #[arg(long, env = "REDIS_URL", default_value = "redis://127.0.0.1:6379")]
        redis_url: String,
        #[arg(long, env = "BIND_ADDR", default_value = "0.0.0.0:8080")]
        bind: SocketAddr,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();

    let cli = Cli::parse();
    let command = cli.command.unwrap_or(Commands::Run {
        market: None,
        bonds: None,
        bench_count: 10_000,
        offline: false,
    });

    match command {
        Commands::Run {
            market,
            bonds,
            bench_count,
            offline,
        } => {
            let (source_label, market_data, bond_list) =
                load_market_and_bonds(market, bonds, offline).await?;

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
                    Ok(r) => {
                        println!(
                            "{:<24} {:>10} {:>10} {:>9} {:>8.4} {:>8.4} {:>9.2} {:>8.4} {:>9.5}",
                            r.bond_id,
                            r.clean_price,
                            r.dirty_price,
                            r.accrued_interest,
                            r.ytm * 100.0,
                            r.ytw * 100.0,
                            r.z_spread_bps,
                            r.modified_duration,
                            r.dv01
                        );
                    }
                    Err(e) => eprintln!("ERROR pricing bond: {e}"),
                }
            }

            println!("\n=== Sample Batch Summary ===");
            println!("{}", serde_json::to_string_pretty(&sample_metrics)?);

            let stress_bonds = expand_portfolio(&bond_list, bench_count);
            let (_, bench_metrics) = engine.price_batch(&stress_bonds);
            println!("\n=== Stress Benchmark ({bench_count} bonds) ===");
            println!("{}", serde_json::to_string_pretty(&json!(bench_metrics))?);
        }
        Commands::SyncMarket => {
            let bundle = fetch_live_treasury_bundle().await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "source": bundle.source,
                    "snapshot": bundle.snapshot,
                    "bonds": bundle.bonds,
                }))?
            );
        }
        Commands::Bench {
            market,
            bonds,
            count,
        } => {
            let market_data: MarketSnapshot =
                serde_json::from_str(&fs::read_to_string(&market)?)?;
            let bond_list: Vec<BondTermSheet> =
                serde_json::from_str(&fs::read_to_string(&bonds)?)?;

            let engine = PricingEngine::new(market_data)?;
            let stress_bonds = expand_portfolio(&bond_list, count);
            let (_, metrics) = engine.price_batch(&stress_bonds);
            println!("{}", serde_json::to_string_pretty(&metrics)?);
        }
        Commands::Migrate { database_url } => {
            let db = Repository::connect(&database_url).await?;
            db.migrate().await?;
            info!("PostgreSQL migrations applied successfully");
        }
        Commands::Serve {
            database_url,
            redis_url,
            bind,
        } => {
            let db = Repository::connect(&database_url).await?;
            db.migrate().await?;
            let cache = RedisStore::connect(&redis_url).await?;
            let default_tenant = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;

            let state = Arc::new(AppState {
                db,
                cache,
                default_tenant,
            });

            // Spawn Redis Streams background worker
            tokio::spawn(run_queue_worker(state.clone()));

            let listener = tokio::net::TcpListener::bind(bind).await?;
            info!("Axum server listening on http://{bind}");
            serve(listener, state).await?;
        }
    }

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

fn expand_portfolio(base: &[BondTermSheet], count: usize) -> Vec<BondTermSheet> {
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

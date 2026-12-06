mod commands;

use std::net::SocketAddr;
use std::path::PathBuf;

use clap::{Parser, Subcommand};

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
        Commands::Run { market, bonds, bench_count, offline } => {
            commands::run::exec_run(market, bonds, bench_count, offline).await?
        }
        Commands::SyncMarket => commands::ops::exec_sync_market().await?,
        Commands::Bench { market, bonds, count } => commands::ops::exec_bench(market, bonds, count)?,
        Commands::Migrate { database_url } => commands::ops::exec_migrate(database_url).await?,
        Commands::Serve { database_url, redis_url, bind } => {
            commands::ops::exec_serve(database_url, redis_url, bind).await?
        }
    }
    Ok(())
}

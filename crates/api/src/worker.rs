use std::sync::Arc;

use cache::AsyncJob;
use market_feed::fetch_live_treasury_bundle;
use pricing_core::engine::PricingEngine;
use pricing_core::types::PricingResult;
use tracing::{error, info, warn};

use crate::AppState;

/// Spawns the Redis Streams background worker loop.
pub async fn run_queue_worker(state: Arc<AppState>) {
    if let Err(e) = state.cache.ensure_consumer_group().await {
        error!("worker failed to create redis consumer group: {e}");
        return;
    }
    info!("Redis Streams background worker started");

    loop {
        match state.cache.read_jobs("worker-1", 10, 2000).await {
            Ok(jobs) => {
                for (msg_id, job) in jobs {
                    process_job(&state, job).await;
                    let _ = state.cache.ack_job(&msg_id).await;
                }
            }
            Err(e) => {
                warn!("worker read error: {e}");
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        }
    }
}

async fn process_job(state: &AppState, job: AsyncJob) {
    match job {
        AsyncJob::MarketSync { tenant_id, .. } => {
            if let Ok(bundle) = fetch_live_treasury_bundle().await {
                let _ = state.db.insert_market_snapshot(tenant_id, &bundle.source, &bundle.snapshot).await;
                let _ = state.db.upsert_bonds_bulk(tenant_id, &bundle.bonds, &bundle.source).await;
            }
        }
        AsyncJob::BatchPrice { job_id, tenant_id, bonds } => {
            if let Ok(Some(stored)) = state.db.get_latest_market_snapshot(tenant_id).await {
                if let Ok(engine) = PricingEngine::new(stored.snapshot) {
                    let (raw, metrics) = engine.price_batch(&bonds);
                    let ok: Vec<PricingResult> = raw.into_iter().filter_map(|r| r.ok()).collect();
                    let _ = state
                        .db
                        .insert_pricing_run_with_results(tenant_id, stored.id, "completed", &metrics, &ok)
                        .await;
                    info!("completed async batch job {job_id} ({} bonds)", ok.len());
                }
            }
        }
    }
}

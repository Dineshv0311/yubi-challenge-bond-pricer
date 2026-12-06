use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use cache::AsyncJob;
use pricing_core::engine::{BatchMetrics, PricingEngine};
use pricing_core::types::{BondTermSheet, PricingResult};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{resolve_tenant, ApiError, AppState};

#[derive(Deserialize)]
pub struct SinglePriceReq {
    bond_id: Option<String>,
    bond: Option<BondTermSheet>,
}

pub async fn price_single(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SinglePriceReq>,
) -> Result<Json<PricingResult>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let stored = state
        .db
        .get_latest_market_snapshot(tenant)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "sync market snapshot first".into()))?;

    let bond = match (req.bond, req.bond_id) {
        (Some(b), _) => b,
        (None, Some(id)) => state.db.get_bond(tenant, &id).await?,
        (None, None) => return Err(ApiError(StatusCode::BAD_REQUEST, "provide bond or bond_id".into())),
    };

    let engine = PricingEngine::new(stored.snapshot)?;
    let (results, metrics) = engine.price_batch(std::slice::from_ref(&bond));
    let res = results.into_iter().next().unwrap().map_err(ApiError::from)?;
    state.db.insert_pricing_run_with_results(tenant, stored.id, "completed", &metrics, std::slice::from_ref(&res)).await?;
    Ok(Json(res))
}

#[derive(Serialize)]
pub struct BatchPriceResp {
    run_id: Uuid,
    metrics: BatchMetrics,
    results: Vec<PricingResult>,
}

pub async fn price_batch_sync(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(bonds): Json<Vec<BondTermSheet>>,
) -> Result<Json<BatchPriceResp>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let stored = state
        .db
        .get_latest_market_snapshot(tenant)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "sync market snapshot first".into()))?;

    let engine = PricingEngine::new(stored.snapshot)?;
    let (raw, metrics) = engine.price_batch(&bonds);
    let results: Vec<PricingResult> = raw.into_iter().filter_map(|r| r.ok()).collect();
    let run_id = state.db.insert_pricing_run_with_results(tenant, stored.id, "completed", &metrics, &results).await?;
    Ok(Json(BatchPriceResp { run_id, metrics, results }))
}

pub async fn price_batch_async(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(bonds): Json<Vec<BondTermSheet>>,
) -> Result<(StatusCode, Json<serde_json::Value>), ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let job_id = Uuid::new_v4();
    let msg_id = state
        .cache
        .enqueue_job(&AsyncJob::BatchPrice { job_id, tenant_id: tenant, bonds })
        .await
        .map_err(|e| ApiError(StatusCode::SERVICE_UNAVAILABLE, e.to_string()))?;
    Ok((StatusCode::ACCEPTED, Json(serde_json::json!({ "job_id": job_id, "stream_msg_id": msg_id, "status": "queued" }))))
}

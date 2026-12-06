use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use market_feed::fetch_live_treasury_bundle;
use pricing_core::types::MarketSnapshot;
use tracing::warn;

use crate::{resolve_tenant, ApiError, AppState};

pub async fn health(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    state.db.health_check().await?;
    let redis_ok = state.cache.ping().await.is_ok();
    let latest = state.db.get_latest_market_snapshot(tenant).await?;

    Ok(Json(serde_json::json!({
        "status": "ok",
        "db": "connected",
        "redis": if redis_ok { "connected" } else { "degraded" },
        "latest_market_date": latest.map(|s| s.snapshot.valuation_date),
    })))
}

pub async fn sync_market(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let bundle = fetch_live_treasury_bundle()
        .await
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;

    let snapshot_id = state
        .db
        .insert_market_snapshot(tenant, &bundle.source, &bundle.snapshot)
        .await?;
    let synced_bonds = state
        .db
        .upsert_bonds_bulk(tenant, &bundle.bonds, &bundle.source)
        .await?;

    if let Err(e) = state
        .cache
        .set_latest_market(tenant, &bundle.snapshot, 300)
        .await
    {
        warn!("failed to cache market snapshot in redis: {e}");
    }

    Ok(Json(serde_json::json!({
        "snapshot_id": snapshot_id,
        "source": bundle.source,
        "synced_bonds": synced_bonds,
        "snapshot": bundle.snapshot,
    })))
}

pub async fn latest_market(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<MarketSnapshot>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    if let Ok(Some(cached)) = state.cache.get_latest_market(tenant).await {
        return Ok(Json(cached));
    }
    let stored = state
        .db
        .get_latest_market_snapshot(tenant)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "no market snapshot synced yet".into()))?;
    let _ = state
        .cache
        .set_latest_market(tenant, &stored.snapshot, 300)
        .await;
    Ok(Json(stored.snapshot))
}

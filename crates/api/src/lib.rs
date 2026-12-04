use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cache::{AsyncJob, RedisStore};
use db::Repository;
use market_feed::fetch_live_treasury_bundle;
use pricing_core::calendar::HolidayCalendar;
use pricing_core::elasticity::evaluate_elasticity;
use pricing_core::engine::{BatchMetrics, PricingEngine};
use pricing_core::schedule::generate_schedule;
use pricing_core::types::{
    BondTermSheet, CashFlow, ElasticityImpact, ElasticitySpec, MarketSnapshot, PricingResult,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::{error, info, warn};
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub db: Repository,
    pub cache: RedisStore,
    pub default_tenant: Uuid,
}

pub struct ApiError(StatusCode, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

impl From<db::DbError> for ApiError {
    fn from(e: db::DbError) -> Self {
        match e {
            db::DbError::NotFound(m) => ApiError(StatusCode::NOT_FOUND, m),
            other => ApiError(StatusCode::INTERNAL_SERVER_ERROR, other.to_string()),
        }
    }
}

impl From<pricing_core::error::PricingError> for ApiError {
    fn from(e: pricing_core::error::PricingError) -> Self {
        ApiError(StatusCode::BAD_REQUEST, e.to_string())
    }
}

fn resolve_tenant(headers: &HeaderMap, default: Uuid) -> Uuid {
    headers
        .get("x-tenant-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or(default)
}

pub async fn serve(listener: tokio::net::TcpListener, state: Arc<AppState>) -> std::io::Result<()> {
    let app = build_router(state);
    axum::serve(listener, app).await
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/market/sync", post(sync_market))
        .route("/api/v1/market/latest", get(latest_market))
        .route("/api/v1/bonds", get(list_bonds).post(create_bond))
        .route("/api/v1/bonds/:id", get(get_bond))
        .route("/api/v1/bonds/:id/schedule", get(get_bond_schedule))
        .route("/api/v1/price", post(price_single))
        .route("/api/v1/price/batch", post(price_batch_sync))
        .route("/api/v1/price/batch/async", post(price_batch_async))
        .route("/api/v1/elasticity/simulate", post(simulate_elasticity))
        .route("/api/v1/runs", get(list_runs))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health(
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

async fn sync_market(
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

async fn latest_market(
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

#[derive(Deserialize)]
struct BondQuery {
    currency: Option<String>,
    limit: Option<i64>,
}

async fn list_bonds(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<BondQuery>,
) -> Result<Json<Vec<BondTermSheet>>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let bonds = state
        .db
        .list_bonds(tenant, q.currency.as_deref(), q.limit.unwrap_or(100))
        .await?;
    Ok(Json(bonds))
}

async fn create_bond(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(bond): Json<BondTermSheet>,
) -> Result<(StatusCode, Json<BondTermSheet>), ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let cal = HolidayCalendar::default();
    let _ = generate_schedule(&bond, &cal)?;
    state
        .db
        .upsert_bonds_bulk(tenant, std::slice::from_ref(&bond), "manual")
        .await?;
    Ok((StatusCode::CREATED, Json(bond)))
}

async fn get_bond(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<BondTermSheet>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    Ok(Json(state.db.get_bond(tenant, &id).await?))
}

async fn get_bond_schedule(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Vec<CashFlow>>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let bond = state.db.get_bond(tenant, &id).await?;
    let cal = HolidayCalendar::default();
    Ok(Json(generate_schedule(&bond, &cal)?))
}

#[derive(Deserialize)]
struct SinglePriceReq {
    bond_id: Option<String>,
    bond: Option<BondTermSheet>,
}

async fn price_single(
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
        (None, None) => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "provide either bond or bond_id".into(),
            ))
        }
    };

    let engine = PricingEngine::new(stored.snapshot)?;
    let (results, metrics) = engine.price_batch(std::slice::from_ref(&bond));
    let res = results
        .into_iter()
        .next()
        .unwrap()
        .map_err(ApiError::from)?;

    let _ = state
        .db
        .insert_pricing_run_with_results(
            tenant,
            stored.id,
            "completed",
            &metrics,
            std::slice::from_ref(&res),
        )
        .await?;

    Ok(Json(res))
}

#[derive(Serialize)]
struct BatchPriceResp {
    run_id: Uuid,
    metrics: BatchMetrics,
    results: Vec<PricingResult>,
}

async fn price_batch_sync(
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
    let (raw_results, metrics) = engine.price_batch(&bonds);
    let ok_results: Vec<PricingResult> = raw_results.into_iter().filter_map(|r| r.ok()).collect();

    let run_id = state
        .db
        .insert_pricing_run_with_results(tenant, stored.id, "completed", &metrics, &ok_results)
        .await?;

    Ok(Json(BatchPriceResp {
        run_id,
        metrics,
        results: ok_results,
    }))
}

async fn price_batch_async(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(bonds): Json<Vec<BondTermSheet>>,
) -> Result<(StatusCode, Json<serde_json::Value>), ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let job_id = Uuid::new_v4();
    let msg_id = state
        .cache
        .enqueue_job(&AsyncJob::BatchPrice {
            job_id,
            tenant_id: tenant,
            bonds,
        })
        .await
        .map_err(|e| ApiError(StatusCode::SERVICE_UNAVAILABLE, e.to_string()))?;

    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({
            "job_id": job_id,
            "stream_msg_id": msg_id,
            "status": "queued"
        })),
    ))
}

#[derive(Deserialize)]
struct ElasticitySimReq {
    spec: ElasticitySpec,
    modified_duration: f64,
    base_ytm: f64,
    quantities: Vec<Decimal>,
}

async fn simulate_elasticity(
    Json(req): Json<ElasticitySimReq>,
) -> Result<Json<Vec<ElasticityImpact>>, ApiError> {
    let mut out = Vec::with_capacity(req.quantities.len());
    for q in req.quantities {
        let mut s = req.spec.clone();
        s.order_quantity = q;
        out.push(evaluate_elasticity(&s, req.modified_duration, req.base_ytm)?);
    }
    Ok(Json(out))
}

async fn list_runs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<db::PricingRunSummary>>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    Ok(Json(state.db.list_recent_runs(tenant, 20).await?))
}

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
                    match job {
                        AsyncJob::MarketSync { tenant_id, .. } => {
                            if let Ok(bundle) = fetch_live_treasury_bundle().await {
                                let _ = state
                                    .db
                                    .insert_market_snapshot(
                                        tenant_id,
                                        &bundle.source,
                                        &bundle.snapshot,
                                    )
                                    .await;
                                let _ = state
                                    .db
                                    .upsert_bonds_bulk(tenant_id, &bundle.bonds, &bundle.source)
                                    .await;
                            }
                        }
                        AsyncJob::BatchPrice {
                            job_id,
                            tenant_id,
                            bonds,
                        } => {
                            if let Ok(Some(stored)) =
                                state.db.get_latest_market_snapshot(tenant_id).await
                            {
                                if let Ok(engine) = PricingEngine::new(stored.snapshot) {
                                    let (raw, metrics) = engine.price_batch(&bonds);
                                    let ok: Vec<PricingResult> =
                                        raw.into_iter().filter_map(|r| r.ok()).collect();
                                    let _ = state
                                        .db
                                        .insert_pricing_run_with_results(
                                            tenant_id,
                                            stored.id,
                                            "completed",
                                            &metrics,
                                            &ok,
                                        )
                                        .await;
                                    info!("completed async batch job {job_id} ({} bonds)", ok.len());
                                }
                            }
                        }
                    }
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

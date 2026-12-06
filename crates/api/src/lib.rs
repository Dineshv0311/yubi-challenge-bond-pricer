mod handlers;
mod worker;

use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cache::RedisStore;
use db::Repository;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

pub use worker::run_queue_worker;

#[derive(Clone)]
pub struct AppState {
    pub db: Repository,
    pub cache: RedisStore,
    pub default_tenant: Uuid,
}

pub struct ApiError(pub StatusCode, pub String);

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

pub(crate) fn resolve_tenant(headers: &HeaderMap, default: Uuid) -> Uuid {
    headers
        .get("x-tenant-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or(default)
}

pub async fn serve(listener: tokio::net::TcpListener, state: Arc<AppState>) -> std::io::Result<()> {
    axum::serve(listener, build_router(state)).await
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/v1/health", get(handlers::market::health))
        .route("/api/v1/market/sync", post(handlers::market::sync_market))
        .route("/api/v1/market/latest", get(handlers::market::latest_market))
        .route("/api/v1/bonds", get(handlers::bonds::list_bonds).post(handlers::bonds::create_bond))
        .route("/api/v1/bonds/:id", get(handlers::bonds::get_bond))
        .route("/api/v1/bonds/:id/schedule", get(handlers::bonds::get_bond_schedule))
        .route("/api/v1/price", post(handlers::pricing::price_single))
        .route("/api/v1/price/batch", post(handlers::pricing::price_batch_sync))
        .route("/api/v1/price/batch/async", post(handlers::pricing::price_batch_async))
        .route("/api/v1/elasticity/simulate", post(handlers::analytics::simulate_elasticity))
        .route("/api/v1/runs", get(handlers::analytics::list_runs))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

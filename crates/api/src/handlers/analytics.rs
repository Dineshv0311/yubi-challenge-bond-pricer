use std::sync::Arc;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use pricing_core::elasticity::evaluate_elasticity;
use pricing_core::types::{ElasticityImpact, ElasticitySpec};
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::{resolve_tenant, ApiError, AppState};

#[derive(Deserialize)]
pub struct ElasticitySimReq {
    spec: ElasticitySpec,
    modified_duration: f64,
    base_ytm: f64,
    quantities: Vec<Decimal>,
}

pub async fn simulate_elasticity(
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

pub async fn list_runs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<db::PricingRunSummary>>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    Ok(Json(state.db.list_recent_runs(tenant, 20).await?))
}

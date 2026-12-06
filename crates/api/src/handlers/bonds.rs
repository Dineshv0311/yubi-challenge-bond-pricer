use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use pricing_core::calendar::HolidayCalendar;
use pricing_core::schedule::generate_schedule;
use pricing_core::types::{BondTermSheet, CashFlow};
use serde::Deserialize;

use crate::{resolve_tenant, ApiError, AppState};

#[derive(Deserialize)]
pub struct BondQuery {
    currency: Option<String>,
    limit: Option<i64>,
}

pub async fn list_bonds(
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

pub async fn create_bond(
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

pub async fn get_bond(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<BondTermSheet>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    Ok(Json(state.db.get_bond(tenant, &id).await?))
}

pub async fn get_bond_schedule(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Vec<CashFlow>>, ApiError> {
    let tenant = resolve_tenant(&headers, state.default_tenant);
    let bond = state.db.get_bond(tenant, &id).await?;
    let cal = HolidayCalendar::default();
    Ok(Json(generate_schedule(&bond, &cal)?))
}

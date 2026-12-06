use std::collections::HashMap;

use pricing_core::types::PricingResult;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use crate::{DbError, PricingRunSummary};

pub(crate) async fn fetch_results_by_run(
    tx: &mut Transaction<'_, Postgres>,
    run_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<PricingResult>>, DbError> {
    let mut by_run: HashMap<Uuid, Vec<PricingResult>> = HashMap::new();
    if run_ids.is_empty() {
        return Ok(by_run);
    }

    let rows = sqlx::query(
        r#"
        SELECT run_id, bond_id, settlement_date, clean_price, dirty_price, accrued_interest,
               ytm, ytw, z_spread_bps, macaulay_duration, modified_duration, dv01, convexity, elasticity_json
        FROM pricing_results WHERE run_id = ANY($1) ORDER BY bond_id ASC
        "#,
    )
    .bind(run_ids)
    .fetch_all(&mut **tx)
    .await?;

    for row in rows {
        let run_id: Uuid = row.get("run_id");
        let e_val: Option<serde_json::Value> = row.get("elasticity_json");
        by_run.entry(run_id).or_default().push(PricingResult {
            bond_id: row.get("bond_id"),
            settlement_date: row.get("settlement_date"),
            clean_price: row.get("clean_price"),
            dirty_price: row.get("dirty_price"),
            accrued_interest: row.get("accrued_interest"),
            ytm: row.get("ytm"),
            ytw: row.get("ytw"),
            z_spread_bps: row.get("z_spread_bps"),
            macaulay_duration: row.get("macaulay_duration"),
            modified_duration: row.get("modified_duration"),
            dv01: row.get("dv01"),
            convexity: row.get("convexity"),
            cash_flow_count: 0,
            elasticity_impact: e_val.map(serde_json::from_value).transpose()?,
        });
    }
    Ok(by_run)
}

pub(crate) fn map_run_summary(
    r: sqlx::postgres::PgRow,
    by_run: &mut HashMap<Uuid, Vec<PricingResult>>,
) -> PricingRunSummary {
    let id: Uuid = r.get("id");
    PricingRunSummary {
        id,
        snapshot_id: r.get("snapshot_id"),
        status: r.get("status"),
        total_bonds: r.get("total_bonds"),
        succeeded: r.get("succeeded"),
        failed: r.get("failed"),
        total_elapsed_ms: r.get("total_elapsed_ms"),
        throughput_bonds_per_sec: r.get("throughput_bonds_per_sec"),
        latency_p50_us: r.get("latency_p50_us"),
        latency_p95_us: r.get("latency_p95_us"),
        latency_p99_us: r.get("latency_p99_us"),
        results: by_run.remove(&id).unwrap_or_default(),
    }
}

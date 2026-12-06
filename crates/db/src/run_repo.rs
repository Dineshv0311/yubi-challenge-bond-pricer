use pricing_core::engine::BatchMetrics;
use pricing_core::types::PricingResult;
use sqlx::Row;
use uuid::Uuid;

use crate::result_repo::insert_results_bulk;
use crate::run_query::{fetch_results_by_run, map_run_summary};
use crate::{DbError, PricingRunSummary, Repository};

impl Repository {
    /// Persists a pricing run and all its results in a single bulk UNNEST insert (zero N+1).
    pub async fn insert_pricing_run_with_results(
        &self,
        tenant_id: Uuid,
        snapshot_id: Uuid,
        status: &str,
        metrics: &BatchMetrics,
        results: &[PricingResult],
    ) -> Result<Uuid, DbError> {
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let run_id = Uuid::new_v4();

        sqlx::query(
            r#"
            INSERT INTO pricing_runs (
                id, tenant_id, snapshot_id, status, total_bonds, succeeded, failed,
                total_elapsed_ms, throughput_bonds_per_sec, latency_p50_us, latency_p95_us, latency_p99_us
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            "#,
        )
        .bind(run_id).bind(tenant_id).bind(snapshot_id).bind(status)
        .bind(metrics.total_bonds as i32).bind(metrics.succeeded as i32).bind(metrics.failed as i32)
        .bind(metrics.total_elapsed_ms).bind(metrics.throughput_bonds_per_sec)
        .bind(metrics.latency_p50_us).bind(metrics.latency_p95_us).bind(metrics.latency_p99_us)
        .execute(&mut *tx)
        .await?;

        insert_results_bulk(&mut tx, tenant_id, run_id, results).await?;
        tx.commit().await?;
        Ok(run_id)
    }

    /// Fetches recent pricing runs with their results in 2 batched queries (zero N+1).
    pub async fn list_recent_runs(
        &self,
        tenant_id: Uuid,
        limit: i64,
    ) -> Result<Vec<PricingRunSummary>, DbError> {
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let run_rows = sqlx::query(
            r#"
            SELECT id, snapshot_id, status, total_bonds, succeeded, failed,
                   total_elapsed_ms, throughput_bonds_per_sec, latency_p50_us, latency_p95_us, latency_p99_us
            FROM pricing_runs ORDER BY created_at DESC LIMIT $1
            "#,
        )
        .bind(limit.clamp(1, 50))
        .fetch_all(&mut *tx)
        .await?;

        let run_ids: Vec<Uuid> = run_rows.iter().map(|r| r.get("id")).collect();
        let mut by_run = fetch_results_by_run(&mut tx, &run_ids).await?;
        tx.commit().await?;

        Ok(run_rows
            .into_iter()
            .map(|r| map_run_summary(r, &mut by_run))
            .collect())
    }
}

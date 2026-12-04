use chrono::NaiveDate;
use pricing_core::engine::BatchMetrics;
use pricing_core::types::{BondTermSheet, CurvePoint, MarketSnapshot, PricingResult};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredMarketSnapshot {
    pub id: Uuid,
    pub source: String,
    pub snapshot: MarketSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricingRunSummary {
    pub id: Uuid,
    pub snapshot_id: Uuid,
    pub status: String,
    pub total_bonds: i32,
    pub succeeded: i32,
    pub failed: i32,
    pub total_elapsed_ms: f64,
    pub throughput_bonds_per_sec: f64,
    pub latency_p50_us: f64,
    pub latency_p95_us: f64,
    pub latency_p99_us: f64,
    pub results: Vec<PricingResult>,
}

#[derive(Clone)]
pub struct Repository {
    pool: PgPool,
}

impl Repository {
    pub async fn connect(database_url: &str) -> Result<Self, DbError> {
        let pool = PgPoolOptions::new()
            .max_connections(16)
            .connect(database_url)
            .await?;
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Runs embedded SQLx migrations (tables, partitions, indexes, RLS policies).
    pub async fn migrate(&self) -> Result<(), DbError> {
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        Ok(())
    }

    /// Sets the PostgreSQL RLS tenant context for the lifetime of the transaction.
    async fn begin_tenant_tx(&self, tenant_id: Uuid) -> Result<Transaction<'_, Postgres>, DbError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await?;
        Ok(tx)
    }

    pub async fn health_check(&self) -> Result<(), DbError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    pub async fn insert_market_snapshot(
        &self,
        tenant_id: Uuid,
        source: &str,
        snapshot: &MarketSnapshot,
    ) -> Result<Uuid, DbError> {
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let id = Uuid::new_v4();
        let curve_json = serde_json::to_value(&snapshot.curve_points)?;
        let holidays_json = serde_json::to_value(&snapshot.holidays)?;

        sqlx::query(
            r#"
            INSERT INTO market_snapshots
                (id, tenant_id, source, valuation_date, settlement_days, curve_name, curve_points, holidays)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            "#,
        )
        .bind(id)
        .bind(tenant_id)
        .bind(source)
        .bind(snapshot.valuation_date)
        .bind(snapshot.settlement_days as i32)
        .bind(&snapshot.curve_name)
        .bind(curve_json)
        .bind(holidays_json)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(id)
    }

    pub async fn get_latest_market_snapshot(
        &self,
        tenant_id: Uuid,
    ) -> Result<Option<StoredMarketSnapshot>, DbError> {
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let row = sqlx::query(
            r#"
            SELECT id, source, valuation_date, settlement_days, curve_name, curve_points, holidays
            FROM market_snapshots
            ORDER BY valuation_date DESC, created_at DESC
            LIMIT 1
            "#,
        )
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;

        let Some(row) = row else {
            return Ok(None);
        };

        let id: Uuid = row.get("id");
        let source: String = row.get("source");
        let valuation_date: NaiveDate = row.get("valuation_date");
        let settlement_days: i32 = row.get("settlement_days");
        let curve_name: String = row.get("curve_name");
        let curve_points: Vec<CurvePoint> =
            serde_json::from_value(row.get::<serde_json::Value, _>("curve_points"))?;
        let holidays: Vec<NaiveDate> =
            serde_json::from_value(row.get::<serde_json::Value, _>("holidays"))?;

        Ok(Some(StoredMarketSnapshot {
            id,
            source,
            snapshot: MarketSnapshot {
                valuation_date,
                settlement_days: settlement_days.max(0) as u32,
                curve_name,
                curve_points,
                holidays,
            },
        }))
    }

    /// Bulk upserts bonds in a single UNNEST statement (zero N+1 queries).
    pub async fn upsert_bonds_bulk(
        &self,
        tenant_id: Uuid,
        bonds: &[BondTermSheet],
        source: &str,
    ) -> Result<usize, DbError> {
        if bonds.is_empty() {
            return Ok(0);
        }
        let mut tx = self.begin_tenant_tx(tenant_id).await?;

        let mut ids = Vec::with_capacity(bonds.len());
        let mut currencies = Vec::with_capacity(bonds.len());
        let mut face_values = Vec::with_capacity(bonds.len());
        let mut issue_dates = Vec::with_capacity(bonds.len());
        let mut maturity_dates = Vec::with_capacity(bonds.len());
        let mut frequencies = Vec::with_capacity(bonds.len());
        let mut day_counts = Vec::with_capacity(bonds.len());
        let mut business_days = Vec::with_capacity(bonds.len());
        let mut term_sheets = Vec::with_capacity(bonds.len());

        for b in bonds {
            ids.push(b.id.clone());
            currencies.push(b.currency.clone());
            face_values.push(b.face_value);
            issue_dates.push(b.issue_date);
            maturity_dates.push(b.maturity_date);
            frequencies.push(format!("{:?}", b.frequency));
            day_counts.push(format!("{:?}", b.day_count));
            business_days.push(format!("{:?}", b.business_day));
            term_sheets.push(serde_json::to_value(b)?);
        }

        sqlx::query(
            r#"
            INSERT INTO bonds (
                id, tenant_id, currency, face_value, issue_date, maturity_date,
                frequency, day_count, business_day, term_sheet_json, source
            )
            SELECT
                u.id, $1, u.currency, u.face_value, u.issue_date, u.maturity_date,
                u.frequency, u.day_count, u.business_day, u.term_sheet_json, $2
            FROM UNNEST(
                $3::text[], $4::text[], $5::numeric[], $6::date[], $7::date[],
                $8::text[], $9::text[], $10::text[], $11::jsonb[]
            ) AS u(id, currency, face_value, issue_date, maturity_date, frequency, day_count, business_day, term_sheet_json)
            ON CONFLICT (tenant_id, id) DO UPDATE SET
                currency = EXCLUDED.currency,
                face_value = EXCLUDED.face_value,
                issue_date = EXCLUDED.issue_date,
                maturity_date = EXCLUDED.maturity_date,
                frequency = EXCLUDED.frequency,
                day_count = EXCLUDED.day_count,
                business_day = EXCLUDED.business_day,
                term_sheet_json = EXCLUDED.term_sheet_json,
                source = EXCLUDED.source,
                updated_at = now()
            "#,
        )
        .bind(tenant_id)
        .bind(source)
        .bind(&ids)
        .bind(&currencies)
        .bind(&face_values)
        .bind(&issue_dates)
        .bind(&maturity_dates)
        .bind(&frequencies)
        .bind(&day_counts)
        .bind(&business_days)
        .bind(&term_sheets)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(bonds.len())
    }

    pub async fn list_bonds(
        &self,
        tenant_id: Uuid,
        currency: Option<&str>,
        limit: i64,
    ) -> Result<Vec<BondTermSheet>, DbError> {
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let rows = sqlx::query(
            r#"
            SELECT term_sheet_json
            FROM bonds
            WHERE ($1::text IS NULL OR currency = $1)
            ORDER BY maturity_date ASC, id ASC
            LIMIT $2
            "#,
        )
        .bind(currency)
        .bind(limit.clamp(1, 500))
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let val: serde_json::Value = row.get("term_sheet_json");
            out.push(serde_json::from_value(val)?);
        }
        Ok(out)
    }

    pub async fn get_bond(&self, tenant_id: Uuid, id: &str) -> Result<BondTermSheet, DbError> {
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let row = sqlx::query("SELECT term_sheet_json FROM bonds WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        tx.commit().await?;

        let row = row.ok_or_else(|| DbError::NotFound(format!("bond {id}")))?;
        let val: serde_json::Value = row.get("term_sheet_json");
        Ok(serde_json::from_value(val)?)
    }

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
        .bind(run_id)
        .bind(tenant_id)
        .bind(snapshot_id)
        .bind(status)
        .bind(metrics.total_bonds as i32)
        .bind(metrics.succeeded as i32)
        .bind(metrics.failed as i32)
        .bind(metrics.total_elapsed_ms)
        .bind(metrics.throughput_bonds_per_sec)
        .bind(metrics.latency_p50_us)
        .bind(metrics.latency_p95_us)
        .bind(metrics.latency_p99_us)
        .execute(&mut *tx)
        .await?;

        if !results.is_empty() {
            let mut bond_ids = Vec::with_capacity(results.len());
            let mut settlement_dates = Vec::with_capacity(results.len());
            let mut clean_prices: Vec<Decimal> = Vec::with_capacity(results.len());
            let mut dirty_prices: Vec<Decimal> = Vec::with_capacity(results.len());
            let mut accrued: Vec<Decimal> = Vec::with_capacity(results.len());
            let mut ytms = Vec::with_capacity(results.len());
            let mut ytws = Vec::with_capacity(results.len());
            let mut z_spreads = Vec::with_capacity(results.len());
            let mut mac_durs = Vec::with_capacity(results.len());
            let mut mod_durs = Vec::with_capacity(results.len());
            let mut dv01s = Vec::with_capacity(results.len());
            let mut convexities = Vec::with_capacity(results.len());
            let mut elasticities: Vec<Option<serde_json::Value>> =
                Vec::with_capacity(results.len());

            for r in results {
                bond_ids.push(r.bond_id.clone());
                settlement_dates.push(r.settlement_date);
                clean_prices.push(r.clean_price);
                dirty_prices.push(r.dirty_price);
                accrued.push(r.accrued_interest);
                ytms.push(r.ytm);
                ytws.push(r.ytw);
                z_spreads.push(r.z_spread_bps);
                mac_durs.push(r.macaulay_duration);
                mod_durs.push(r.modified_duration);
                dv01s.push(r.dv01);
                convexities.push(r.convexity);
                elasticities.push(
                    r.elasticity_impact
                        .as_ref()
                        .map(serde_json::to_value)
                        .transpose()?,
                );
            }

            sqlx::query(
                r#"
                INSERT INTO pricing_results (
                    tenant_id, run_id, bond_id, settlement_date, clean_price, dirty_price,
                    accrued_interest, ytm, ytw, z_spread_bps, macaulay_duration,
                    modified_duration, dv01, convexity, elasticity_json
                )
                SELECT
                    $1, $2, u.bond_id, u.settlement_date, u.clean_price, u.dirty_price,
                    u.accrued_interest, u.ytm, u.ytw, u.z_spread_bps, u.macaulay_duration,
                    u.modified_duration, u.dv01, u.convexity, u.elasticity_json
                FROM UNNEST(
                    $3::text[], $4::date[], $5::numeric[], $6::numeric[], $7::numeric[],
                    $8::float8[], $9::float8[], $10::float8[], $11::float8[],
                    $12::float8[], $13::float8[], $14::float8[], $15::jsonb[]
                ) AS u(
                    bond_id, settlement_date, clean_price, dirty_price, accrued_interest,
                    ytm, ytw, z_spread_bps, macaulay_duration, modified_duration,
                    dv01, convexity, elasticity_json
                )
                "#,
            )
            .bind(tenant_id)
            .bind(run_id)
            .bind(&bond_ids)
            .bind(&settlement_dates)
            .bind(&clean_prices)
            .bind(&dirty_prices)
            .bind(&accrued)
            .bind(&ytms)
            .bind(&ytws)
            .bind(&z_spreads)
            .bind(&mac_durs)
            .bind(&mod_durs)
            .bind(&dv01s)
            .bind(&convexities)
            .bind(&elasticities)
            .execute(&mut *tx)
            .await?;
        }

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
                   total_elapsed_ms, throughput_bonds_per_sec,
                   latency_p50_us, latency_p95_us, latency_p99_us
            FROM pricing_runs
            ORDER BY created_at DESC
            LIMIT $1
            "#,
        )
        .bind(limit.clamp(1, 50))
        .fetch_all(&mut *tx)
        .await?;

        let run_ids: Vec<Uuid> = run_rows.iter().map(|r| r.get("id")).collect();
        let result_rows = if run_ids.is_empty() {
            Vec::new()
        } else {
            sqlx::query(
                r#"
                SELECT run_id, bond_id, settlement_date, clean_price, dirty_price,
                       accrued_interest, ytm, ytw, z_spread_bps, macaulay_duration,
                       modified_duration, dv01, convexity, elasticity_json
                FROM pricing_results
                WHERE run_id = ANY($1)
                ORDER BY bond_id ASC
                "#,
            )
            .bind(&run_ids)
            .fetch_all(&mut *tx)
            .await?
        };
        tx.commit().await?;

        let mut by_run: std::collections::HashMap<Uuid, Vec<PricingResult>> =
            std::collections::HashMap::new();
        for row in result_rows {
            let run_id: Uuid = row.get("run_id");
            let elasticity_val: Option<serde_json::Value> = row.get("elasticity_json");
            let elasticity_impact = elasticity_val
                .map(serde_json::from_value)
                .transpose()?;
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
                elasticity_impact,
            });
        }

        let summaries = run_rows
            .into_iter()
            .map(|r| {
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
            })
            .collect();

        Ok(summaries)
    }
}

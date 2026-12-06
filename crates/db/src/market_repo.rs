use chrono::NaiveDate;
use pricing_core::types::{CurvePoint, MarketSnapshot};
use sqlx::Row;
use uuid::Uuid;

use crate::{DbError, Repository, StoredMarketSnapshot};

impl Repository {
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
}

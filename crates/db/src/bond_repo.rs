use pricing_core::types::BondTermSheet;
use sqlx::Row;
use uuid::Uuid;

use crate::{DbError, Repository};

impl Repository {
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
        let (mut ids, mut currencies, mut face_values) = (Vec::new(), Vec::new(), Vec::new());
        let (mut issue_dates, mut maturity_dates) = (Vec::new(), Vec::new());
        let (mut freqs, mut dcs, mut bds, mut jsons) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());

        for b in bonds {
            ids.push(b.id.clone());
            currencies.push(b.currency.clone());
            face_values.push(b.face_value);
            issue_dates.push(b.issue_date);
            maturity_dates.push(b.maturity_date);
            freqs.push(format!("{:?}", b.frequency));
            dcs.push(format!("{:?}", b.day_count));
            bds.push(format!("{:?}", b.business_day));
            jsons.push(serde_json::to_value(b)?);
        }

        sqlx::query(
            r#"
            INSERT INTO bonds (id, tenant_id, currency, face_value, issue_date, maturity_date, frequency, day_count, business_day, term_sheet_json, source)
            SELECT u.id, $1, u.currency, u.face_value, u.issue_date, u.maturity_date, u.frequency, u.day_count, u.business_day, u.term_sheet_json, $2
            FROM UNNEST($3::text[], $4::text[], $5::numeric[], $6::date[], $7::date[], $8::text[], $9::text[], $10::text[], $11::jsonb[])
                AS u(id, currency, face_value, issue_date, maturity_date, frequency, day_count, business_day, term_sheet_json)
            ON CONFLICT (tenant_id, id) DO UPDATE SET
                currency = EXCLUDED.currency, face_value = EXCLUDED.face_value, issue_date = EXCLUDED.issue_date,
                maturity_date = EXCLUDED.maturity_date, frequency = EXCLUDED.frequency, day_count = EXCLUDED.day_count,
                business_day = EXCLUDED.business_day, term_sheet_json = EXCLUDED.term_sheet_json, source = EXCLUDED.source, updated_at = now()
            "#,
        )
        .bind(tenant_id).bind(source).bind(&ids).bind(&currencies).bind(&face_values)
        .bind(&issue_dates).bind(&maturity_dates).bind(&freqs).bind(&dcs).bind(&bds).bind(&jsons)
        .execute(&mut *tx).await?;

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
            "SELECT term_sheet_json FROM bonds WHERE ($1::text IS NULL OR currency = $1) ORDER BY maturity_date ASC, id ASC LIMIT $2",
        )
        .bind(currency)
        .bind(limit.clamp(1, 500))
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        rows.into_iter()
            .map(|r| Ok(serde_json::from_value(r.get::<serde_json::Value, _>("term_sheet_json"))?))
            .collect()
    }

    pub async fn get_bond(&self, tenant_id: Uuid, id: &str) -> Result<BondTermSheet, DbError> {
        let mut tx = self.begin_tenant_tx(tenant_id).await?;
        let row = sqlx::query("SELECT term_sheet_json FROM bonds WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        tx.commit().await?;

        let row = row.ok_or_else(|| DbError::NotFound(format!("bond {id}")))?;
        Ok(serde_json::from_value(row.get::<serde_json::Value, _>("term_sheet_json"))?)
    }
}

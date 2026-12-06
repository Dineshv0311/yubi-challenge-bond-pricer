use pricing_core::types::PricingResult;
use rust_decimal::Decimal;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::DbError;

pub(crate) async fn insert_results_bulk(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    run_id: Uuid,
    results: &[PricingResult],
) -> Result<(), DbError> {
    if results.is_empty() {
        return Ok(());
    }
    let n = results.len();
    let (mut bond_ids, mut settlement_dates) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut clean, mut dirty, mut accrued): (Vec<Decimal>, Vec<Decimal>, Vec<Decimal>) =
        (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut ytms, mut ytws, mut z_spds) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut mac_durs, mut mod_durs, mut dv01s, mut convs) =
        (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    let mut elasticities: Vec<Option<serde_json::Value>> = Vec::with_capacity(n);

    for r in results {
        bond_ids.push(r.bond_id.clone());
        settlement_dates.push(r.settlement_date);
        clean.push(r.clean_price);
        dirty.push(r.dirty_price);
        accrued.push(r.accrued_interest);
        ytms.push(r.ytm);
        ytws.push(r.ytw);
        z_spds.push(r.z_spread_bps);
        mac_durs.push(r.macaulay_duration);
        mod_durs.push(r.modified_duration);
        dv01s.push(r.dv01);
        convs.push(r.convexity);
        elasticities.push(r.elasticity_impact.as_ref().map(serde_json::to_value).transpose()?);
    }

    sqlx::query(
        r#"
        INSERT INTO pricing_results (
            tenant_id, run_id, bond_id, settlement_date, clean_price, dirty_price,
            accrued_interest, ytm, ytw, z_spread_bps, macaulay_duration,
            modified_duration, dv01, convexity, elasticity_json
        )
        SELECT $1, $2, u.bond_id, u.settlement_date, u.clean_price, u.dirty_price,
               u.accrued_interest, u.ytm, u.ytw, u.z_spread_bps, u.macaulay_duration,
               u.modified_duration, u.dv01, u.convexity, u.elasticity_json
        FROM UNNEST(
            $3::text[], $4::date[], $5::numeric[], $6::numeric[], $7::numeric[],
            $8::float8[], $9::float8[], $10::float8[], $11::float8[],
            $12::float8[], $13::float8[], $14::float8[], $15::jsonb[]
        ) AS u(
            bond_id, settlement_date, clean_price, dirty_price, accrued_interest,
            ytm, ytw, z_spread_bps, macaulay_duration, modified_duration, dv01, convexity, elasticity_json
        )
        "#,
    )
    .bind(tenant_id).bind(run_id).bind(&bond_ids).bind(&settlement_dates)
    .bind(&clean).bind(&dirty).bind(&accrued).bind(&ytms).bind(&ytws).bind(&z_spds)
    .bind(&mac_durs).bind(&mod_durs).bind(&dv01s).bind(&convs).bind(&elasticities)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

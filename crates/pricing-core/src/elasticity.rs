use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::error::PricingError;
use crate::types::{ElasticityImpact, ElasticitySpec};

/// Evaluates price elasticity of demand and institutional block-clearing price.
///
/// Uses a constant-elasticity demand curve:
///   Q(P) = Q0 * (P / P0)^ε
/// Inverting for the clearing price P* at order quantity Q*:
///   P* = P0 * (Q* / Q0)^(1 / ε)
/// Combined with a linear market-depth concession for excess demand above Q0:
///   impact_bps = (P* - P0) / P0 * 10_000 - liquidity_impact_bps * max(0, (Q* - Q0) / Q0)
pub fn evaluate_elasticity(
    spec: &ElasticitySpec,
    modified_duration: f64,
    base_ytm: f64,
) -> Result<ElasticityImpact, PricingError> {
    if spec.base_price <= dec!(0) || spec.base_demand <= dec!(0) {
        return Err(PricingError::InvalidElasticityParams(
            "base_price and base_demand must be positive".into(),
        ));
    }
    if spec.order_quantity < dec!(0) {
        return Err(PricingError::InvalidElasticityParams(
            "order_quantity must be non-negative".into(),
        ));
    }
    if !spec.price_elasticity.is_finite() || spec.price_elasticity >= -1e-9 {
        return Err(PricingError::InvalidElasticityParams(
            "price_elasticity must be strictly negative (downward-sloping demand)".into(),
        ));
    }

    let p0 = spec.base_price.to_f64().unwrap_or(100.0);
    let q0 = spec.base_demand.to_f64().unwrap_or(1.0);
    let q_order = spec.order_quantity.to_f64().unwrap_or(0.0);

    // Yield semi-elasticity: (%ΔQ / Δy) = ε_p * (%ΔP / Δy) ≈ -ε_p * D_mod
    let yield_semi_elasticity = -spec.price_elasticity * modified_duration;

    if q_order == 0.0 {
        return Ok(ElasticityImpact {
            price_elasticity: spec.price_elasticity,
            yield_semi_elasticity,
            clearing_price: spec.base_price,
            price_impact_bps: 0.0,
            clearing_yield: base_ytm,
            clearing_proceeds: dec!(0),
        });
    }

    let ratio = (q_order / q0).max(1e-6);
    let iso_elastic_price = p0 * ratio.powf(1.0 / spec.price_elasticity);

    // Additional microstructure liquidity concession when block exceeds baseline depth.
    let excess_ratio = ((q_order - q0) / q0).max(0.0);
    let liquidity_concession = p0 * (spec.liquidity_impact_bps * excess_ratio / 10_000.0);

    let clearing_p_f64 = (iso_elastic_price - liquidity_concession).max(0.01);
    let price_impact_bps = ((clearing_p_f64 - p0) / p0) * 10_000.0;

    // First-order yield adjustment from price change: Δy ≈ - (ΔP / P0) / D_mod
    let delta_y = if modified_duration.abs() > 1e-9 {
        -((clearing_p_f64 - p0) / p0) / modified_duration
    } else {
        0.0
    };
    let clearing_yield = base_ytm + delta_y;

    let clearing_price = Decimal::from_f64_retain(clearing_p_f64)
        .unwrap_or(spec.base_price)
        .round_dp(6);
    let clearing_proceeds = (spec.order_quantity * clearing_price / dec!(100)).round_dp(4);

    Ok(ElasticityImpact {
        price_elasticity: spec.price_elasticity,
        yield_semi_elasticity,
        clearing_price,
        price_impact_bps,
        clearing_yield,
        clearing_proceeds,
    })
}

use pricing_core::elasticity::evaluate_elasticity;
use pricing_core::error::PricingError;
use pricing_core::types::ElasticitySpec;
use rust_decimal_macros::dec;

#[test]
fn invariant_elasticity_downward_sloping_and_zero_order() {
    let zero_order = ElasticitySpec {
        base_price: dec!(100.0),
        base_demand: dec!(1000000),
        price_elasticity: -2.5,
        order_quantity: dec!(0),
        liquidity_impact_bps: 10.0,
    };
    let zero_res = evaluate_elasticity(&zero_order, 4.5, 0.07).unwrap();
    assert_eq!(zero_res.clearing_price, dec!(100.0));
    assert_eq!(zero_res.price_impact_bps, 0.0);

    let large_order = ElasticitySpec {
        order_quantity: dec!(2000000),
        ..zero_order.clone()
    };
    let large_res = evaluate_elasticity(&large_order, 4.5, 0.07).unwrap();
    assert!(large_res.clearing_price < zero_order.base_price);
    assert!(large_res.clearing_yield > 0.07);

    let invalid = ElasticitySpec {
        price_elasticity: 1.5,
        ..zero_order
    };
    assert!(matches!(
        evaluate_elasticity(&invalid, 4.5, 0.07),
        Err(PricingError::InvalidElasticityParams(_))
    ));
}

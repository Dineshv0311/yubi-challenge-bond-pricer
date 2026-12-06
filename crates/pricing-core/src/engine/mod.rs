mod stats;

use std::time::Instant;

use rayon::prelude::*;

use crate::calendar::HolidayCalendar;
use crate::curve::ZeroCurve;
use crate::error::PricingError;
use crate::pricer::price_bond;
use crate::types::{BondTermSheet, MarketSnapshot, PricingResult};

pub use stats::BatchMetrics;

/// High-throughput deterministic batch pricing engine.
pub struct PricingEngine {
    market: MarketSnapshot,
    curve: ZeroCurve,
    calendar: HolidayCalendar,
}

impl PricingEngine {
    pub fn new(market: MarketSnapshot) -> Result<Self, PricingError> {
        let curve = ZeroCurve::new(market.curve_points.clone())?;
        let calendar = HolidayCalendar::new(market.holidays.iter().copied());
        Ok(Self {
            market,
            curve,
            calendar,
        })
    }

    pub fn price_one(&self, bond: &BondTermSheet) -> Result<PricingResult, PricingError> {
        price_bond(bond, &self.market, &self.curve, &self.calendar)
    }

    pub fn price_batch(
        &self,
        bonds: &[BondTermSheet],
    ) -> (Vec<Result<PricingResult, PricingError>>, BatchMetrics) {
        let batch_start = Instant::now();

        let outputs: Vec<(Result<PricingResult, PricingError>, f64)> = bonds
            .par_iter()
            .map(|bond| {
                let t0 = Instant::now();
                let res = price_bond(bond, &self.market, &self.curve, &self.calendar);
                (res, t0.elapsed().as_secs_f64() * 1_000_000.0)
            })
            .collect();

        let elapsed_s = batch_start.elapsed().as_secs_f64().max(1e-9);
        stats::aggregate_batch(outputs, elapsed_s)
    }

    pub fn price_batch_sequential(
        &self,
        bonds: &[BondTermSheet],
    ) -> Vec<Result<PricingResult, PricingError>> {
        bonds.iter().map(|b| self.price_one(b)).collect()
    }
}

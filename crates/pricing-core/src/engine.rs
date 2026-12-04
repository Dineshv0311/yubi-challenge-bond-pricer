use std::time::Instant;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::calendar::HolidayCalendar;
use crate::curve::ZeroCurve;
use crate::error::PricingError;
use crate::pricer::price_bond;
use crate::types::{BondTermSheet, MarketSnapshot, PricingResult};

/// Summary statistics for a batch pricing run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchMetrics {
    pub total_bonds: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub total_elapsed_ms: f64,
    pub throughput_bonds_per_sec: f64,
    pub latency_p50_us: f64,
    pub latency_p95_us: f64,
    pub latency_p99_us: f64,
}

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

    /// Prices a single bond.
    pub fn price_one(&self, bond: &BondTermSheet) -> Result<PricingResult, PricingError> {
        price_bond(bond, &self.market, &self.curve, &self.calendar)
    }

    /// Prices a batch of bonds in parallel using Rayon while preserving input order
    /// and deterministic outputs.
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
                let elapsed_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
                (res, elapsed_us)
            })
            .collect();

        let total_elapsed_s = batch_start.elapsed().as_secs_f64().max(1e-9);
        let mut results = Vec::with_capacity(outputs.len());
        let mut latencies_us = Vec::with_capacity(outputs.len());
        let mut succeeded = 0usize;
        let mut failed = 0usize;

        for (res, us) in outputs {
            if res.is_ok() {
                succeeded += 1;
            } else {
                failed += 1;
            }
            results.push(res);
            latencies_us.push(us);
        }

        latencies_us.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let metrics = BatchMetrics {
            total_bonds: bonds.len(),
            succeeded,
            failed,
            total_elapsed_ms: total_elapsed_s * 1_000.0,
            throughput_bonds_per_sec: bonds.len() as f64 / total_elapsed_s,
            latency_p50_us: percentile(&latencies_us, 0.50),
            latency_p95_us: percentile(&latencies_us, 0.95),
            latency_p99_us: percentile(&latencies_us, 0.99),
        };

        (results, metrics)
    }

    /// Sequential reference execution for determinism verification.
    pub fn price_batch_sequential(
        &self,
        bonds: &[BondTermSheet],
    ) -> Vec<Result<PricingResult, PricingError>> {
        bonds.iter().map(|b| self.price_one(b)).collect()
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

use serde::{Deserialize, Serialize};

use crate::error::PricingError;
use crate::types::PricingResult;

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

pub fn aggregate_batch(
    outputs: Vec<(Result<PricingResult, PricingError>, f64)>,
    elapsed_s: f64,
) -> (Vec<Result<PricingResult, PricingError>>, BatchMetrics) {
    let total = outputs.len();
    let mut results = Vec::with_capacity(total);
    let mut latencies = Vec::with_capacity(total);
    let (mut succeeded, mut failed) = (0usize, 0usize);

    for (res, us) in outputs {
        if res.is_ok() {
            succeeded += 1;
        } else {
            failed += 1;
        }
        results.push(res);
        latencies.push(us);
    }

    latencies.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let metrics = BatchMetrics {
        total_bonds: total,
        succeeded,
        failed,
        total_elapsed_ms: elapsed_s * 1_000.0,
        throughput_bonds_per_sec: total as f64 / elapsed_s,
        latency_p50_us: percentile(&latencies, 0.50),
        latency_p95_us: percentile(&latencies, 0.95),
        latency_p99_us: percentile(&latencies, 0.99),
    };

    (results, metrics)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

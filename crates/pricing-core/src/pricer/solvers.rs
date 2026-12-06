use crate::curve::ZeroCurve;
use crate::error::PricingError;

const SOLVER_TOL: f64 = 1e-12;
const MAX_ITER: usize = 100;

#[inline]
pub fn pv_from_yield(amounts: &[f64], times: &[f64], y: f64, freq: f64) -> f64 {
    let base = 1.0 + y / freq;
    if base <= 0.0 {
        return f64::INFINITY;
    }
    amounts
        .iter()
        .zip(times.iter())
        .map(|(&amt, &t)| amt * base.powf(-freq * t))
        .sum()
}

#[inline]
fn dpv_dy(amounts: &[f64], times: &[f64], y: f64, freq: f64) -> f64 {
    let base = 1.0 + y / freq;
    amounts
        .iter()
        .zip(times.iter())
        .map(|(&amt, &t)| -t * amt * base.powf(-freq * t - 1.0))
        .sum()
}

#[inline]
pub fn pv_from_curve(amounts: &[f64], times: &[f64], curve: &ZeroCurve, spread: f64) -> f64 {
    amounts
        .iter()
        .zip(times.iter())
        .map(|(&amt, &t)| amt * curve.discount_factor(t, spread))
        .sum()
}

pub fn solve_ytm(
    amounts: &[f64],
    times: &[f64],
    freq: f64,
    target_dirty_price: f64,
) -> Result<f64, PricingError> {
    if target_dirty_price <= 0.0 {
        return Err(PricingError::SolverConvergenceFailed(
            "target dirty price must be positive".into(),
        ));
    }
    let mut lo = -freq + 1e-4;
    let mut hi = 2.0;
    while pv_from_yield(amounts, times, hi, freq) > target_dirty_price && hi < 50.0 {
        hi *= 2.0;
    }

    let mut y = 0.06;
    for _ in 0..MAX_ITER {
        let f = pv_from_yield(amounts, times, y, freq) - target_dirty_price;
        if f.abs() < SOLVER_TOL || (hi - lo).abs() < SOLVER_TOL {
            return Ok(y);
        }
        if f > 0.0 { lo = lo.max(y); } else { hi = hi.min(y); }
        let df = dpv_dy(amounts, times, y, freq);
        let next = if df.abs() > 1e-14 { y - f / df } else { 0.5 * (lo + hi) };
        y = if next > lo && next < hi { next } else { 0.5 * (lo + hi) };
    }
    Err(PricingError::SolverConvergenceFailed("YTM solver did not converge".into()))
}

pub fn solve_z_spread(
    amounts: &[f64],
    times: &[f64],
    curve: &ZeroCurve,
    target_dirty_price: f64,
) -> Result<f64, PricingError> {
    let (mut lo, mut hi, mut s) = (-0.50_f64, 1.50_f64, 0.0_f64);
    for _ in 0..MAX_ITER {
        let f = pv_from_curve(amounts, times, curve, s) - target_dirty_price;
        if f.abs() < SOLVER_TOL || (hi - lo).abs() < SOLVER_TOL {
            return Ok(s);
        }
        if f > 0.0 { lo = lo.max(s); } else { hi = hi.min(s); }
        let df: f64 = amounts
            .iter()
            .zip(times.iter())
            .map(|(&amt, &t)| -t * amt * curve.discount_factor(t, s))
            .sum();
        let next = if df.abs() > 1e-14 { s - f / df } else { 0.5 * (lo + hi) };
        s = if next > lo && next < hi { next } else { 0.5 * (lo + hi) };
    }
    Err(PricingError::SolverConvergenceFailed("Z-spread solver did not converge".into()))
}

use crate::error::PricingError;
use crate::types::CurvePoint;

/// Deterministic zero-rate yield curve with piecewise log-linear discount-factor
/// interpolation and flat zero-rate extrapolation.
#[derive(Debug, Clone)]
pub struct ZeroCurve {
    points: Vec<CurvePoint>,
}

impl ZeroCurve {
    /// Constructs a validated, sorted `ZeroCurve` from market points.
    pub fn new(mut points: Vec<CurvePoint>) -> Result<Self, PricingError> {
        if points.is_empty() {
            return Err(PricingError::EmptyMarketCurve);
        }
        for p in &points {
            if !p.tenor_years.is_finite() || p.tenor_years <= 0.0 || !p.zero_rate.is_finite() {
                return Err(PricingError::InvalidMarketQuote(format!(
                    "invalid curve point: tenor={}, rate={}",
                    p.tenor_years, p.zero_rate
                )));
            }
        }
        points.sort_by(|a, b| {
            a.tenor_years
                .partial_cmp(&b.tenor_years)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        // Reject duplicate tenors
        for w in points.windows(2) {
            if (w[1].tenor_years - w[0].tenor_years).abs() < 1e-12 {
                return Err(PricingError::InvalidMarketQuote(format!(
                    "duplicate tenor {} in curve",
                    w[0].tenor_years
                )));
            }
        }
        Ok(Self { points })
    }

    /// Returns the continuously compounded zero rate at `t` years.
    #[inline]
    pub fn zero_rate(&self, t: f64) -> f64 {
        if t <= 0.0 {
            return self.points[0].zero_rate;
        }
        if t <= self.points[0].tenor_years {
            return self.points[0].zero_rate;
        }
        let last = self.points.last().unwrap();
        if t >= last.tenor_years {
            return last.zero_rate;
        }

        // Binary search for bracketing tenors.
        let idx = self
            .points
            .partition_point(|p| p.tenor_years < t)
            .saturating_sub(1);
        let p0 = &self.points[idx];
        let p1 = &self.points[idx + 1];

        // Log-linear interpolation on discount factors <=> linear interpolation on r(t) * t.
        let rt0 = p0.zero_rate * p0.tenor_years;
        let rt1 = p1.zero_rate * p1.tenor_years;
        let w = (t - p0.tenor_years) / (p1.tenor_years - p0.tenor_years);
        let rt = rt0 + w * (rt1 - rt0);
        rt / t
    }

    /// Returns the discount factor `exp(-(r(t) + spread) * t)` at `t` years.
    #[inline]
    pub fn discount_factor(&self, t: f64, spread: f64) -> f64 {
        if t <= 0.0 {
            return 1.0;
        }
        let r = self.zero_rate(t) + spread;
        (-r * t).exp()
    }
}

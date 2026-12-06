use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::error::PricingError;
use crate::types::{AmortizationSpec, BondTermSheet, CouponSpec};

pub fn compute_principal_schedule(
    bond: &BondTermSheet,
    period_dates: &[NaiveDate],
) -> Result<Vec<Decimal>, PricingError> {
    let n = period_dates.len() - 1;
    let mut principals = vec![dec!(0); n];

    match &bond.amortization {
        AmortizationSpec::Bullet => {
            principals[n - 1] = bond.face_value;
        }
        AmortizationSpec::Linear { installments } => {
            let count = (*installments as usize).clamp(1, n);
            let per_installment = (bond.face_value / Decimal::from(count as u64)).round_dp(8);
            let start_idx = n - count;
            let mut allocated = dec!(0);
            for slot in principals.iter_mut().take(n - 1).skip(start_idx) {
                *slot = per_installment;
                allocated += per_installment;
            }
            principals[n - 1] = (bond.face_value - allocated).max(dec!(0));
        }
        AmortizationSpec::Custom { schedule } => {
            let total_frac: Decimal = schedule.iter().map(|t| t.fraction).sum();
            if (total_frac - dec!(1)).abs() > dec!(0.0001) {
                return Err(PricingError::InvalidTermSheet(format!(
                    "custom amortization fractions must sum to 1.0, got {total_frac}"
                )));
            }
            let mut allocated = dec!(0);
            for tranche in schedule {
                if let Some(idx) = period_dates[1..].iter().position(|&d| d >= tranche.date) {
                    let amt = (bond.face_value * tranche.fraction).round_dp(8);
                    principals[idx] += amt;
                    allocated += amt;
                }
            }
            let residual = bond.face_value - allocated;
            if residual.abs() > dec!(0) {
                principals[n - 1] = (principals[n - 1] + residual).max(dec!(0));
            }
        }
    }

    Ok(principals)
}

/// Resolves the annualized coupon rate for a period starting at `accrual_start`.
pub fn resolve_coupon_rate(
    spec: &CouponSpec,
    accrual_start: NaiveDate,
) -> Result<Decimal, PricingError> {
    match spec {
        CouponSpec::Fixed { rate } => Ok(*rate),
        CouponSpec::Zero => Ok(dec!(0)),
        CouponSpec::Floating {
            spread,
            reference_rate,
            floor,
            cap,
        } => {
            let mut r = *reference_rate + *spread;
            if let Some(f) = floor {
                r = r.max(*f);
            }
            if let Some(c) = cap {
                r = r.min(*c);
            }
            Ok(r)
        }
        CouponSpec::StepUp { steps } => {
            if steps.is_empty() {
                return Err(PricingError::InvalidTermSheet(
                    "StepUp coupon requires at least one step".into(),
                ));
            }
            let mut active = steps[0].rate;
            for step in steps {
                if step.effective_date <= accrual_start {
                    active = step.rate;
                } else {
                    break;
                }
            }
            Ok(active)
        }
    }
}

use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::calendar::{add_months_clamped, HolidayCalendar};
use crate::daycount::year_fraction;
use crate::error::PricingError;
use crate::types::{AmortizationSpec, BondTermSheet, CashFlow, CouponSpec, Frequency};

/// Generates the full deterministic cash-flow schedule for a bond term sheet.
pub fn generate_schedule(
    bond: &BondTermSheet,
    calendar: &HolidayCalendar,
) -> Result<Vec<CashFlow>, PricingError> {
    if bond.face_value <= dec!(0) {
        return Err(PricingError::InvalidTermSheet(
            "face_value must be positive".into(),
        ));
    }
    if bond.issue_date >= bond.maturity_date {
        return Err(PricingError::InvalidDateRange {
            start: bond.issue_date.to_string(),
            end: bond.maturity_date.to_string(),
        });
    }

    if bond.frequency == Frequency::Zero || matches!(bond.coupon, CouponSpec::Zero) {
        return generate_zero_coupon_schedule(bond, calendar);
    }

    let period_dates = build_unadjusted_periods(bond)?;
    let num_periods = period_dates.len().saturating_sub(1);
    if num_periods == 0 {
        return Err(PricingError::InvalidTermSheet(
            "schedule produced zero coupon periods".into(),
        ));
    }

    let principal_payments = compute_principal_schedule(bond, &period_dates)?;

    let mut flows = Vec::with_capacity(num_periods);
    let mut remaining_notional = bond.face_value;

    for i in 0..num_periods {
        let accrual_start = period_dates[i];
        let accrual_end = period_dates[i + 1];
        let payment_date = calendar.adjust(accrual_end, bond.business_day);

        let yf = year_fraction(
            accrual_start,
            accrual_end,
            bond.day_count,
            Some(accrual_start),
            Some(accrual_end),
            bond.frequency,
        )?;

        let coupon_rate = resolve_coupon_rate(&bond.coupon, accrual_start)?;
        let yf_dec = Decimal::from_f64_retain(yf).ok_or_else(|| {
            PricingError::InvalidTermSheet("year fraction overflowed Decimal".into())
        })?;

        let coupon_amount = (remaining_notional * coupon_rate * yf_dec).round_dp(8);
        let principal_amount = principal_payments[i].min(remaining_notional).round_dp(8);
        let total_amount = (coupon_amount + principal_amount).round_dp(8);

        flows.push(CashFlow {
            accrual_start,
            accrual_end,
            payment_date,
            coupon_rate,
            coupon_amount,
            principal_amount,
            total_amount,
            remaining_notional,
            year_fraction: yf,
        });

        remaining_notional = (remaining_notional - principal_amount).max(dec!(0));
    }

    Ok(flows)
}

fn generate_zero_coupon_schedule(
    bond: &BondTermSheet,
    calendar: &HolidayCalendar,
) -> Result<Vec<CashFlow>, PricingError> {
    let payment_date = calendar.adjust(bond.maturity_date, bond.business_day);
    let yf = year_fraction(
        bond.issue_date,
        bond.maturity_date,
        bond.day_count,
        Some(bond.issue_date),
        Some(bond.maturity_date),
        Frequency::Annual,
    )?;

    Ok(vec![CashFlow {
        accrual_start: bond.issue_date,
        accrual_end: bond.maturity_date,
        payment_date,
        coupon_rate: dec!(0),
        coupon_amount: dec!(0),
        principal_amount: bond.face_value,
        total_amount: bond.face_value,
        remaining_notional: bond.face_value,
        year_fraction: yf,
    }])
}

/// Builds unadjusted accrual boundary dates `[d0, d1, ..., dn]` supporting
/// short/long first and final stub periods.
fn build_unadjusted_periods(bond: &BondTermSheet) -> Result<Vec<NaiveDate>, PricingError> {
    let step_months = bond.frequency.months_per_period() as i32;
    if step_months <= 0 {
        return Err(PricingError::InvalidTermSheet(
            "non-zero coupon bond must have positive frequency".into(),
        ));
    }

    let mut dates = Vec::new();
    dates.push(bond.issue_date);

    let regular_start = match bond.first_coupon_date {
        Some(first) => {
            if first <= bond.issue_date || first > bond.maturity_date {
                return Err(PricingError::InvalidTermSheet(
                    "first_coupon_date must lie in (issue_date, maturity_date]".into(),
                ));
            }
            dates.push(first);
            first
        }
        None => bond.issue_date,
    };

    let regular_end = match bond.penultimate_coupon_date {
        Some(penult) => {
            if penult < regular_start || penult >= bond.maturity_date {
                return Err(PricingError::InvalidTermSheet(
                    "penultimate_coupon_date must lie in [regular_start, maturity_date)".into(),
                ));
            }
            penult
        }
        None => bond.maturity_date,
    };

    // Roll forward from regular_start up to regular_end.
    let mut k = 1;
    loop {
        let next = add_months_clamped(regular_start, k * step_months);
        if next >= regular_end {
            break;
        }
        dates.push(next);
        k += 1;
    }

    if regular_end > *dates.last().unwrap() {
        dates.push(regular_end);
    }
    if bond.maturity_date > *dates.last().unwrap() {
        dates.push(bond.maturity_date);
    }

    Ok(dates)
}

fn compute_principal_schedule(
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
                if let Some(idx) = period_dates[1..]
                    .iter()
                    .position(|&d| d >= tranche.date)
                {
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

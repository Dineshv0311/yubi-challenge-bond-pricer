mod amortization;
mod periods;

use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::calendar::HolidayCalendar;
use crate::daycount::year_fraction;
use crate::error::PricingError;
use crate::types::{BondTermSheet, CashFlow, CouponSpec, Frequency};

pub use amortization::resolve_coupon_rate;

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
        return periods::generate_zero_coupon_schedule(bond, calendar);
    }

    let period_dates = periods::build_unadjusted_periods(bond)?;
    let num_periods = period_dates.len().saturating_sub(1);
    if num_periods == 0 {
        return Err(PricingError::InvalidTermSheet(
            "schedule produced zero coupon periods".into(),
        ));
    }

    let principal_payments = amortization::compute_principal_schedule(bond, &period_dates)?;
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

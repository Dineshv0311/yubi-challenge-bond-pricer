use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::daycount::year_fraction;
use crate::error::PricingError;
use crate::types::{BondTermSheet, CashFlow, Frequency};

/// Computes exact accrued interest (in currency units of `bond.face_value`) at `settlement_date`.
pub fn compute_accrued_interest(
    bond: &BondTermSheet,
    schedule: &[CashFlow],
    settlement_date: NaiveDate,
) -> Result<Decimal, PricingError> {
    if bond.frequency == Frequency::Zero {
        return Ok(dec!(0));
    }

    for cf in schedule {
        if settlement_date >= cf.accrual_start && settlement_date < cf.accrual_end {
            if settlement_date == cf.accrual_start {
                return Ok(dec!(0));
            }
            let accrued_yf = year_fraction(
                cf.accrual_start,
                settlement_date,
                bond.day_count,
                Some(cf.accrual_start),
                Some(cf.accrual_end),
                bond.frequency,
            )?;
            let accrued_yf_dec = Decimal::from_f64_retain(accrued_yf).ok_or_else(|| {
                PricingError::InvalidTermSheet("accrued year fraction overflow".into())
            })?;
            return Ok((cf.remaining_notional * cf.coupon_rate * accrued_yf_dec).round_dp(8));
        }
    }

    Ok(dec!(0))
}

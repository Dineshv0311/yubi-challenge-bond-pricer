use chrono::NaiveDate;
use rust_decimal_macros::dec;

use crate::calendar::{add_months_clamped, HolidayCalendar};
use crate::daycount::year_fraction;
use crate::error::PricingError;
use crate::types::{BondTermSheet, CashFlow, Frequency};

pub fn generate_zero_coupon_schedule(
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

/// Builds unadjusted accrual boundary dates `[d0, d1, ..., dn]` supporting stubs.
pub fn build_unadjusted_periods(bond: &BondTermSheet) -> Result<Vec<NaiveDate>, PricingError> {
    let step_months = bond.frequency.months_per_period() as i32;
    if step_months <= 0 {
        return Err(PricingError::InvalidTermSheet(
            "non-zero coupon bond must have positive frequency".into(),
        ));
    }

    let mut dates = vec![bond.issue_date];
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

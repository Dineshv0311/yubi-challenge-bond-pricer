mod actual;
mod thirty360;

use chrono::NaiveDate;

use crate::error::PricingError;
use crate::types::{DayCountConvention, Frequency};

/// Computes the exact year fraction between `start` and `end` under `convention`.
pub fn year_fraction(
    start: NaiveDate,
    end: NaiveDate,
    convention: DayCountConvention,
    ref_start: Option<NaiveDate>,
    ref_end: Option<NaiveDate>,
    frequency: Frequency,
) -> Result<f64, PricingError> {
    if start == end {
        return Ok(0.0);
    }
    if start > end {
        return Err(PricingError::InvalidDateRange {
            start: start.to_string(),
            end: end.to_string(),
        });
    }

    let days = (end - start).num_days() as f64;
    match convention {
        DayCountConvention::Act360 => Ok(days / 360.0),
        DayCountConvention::Act365F => Ok(days / 365.0),
        DayCountConvention::ActActIsda => Ok(actual::act_act_isda(start, end)),
        DayCountConvention::ActActIcma => {
            actual::act_act_icma(start, end, days, ref_start, ref_end, frequency)
        }
        DayCountConvention::Thirty360Us => Ok(thirty360::thirty_360_us(start, end)),
        DayCountConvention::ThirtyE360 => Ok(thirty360::thirty_e_360(start, end)),
    }
}

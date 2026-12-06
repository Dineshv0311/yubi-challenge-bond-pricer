use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;

use crate::daycount::year_fraction;
use crate::error::PricingError;
use crate::pricer::solvers::{pv_from_yield, solve_ytm};
use crate::types::{BondTermSheet, CashFlow, OptionKind};

/// Computes Macaulay duration, Modified duration, DV01 (per 100 par), and Convexity.
pub fn compute_risk_metrics(amounts: &[f64], times: &[f64], y: f64, freq: f64) -> (f64, f64, f64, f64) {
    let base = 1.0 + y / freq;
    let pv = pv_from_yield(amounts, times, y, freq);
    if pv <= 0.0 || base <= 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    let (mut weighted_t, mut convexity_sum) = (0.0, 0.0);
    for (&amt, &t) in amounts.iter().zip(times.iter()) {
        let pv_cf = amt * base.powf(-freq * t);
        weighted_t += t * pv_cf;
        convexity_sum += t * (t + 1.0 / freq) * pv_cf;
    }

    let mac_dur = weighted_t / pv;
    let mod_dur = mac_dur / base;
    let dv01 = mod_dur * pv * 1e-4;
    let convexity = convexity_sum / (pv * base * base);
    (mac_dur, mod_dur, dv01, convexity)
}

pub fn compute_ytw(
    bond: &BondTermSheet,
    schedule: &[CashFlow],
    settlement_date: NaiveDate,
    dirty_price_100: f64,
    ytm: f64,
    freq: f64,
) -> Result<f64, PricingError> {
    if bond.embedded_options.is_empty() {
        return Ok(ytm);
    }
    let face_f64 = bond.face_value.to_f64().unwrap_or(100.0);
    let mut worst = ytm;

    for opt in bond.embedded_options.iter().filter(|o| o.date > settlement_date && o.kind == OptionKind::Call) {
        let (mut trunc_amounts, mut trunc_times) = (Vec::new(), Vec::new());
        let mut redeemed = false;
        let mut last_rem = face_f64;

        for cf in schedule {
            if cf.payment_date <= settlement_date {
                last_rem = (cf.remaining_notional - cf.principal_amount).to_f64().unwrap_or(0.0);
                continue;
            }
            if cf.accrual_end <= opt.date {
                let t = year_fraction(settlement_date, cf.payment_date, bond.day_count, Some(cf.accrual_start), Some(cf.accrual_end), bond.frequency)?;
                let mut amt = (cf.coupon_amount.to_f64().unwrap_or(0.0) / face_f64) * 100.0;
                if cf.accrual_end == opt.date {
                    amt += (cf.remaining_notional.to_f64().unwrap_or(0.0) / face_f64) * 100.0 * (opt.price_pct.to_f64().unwrap_or(100.0) / 100.0);
                    redeemed = true;
                } else {
                    amt += (cf.principal_amount.to_f64().unwrap_or(0.0) / face_f64) * 100.0;
                }
                trunc_amounts.push(amt);
                trunc_times.push(t);
                last_rem = (cf.remaining_notional - cf.principal_amount).to_f64().unwrap_or(0.0);
                if redeemed { break; }
            }
        }
        if !redeemed && last_rem > 0.0 {
            trunc_amounts.push((last_rem / face_f64) * 100.0 * (opt.price_pct.to_f64().unwrap_or(100.0) / 100.0));
            trunc_times.push(year_fraction(settlement_date, opt.date, bond.day_count, None, None, bond.frequency)?);
        }
        if !trunc_amounts.is_empty() {
            if let Ok(ytc) = solve_ytm(&trunc_amounts, &trunc_times, freq, dirty_price_100) {
                worst = worst.min(ytc);
            }
        }
    }
    Ok(worst)
}

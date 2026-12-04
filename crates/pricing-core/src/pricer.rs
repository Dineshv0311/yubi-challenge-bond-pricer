use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::calendar::HolidayCalendar;
use crate::curve::ZeroCurve;
use crate::daycount::year_fraction;
use crate::elasticity::evaluate_elasticity;
use crate::error::PricingError;
use crate::schedule::generate_schedule;
use crate::types::{
    BondTermSheet, CashFlow, DayCountConvention, Frequency, MarketSnapshot, OptionKind,
    PricingResult,
};

const SOLVER_TOL: f64 = 1e-12;
const MAX_ITER: usize = 100;

/// Prices a single bond deterministically against `market`.
pub fn price_bond(
    bond: &BondTermSheet,
    market: &MarketSnapshot,
    curve: &ZeroCurve,
    calendar: &HolidayCalendar,
) -> Result<PricingResult, PricingError> {
    let settlement_date = calendar.add_business_days(market.valuation_date, market.settlement_days);
    if settlement_date >= bond.maturity_date {
        return Err(PricingError::SettlementAfterMaturity {
            settlement: settlement_date.to_string(),
            maturity: bond.maturity_date.to_string(),
        });
    }

    let schedule = generate_schedule(bond, calendar)?;
    let accrued_interest = compute_accrued_interest(bond, &schedule, settlement_date)?;

    // Filter remaining future cash flows strictly after settlement_date.
    let future_flows: Vec<&CashFlow> = schedule
        .iter()
        .filter(|cf| cf.payment_date > settlement_date)
        .collect();

    if future_flows.is_empty() {
        return Err(PricingError::SettlementAfterMaturity {
            settlement: settlement_date.to_string(),
            maturity: bond.maturity_date.to_string(),
        });
    }

    let face_f64 = bond.face_value.to_f64().unwrap_or(100.0);
    let freq_f64 = bond.frequency.periods_per_year().max(1) as f64;
    let accrued_per_100 = (accrued_interest / bond.face_value) * dec!(100);

    // Precompute time-in-years from settlement to each future payment date.
    let times: Vec<f64> = future_flows
        .iter()
        .map(|cf| {
            year_fraction(
                settlement_date,
                cf.payment_date,
                bond.day_count,
                Some(cf.accrual_start),
                Some(cf.accrual_end),
                bond.frequency,
            )
        })
        .collect::<Result<Vec<f64>, _>>()?;

    let amounts: Vec<f64> = future_flows
        .iter()
        .map(|cf| (cf.total_amount.to_f64().unwrap_or(0.0) / face_f64) * 100.0)
        .collect();

    // Determine Dirty Price (per 100 par), YTM, and Z-spread depending on input mode:
    // 1. If `quoted_yield` is provided -> price directly from yield, then solve Z-spread.
    // 2. Else if `market_clean_price` is provided -> dirty = clean + accrued, solve YTM & Z-spread.
    // 3. Else -> discount cash flows on benchmark `curve` (Z-spread = 0), then solve YTM.
    let (dirty_price_100, clean_price_100, ytm, z_spread) =
        if let Some(q_yield) = bond.quoted_yield {
            let y = q_yield.to_f64().unwrap_or(0.0);
            let dirty_f64 = pv_from_yield(&amounts, &times, y, freq_f64);
            let dirty_dec = Decimal::from_f64_retain(dirty_f64)
                .unwrap_or(dec!(0))
                .round_dp(6);
            let clean_dec = (dirty_dec - accrued_per_100).round_dp(6);
            let z = solve_z_spread(&amounts, &times, curve, dirty_f64)?;
            (dirty_dec, clean_dec, y, z)
        } else if let Some(mkt_clean) = bond.market_clean_price {
            let clean_dec = mkt_clean.round_dp(6);
            let dirty_dec = (clean_dec + accrued_per_100).round_dp(6);
            let dirty_f64 = dirty_dec.to_f64().unwrap_or(100.0);
            let y = solve_ytm(&amounts, &times, freq_f64, dirty_f64)?;
            let z = solve_z_spread(&amounts, &times, curve, dirty_f64)?;
            (dirty_dec, clean_dec, y, z)
        } else {
            let dirty_f64 = pv_from_curve(&amounts, &times, curve, 0.0);
            let dirty_dec = Decimal::from_f64_retain(dirty_f64)
                .unwrap_or(dec!(0))
                .round_dp(6);
            let clean_dec = (dirty_dec - accrued_per_100).round_dp(6);
            let y = solve_ytm(&amounts, &times, freq_f64, dirty_f64)?;
            (dirty_dec, clean_dec, y, 0.0)
        };

    // Risk sensitivities at YTM.
    let (macaulay_duration, modified_duration, dv01, convexity) =
        compute_risk_metrics(&amounts, &times, ytm, freq_f64);

    // Yield to Worst across embedded call/put schedule (if any).
    let ytw = compute_ytw(
        bond,
        &schedule,
        settlement_date,
        dirty_price_100.to_f64().unwrap_or(100.0),
        ytm,
        freq_f64,
    )?;

    // Optional demand elasticity evaluation.
    let elasticity_impact = if let Some(ref e_spec) = bond.elasticity {
        Some(evaluate_elasticity(e_spec, modified_duration, ytm)?)
    } else {
        None
    };

    Ok(PricingResult {
        bond_id: bond.id.clone(),
        settlement_date,
        clean_price: clean_price_100,
        dirty_price: dirty_price_100,
        accrued_interest: accrued_per_100.round_dp(6),
        ytm,
        ytw,
        z_spread_bps: z_spread * 10_000.0,
        macaulay_duration,
        modified_duration,
        dv01,
        convexity,
        cash_flow_count: future_flows.len(),
        elasticity_impact,
    })
}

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

/// Present value of cash flows discounted at periodic-compounded yield `y`.
#[inline]
pub fn pv_from_yield(amounts: &[f64], times: &[f64], y: f64, freq: f64) -> f64 {
    let base = 1.0 + y / freq;
    if base <= 0.0 {
        return f64::INFINITY;
    }
    let mut pv = 0.0;
    for (&amt, &t) in amounts.iter().zip(times.iter()) {
        pv += amt * base.powf(-freq * t);
    }
    pv
}

/// Derivative d(PV)/dy for Newton-Raphson YTM solving.
#[inline]
fn dpv_dy(amounts: &[f64], times: &[f64], y: f64, freq: f64) -> f64 {
    let base = 1.0 + y / freq;
    let mut deriv = 0.0;
    for (&amt, &t) in amounts.iter().zip(times.iter()) {
        deriv += -t * amt * base.powf(-freq * t - 1.0);
    }
    deriv
}

/// Present value discounted on `curve` plus constant continuous `spread`.
#[inline]
fn pv_from_curve(amounts: &[f64], times: &[f64], curve: &ZeroCurve, spread: f64) -> f64 {
    let mut pv = 0.0;
    for (&amt, &t) in amounts.iter().zip(times.iter()) {
        pv += amt * curve.discount_factor(t, spread);
    }
    pv
}

/// Deterministic hybrid Newton-Raphson + Bisection solver for Yield to Maturity.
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
    let mut hi = 2.0; // 200% upper yield bound

    // Expand upper bound if needed.
    while pv_from_yield(amounts, times, hi, freq) > target_dirty_price && hi < 50.0 {
        hi *= 2.0;
    }

    let mut y = 0.06; // initial guess 6%
    for _ in 0..MAX_ITER {
        let f = pv_from_yield(amounts, times, y, freq) - target_dirty_price;
        if f.abs() < SOLVER_TOL {
            return Ok(y);
        }
        if f > 0.0 {
            lo = lo.max(y);
        } else {
            hi = hi.min(y);
        }

        let df = dpv_dy(amounts, times, y, freq);
        let next = if df.abs() > 1e-14 {
            y - f / df
        } else {
            0.5 * (lo + hi)
        };

        // Safeguard: fall back to bisection if Newton step leaves bracket.
        y = if next > lo && next < hi {
            next
        } else {
            0.5 * (lo + hi)
        };

        if (hi - lo).abs() < SOLVER_TOL {
            return Ok(y);
        }
    }

    Err(PricingError::SolverConvergenceFailed(
        "YTM solver did not converge within max iterations".into(),
    ))
}

/// Deterministic hybrid Newton-Raphson + Bisection solver for Z-spread (continuous).
pub fn solve_z_spread(
    amounts: &[f64],
    times: &[f64],
    curve: &ZeroCurve,
    target_dirty_price: f64,
) -> Result<f64, PricingError> {
    let mut lo: f64 = -0.50;
    let mut hi: f64 = 1.50;
    let mut s: f64 = 0.0;

    for _ in 0..MAX_ITER {
        let pv = pv_from_curve(amounts, times, curve, s);
        let f = pv - target_dirty_price;
        if f.abs() < SOLVER_TOL {
            return Ok(s);
        }
        if f > 0.0 {
            lo = lo.max(s);
        } else {
            hi = hi.min(s);
        }

        let mut df = 0.0;
        for (&amt, &t) in amounts.iter().zip(times.iter()) {
            df += -t * amt * curve.discount_factor(t, s);
        }

        let next = if df.abs() > 1e-14 {
            s - f / df
        } else {
            0.5 * (lo + hi)
        };

        s = if next > lo && next < hi {
            next
        } else {
            0.5 * (lo + hi)
        };

        if (hi - lo).abs() < SOLVER_TOL {
            return Ok(s);
        }
    }

    Err(PricingError::SolverConvergenceFailed(
        "Z-spread solver did not converge".into(),
    ))
}

/// Computes Macaulay duration, Modified duration, DV01 (per 100 par), and Convexity.
pub fn compute_risk_metrics(amounts: &[f64], times: &[f64], y: f64, freq: f64) -> (f64, f64, f64, f64) {
    let base = 1.0 + y / freq;
    let pv = pv_from_yield(amounts, times, y, freq);
    if pv <= 0.0 || base <= 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    let mut weighted_t = 0.0;
    let mut convexity_sum = 0.0;
    for (&amt, &t) in amounts.iter().zip(times.iter()) {
        let df = base.powf(-freq * t);
        let pv_cf = amt * df;
        weighted_t += t * pv_cf;
        convexity_sum += t * (t + 1.0 / freq) * pv_cf;
    }

    let mac_dur = weighted_t / pv;
    let mod_dur = mac_dur / base;
    let dv01 = mod_dur * pv * 1e-4;
    let convexity = convexity_sum / (pv * base * base);

    (mac_dur, mod_dur, dv01, convexity)
}

fn compute_ytw(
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

    for opt in &bond.embedded_options {
        if opt.date <= settlement_date || opt.kind != OptionKind::Call {
            continue;
        }
        let mut trunc_amounts = Vec::new();
        let mut trunc_times = Vec::new();
        let mut redeemed = false;
        let mut last_remaining_notional = face_f64;

        for cf in schedule {
            if cf.payment_date <= settlement_date {
                last_remaining_notional = (cf.remaining_notional - cf.principal_amount)
                    .to_f64()
                    .unwrap_or(0.0);
                continue;
            }
            if cf.accrual_end <= opt.date {
                let t = year_fraction(
                    settlement_date,
                    cf.payment_date,
                    bond.day_count,
                    Some(cf.accrual_start),
                    Some(cf.accrual_end),
                    bond.frequency,
                )?;
                let mut amt = (cf.coupon_amount.to_f64().unwrap_or(0.0) / face_f64) * 100.0;
                if cf.accrual_end == opt.date {
                    let rem_pct = (cf.remaining_notional.to_f64().unwrap_or(0.0) / face_f64) * 100.0;
                    amt += rem_pct * (opt.price_pct.to_f64().unwrap_or(100.0) / 100.0);
                    redeemed = true;
                } else {
                    amt += (cf.principal_amount.to_f64().unwrap_or(0.0) / face_f64) * 100.0;
                }
                trunc_amounts.push(amt);
                trunc_times.push(t);
                last_remaining_notional = (cf.remaining_notional - cf.principal_amount)
                    .to_f64()
                    .unwrap_or(0.0);
                if redeemed {
                    break;
                }
            }
        }

        if !redeemed && last_remaining_notional > 0.0 {
            let t_opt = year_fraction(
                settlement_date,
                opt.date,
                bond.day_count,
                None,
                None,
                bond.frequency,
            )?;
            let rem_pct = (last_remaining_notional / face_f64) * 100.0;
            trunc_amounts.push(rem_pct * (opt.price_pct.to_f64().unwrap_or(100.0) / 100.0));
            trunc_times.push(t_opt);
        }

        if !trunc_amounts.is_empty() {
            if let Ok(ytc) = solve_ytm(&trunc_amounts, &trunc_times, freq, dirty_price_100) {
                worst = worst.min(ytc);
            }
        }
    }

    Ok(worst)
}

/// Helper to price a bond using `DayCountConvention::Act365F` sanity fallback if needed.
#[allow(dead_code)]
fn _unused_marker(_: DayCountConvention) {}

export interface CurvePoint {
  tenor_years: number;
  zero_rate: number;
}

export interface MarketSnapshot {
  valuation_date: string;
  settlement_days: number;
  curve_name: string;
  curve_points: CurvePoint[];
  holidays: string[];
}

export interface HealthResponse {
  status: string;
  db: string;
  redis: string;
  latest_market_date: string | null;
}

export interface BondTermSheet {
  id: string;
  currency: string;
  face_value: string;
  issue_date: string;
  maturity_date: string;
  first_coupon_date: string | null;
  penultimate_coupon_date: string | null;
  frequency: "Annual" | "SemiAnnual" | "Quarterly" | "Monthly" | "Zero";
  day_count: "Act360" | "Act365F" | "ActActIsda" | "ActActIcma" | "Thirty360Us" | "ThirtyE360";
  business_day: "Unadjusted" | "Following" | "ModifiedFollowing" | "Preceding";
  coupon:
    | { type: "Fixed"; rate: string }
    | { type: "Zero" }
    | { type: "Floating"; spread: string; reference_rate: string; floor: string | null; cap: string | null }
    | { type: "StepUp"; steps: { effective_date: string; rate: string }[] };
  amortization: { type: "Bullet" } | { type: "Linear"; installments: number };
  market_clean_price: string | null;
  quoted_yield: string | null;
}

export interface ElasticityImpact {
  price_elasticity: number;
  yield_semi_elasticity: number;
  clearing_price: string;
  price_impact_bps: number;
  clearing_yield: number;
  clearing_proceeds: string;
}

export interface PricingResult {
  bond_id: string;
  settlement_date: string;
  clean_price: string;
  dirty_price: string;
  accrued_interest: string;
  ytm: number;
  ytw: number;
  z_spread_bps: number;
  macaulay_duration: number;
  modified_duration: number;
  dv01: number;
  convexity: number;
  cash_flow_count: number;
  elasticity_impact: ElasticityImpact | null;
}

export interface CashFlow {
  accrual_start: string;
  accrual_end: string;
  payment_date: string;
  coupon_rate: string;
  coupon_amount: string;
  principal_amount: string;
  total_amount: string;
  remaining_notional: string;
  year_fraction: number;
}

export interface PricingRunSummary {
  id: string;
  snapshot_id: string;
  status: string;
  total_bonds: number;
  succeeded: number;
  failed: number;
  total_elapsed_ms: number;
  throughput_bonds_per_sec: number;
  latency_p50_us: number;
  latency_p95_us: number;
  latency_p99_us: number;
}

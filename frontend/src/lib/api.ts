export const API_BASE =
  process.env.NEXT_PUBLIC_API_URL || "http://localhost:8080/api/v1";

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
  day_count:
    | "Act360"
    | "Act365F"
    | "ActActIsda"
    | "ActActIcma"
    | "Thirty360Us"
    | "ThirtyE360";
  business_day:
    | "Unadjusted"
    | "Following"
    | "ModifiedFollowing"
    | "Preceding";
  coupon:
    | { type: "Fixed"; rate: string }
    | { type: "Zero" }
    | {
        type: "Floating";
        spread: string;
        reference_rate: string;
        floor: string | null;
        cap: string | null;
      }
    | {
        type: "StepUp";
        steps: { effective_date: string; rate: string }[];
      };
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

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${API_BASE}${path}`, {
    ...init,
    headers: {
      "Content-Type": "application/json",
      ...(init?.headers || {}),
    },
  });
  if (!res.ok) {
    const errText = await res.text();
    throw new Error(errText || `HTTP ${res.status}`);
  }
  return res.json() as Promise<T>;
}

export const getHealth = () => apiFetch<HealthResponse>("/health");

export const syncMarket = () =>
  apiFetch<{
    snapshot_id: string;
    source: string;
    synced_bonds: number;
    snapshot: MarketSnapshot;
  }>("/market/sync", { method: "POST" });

export const getLatestMarket = () => apiFetch<MarketSnapshot>("/market/latest");

export const listBonds = () => apiFetch<BondTermSheet[]>("/bonds");

export const getBondSchedule = (id: string) =>
  apiFetch<CashFlow[]>(`/bonds/${encodeURIComponent(id)}/schedule`);

export const priceBond = (payload: {
  bond_id?: string;
  bond?: BondTermSheet;
}) =>
  apiFetch<PricingResult>("/price", {
    method: "POST",
    body: JSON.stringify(payload),
  });

export const simulateElasticity = (payload: {
  spec: {
    base_price: string;
    base_demand: string;
    price_elasticity: number;
    order_quantity: string;
    liquidity_impact_bps: number;
  };
  modified_duration: number;
  base_ytm: number;
  quantities: string[];
}) =>
  apiFetch<ElasticityImpact[]>("/elasticity/simulate", {
    method: "POST",
    body: JSON.stringify(payload),
  });

export const listRuns = () => apiFetch<PricingRunSummary[]>("/runs");

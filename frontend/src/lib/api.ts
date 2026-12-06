import type {
  BondTermSheet,
  CashFlow,
  ElasticityImpact,
  HealthResponse,
  MarketSnapshot,
  PricingResult,
  PricingRunSummary,
} from "./types";

export const API_BASE =
  process.env.NEXT_PUBLIC_API_URL || "http://localhost:8080/api/v1";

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

export const priceBond = (payload: { bond_id?: string; bond?: BondTermSheet }) =>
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

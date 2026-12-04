"use client";

import { useCallback, useEffect, useState } from "react";
import {
  BondTermSheet,
  CashFlow,
  ElasticityImpact,
  getBondSchedule,
  getHealth,
  getLatestMarket,
  HealthResponse,
  listBonds,
  listRuns,
  MarketSnapshot,
  priceBond,
  PricingResult,
  PricingRunSummary,
  simulateElasticity,
  syncMarket,
} from "@/lib/api";

export default function DashboardPage() {
  const [health, setHealth] = useState<HealthResponse | null>(null);
  const [market, setMarket] = useState<MarketSnapshot | null>(null);
  const [bonds, setBonds] = useState<BondTermSheet[]>([]);
  const [selectedBondId, setSelectedBondId] = useState<string>("");
  const [pricing, setPricing] = useState<PricingResult | null>(null);
  const [schedule, setSchedule] = useState<CashFlow[]>([]);
  const [runs, setRuns] = useState<PricingRunSummary[]>([]);

  // Elasticity controls
  const [elasticity, setElasticity] = useState<number>(-2.5);
  const [baseDemand, setBaseDemand] = useState<string>("50000000");
  const [liquidityBps, setLiquidityBps] = useState<number>(12);
  const [simResults, setSimResults] = useState<ElasticityImpact[]>([]);

  const [loading, setLoading] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);

  const refreshAll = useCallback(async () => {
    try {
      setError(null);
      const [h, bList, rList] = await Promise.all([
        getHealth(),
        listBonds(),
        listRuns(),
      ]);
      setHealth(h);
      setBonds(bList);
      setRuns(rList);
      try {
        const m = await getLatestMarket();
        setMarket(m);
      } catch {
        setMarket(null);
      }
      if (bList.length > 0 && !selectedBondId) {
        setSelectedBondId(bList[0].id);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to reach Axum API");
    }
  }, [selectedBondId]);

  useEffect(() => {
    refreshAll();
  }, [refreshAll]);

  const handleSyncMarket = async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await syncMarket();
      setMarket(res.snapshot);
      await refreshAll();
    } catch (e) {
      setError(e instanceof Error ? e.message : "Market sync failed");
    } finally {
      setLoading(false);
    }
  };

  const handlePriceSelected = async (bondId: string) => {
    if (!bondId) return;
    setLoading(true);
    setError(null);
    try {
      const [pRes, sched] = await Promise.all([
        priceBond({ bond_id: bondId }),
        getBondSchedule(bondId),
      ]);
      setPricing(pRes);
      setSchedule(sched);

      const qBase = Number(baseDemand) || 50_000_000;
      const quantities = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0].map((m) =>
        Math.round(qBase * m).toString()
      );
      const sims = await simulateElasticity({
        spec: {
          base_price: pRes.clean_price,
          base_demand: baseDemand,
          price_elasticity: elasticity,
          order_quantity: baseDemand,
          liquidity_impact_bps: liquidityBps,
        },
        modified_duration: pRes.modified_duration,
        base_ytm: pRes.ytm,
        quantities,
      });
      setSimResults(sims);
      const rList = await listRuns();
      setRuns(rList);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Pricing failed");
    } finally {
      setLoading(false);
    }
  };

  const isHealthy = health?.status === "ok";

  return (
    <div className="min-h-screen bg-[#F7F8FA] text-[#111827] font-sans antialiased">
      {/* Top Navigation Bar */}
      <header className="bg-white border-b border-[#E5E7EB]">
        <div className="max-w-7xl mx-auto px-6 py-4 flex flex-wrap items-center justify-between gap-4">
          <div>
            <div className="flex items-center gap-2.5">
              <span className="inline-block w-2.5 h-2.5 rounded-sm bg-[#0F4C81]" />
              <h1 className="text-lg font-semibold tracking-tight text-[#111827]">
                Yubi Fixed-Income Pricing Workbench
              </h1>
            </div>
            <p className="text-xs text-[#6B7280] mt-0.5">
              Deterministic Bond Valuation, Live US Treasury Curve &amp; Demand Elasticity
            </p>
          </div>

          <div className="flex items-center gap-3">
            <div className="flex items-center gap-2 px-3 py-1.5 rounded-md bg-[#F9FAFB] border border-[#E5E7EB] text-xs text-[#374151]">
              <span
                className={`w-2 h-2 rounded-full ${
                  isHealthy ? "bg-[#15803D]" : "bg-[#B91C1C]"
                }`}
              />
              <span>
                API: {isHealthy ? "Online" : "Offline"} &middot; DB:{" "}
                {health?.db ?? "—"} &middot; Redis: {health?.redis ?? "—"}
              </span>
            </div>
            <button
              onClick={handleSyncMarket}
              disabled={loading}
              className="px-3.5 py-1.5 rounded-md bg-[#111827] hover:bg-[#1F2937] disabled:opacity-50 text-xs font-medium text-white transition cursor-pointer"
            >
              {loading ? "Syncing..." : "Sync Live Treasury Feed"}
            </button>
          </div>
        </div>
      </header>

      <main className="max-w-7xl mx-auto px-6 py-6 space-y-6">
        {error && (
          <div className="p-3 rounded-md bg-[#FEF2F2] border border-[#FECACA] text-[#991B1B] text-xs">
            {error}
          </div>
        )}

        {/* Row 1: Yield Curve + Bond Valuation */}
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          {/* Yield Curve */}
          <section className="rounded-lg bg-white border border-[#E5E7EB] p-5 space-y-4">
            <div className="flex items-center justify-between border-b border-[#F3F4F6] pb-3">
              <h2 className="text-sm font-semibold text-[#111827]">
                Benchmark Zero Curve
              </h2>
              <span className="text-xs font-mono text-[#6B7280]">
                {market
                  ? `${market.curve_name} (${market.valuation_date})`
                  : "Not synced"}
              </span>
            </div>
            {market && market.curve_points.length > 0 ? (
              <YieldCurveSvg points={market.curve_points} />
            ) : (
              <p className="text-xs text-[#6B7280] py-14 text-center">
                Click &ldquo;Sync Live Treasury Feed&rdquo; to load real-time rates.
              </p>
            )}
          </section>

          {/* Bond Valuation & Risk */}
          <section className="rounded-lg bg-white border border-[#E5E7EB] p-5 space-y-4">
            <div className="flex items-center justify-between border-b border-[#F3F4F6] pb-3">
              <h2 className="text-sm font-semibold text-[#111827]">
                Bond Valuation &amp; Risk Sensitivities
              </h2>
              {pricing && (
                <span className="text-xs font-mono text-[#6B7280]">
                  Settle: {pricing.settlement_date}
                </span>
              )}
            </div>

            <div className="flex gap-2.5">
              <select
                value={selectedBondId}
                onChange={(e) => setSelectedBondId(e.target.value)}
                className="flex-1 rounded-md bg-[#F9FAFB] border border-[#D1D5DB] px-3 py-1.5 text-xs text-[#111827] focus:outline-none focus:border-[#0F4C81]"
              >
                {bonds.length === 0 && <option value="">No bonds synced</option>}
                {bonds.map((b) => (
                  <option key={b.id} value={b.id}>
                    {b.id} ({b.currency} &middot; {b.day_count} &middot;{" "}
                    {b.frequency})
                  </option>
                ))}
              </select>
              <button
                onClick={() => handlePriceSelected(selectedBondId)}
                disabled={loading || !selectedBondId}
                className="px-4 py-1.5 rounded-md bg-[#0F4C81] hover:bg-[#0B3B66] disabled:opacity-50 text-xs font-medium text-white transition cursor-pointer"
              >
                Price Bond
              </button>
            </div>

            {pricing ? (
              <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 pt-1">
                <MetricCard label="Clean Price" value={pricing.clean_price} />
                <MetricCard label="Dirty Price" value={pricing.dirty_price} />
                <MetricCard label="Accrued" value={pricing.accrued_interest} />
                <MetricCard
                  label="YTM / YTW"
                  value={`${(pricing.ytm * 100).toFixed(4)}%`}
                />
                <MetricCard
                  label="Z-Spread"
                  value={`${pricing.z_spread_bps.toFixed(2)} bps`}
                />
                <MetricCard
                  label="Mod. Duration"
                  value={pricing.modified_duration.toFixed(4)}
                />
                <MetricCard label="DV01" value={pricing.dv01.toFixed(5)} />
                <MetricCard
                  label="Convexity"
                  value={pricing.convexity.toFixed(3)}
                />
              </div>
            ) : (
              <p className="text-xs text-[#6B7280] py-10 text-center">
                Select an instrument and click &ldquo;Price Bond&rdquo; to compute valuation.
              </p>
            )}
          </section>
        </div>

        {/* Row 2: Demand Elasticity Simulator */}
        <section className="rounded-lg bg-white border border-[#E5E7EB] p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-4 border-b border-[#F3F4F6] pb-3">
            <h2 className="text-sm font-semibold text-[#111827]">
              Price Elasticity of Demand Simulator
            </h2>
            <div className="flex flex-wrap gap-4 text-xs text-[#374151]">
              <label className="flex items-center gap-2">
                <span>Elasticity (ε):</span>
                <input
                  type="number"
                  step="0.1"
                  max="-0.1"
                  value={elasticity}
                  onChange={(e) => setElasticity(Number(e.target.value))}
                  className="w-20 rounded-md bg-[#F9FAFB] border border-[#D1D5DB] px-2 py-1 font-mono"
                />
              </label>
              <label className="flex items-center gap-2">
                <span>Base Demand:</span>
                <input
                  type="text"
                  value={baseDemand}
                  onChange={(e) => setBaseDemand(e.target.value)}
                  className="w-28 rounded-md bg-[#F9FAFB] border border-[#D1D5DB] px-2 py-1 font-mono"
                />
              </label>
              <label className="flex items-center gap-2">
                <span>Liquidity Impact (bps):</span>
                <input
                  type="number"
                  value={liquidityBps}
                  onChange={(e) => setLiquidityBps(Number(e.target.value))}
                  className="w-20 rounded-md bg-[#F9FAFB] border border-[#D1D5DB] px-2 py-1 font-mono"
                />
              </label>
            </div>
          </div>

          {simResults.length > 0 ? (
            <div className="overflow-x-auto">
              <table className="w-full text-xs text-left">
                <thead className="uppercase text-[11px] text-[#6B7280] border-b border-[#E5E7EB]">
                  <tr>
                    <th className="py-2 pr-4 font-medium">Elasticity (ε)</th>
                    <th className="py-2 pr-4 font-medium">Yield Semi-ε</th>
                    <th className="py-2 pr-4 font-medium">Clearing Price</th>
                    <th className="py-2 pr-4 font-medium">Price Impact (bps)</th>
                    <th className="py-2 pr-4 font-medium">Clearing Yield</th>
                    <th className="py-2 font-medium">Proceeds</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[#F3F4F6] font-mono tabular-nums">
                  {simResults.map((s, idx) => (
                    <tr key={idx} className="hover:bg-[#F9FAFB]">
                      <td className="py-2 pr-4">{s.price_elasticity.toFixed(2)}</td>
                      <td className="py-2 pr-4">
                        {s.yield_semi_elasticity.toFixed(2)}
                      </td>
                      <td className="py-2 pr-4 font-semibold text-[#111827]">
                        {s.clearing_price}
                      </td>
                      <td
                        className={`py-2 pr-4 ${
                          s.price_impact_bps < 0
                            ? "text-[#B91C1C]"
                            : "text-[#15803D]"
                        }`}
                      >
                        {s.price_impact_bps.toFixed(2)}
                      </td>
                      <td className="py-2 pr-4">
                        {(s.clearing_yield * 100).toFixed(4)}%
                      </td>
                      <td className="py-2">{s.clearing_proceeds}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="text-xs text-[#6B7280]">
              Price a bond above to simulate clearing prices across block sizes.
            </p>
          )}
        </section>

        {/* Row 3: Cash-Flow Schedule + Recent Runs */}
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <section className="rounded-lg bg-white border border-[#E5E7EB] p-5 space-y-3">
            <h2 className="text-sm font-semibold text-[#111827] border-b border-[#F3F4F6] pb-2">
              Cash-Flow Schedule
            </h2>
            <div className="max-h-72 overflow-y-auto">
              <table className="w-full text-xs text-left">
                <thead className="text-[11px] uppercase text-[#6B7280] border-b border-[#E5E7EB]">
                  <tr>
                    <th className="py-2 font-medium">Payment Date</th>
                    <th className="py-2 font-medium">Rate</th>
                    <th className="py-2 font-medium">Coupon</th>
                    <th className="py-2 font-medium">Principal</th>
                    <th className="py-2 font-medium">Total</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[#F3F4F6] font-mono tabular-nums">
                  {schedule.slice(0, 20).map((cf, i) => (
                    <tr key={i} className="hover:bg-[#F9FAFB]">
                      <td className="py-1.5">{cf.payment_date}</td>
                      <td className="py-1.5">{cf.coupon_rate}</td>
                      <td className="py-1.5">{cf.coupon_amount}</td>
                      <td className="py-1.5">{cf.principal_amount}</td>
                      <td className="py-1.5 font-medium">{cf.total_amount}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>

          <section className="rounded-lg bg-white border border-[#E5E7EB] p-5 space-y-3">
            <h2 className="text-sm font-semibold text-[#111827] border-b border-[#F3F4F6] pb-2">
              Persisted Pricing Runs (PostgreSQL Partitioned)
            </h2>
            <div className="max-h-72 overflow-y-auto">
              <table className="w-full text-xs text-left">
                <thead className="text-[11px] uppercase text-[#6B7280] border-b border-[#E5E7EB]">
                  <tr>
                    <th className="py-2 font-medium">Run ID</th>
                    <th className="py-2 font-medium">Bonds</th>
                    <th className="py-2 font-medium">Throughput</th>
                    <th className="py-2 font-medium">p50 (µs)</th>
                    <th className="py-2 font-medium">p99 (µs)</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[#F3F4F6] font-mono tabular-nums">
                  {runs.map((r) => (
                    <tr key={r.id} className="hover:bg-[#F9FAFB]">
                      <td className="py-1.5 text-[#4B5563]">
                        {r.id.slice(0, 8)}...
                      </td>
                      <td className="py-1.5">{r.total_bonds}</td>
                      <td className="py-1.5">
                        {Math.round(r.throughput_bonds_per_sec).toLocaleString()}
                        /s
                      </td>
                      <td className="py-1.5">{r.latency_p50_us.toFixed(1)}</td>
                      <td className="py-1.5">{r.latency_p99_us.toFixed(1)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>
        </div>
      </main>
    </div>
  );
}

function MetricCard({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-md bg-[#F9FAFB] border border-[#E5E7EB] p-3">
      <div className="text-[10px] uppercase tracking-wider text-[#6B7280] font-medium">
        {label}
      </div>
      <div className="text-sm font-mono tabular-nums font-semibold text-[#111827] mt-0.5">
        {value}
      </div>
    </div>
  );
}

function YieldCurveSvg({
  points,
}: {
  points: { tenor_years: number; zero_rate: number }[];
}) {
  const w = 520;
  const h = 190;
  const pad = 32;
  const maxT = Math.max(...points.map((p) => p.tenor_years), 1);
  const rates = points.map((p) => p.zero_rate * 100);
  const minR = Math.min(...rates) - 0.25;
  const maxR = Math.max(...rates) + 0.25;
  const spanR = Math.max(maxR - minR, 0.5);

  const coords = points.map((p) => {
    const x = pad + (p.tenor_years / maxT) * (w - 2 * pad);
    const y = h - pad - ((p.zero_rate * 100 - minR) / spanR) * (h - 2 * pad);
    return { x, y, p };
  });

  const pathD = coords
    .map((c, i) => `${i === 0 ? "M" : "L"} ${c.x.toFixed(1)} ${c.y.toFixed(1)}`)
    .join(" ");

  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="w-full h-48">
      <line
        x1={pad}
        y1={h - pad}
        x2={w - pad}
        y2={h - pad}
        stroke="#E5E7EB"
        strokeWidth="1"
      />
      <line
        x1={pad}
        y1={pad}
        x2={pad}
        y2={h - pad}
        stroke="#E5E7EB"
        strokeWidth="1"
      />
      <path d={pathD} fill="none" stroke="#0F4C81" strokeWidth="2" />
      {coords.map((c, i) => (
        <g key={i}>
          <circle cx={c.x} cy={c.y} r="3.5" fill="#0F4C81" />
          <text
            x={c.x}
            y={c.y - 8}
            textAnchor="middle"
            fill="#111827"
            fontSize="10"
            fontFamily="monospace"
          >
            {(c.p.zero_rate * 100).toFixed(2)}%
          </text>
          <text
            x={c.x}
            y={h - 12}
            textAnchor="middle"
            fill="#6B7280"
            fontSize="10"
            fontFamily="monospace"
          >
            {c.p.tenor_years}Y
          </text>
        </g>
      ))}
    </svg>
  );
}

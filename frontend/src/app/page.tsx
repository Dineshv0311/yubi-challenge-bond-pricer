"use client";

import { useCallback, useEffect, useState } from "react";
import { BondValuationPanel } from "@/components/BondValuationPanel";
import { CashFlowTable } from "@/components/CashFlowTable";
import { ElasticitySimulator } from "@/components/ElasticitySimulator";
import { HeaderBar } from "@/components/HeaderBar";
import { RunsTable } from "@/components/RunsTable";
import { YieldCurveChart } from "@/components/YieldCurveChart";
import {
  getBondSchedule, getHealth, getLatestMarket, listBonds, listRuns,
  priceBond, simulateElasticity, syncMarket,
} from "@/lib/api";
import type {
  BondTermSheet, CashFlow, ElasticityImpact, HealthResponse,
  MarketSnapshot, PricingResult, PricingRunSummary,
} from "@/lib/types";

export default function DashboardPage() {
  const [health, setHealth] = useState<HealthResponse | null>(null);
  const [market, setMarket] = useState<MarketSnapshot | null>(null);
  const [bonds, setBonds] = useState<BondTermSheet[]>([]);
  const [selectedBondId, setSelectedBondId] = useState("");
  const [pricing, setPricing] = useState<PricingResult | null>(null);
  const [schedule, setSchedule] = useState<CashFlow[]>([]);
  const [runs, setRuns] = useState<PricingRunSummary[]>([]);
  const [elasticity, setElasticity] = useState(-2.5);
  const [baseDemand, setBaseDemand] = useState("50000000");
  const [liquidityBps, setLiquidityBps] = useState(12);
  const [simResults, setSimResults] = useState<ElasticityImpact[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refreshAll = useCallback(async () => {
    try {
      setError(null);
      const [h, bList, rList] = await Promise.all([getHealth(), listBonds(), listRuns()]);
      setHealth(h);
      setBonds(bList);
      setRuns(rList);
      try { setMarket(await getLatestMarket()); } catch { setMarket(null); }
      if (bList.length > 0 && !selectedBondId) setSelectedBondId(bList[0].id);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to reach Axum API");
    }
  }, [selectedBondId]);

  useEffect(() => { refreshAll(); }, [refreshAll]);

  const handleSyncMarket = async () => {
    setLoading(true);
    setError(null);
    try {
      setMarket((await syncMarket()).snapshot);
      await refreshAll();
    } catch (e) {
      setError(e instanceof Error ? e.message : "Market sync failed");
    } finally { setLoading(false); }
  };

  const handlePriceSelected = async (bondId: string) => {
    if (!bondId) return;
    setLoading(true);
    setError(null);
    try {
      const [pRes, sched] = await Promise.all([priceBond({ bond_id: bondId }), getBondSchedule(bondId)]);
      setPricing(pRes);
      setSchedule(sched);
      const qBase = Number(baseDemand) || 50_000_000;
      const quantities = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0].map((m) => Math.round(qBase * m).toString());
      setSimResults(await simulateElasticity({
        spec: { base_price: pRes.clean_price, base_demand: baseDemand, price_elasticity: elasticity, order_quantity: baseDemand, liquidity_impact_bps: liquidityBps },
        modified_duration: pRes.modified_duration, base_ytm: pRes.ytm, quantities,
      }));
      setRuns(await listRuns());
    } catch (e) {
      setError(e instanceof Error ? e.message : "Pricing failed");
    } finally { setLoading(false); }
  };

  return (
    <div className="min-h-screen bg-[#F7F8FA] text-[#111827] font-sans antialiased">
      <HeaderBar health={health} loading={loading} onSyncMarket={handleSyncMarket} />
      <main className="max-w-7xl mx-auto px-6 py-6 space-y-6">
        {error && <div className="p-3 rounded-md bg-[#FEF2F2] border border-[#FECACA] text-[#991B1B] text-xs">{error}</div>}
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <YieldCurveChart market={market} />
          <BondValuationPanel bonds={bonds} selectedBondId={selectedBondId} onSelectBond={setSelectedBondId} onPrice={handlePriceSelected} pricing={pricing} loading={loading} />
        </div>
        <ElasticitySimulator elasticity={elasticity} baseDemand={baseDemand} liquidityBps={liquidityBps} onElasticityChange={setElasticity} onBaseDemandChange={setBaseDemand} onLiquidityBpsChange={setLiquidityBps} simResults={simResults} />
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <CashFlowTable schedule={schedule} />
          <RunsTable runs={runs} />
        </div>
      </main>
    </div>
  );
}

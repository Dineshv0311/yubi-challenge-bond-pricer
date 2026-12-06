import type { ElasticityImpact } from "@/lib/types";

interface ElasticitySimulatorProps {
  elasticity: number;
  baseDemand: string;
  liquidityBps: number;
  onElasticityChange: (val: number) => void;
  onBaseDemandChange: (val: string) => void;
  onLiquidityBpsChange: (val: number) => void;
  simResults: ElasticityImpact[];
}

export function ElasticitySimulator({
  elasticity,
  baseDemand,
  liquidityBps,
  onElasticityChange,
  onBaseDemandChange,
  onLiquidityBpsChange,
  simResults,
}: ElasticitySimulatorProps) {
  return (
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
              onChange={(e) => onElasticityChange(Number(e.target.value))}
              className="w-20 rounded-md bg-[#F9FAFB] border border-[#D1D5DB] px-2 py-1 font-mono"
            />
          </label>
          <label className="flex items-center gap-2">
            <span>Base Demand:</span>
            <input
              type="text"
              value={baseDemand}
              onChange={(e) => onBaseDemandChange(e.target.value)}
              className="w-28 rounded-md bg-[#F9FAFB] border border-[#D1D5DB] px-2 py-1 font-mono"
            />
          </label>
          <label className="flex items-center gap-2">
            <span>Liquidity Impact (bps):</span>
            <input
              type="number"
              value={liquidityBps}
              onChange={(e) => onLiquidityBpsChange(Number(e.target.value))}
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
                  <td className="py-2 pr-4">{s.yield_semi_elasticity.toFixed(2)}</td>
                  <td className="py-2 pr-4 font-semibold text-[#111827]">{s.clearing_price}</td>
                  <td className={`py-2 pr-4 ${s.price_impact_bps < 0 ? "text-[#B91C1C]" : "text-[#15803D]"}`}>
                    {s.price_impact_bps.toFixed(2)}
                  </td>
                  <td className="py-2 pr-4">{(s.clearing_yield * 100).toFixed(4)}%</td>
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
  );
}

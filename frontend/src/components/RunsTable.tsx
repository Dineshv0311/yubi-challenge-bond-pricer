import type { PricingRunSummary } from "@/lib/types";

export function RunsTable({ runs }: { runs: PricingRunSummary[] }) {
  return (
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
                <td className="py-1.5 text-[#4B5563]">{r.id.slice(0, 8)}...</td>
                <td className="py-1.5">{r.total_bonds}</td>
                <td className="py-1.5">
                  {Math.round(r.throughput_bonds_per_sec).toLocaleString()}/s
                </td>
                <td className="py-1.5">{r.latency_p50_us.toFixed(1)}</td>
                <td className="py-1.5">{r.latency_p99_us.toFixed(1)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

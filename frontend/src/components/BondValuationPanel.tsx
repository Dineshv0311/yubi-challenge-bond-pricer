import type { BondTermSheet, PricingResult } from "@/lib/types";

interface BondValuationPanelProps {
  bonds: BondTermSheet[];
  selectedBondId: string;
  onSelectBond: (id: string) => void;
  onPrice: (id: string) => void;
  pricing: PricingResult | null;
  loading: boolean;
}

export function BondValuationPanel({
  bonds,
  selectedBondId,
  onSelectBond,
  onPrice,
  pricing,
  loading,
}: BondValuationPanelProps) {
  return (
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
          onChange={(e) => onSelectBond(e.target.value)}
          className="flex-1 rounded-md bg-[#F9FAFB] border border-[#D1D5DB] px-3 py-1.5 text-xs text-[#111827] focus:outline-none focus:border-[#0F4C81]"
        >
          {bonds.length === 0 && <option value="">No bonds synced</option>}
          {bonds.map((b) => (
            <option key={b.id} value={b.id}>
              {b.id} ({b.currency} &middot; {b.day_count} &middot; {b.frequency})
            </option>
          ))}
        </select>
        <button
          onClick={() => onPrice(selectedBondId)}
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
          <MetricCard label="YTM / YTW" value={`${(pricing.ytm * 100).toFixed(4)}%`} />
          <MetricCard label="Z-Spread" value={`${pricing.z_spread_bps.toFixed(2)} bps`} />
          <MetricCard label="Mod. Duration" value={pricing.modified_duration.toFixed(4)} />
          <MetricCard label="DV01" value={pricing.dv01.toFixed(5)} />
          <MetricCard label="Convexity" value={pricing.convexity.toFixed(3)} />
        </div>
      ) : (
        <p className="text-xs text-[#6B7280] py-10 text-center">
          Select an instrument and click &ldquo;Price Bond&rdquo; to compute valuation.
        </p>
      )}
    </section>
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

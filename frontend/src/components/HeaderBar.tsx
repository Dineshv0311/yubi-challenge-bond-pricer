import type { HealthResponse } from "@/lib/types";

interface HeaderBarProps {
  health: HealthResponse | null;
  loading: boolean;
  onSyncMarket: () => void;
}

export function HeaderBar({ health, loading, onSyncMarket }: HeaderBarProps) {
  const isHealthy = health?.status === "ok";

  return (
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
            onClick={onSyncMarket}
            disabled={loading}
            className="px-3.5 py-1.5 rounded-md bg-[#111827] hover:bg-[#1F2937] disabled:opacity-50 text-xs font-medium text-white transition cursor-pointer"
          >
            {loading ? "Syncing..." : "Sync Live Treasury Feed"}
          </button>
        </div>
      </div>
    </header>
  );
}

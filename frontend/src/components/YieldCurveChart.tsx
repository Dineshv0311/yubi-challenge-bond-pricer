import type { CurvePoint, MarketSnapshot } from "@/lib/types";

export function YieldCurveChart({ market }: { market: MarketSnapshot | null }) {
  return (
    <section className="rounded-lg bg-white border border-[#E5E7EB] p-5 space-y-4">
      <div className="flex items-center justify-between border-b border-[#F3F4F6] pb-3">
        <h2 className="text-sm font-semibold text-[#111827]">
          Benchmark Zero Curve
        </h2>
        <span className="text-xs font-mono text-[#6B7280]">
          {market ? `${market.curve_name} (${market.valuation_date})` : "Not synced"}
        </span>
      </div>
      {market && market.curve_points.length > 0 ? (
        <CurveSvg points={market.curve_points} />
      ) : (
        <p className="text-xs text-[#6B7280] py-14 text-center">
          Click &ldquo;Sync Live Treasury Feed&rdquo; to load real-time rates.
        </p>
      )}
    </section>
  );
}

function CurveSvg({ points }: { points: CurvePoint[] }) {
  const [w, h, pad] = [520, 190, 32];
  const maxT = Math.max(...points.map((p) => p.tenor_years), 1);
  const rates = points.map((p) => p.zero_rate * 100);
  const minR = Math.min(...rates) - 0.25;
  const spanR = Math.max(Math.max(...rates) + 0.25 - minR, 0.5);

  const coords = points.map((p) => ({
    x: pad + (p.tenor_years / maxT) * (w - 2 * pad),
    y: h - pad - ((p.zero_rate * 100 - minR) / spanR) * (h - 2 * pad),
    p,
  }));
  const pathD = coords
    .map((c, i) => `${i === 0 ? "M" : "L"} ${c.x.toFixed(1)} ${c.y.toFixed(1)}`)
    .join(" ");

  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="w-full h-48">
      <line x1={pad} y1={h - pad} x2={w - pad} y2={h - pad} stroke="#E5E7EB" strokeWidth="1" />
      <line x1={pad} y1={pad} x2={pad} y2={h - pad} stroke="#E5E7EB" strokeWidth="1" />
      <path d={pathD} fill="none" stroke="#0F4C81" strokeWidth="2" />
      {coords.map((c, i) => (
        <g key={i}>
          <circle cx={c.x} cy={c.y} r="3.5" fill="#0F4C81" />
          <text x={c.x} y={c.y - 8} textAnchor="middle" fill="#111827" fontSize="10" fontFamily="monospace">
            {(c.p.zero_rate * 100).toFixed(2)}%
          </text>
          <text x={c.x} y={h - 12} textAnchor="middle" fill="#6B7280" fontSize="10" fontFamily="monospace">
            {c.p.tenor_years}Y
          </text>
        </g>
      ))}
    </svg>
  );
}

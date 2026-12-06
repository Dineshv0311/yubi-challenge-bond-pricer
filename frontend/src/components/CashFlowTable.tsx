import type { CashFlow } from "@/lib/types";

export function CashFlowTable({ schedule }: { schedule: CashFlow[] }) {
  return (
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
  );
}

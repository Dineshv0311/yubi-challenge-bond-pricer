# Submission Header: Problem 1 – High-Precision Bond Pricing Engine

- **Candidate Name:** [Your Full Name]
- **Institution & Roll Identifier:** [College Name | Roll Number]
- **GitHub Repository Link:** [Public GitHub Repository URL]
- **Target Commit Hash:** [Exact 7-to-40 character SHA]

---

## 1. Problem Definition
Institutional fixed-income platforms require a deterministic, high-throughput pricing engine capable of valuing heterogeneous debt instruments (fixed, floating, zero-coupon, step-up, amortizing, callable) under strict financial math conventions. Beyond static valuation, primary issuances and secondary block trades require modeling price elasticity of demand to quantify clearing prices and liquidity concessions.

## 2. Solution Approach with Use Case
1. **Market Ingestion:** Load a `MarketSnapshot` (zero-rate curve tenors, settlement lag `T+N`, holiday calendar) and `BondTermSheet[]` JSON.
2. **Schedule & Accrual:** Generate deterministic cash-flow schedules with stub periods, amortization, and step-up/capped-floating coupons.
3. **Valuation & Risk:** Compute Clean/Dirty Price, Accrued Interest, YTM, YTW, Z-Spread, Macaulay/Modified Duration, DV01, and Convexity.
4. **Demand Elasticity:** Evaluate institutional block-clearing price, yield semi-elasticity, and proceeds.

**Decision Trade-off:** Chose Rust with hybrid `Decimal`/`f64` representation over pure `f64` (risks monetary rounding drift) or pure `Decimal` transcendental math (100x slower for YTM/Z-spread root finding).

## 3. User Interface Design
Provides a structured CLI (`run`, `bench`) outputting tabular per-bond valuation, indented elasticity impact breakdowns, and JSON batch telemetry (`p50`/`p95`/`p99` latency and throughput) for automated grading and CI pipelines.

## 4. System Architecture & Technical Approach
- **Financial Math & Curves (`daycount.rs`, `calendar.rs`, `curve.rs`):** Implements `ACT/360`, `ACT/365F`, `ACT/ACT_ISDA` (leap-year split), `ACT/ACT_ICMA`, `30/360_US` (EOM rules), and `30E/360`. Curve discounting uses piecewise log-linear discount-factor interpolation (`O(log N)` binary search) with flat zero-rate extrapolation.
- **Data Structures & Solvers (`types.rs`, `pricer.rs`):** Uses `rust_decimal::Decimal` (128-bit base-10) for cash flows, accrued interest, and clean/dirty parity. YTM and Z-spread use a safeguarded hybrid Newton-Raphson + Bisection solver (`tol = 1e-12`, max 100 iterations), guaranteeing convergence even on steep or amortizing schedules.
- **Elasticity (`elasticity.rs`):** Models iso-elastic demand $Q(P) = Q_0 (P/P_0)^\varepsilon$ with excess-demand liquidity concessions and duration-linked yield semi-elasticity.
- **Parallelism (`engine.rs`):** Stateless `PricingEngine` fans out across bonds via `rayon::par_iter()`, preserving input order without locks or shared mutable state.

## 5. Invariants, Concurrency & Edge Conditions
- **Guaranteed Invariants:**
  - Exact `Dirty == Clean + Accrued` `Decimal` parity.
  - Strict price-yield monotonicity ($\partial P / \partial y < 0$).
  - Par bond parity (Coupon = YTM on coupon date $\implies$ Clean = 100.000000).
  - Bit-for-bit determinism between parallel (`rayon`) and sequential execution.
  - Total amortized principal equals `face_value`.
- **Edge & Adversarial Cases Tested (`tests/pricing_invariants.rs`):** Leap-year `ACT/ACT_ISDA` boundaries, `30/360` Feb-29/28 EOM rules, `ModifiedFollowing` month-end rollbacks, short stubs, settlement-on/after-maturity rejection, and 1,000 randomized bonds.

## 6. Empirical Benchmarks & Performance Metrics
Executed on Windows x86_64 (`cargo run --release --locked -- run`, 5-bond heterogeneous portfolio & 10,000-bond stress batch, `T+1` settlement, `INR_GSEC_BENCHMARK_2026` curve):
- **Sample Batch (5 bonds):** `0.54 ms` total, `p50 = 44.0 µs`, `p95 = 51.0 µs`, `p99 = 51.0 µs`, `0` failures.
- **Stress Batch (10,000 bonds):** `6.52 ms` total, **`1,533,483` bonds/sec**, `p50 = 8.0 µs`, `p95 = 13.2 µs`, `p99 = 92.0 µs`, `0` failures.
- **Test Suite:** 8/8 unit, edge-case, and 1,000-bond invariant tests pass in `0.01s`.

## 7. Trade-Off Analysis & Scalability Limits
- **Trade-offs:** Static curve snapshots and in-memory term sheets maximize cache locality and throughput at the cost of requiring external orchestration for streaming market ticks.
- **10x Scale Bottlenecks & Remediation:** At 100k+ bonds/batch, `Vec<CashFlow>` heap allocations per bond and JSON deserialization dominate runtime. Remediation: pre-allocate arena/scratch buffers per worker thread, switch ingestion to zero-copy binary/Arrow IPC, and shard portfolios across stateless gRPC workers.

## 8. AI Assistance Audit Log (Mandatory)
- **Tools Utilized:** Antigravity AI engineering assistant (Gemini 4 Hydrogen).
- **Flawed Logic & Fix:** During initial implementation of `compute_ytw` in `src/pricer.rs`, the AI matched call dates against `cf.payment_date <= opt.date`. When a call date (`2028-07-01`) fell on a Saturday, `ModifiedFollowing` shifted `payment_date` to Monday (`2028-07-03`), causing the call-date cash flow to be skipped and producing an invalid YTW of `-84.99%` on `INFRA-AMORT-30`. **Diagnosis & Fix:** Aligned call truncation against `cf.accrual_end <= opt.date` and added explicit redemption of remaining notional at `opt.date`, yielding a valid `4.9803%` YTW.

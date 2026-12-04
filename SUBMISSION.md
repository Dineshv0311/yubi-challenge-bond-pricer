# Submission Header: Problem 1 – High-Precision Bond Pricing Engine

- **Candidate Name:** Dinesh V
- **Institution & Roll Identifier:** VIT Chennai | 23BRS1412
- **GitHub Repository Link:** https://github.com/Dineshv0311/yubi-challenge-bond-pricer
- **Target Commit Hash:** Frozen at submitted `main` HEAD SHA (verified at submission)

---

## 1. Problem Definition
Institutional fixed-income platforms require a deterministic, high-throughput pricing engine capable of valuing heterogeneous debt instruments (fixed, floating, zero-coupon, step-up, amortizing, callable) under strict financial math conventions. Beyond static valuation, primary issuances and secondary block trades require modeling price elasticity of demand to quantify clearing prices and liquidity concessions.

## 2. Solution Approach with Use Case
1. **Live Market Ingestion:** `market-feed` (`tokio` + `reqwest`) fetches live US Treasury rates and instruments (or ingests out-of-sample JSON files).
2. **Schedule & Accrual:** `pricing-core` generates deterministic cash-flow schedules with stub periods, amortization, and step-up/capped-floating coupons.
3. **Valuation & Risk:** Computes Clean/Dirty Price, Accrued Interest, YTM, YTW, Z-Spread, Macaulay/Modified Duration, DV01, and Convexity.
4. **Demand Elasticity & Persistence:** Evaluates block-clearing price and yield semi-elasticity; `api` + `db` + `cache` persist runs into partitioned PostgreSQL tables with Redis caching.

**Decision Trade-off:** Chose Rust with hybrid `Decimal`/`f64` representation over pure `f64` (risks monetary rounding drift) or pure `Decimal` transcendental math (100x slower for YTM/Z-spread root finding).

## 3. User Interface Design
Provides both a `clap` CLI (`run`, `sync-market`, `bench`, `migrate`, `serve`) and a Next.js 16 + Tailwind CSS institutional workbench (`frontend/`) featuring a live SVG yield-curve chart, bond valuation cards, demand-elasticity simulator, cash-flow schedule, and persisted run telemetry.

## 4. System Architecture & Technical Approach
- **Modular Workspace (`crates/`):** Separates pure deterministic math (`pricing-core`) from async I/O (`market-feed`, `db`, `cache`, `api`).
- **Financial Math & Curves:** Implements `ACT/360`, `ACT/365F`, `ACT/ACT_ISDA`, `ACT/ACT_ICMA`, `30/360_US`, and `30E/360`. Curve discounting uses piecewise log-linear discount-factor interpolation (`O(log N)` binary search) with flat zero-rate extrapolation.
- **Solvers & Elasticity:** Uses `rust_decimal::Decimal` (128-bit base-10) for cash flows, accrued interest, and clean/dirty parity, paired with a safeguarded hybrid Newton-Raphson + Bisection solver (`tol = 1e-12`, max 100 iterations). Elasticity models iso-elastic demand $Q(P) = Q_0 (P/P_0)^\varepsilon$ with excess-demand liquidity concessions.
- **Data & Parallelism:** `rayon::par_iter()` fans out batch pricing lock-free. PostgreSQL 16 uses Row-Level Security (`app.current_tenant_id`), monthly `RANGE (created_at)` partitioning on `pricing_results`, and bulk `UNNEST` inserts (zero N+1 queries).

## 5. Invariants, Concurrency & Edge Conditions
- **Guaranteed Invariants:** Exact `Dirty == Clean + Accrued` `Decimal` parity; strict price-yield monotonicity ($\partial P / \partial y < 0$); par bond parity; bit-for-bit parallel vs. sequential determinism; total amortized principal equals `face_value`.
- **Edge & Adversarial Cases Tested (`tests/pricing_invariants.rs`):** Leap-year `ACT/ACT_ISDA` boundaries, `30/360` Feb-29/28 EOM rules, `ModifiedFollowing` month-end rollbacks, short stubs, settlement-on/after-maturity rejection, and 1,000 randomized bonds.

## 6. Empirical Benchmarks & Performance Metrics
Executed on Windows x86_64 (`cargo run --release --locked`, live `US_TREASURY_LIVE_2026-10-31` curve, `T+1` settlement):
- **Live Treasury Batch (4 bonds):** `0.78 ms` total, `p50 = 25.5 µs`, `p95 = 72.8 µs`, `0` failures.
- **Stress Batch (10,000 bonds):** `6.44 ms` total, **`1,551,807` bonds/sec**, `p50 = 6.5 µs`, `p95 = 21.6 µs`, `p99 = 43.9 µs`, `0` failures.
- **Test Suite:** 8/8 unit, edge-case, and 1,000-bond invariant tests pass in `0.01s` (verified both locally and inside Docker `tester` stage).

## 7. Trade-Off Analysis & Scalability Limits
- **Trade-offs:** Static curve snapshots and in-memory term sheets maximize cache locality and throughput over live per-tick streaming; Redis Streams queues handle async 100k+ batch jobs without slowing synchronous `<10ms` requests.
- **10x Scale Bottlenecks & Remediation:** At 100k+ bonds/batch, `Vec<CashFlow>` heap allocations and JSON parsing dominate. Remediation: thread-local arena buffers, zero-copy Arrow IPC ingestion, and horizontal sharding across stateless `api` workers.

## 8. AI Assistance Audit Log (Mandatory)
- **Tools Utilized:** Antigravity AI engineering assistant (Gemini 4 Hydrogen).
- **Flawed Logic & Fix:** Initial `compute_ytw` matched call dates against `cf.payment_date <= opt.date`. When a call date (`2028-07-01`) fell on a Saturday, `ModifiedFollowing` shifted `payment_date` to Monday (`2028-07-03`), skipping the call-date cash flow and producing `-84.99%` YTW on `INFRA-AMORT-30`. **Fix:** Aligned truncation against `cf.accrual_end <= opt.date` and explicitly redeemed remaining notional at `opt.date`, yielding `4.9803%` YTW.

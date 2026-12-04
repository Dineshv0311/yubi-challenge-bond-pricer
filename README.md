# Yubi High-Precision Bond Pricing Engine

**Problem Statement 1 — High-Precision Bond Pricing Engine**  
A deterministic, high-throughput fixed-income bond pricing, risk analytics, and demand-elasticity engine built in Rust.

## One-Command Execution Routine

Run end-to-end on the sample evaluation dataset (completes in < 3 minutes, typically < 2 seconds after build):

```bash
docker build -t yubi-bond-pricer . && docker run --rm yubi-bond-pricer
```

Or natively with Cargo / Make:

```bash
make run
```

To run the full unit, edge-case, and invariant test suite:

```bash
make test
```

## Architectural Execution Flow

```
MarketSnapshot (JSON) + BondTermSheet[] (JSON)
        │
        ▼
[HolidayCalendar & ZeroCurve]  ──► Log-linear discount factor interpolation + flat extrapolation
        │
        ▼
[CashFlow Schedule Generator]  ──► Fixed / Floating (Cap/Floor) / Step-Up / Zero / Amortizing / Stubs
        │                          Exact 128-bit Decimal monetary & coupon arithmetic
        ▼
[Deterministic Pricer & Solver] ─► Clean/Dirty/Accrued parity, Hybrid Newton-Raphson + Bisection YTM/YTW/Z-Spread
        │                          Macaulay & Modified Duration, DV01, Convexity
        ▼
[Elasticity-of-Demand Model]   ──► Iso-elastic clearing price, liquidity concession, yield semi-elasticity
        │
        ▼
[Rayon Parallel Batch Engine]  ──► Deterministic order-preserving parallel evaluation + p50/p95/p99 metrics
```

## Repository Layout

```
.
├── Cargo.toml                  # Crate manifest with pinned dependency versions
├── Cargo.lock                  # Reproducible dependency lockfile
├── Dockerfile                  # Multi-stage reproducible build & test container
├── Makefile                    # One-command run, test, bench, and docker targets
├── README.md                   # Architecture & execution instructions
├── SUBMISSION.md               # Concise technical engineering write-up (<= 800 words)
├── data/
│   ├── sample_market.json      # Benchmark INR G-Sec zero curve & holiday calendar
│   └── sample_bonds.json       # Fixed, Floating, Step-Up Amortizing Callable, and Zero-Coupon bonds
├── src/
│   ├── lib.rs
│   ├── main.rs                 # CLI entrypoint (`run`, `bench`)
│   ├── types.rs                # Domain models & term-sheet schema
│   ├── error.rs                # Typed error hierarchy
│   ├── daycount.rs             # ACT/360, ACT/365F, ACT/ACT (ISDA & ICMA), 30/360 US, 30E/360
│   ├── calendar.rs             # Following, Modified Following, Preceding, Unadjusted + clamped month math
│   ├── schedule.rs             # Cash-flow schedule generator (stubs, step-ups, floaters, amortization)
│   ├── curve.rs                # Zero-rate curve interpolation & discounting
│   ├── elasticity.rs           # Price elasticity of demand & block-clearing impact
│   ├── pricer.rs               # Deterministic pricer, YTM/YTW/Z-spread solvers, duration/DV01/convexity
│   └── engine.rs               # Parallel batch pricing engine & latency percentile telemetry
└── tests/
    └── pricing_invariants.rs   # Unit, edge-case, and 1,000-bond randomized invariant tests
```

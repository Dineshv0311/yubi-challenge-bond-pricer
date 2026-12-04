# Yubi High-Precision Bond Pricing Engine

**Problem Statement 1 — High-Precision Bond Pricing Engine**  
A deterministic, high-throughput fixed-income bond pricing, live market-feed, and demand-elasticity platform built with a modular Rust Cargo Workspace, Axum REST API, PostgreSQL 16 (SQLx + RLS + Range Partitions), Redis 7 (cache + Streams worker), and a Next.js 16 + Tailwind CSS workbench.

## One-Command Execution Routine

Run end-to-end on the sample evaluation dataset in a single command (builds & runs within 3 minutes):

```bash
docker build -t yubi-bond-pricer . && docker run --rm yubi-bond-pricer
```

Or natively with Make / Cargo (fetches live US Treasury rates via `tokio` + `reqwest`, or falls back to `data/` if offline):

```bash
make run
```

To run the full unit, edge-case, and invariant test suite:

```bash
make test
```

To launch the full production stack (PostgreSQL 16, Redis 7, Axum REST API + Redis Streams worker):

```bash
docker compose up --build -d
```

## Architectural Execution Flow

```text
Live US Treasury API (tokio + reqwest) / File Input (JSON)
        │
        ▼
[market-feed]  ──► Dynamic MarketSnapshot + BondTermSheet[] (zero hardcoded rates)
        │
        ▼
[pricing-core] ──► HolidayCalendar & ZeroCurve (log-linear DF interpolation)
        │          CashFlow Schedule (Fixed, Floating, StepUp, Zero, Stubs, Amortizing)
        │          Exact 128-bit Decimal parity + Hybrid Newton-Raphson/Bisection (YTM/YTW/Z-Spread)
        │          Elasticity-of-Demand Model + Rayon Parallel Batch Engine
        ▼
[db + cache]   ──► PostgreSQL 16 (RLS, monthly partitioned pricing_results, bulk UNNEST)
        │          Redis 7 (snapshot cache + Redis Streams async job queue)
        ▼
[api + ui]     ──► Axum REST API (:8080) + Next.js 16 Institutional Workbench (:3000)
```

## Repository Layout

```text
.
├── Cargo.toml                  # Workspace manifest & pinned versions
├── Cargo.lock                  # Reproducible dependency lockfile
├── Dockerfile                  # Multi-stage build (tester -> builder -> runtime)
├── docker-compose.yml          # PostgreSQL 16, Redis 7, tester, and Axum API
├── Makefile                    # One-command run, test, bench, and docker targets
├── README.md                   # Architecture & execution instructions
├── SUBMISSION.md               # Technical engineering write-up (<= 800 words)
├── docs/                       # Detailed Architecture, REST API, and DB Schema specs
├── crates/
│   ├── pricing-core/           # Pure deterministic financial math & elasticity
│   ├── market-feed/            # Async tokio + reqwest live US Treasury feed
│   ├── db/                     # SQLx PostgreSQL repository (RLS, partitions, bulk UNNEST)
│   ├── cache/                  # Redis 7 caching & Redis Streams job queue
│   └── api/                    # Axum REST API & background queue worker
├── frontend/                   # Next.js 16 + Tailwind CSS v4 workbench
├── data/                       # Sample market curve & heterogeneous bond term sheets
├── src/main.rs                 # Clap CLI (`run`, `sync-market`, `bench`, `migrate`, `serve`)
└── tests/pricing_invariants.rs # Unit, edge-case, and 1,000-bond invariant tests
```

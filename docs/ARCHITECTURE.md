# Modular Workspace Architecture

## 1. Cargo Workspace & Frontend Layout

```text
yubi-challenge-/
├── Cargo.toml                 # Workspace root + main binary crate
├── Cargo.lock                 # Pinned dependency lockfile
├── docker-compose.yml         # PostgreSQL 16, Redis 7, Rust API/Worker, Next.js Frontend
├── Dockerfile                 # Multi-stage Rust build (tester -> builder -> runtime)
├── README.md                  # Required root README
├── SUBMISSION.md              # Required root technical write-up (<= 800 words)
├── docs/                      # Design & specification documents
│   ├── ARCHITECTURE.md
│   ├── API_SPEC.md
│   └── DB_SCHEMA.md
├── crates/
│   ├── pricing-core/          # Pure deterministic math (zero I/O)
│   ├── market-feed/           # Async tokio + reqwest live Treasury/bond feeds
│   ├── db/                    # PostgreSQL SQLx pool, RLS context, bulk queries, partitions
│   ├── cache/                 # Redis 7 caching & Redis Streams async job queue
│   └── api/                   # Axum REST API + background queue worker
├── frontend/                  # Next.js 16 + Tailwind CSS dashboard
├── src/
│   └── main.rs                # Clap CLI (`run`, `bench`, `sync-market`, `serve`, `migrate`)
└── tests/
    └── pricing_invariants.rs  # Unit, edge-case, and 1,000-bond invariant verification suite
```

## 2. When Queue Workers Are Used vs. Synchronous Execution
- **Synchronous In-Process (`rayon`):** Single-bond pricing and interactive batches (< 10k bonds) execute in ~8 µs/bond directly in memory without queue serialization overhead.
- **Async Queue Worker (Redis Streams + Tokio):** Large portfolio batch jobs (100k+ bonds) and scheduled/triggered external `market-feed` HTTP syncs are enqueued to Redis Streams so Axum handlers return `202 Accepted` immediately without blocking HTTP threads.

# Database Schema Design (PostgreSQL + SQLx)

Engine: **PostgreSQL 16** (`postgres:16-alpine`) with **SQLx**, **Row-Level Security (RLS)**, **Range Partitioning**, and **Bulk Queries (Zero N+1)**.

---

## 1. Why Each Index Exists
- `idx_market_snapshots_val_date (tenant_id, valuation_date DESC, created_at DESC)`: Powers `GET /api/v1/market/latest` with an index-only backward scan instead of a full table scan.
- `idx_bonds_tenant_currency_maturity (tenant_id, currency, maturity_date)`: Accelerates filtered portfolio queries (`WHERE tenant_id = $1 AND currency = $2`) and maturity-ladder sorting.
- `idx_pricing_results_bond_run (tenant_id, bond_id, run_id)`: Enables fast joins between `pricing_runs`, `pricing_results`, and `bonds` without scanning historical partitions.

## 2. Avoiding N+1 Queries
- **Batch Reads:** Fetch `pricing_runs` + `pricing_results` via single `JOIN` or `WHERE run_id = ANY($1)` queries—never per-row loops.
- **Batch Writes:** Persist 10,000+ `pricing_results` in a single `UNNEST($1::uuid[], ...)` bulk `INSERT` rather than `N` round-trips.

## 3. Row-Level Security (RLS)
Every tenant-scoped table enforces isolation at the PostgreSQL layer:
```sql
ALTER TABLE bonds ENABLE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_bonds ON bonds
    USING (tenant_id = current_setting('app.current_tenant_id', true)::uuid);
```
Axum middleware sets `SET LOCAL app.current_tenant_id = '<uuid>'` inside each request transaction.

## 4. Schema & Partitioning

```sql
CREATE EXTENSION IF NOT EXISTS "pgcrypto";

CREATE TABLE IF NOT EXISTS market_snapshots (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL,
    source          TEXT NOT NULL,
    valuation_date  DATE NOT NULL,
    settlement_days INTEGER NOT NULL DEFAULT 1,
    curve_name      TEXT NOT NULL,
    curve_points    JSONB NOT NULL,
    holidays        JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_market_snapshots_val_date
    ON market_snapshots (tenant_id, valuation_date DESC, created_at DESC);

CREATE TABLE IF NOT EXISTS bonds (
    id              TEXT NOT NULL,
    tenant_id       UUID NOT NULL,
    currency        TEXT NOT NULL,
    face_value      NUMERIC(24, 8) NOT NULL,
    issue_date      DATE NOT NULL,
    maturity_date   DATE NOT NULL,
    frequency       TEXT NOT NULL,
    day_count       TEXT NOT NULL,
    business_day    TEXT NOT NULL,
    term_sheet_json JSONB NOT NULL,
    source          TEXT NOT NULL DEFAULT 'manual',
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id)
);

CREATE INDEX IF NOT EXISTS idx_bonds_tenant_currency_maturity
    ON bonds (tenant_id, currency, maturity_date);

CREATE TABLE IF NOT EXISTS pricing_runs (
    id                       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id                UUID NOT NULL,
    snapshot_id              UUID NOT NULL REFERENCES market_snapshots(id),
    status                   TEXT NOT NULL DEFAULT 'completed', -- queued | running | completed | failed
    total_bonds              INTEGER NOT NULL,
    succeeded                INTEGER NOT NULL,
    failed                   INTEGER NOT NULL,
    total_elapsed_ms         DOUBLE PRECISION NOT NULL,
    throughput_bonds_per_sec DOUBLE PRECISION NOT NULL,
    latency_p50_us           DOUBLE PRECISION NOT NULL,
    latency_p95_us           DOUBLE PRECISION NOT NULL,
    latency_p99_us           DOUBLE PRECISION NOT NULL,
    created_at               TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Partitioned by month on created_at for 10x+ historical scale & fast partition pruning
CREATE TABLE IF NOT EXISTS pricing_results (
    id                  UUID NOT NULL DEFAULT gen_random_uuid(),
    tenant_id           UUID NOT NULL,
    run_id              UUID NOT NULL REFERENCES pricing_runs(id) ON DELETE CASCADE,
    bond_id             TEXT NOT NULL,
    settlement_date     DATE NOT NULL,
    clean_price         NUMERIC(24, 6) NOT NULL,
    dirty_price         NUMERIC(24, 6) NOT NULL,
    accrued_interest    NUMERIC(24, 6) NOT NULL,
    ytm                 DOUBLE PRECISION NOT NULL,
    ytw                 DOUBLE PRECISION NOT NULL,
    z_spread_bps        DOUBLE PRECISION NOT NULL,
    macaulay_duration   DOUBLE PRECISION NOT NULL,
    modified_duration   DOUBLE PRECISION NOT NULL,
    dv01                DOUBLE PRECISION NOT NULL,
    convexity           DOUBLE PRECISION NOT NULL,
    elasticity_json     JSONB,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (id, created_at)
) PARTITION BY RANGE (created_at);

CREATE TABLE IF NOT EXISTS pricing_results_2026_12
    PARTITION OF pricing_results
    FOR VALUES FROM ('2026-12-01') TO ('2027-01-01');

CREATE TABLE IF NOT EXISTS pricing_results_default
    PARTITION OF pricing_results DEFAULT;

CREATE INDEX IF NOT EXISTS idx_pricing_results_bond_run
    ON pricing_results (tenant_id, bond_id, run_id);
```

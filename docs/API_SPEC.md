# REST API Specification (Axum)

Base URL: `/api/v1`  
Content-Type: `application/json`

---

## 1. Health & Telemetry

### `GET /api/v1/health`
Returns service status, DB connectivity, and latest market snapshot timestamp.
- **Response `200 OK`:**
```json
{
  "status": "ok",
  "db": "connected",
  "latest_market_date": "2026-10-31"
}
```

---

## 2. Live Market Data

### `POST /api/v1/market/sync`
Triggers an async `tokio` + `reqwest` fetch from the configured live market feed (e.g., US Treasury Fiscal Data API), persists the `MarketSnapshot` and live `BondTermSheet`s into SQLx, and returns the synced snapshot.
- **Request Body (optional):**
```json
{
  "provider": "treasury_fiscaldata"
}
```
- **Response `200 OK`:** `MarketSnapshot` + count of synced instruments.

### `GET /api/v1/market/latest`
Fetches the most recent persisted `MarketSnapshot` from the database.

---

## 3. Bonds & Term Sheets

### `GET /api/v1/bonds`
Lists all stored bond term sheets (supports `?currency=USD&limit=50`).

### `POST /api/v1/bonds`
Validates and persists a new `BondTermSheet` (Fixed, Floating, StepUp, Zero, Bullet/Amortizing).

### `GET /api/v1/bonds/{id}`
Returns a single `BondTermSheet` by ID.

### `GET /api/v1/bonds/{id}/schedule`
Generates and returns the deterministic `CashFlow[]` schedule for `{id}` without mutating state.

---

## 4. Pricing, Batch & Demand Elasticity

### `POST /api/v1/price`
Prices a single bond (either by `bond_id` from DB or inline `BondTermSheet`) against the latest (or specified `snapshot_id`) market curve, persists the `PricingResult`, and returns it.
- **Response `200 OK`:** `PricingResult` (clean/dirty/accrued, YTM, YTW, Z-spread, duration, DV01, convexity, optional `ElasticityImpact`).

### `POST /api/v1/price/batch`
Prices an array of `BondTermSheet`s in parallel using `rayon`, returning `results[]` + `BatchMetrics` (`total_elapsed_ms`, `throughput_bonds_per_sec`, `p50`, `p95`, `p99` in µs).

### `POST /api/v1/elasticity/simulate`
Evaluates demand elasticity across a sweep of `order_quantity` values for a bond, returning clearing price, price impact (bps), clearing yield, and proceeds for interactive charting.

---

## 5. Historical Runs

### `GET /api/v1/runs`
Lists recent batch/single pricing runs with timestamps and latency metrics.

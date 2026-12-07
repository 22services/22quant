# Strategy Lab: API contract (Rust engine ↔ web UI)

`q22 lab` starts a local web app (default `http://127.0.0.1:8822/lab?token=…`; the URL is
printed in the terminal). The engine is Rust (crate `q22-research`, module `factory`). The UI is
plain HTML/JS/CSS embedded in the binary. It is bilingual (EN / FR) and there is no build step.

## Auth
Every `/api/*` call needs the session token, passed either as `Authorization: Bearer <token>` or
as `?token=<token>`. The page reads `token` from its own URL.

## Routes
| Method | Path | Body / result |
|---|---|---|
| GET | `/lab` | `lab.html` |
| GET | `/lab.js`, `/lab.css` | assets |
| GET | `/vendor/lightweight-charts.js` | TradingView Lightweight Charts (already vendored) |
| GET | `/api/lab/state` | `LabState` (poll every 1 s) |
| POST | `/api/lab/run` | `{ "cost": "bps" \| "contract", "seed": 22 }` → `{ "ok": true }` or 409 if a run is already going |
| GET | `/api/lab/runs` | `[{ "name": "factory_20261207_101500.json", "modified": "…" }]` |
| GET | `/api/lab/run/{name}` | a saved `Result` |

## LabState
```json
{
  "status": "idle" | "running" | "done" | "error",
  "phase": "scout" | "builder" | "backtester" | "risk" | "statistician" | "devil" | "judge" | "portfolio" | null,
  "progress": 0.0,
  "log": [ { "t": "2026-12-07T10:15:00Z", "agent": "statistician", "en": "…", "fr": "…" } ],
  "data_ok": true,
  "data_hint": "run q22 databento … (shown when data_ok = false)",
  "error": null,
  "result": Result | null
}
```

## Result
```json
{
  "run_id": "20261207_101500", "cost": "bps", "seed": 22,
  "is":  { "from": "2010-06-07", "to": "2018-12-31", "days": 2178 },
  "oos": { "from": "2019-01-02", "to": "2026-07-09", "days": 1940 },
  "n_strategies": 2160,
  "dsr_benchmark_sr": 0.21,
  "agents": [
    { "id": "scout",        "in": 0,    "out": 40 },
    { "id": "builder",      "in": 40,   "out": 2160 },
    { "id": "backtester",   "in": 2160, "out": 1890 },
    { "id": "risk",         "in": 1890, "out": 900 },
    { "id": "statistician", "in": 900,  "out": 12 },
    { "id": "devil",        "in": 12,   "out": 4 },
    { "id": "judge",        "in": 4,    "out": 2 },
    { "id": "portfolio",    "in": 2,    "out": 2 }
  ],
  "funnel": [ { "gate": "trades",  "passed": 1890 },
              { "gate": "positive","passed": 610 }, … ],
  "strategies": [ Strategy, … ],
  "finalists":  [ Finalist, … ],
  "portfolio":  Portfolio | null,
  "verdict": "edge_found" | "no_edge"
}
```
* `strategies` holds the top 300 by IS t-stat, with every gate.
* Gate ids, in order: `trades` (n ≥ 150), `positive` (net R > 0), `t3` (t ≥ 3), `dsr`
  (Deflated Sharpe ≥ 0.95), `years` (≥ 60% positive years), `costs2` (still > 0 with costs ×2),
  `es` (same rule on ES > 0), `plateau` (median of stop/target siblings > 0), `drawdown` (IS max
  DD ≤ 8R), `oos` (out-of-sample t ≥ 2.3 and > 0).

Strategy:
```json
{ "id": 17, "name": "ORB 15m · follow · peer agrees · stop 0.25 ATR · 2R",
  "family": "orb", "entry": "ORB 15m follow", "filter": "peer_agree", "stop": "0.25ATR", "target": "2R",
  "n": 812, "per_year": 95.1, "mean_r": 0.071, "t": 3.4, "win": 0.41, "sr": 0.12, "dsr": 0.97,
  "years_pos": 0.78, "costs2_r": 0.03, "es_r": 0.05, "plateau_r": 0.04, "maxdd_r": 6.5,
  "gates": { "trades": true, "positive": true, … }, "stage": "devil" }
```
`stage` is the last agent the strategy got through.

Finalist:
```json
{ "id": 17, "name": "…", "is": Stats, "oos": Stats, "oos_pass": true,
  "years": [ { "year": 2019, "n": 90, "r": 7.2 } ],
  "equity": [ { "time": "2010-06-08", "value": 0.0 } ],
  "split": "2019-01-02" }
```
Stats = `{ n, mean_r, t, win, sr, maxdd_r, total_r }`. The equity is cumulative R by day across
IS and OOS; `split` marks the start of OOS.

Portfolio:
```json
{ "members": [17, 403], "oos": Stats,
  "usd_per_r": 250, "equity": [ { "time": "2019-01-02", "value": 0.0 } ],
  "prop": { "firm": "LucidFlex 50K", "attempts": 300, "pass_rate": 0.48, "fail_rate": 0.21 } }
```

## The 8 agents (deterministic Rust components, no LLM and no API key needed)
| id | EN | FR | Job | Gates it owns |
|---|---|---|---|---|
| scout | Scout | Éclaireur | Proposes ~40 entry ideas from documented intraday effects (ORB, gaps, prior-day / overnight levels, momentum, mean reversion, time cycles, NQ/ES divergence) | — |
| builder | Builder | Constructeur | Crosses each idea with 6 filters × 3 stops × 3 targets → ~2,160 strategies | — |
| backtester | Backtester | Backtesteur | Runs every strategy on 2010–2018 (IS) 1-minute NQ with costs | trades |
| risk | Risk manager | Gestionnaire de risque | Kills anything a prop firm would kill | positive, drawdown |
| statistician | Statistician | Statisticien | Kills luck: t ≥ 3, Deflated Sharpe over all trials | t3, dsr |
| devil | Devil's advocate | Avocat du diable | Tries to break survivors: costs ×2, same rule on ES, neighbouring parameters, year by year | costs2, es, plateau, years |
| judge | Judge | Juge | Opens the sealed 2019–2026 data once for ≤ 5 finalists | oos |
| portfolio | Portfolio manager | Gérant de portefeuille | Combines OOS survivors; LucidFlex 50K pass rate | — |

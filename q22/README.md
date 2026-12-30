# q22 — automated multi-strategy trading for prop-firm accounts (Rust)

q22 is an automated trading engine written in Rust. It runs several published strategies, reads
the market regime every session, and wraps every order in a **compliance guard** built from the
prop firm's rules, so the account is neither blown nor banned. You supervise it in a **local web
dashboard** with pause, flatten and kill controls. The *same* engine runs the backtest, the
replay demo, paper trading and live trading, so what you test is what trades.

Everything is free and open source except the broker's own fees: the TopstepX API costs
$14.50/month with the Topstep code (otherwise $29). Bybit's API, the market data used here and all
libraries are free. **No Python anywhere**: Rust (tokio, axum, reqwest) plus a vanilla-JS
dashboard using TradingView Lightweight Charts.

> **The honest bottom line (16 years of real NQ/ES futures, details in [§7](#7-results--16-years-of-nq-and-es-futures-20102026))**
> * **NQ/ES divergence (SMT/SSMT) as a reversal signal has no edge.**
>   * Pre-registered tests: 8 SMT/SSMT variants plus spread reversion/momentum, lead–lag and
>     gap divergence, on 2,178 in-sample sessions. Every one failed.
>   * After an SMT event, price drifts by **0.00 ATR** at 30, 60 and 120 minutes, the same as
>     random entries.
> * **Divergence is useful as a *filter*.**
>   * A momentum breakout the other index *does not confirm* is a much worse trade, in all four
>     tests.
>   * The shipped bots only take **breakouts confirmed by both NQ and ES**.
> * **The combined bot** (MNQ and MES intraday momentum, each confirmed by the other index) was
>   frozen in-sample, then tested once on 2019-01 → 2026-07 with real micro costs:
>
>   | OOS result | Value |
>   |---|---|
>   | Net | **+$11.0k**, PF 1.14, Sharpe 0.51 |
>   | Max drawdown | −$2.4k |
>   | Worst day | −$461 |
>   | Positive years | 5 of 8 |
>   | Topstep/Lucid 50K pass rate (rolling) | **≈45%** (CI 22–70%) |
>   | Median time to pass | ~6 months |
>
>   **Label: PLAUSIBLE, not proven.** The deflated Sharpe after 30 trials is 0.24, and 2025–2026
>   YTD is flat to negative.
> * **Lucid works through Rithmic** (after Rithmic's one-time conformance test). Tradovate's API
>   is closed to prop accounts. LucidFlex (one-time fee) makes each attempt about 3× cheaper
>   than Topstep's monthly billing.
> * Nothing here makes money *quickly*. Run `signals` first, then `assist`, before `auto`.
>
> **For an FTMO account: US100 alone, two rules ([§7.17](#717-ftmo-which-instruments-and-what-to-do-with-them-addenda-azbe))**
> * FTMO makes you close everything every evening on Instant, so what decides is how far an instrument moves in a day against the
>   price of a trade. **US100 is the best of the 35 instruments whose spread it shows; forex costs three times as much for the same
>   bet**, and three families of forex ideas left nothing proven after costs.
> * US100 held all day and followed when it leaves its usual noise, June 2010 to November 2026, after costs: **Sharpe 1.40** (0.8 to 0.9
>   since mid-2020). An Instant $100K ($3,202) was worth **+$3,400 to +$4,500** over two years with half of the edge gone; a 1-Step
>   ($533) **+$4,200 to +$5,300**.
> * **Label: PLAUSIBLE, not proven.** The one instrument never seen before (US30) failed. The forward test starts on 30 December 2026.
> * `q22 instant-today` prints the day: lots, hours in Paris, lines, limits.
>
> **For an account that lets you hold for weeks: a puzzle of five sources in 17 markets ([§7.16](#716-the-puzzle-five-sources-17-markets-one-account-addenda-auay))**
> * Shares, gold, economic news, currency value and coin trends, held together at small sizes in one prop account that
>   allows positions for weeks (BrightFunded, two steps, swap-free). June 2010 to July 2026, after costs: +9.9% a year at 10%
>   volatility, **Sharpe 1.02**, deepest loss 18%, worst year −6%.
> * A $562 evaluation was worth **+$6,600 to +$6,900** on average, and still **+$2,600 to +$3,900 with half of the edge gone**.
>   After two years about 60 in 100 had been paid at least once, 15 were lost without a payout, 25 were still open. The first
>   payout took about nine months.
> * **Label: PLAUSIBLE, not proven.** Every day used has been seen. Its forward test starts on 25 December 2026 (Addendum AX).
>   Since 2020 it earned no more than shares and gold alone, though it lost fewer accounts.
> * `q22 puzzle-today` prints what to hold today, in lots.
>
> **First strategy here to pass its tests, in a prop account that lets you hold overnight ([§7.15](#715-us-shares-held-at-constant-risk-addenda-as-at))**
> * **US shares, always held, at constant risk.** Over a hundred years of days, under HyroTrader's rules, a
>   $579 evaluation was worth **+$3,192 on average**, positive in each of the ten decades. t is 3.5.
> * **The average hides many blanks:** 65 evaluations in 100 paid nothing. Since 1962 alone the value is
>   +$1,870. About half of it comes from the contract, not from the shares. Japan's shares, on the same rule, have earned
>   nothing since 1990.
> * **With the funding book beside it** (July 2021 to 2026): +$8,700 to +$9,400 per evaluation, and the deepest loss
>   falls from 40–54% to 22–28%. **Not proven:** the pair lost 14 to 20% in 2022.
>
> **Crypto, tested in December 2026 (details in [§7.13](#713-crypto-arbitrage-with-and-without-break-even-addenda-y-z-am-aq-ar) and [§7.14](#714-the-funding-book-a-candidate-on-trial-addenda-aaap))**
> * **Arbitrage exists and pays less than a T-bill.** The same perpetual on two exchanges, 2023–26:
>   +3.3% a year after costs, against 4.5% for T-bills. It needs your own money on both exchanges,
>   and prop firms ban it across accounts.
> * **A break-even stop makes losses smaller *and* wins rarer.** It never made price arbitrage better
>   (worse in 26 comparisons of 30, equal in 4), made funding arbitrage worse in 12 of 12, and
>   changed nothing on 27,246 NQ trades.
> * **A candidate for a prop account: the funding book.** On Bybit's prices and HyroTrader's rules,
>   a $579 evaluation was worth **+$11,400 to +$12,600** on the days of 2023–26, against +$500 to
>   +$1,700 for the same machine without an edge.
>   **Label: NOT PROVEN.** t is about 2 where 3 is required; ten losing quarters (−45%) came before ten
>   winning ones (+108%); an evaluation bought in 2021–22 was worth about nothing (+$39).
>   The book is frozen and will be judged on days that no test has seen (`q22 forward`, first look on
>   2027-02-28).

---

## 1. Two-minute demo (no account, no key)

```bash
curl https://sh.rustup.rs -sSf | sh          # once: install Rust (stable ≥ 1.85)
cd q22
cargo run --release -p q22-app -- run -c config/demo_replay.toml
# → open the http://127.0.0.1:8722/?token=… URL printed in the terminal
```

The demo replays real NQ futures minutes (Apr→Sep 2026, bundled) through the full engine under
Topstep 50K rules at 50 bars per second, with simulated fills. You'll see the regime, every
signal, every block and its reason, fills, the account buffer and the equity curve.

## 2. Commands

| Command | What it does |
|---|---|
| `q22 run -c config/….toml` | Engine + dashboard. Paper, replay or live depending on `[runtime]`. |
| `q22 check -c config/….toml` | Validates a config and prints the compliance checklist for its firm. |
| `q22 rules [name]` | Lists the prop-firm presets (or prints one in full). |
| `q22 backtest -c … --data SYM=file.csv[@TZ]` | Backtest with a prop-evaluation replay. JSON report in `reports/`. |
| `q22 compare -c … --data …` | Ablation: all strategies with and without regime gating/adaptive health, then each one alone, with Deflated Sharpe. |
| `q22 passrate -c … --data …` | Starts a fresh evaluation every N sessions: probability of passing, time to pass or fail, CI. |
| `q22 serve --reports reports` | Dashboard for reports only (no engine). |
| `q22 fetch-data --out data` | Downloads the free research datasets (index 5-min 2020-23, BTC hourly). |
| `q22 databento --input … --root NQ --out … [--adjust panama\|ratio]` | Databento all-contract OHLCV-1m → continuous front month: volume roll without look-ahead, Panama or ratio back-adjustment, plus a roll log. |
| `q22 study [--cost contract\|bps]` | The pre-registered NQ/ES event studies (SMT/SSMT, relative value, lead–lag, gaps), with placebo and null groups. **In-sample only** unless `--force-oos`. |
| `q22 cycles [--cost bps\|contract]` | The "time cycles" study (Addendum C): does the next cycle (6 h, 90 min, 60 min) reach for the previous high/low, and does "hold" vs "raid" predict the next move? Day-swap nulls, placebo levels, trades, plus the exploratory SMT split and arcsine-law timing. Reports IS and OOS side by side. |
| `q22 cycle-smt --phase is\|oos` | NQ/ES divergence at cycle levels with stacked confirmations (engulfing, news, session, 3 stops × 5 targets; Addendum D). `is` runs the 1,080-variant grid and selects; `oos` runs only what IS selected. |
| `q22 edges` | Independent sources (overnight NQ, risk parity, GTAA, turn of month) and their equal-risk combination with P3 and trend, with robustness checks (Addendum K). |
| `q22 fetch-markets` · `q22 trend` | Multi-market trend following (23 ETFs) with vol-target and drawdown-control overlays (Addendum I). |
| `q22 lab [--bind 127.0.0.1:8822]` | **Strategy Lab web app** (Chrome, EN/FR): 2,160 strategies through 8 agents, kill funnel, leaderboard, finalists, prop simulation. `q22 factory` runs it headless. |
| `q22 broker-check -c …` | Connects to the configured broker (ProjectX, Rithmic, Tradovate, Bybit) and prints the account, positions and recent bars. **Read-only.** |
| `q22 instant-today [--account instant\|1-step\|2-step] [--first 100000] [--balance …] [--highest …] [--open …] [--close …] [--best …]` | **FTMO** (§7.17): US100's lots, hours in Paris and lines for the day, the account's limits, and the count of its forward test. |
| `q22 instant-study` · `cheapest` · `trend-day` · `nights` · `payer-days` · `clock` · `ftmo-costs` · `fetch-fixings` · `fetch-cfd` | The tests behind it (Addenda BE, BD, BC, BB, BA, AZ) and their data. |
| `q22 puzzle-today [--balance 100000] [--equity 101500] [--held "GBPUSD=-0.64,XAUUSD=0.06"]` | **The puzzle** (§7.16): what to hold today in each market, in lots, which piece asks for it, what to change, and the count of its forward test. |
| `q22 fetch-macro` · `macro` · `payers` · `payers-why` · `puzzle` · `puzzle-layers` | Its data (prices, rates and economic series of ten countries), and the tests of §7.16 (AU, AV, AW, AY). |
| `q22 shares-today [--balance 100000] [--held 60000] [--market SPY]` | **The shares book** (§7.15): how much SPY to hold after New York's last close, and whether to trade. |
| `q22 fetch-shares` · `shares` · `shares-above` | A hundred years of US shares, and the tests of §7.15 (AS; with a ten-month filter, AT). |
| `q22 fetch-forward [--now]` · `q22 forward` · `q22 positions --balance 100000` | **The funding book** (§7.14): its data (about ten minutes; `--now` goes up to yesterday), its verdict on new days, and the positions it holds after the last close. |
| `q22 fetch-crypto` · `crypto-arb` · `break-even` | Price arbitrage between exchanges and the break-even stop (Addendum Y). |
| `q22 fetch-carry` · `carry` · `funding-arb` | Spot against perpetual (Z); the same perpetual on Binance and Bybit (AM). |
| `q22 coin-pairs` | Pairs of coins inside one account, with and without break-even (AQ). |
| `q22 fetch-crypto-daily` · `crypto-trend` · `crypto-contract` | Crypto trend and constant-risk books on HyroTrader's rules (AA, AB). |
| `q22 fetch-perps [--wide]` · `fetch-market-caps [--fill]` · `fetch-bybit` · `fetch-zone` · `fetch-flow` | Data of the tests below, in `data/crypto/`. |
| `q22 crypto-premia` · `carry-book [--bybit] [--by-risk] [--until-median]` · `zone` | From four premia (AC) to the funding book: on Binance (AD), on Bybit (AE), weighted by risk (AF), kept longer (AG), without the Innovation Zone (AJ). |
| `q22 issuance` · `patience` · `flow` · `rankings` · `even-betas` · `follow` | What was tried to improve it: new supply (AH), waiting orders (AI), taker flow (AK), ten documented rankings (AL), equal betas (AO), following its phases (AP). |

All commands are run as `cargo run --release -p q22-app -- <command> …`, or use
`target/release/q22` after one build. Reproduce every number in this README:

```bash
q22 fetch-data --out data
q22 compare  -c config/research_ablation.toml --data MNQ=data/USATECHIDXUSD_M5.csv --label ndx5m
q22 compare  -c config/research_ablation.toml --data MES=data/USA500IDXUSD_M5.csv  --label spx5m
q22 compare  -c config/research_ablation.toml --data MNQ=data/NQ_1m_sample_2026.csv --label nq2026
q22 passrate -c config/backtest_futures.toml --data MNQ=data/USATECHIDXUSD_M5.csv --label passrate_topstep50k_mnq_ndx2020_23
q22 passrate -c config/backtest_es.toml      --data MES=data/USA500IDXUSD_M5.csv  --label passrate_topstep50k_mes_spx2020_23
q22 backtest -c config/hyrotrader_btc.toml   --data BTCUSDT=data/btc_hourly.csv --from 2014-01-01 --label btc_hyrotrader_daily_trend
q22 passrate -c config/hyrotrader_btc.toml   --data BTCUSDT=data/btc_hourly.csv --from 2014-01-01 --warmup 200 --every 10 --label passrate_hyrotrader_btc_2014_26
```

## 3. Which prop firms can run it without a ban

Automation rules differ by firm, and some differ between the evaluation and the funded account.
q22 encodes the firm's stance in each preset (`automation = Full | EvaluationOnly | AssistOnly`).
It **refuses to start live `auto` mode on a firm that does not allow it**.

| Firm | Bots allowed? | How q22 connects | Status in q22 |
|---|---|---|---|
| **Topstep** (Combine → Express Funded) | **Yes, through the TopstepX API**, which must be actively monitored. **No VPS, VPN or remote servers**: run it on your own computer. HFT, micro-scalping and max size into tier-1 news are banned. | ProjectX Gateway REST (`api.topstepx.com`), API key from your Topstep dashboard | **Implemented** (`config/topstep_50k_live.toml`) |
| **HyroTrader** (crypto, Bybit) | **Yes, when the strategy is your own** (terms of 2026-12-14: bots and AI agents allowed; copy trading, third-party signals, and hedging or arbitrage across accounts banned). Every account is simulated, funded ones included. Its Tealstreet and Tiger terminals are closed to the US, Canada, mainland China, Hong Kong, Singapore and wherever Bybit is restricted. | Bybit v5 REST on a **demo** sub-account (`api-demo.bybit.com`), before and after funding | **Implemented** (`config/hyrotrader_btc.toml`); `q22 positions` for the funding book, orders by hand |
| **Lucid Trading** (LucidFlex / LucidPro) | **Yes**, in evaluation and funded accounts; HFT is the only automation ban. Flat by 4:45 PM ET. | **Rithmic R \| Protocol** (WebSocket + protobuf, via `rithmic-rs`). It needs Rithmic's one-time **conformance test**, which gives you the app-name prefix and URL. | **Implemented** (`config/nq_es_lucidflex_50k.toml`, presets `lucidflex_50k` and `lucidpro_50k`) |
| Tradovate-hosted prop accounts (Lucid, Apex, Tradeify…) | Tradovate itself **does not give API access to prop or evaluation accounts**. A personal API key cannot reach them. | Only authorised partner bridges (TradingView webhooks via PickMyTrade or TradersPost) | Not supported. Use Rithmic for Lucid. |
| Your own Tradovate account | Yes: funded account of at least $1,000 plus the $25/month API add-on (CME data for the API is extra) | Tradovate REST + market-data WebSocket | **Implemented** (`broker = "tradovate"`) |
| **Apex Trader Funding** | Evaluation yes; **fully automated trading prohibited on PA/Live** | — | Preset `apex_100k_eod` → use `mode = "assist"` (you click every entry) |

If you trade your own Bybit account, use the `personal` preset: a 25% kill-switch drawdown and a
3% daily stop are the only rules.

## 4. Architecture

```
 bars (CSV replay | TopstepX | Rithmic | Tradovate | Bybit | Bybit public)
   │   all instruments of one timestamp are ingested together, then each decides
   ▼
 MarketState ── daily layer: ATR, ADX, efficiency ratio, vol percentile → Regime
   │            session layer: VWAP, noise profile σ(time-of-day), opening range, gap
   ▼
 Strategies (noise_breakout, orb, last_half_hour, vwap_reversion, daily_trend)
   │  each proposes: side, stop, target, confidence, reason — and may read its peers
   │  (e.g. noise_breakout's NQ ↔ ES confirmation filter)
   ▼
 Allocator  score = regime affinity × health × confidence; one net position per instrument
   ▼
 Sizing     risk $ (or % equity) ÷ stop distance, capped by 15% of the buffer and the firm's max contracts
   ▼
 ComplianceGuard ── refuses or flattens with a written reason (see §6)
   ▼
 Commands → SimBroker (backtest/paper)  or  Broker (ProjectX / Rithmic / Tradovate / Bybit) → fills → PropTracker
   ▼
 Snapshot → dashboard (SSE stream) + journal (state/trades.jsonl)
```

| Crate | Contents |
|---|---|
| `q22-core` | Bars, instruments (NQ/MNQ/ES/MES/YM/MYM/RTY/M2K/MBT/BTC/ETH/SOL), CME/crypto sessions, CME front-month calendar, CSV loaders (auto-detected formats and time zones), the Databento continuous-series builder, indicators, statistics (PSR, DSR, MinTRL). |
| `q22-engine` | Regime classifier, strategies (cross-asset aware), allocator, prop rules and tracker, compliance guard, engine, backtester and pass-rate study, dashboard snapshot. |
| `q22-broker` | `Broker` trait. **ProjectX** (TopstepX) with rate limiting and token refresh. **Rithmic** R \| Protocol (Lucid) via `rithmic-rs`, with exchange-side brackets. **Tradovate** REST + market-data WebSocket. **Bybit** v5 with HMAC signing and exchange-side stops. |
| `q22-research` | Pre-registered event studies on aligned NQ/ES minutes: trade simulation with costs, time-matched placebo, null groups, forward-drift diagnostics. |
| `q22-app` | `q22` CLI, live runner (timestamp synchronisation across instruments, reconciliation, unmanaged-position handling, CRITICAL flatten on errors), axum dashboard, embedded UI. |

About 10,900 lines of Rust and JS. 48 unit tests (`cargo test --workspace`) cover:
* the HMAC test vectors and the Rithmic/Tradovate message handling;
* the Databento roll and back-adjustment, the CME roll calendar and sessions;
* indicators and DSR;
* prop rules, guard rules and the allocator;
* the fill model (stop before target inside one bar), the research simulator, end-to-end
  backtests and the pass-rate study.

## 5. Strategies and market conditions

Every strategy is a published idea with **fixed, un-optimised defaults**. Each declares which
regimes it suits.

| id | Idea (source) | Built for | Shipped |
|---|---|---|---|
| `noise_breakout` | Intraday momentum out of a time-of-day "noise area" (bands from the last 14 sessions' σ at each minute). Checks every 30 min from 10:00 ET; trailing stop at max(band, VWAP). [Zarattini, Aziz & Barbon 2024] | trend, volatile | **on** |
| `orb` | 15-min opening-range breakout, close-confirmed, 2R target, break-even at 1R [Crabel 1990; Zarattini & Aziz 2023] | trend, volatile | off (weak) |
| `last_half_hour` | Overnight + first half-hour return predicts the last half-hour [Gao, Han, Li & Zhou 2018] | all but shock | off (lost money) |
| `vwap_reversion` | Fade 2σ VWAP extensions on non-trending days | ranging, neutral | off (no edge after costs) |
| `daily_trend` | BTC/ETH time-series momentum ensemble (20/60/120-day returns, EWMA crossovers, 55-day breakout), Chandelier stop, vol targeting [Moskowitz, Ooi & Pedersen 2012; q22 research] | any, 24/7 | on for crypto |

`noise_breakout` has two options:
* `exit_mode`: `resting` is a trailing stop at max(band, VWAP); `checks` is the paper's
  30-minute exits with a protective stop at `protect_atr` × daily ATR.
* `peer_filter`: `confirm` trades a breakout only if the other index is also outside its own
  noise area on the same side; `diverge` trades only unconfirmed breakouts and exists for
  measurement.

The shipped NQ/ES portfolio uses `confirm` on both bots (§7.3).

**Regime** is classified once per session from completed daily bars, with no look-ahead:
Shock → Trending up/down → Volatile → Ranging → Neutral, first match wins. The inputs are
ADX(14), the 10-day efficiency ratio, the 252-day ATR percentile and the opening gap. The
thresholds are round numbers fixed in advance. Every regime and every decision is logged and
shown in the dashboard.

**Why gating ships off:** the ablation (§7) shows that gating strategies by daily regime lowered
Sharpe every time. Intraday momentum already selects trend days by itself: it only triggers when
price leaves the noise area. A daily filter mostly removes the best trend days that start out of
a quiet regime. To re-enable it, set `[allocator] regime_gating = true` and
`adaptive_health = true`.

## 6. The compliance guard

These rules keep the account alive and inside the firm's terms. They are all in
`crates/q22-engine/src/guard.rs`, and each refusal is logged with its reason. The defaults are
stricter than the firms'.

* **Session discipline (CME):** new entries 09:35–15:45 ET only. Everything is flattened by
  15:58 ET, or by the firm's own cut-off if earlier (Topstep: 15:10 CT).
* **Personal daily loss stop:** 30% of the max loss (≤ 80% of any firm daily loss limit). It
  halts the day and flattens.
* **Buffer floor:** no new risk when the buffer to the max-loss threshold is below 25% of the max
  loss. Per-trade risk is capped at 15% of the remaining buffer, so size shrinks automatically
  in a drawdown.
* **Consistency-aware profit lock:** stops for the day at 80% of the largest day the firm's
  consistency rule allows without raising the target. For Topstep that is $1,200 on day one; it
  widens as profit accumulates. Locking helped in testing (§7).
* **Behaviour limits:** max trades per day, max consecutive losses, a 120 s cool-down between
  entries, an order-rate limiter (anti-HFT), a 30 s minimum hold (anti micro-scalping), news
  blackout windows, and no opposite positions in correlated instruments (no hedging).
* **Operator heartbeat:** in live mode, no new entries unless the dashboard has been visible
  within the last N seconds (Topstep requires automation to be actively monitored).
* **Exchange-side protection:** every entry gets a resting stop (and a target when the strategy
  has one). On Bybit, stop-loss and take-profit are attached to the order itself.
  Reconciliation cancels orphan orders. An unexpected position raises an alert (or is
  flattened), and an order error triggers a CRITICAL flatten.
* **Contract limits:** the firm's maximum contracts (a micro counts as 0.1 mini) and an optional
  personal cap.

Firm rules modelled in `prop.rs`:
* drawdown: static, intraday trailing, or end-of-day trailing with a lock at the starting balance;
* daily loss: from the day's start or from the day's high (HyroTrader); it either halts the day
  or fails the account;
* consistency: share of the target, or share of total profit (a big day raises the target);
* profit target, minimum trading days, overnight permission, flat-by time, max risk per
  position, max leverage.

## 7. Results — 16 years of NQ and ES futures (2010–2026)

### 7.1 Data and method

* **Data:** Databento GLBX `ohlcv-1m`, every ES and NQ contract, 2010-06-06 → 2026-07-09.
  `q22 databento` turns it into a continuous front-month series:
  * Databento's one-digit years are resolved (ESM0 means 2010 *or* 2020);
  * the series rolls when the next contract out-traded the front on the previous session;
  * it produces 65 rolls and 4,144 sessions.
* **Back-adjustment:**
  * Panama (exact point P&L) for the registered tests;
  * ratio (exact percentages) for the cost model below.
* **Pre-registration:** [`research/PREREGISTRATION.md`](research/PREREGISTRATION.md) fixed
  everything before any result was computed, and was committed to git:
  * the hypotheses and their parameters;
  * the fill model;
  * the in-sample period, **2010-06 → 2018-12**;
  * the out-of-sample period, **2019-01 → 2026-07**, touched once by a frozen portfolio;
  * the pass criteria.

  Every later change is in its deviation log. All **30 trials** count toward the Deflated Sharpe.
* **Two cost models, both always reported:**
  * the registered one: $0.75 commission plus 1 tick per side per micro;
  * a **today-calibrated basis-point model** (MNQ 0.25 bp, MES 0.615 bp per side). It shows
    whether a rule would pay at 2026 costs, because a micro's fixed cost was 3–10× larger
    relative to price when NQ traded at 2,000.

### 7.2 Divergence as a reversal signal: rejected

In-sample results, 2,178 sessions (files: `results/study_is.txt` and `results/study_is_bps.txt`):

| Hypothesis | Trades | Net R per trade (registered costs / bps) | Gross R | vs placebo t | Verdict |
|---|---|---|---|---|---|
| A1–A4: SMT at previous-session, overnight, opening-range and 1-min fractal extremes (8 variants) | 977–2,692 | −0.33…−0.52 / −0.13…−0.23 | −0.08…−0.02 | −1.3…+1.4 | **fail** |
| B1/B2: intraday NQ–ES spread z ≥ 2, fade or follow (4) | 1,158 | about −0.12 / −0.03 | about 0 | ≤ 0.6 | **fail** |
| C1: lead–lag at 5 minutes | 254 | −0.34 / −0.10 | 0.00 | −0.5 | **fail** |
| D2: fade breakouts the other index does not confirm | 1,454 | −0.08 / +0.01 | +0.04 | 1.1 | **fail** |
| E1: opposite-sign opening gaps | 21 | | | | too rare |
| A1n: *both* indices sweep the previous-session extreme, then fail (snooped from a null group) | 198 | +0.12 (bps) | +0.17 | 1.6 | **fail** (t 1.2) |

The forward drift after SMT events is under **0.01 daily ATR** at +30, +60 and +120 minutes.
SMT carries no directional information on NQ/ES 1-minute data.

### 7.3 Divergence as a filter: the useful part

The same momentum rule (noise-area breakout) was split by whether the other index confirms the
breakout (in-sample, bps costs):

| Variant | Confirmed: Sharpe | Divergent: Sharpe |
|---|---|---|
| MNQ, resting trail | 1.17 | 0.51 |
| MNQ, 30-min exits | 0.91 | 0.03 |
| MES, resting trail | 0.51 | −0.32 |
| MES, 30-min exits | 0.68 | −0.17 |

**Unconfirmed breakouts are much worse every time.** The shipped bots therefore trade only
breakouts confirmed by both NQ and ES. The dashboard's "NQ ↔ ES confirmation" panel shows the
state live.

### 7.4 The frozen portfolio

Two bots, frozen before the OOS run:
* **nb_mnq:** MNQ momentum, resting trail, confirmed by MES;
* **nb_mes:** MES momentum, the paper's 30-minute exits, confirmed by MNQ.

Both risk $250 per trade, inside the guard's 15%-of-buffer cap.

| Period | Costs | Net | Sharpe | Max DD | Worst day | Years + | Topstep 50K pass (CI) | Median sessions to pass |
|---|---|---|---|---|---|---|---|---|
| IS 2010–18 | bps | +$41.9k | 1.16 | −$4.6k | −$557 | | 52% (36–68%) | 54 |
| **OOS 2019–26** | **micro, registered** | **+$11.0k** | **0.51** | −$2.4k | −$461 | **5/8** | **45% (22–70%)** | 125 |
| OOS 2019–26 | bps | +$14.6k | 0.75 | −$2.7k | −$427 | 5/8 | 75% (48–91%) | 133 |

OOS pass rates under Lucid's rules (micro costs / bps):
* **LucidFlex 50K:** 45% / 75%;
* **LucidPro 50K:** 42% / 71%.

**What to take from this:**
* **It wins, modestly.** The sum of the bots is positive out-of-sample under both cost
  models, and the worst day is well inside every firm's daily limit.
* **It is not proven.**
  * The deflated Sharpe after 30 trials is 0.24 with micro costs and 0.51 with bps costs.
  * About half of the OOS profit comes from 2022.
  * 2025 and 2026 YTD are flat to negative.
* **The drawdown misses my own pre-registered "prop-friendly" bar.** The 7.5-year max DD
  ($2.4k at $250 per trade) is above the $1k target. Meeting it needs about $100 risk per
  trade, at which most signals cannot be sized.
* **Two known weaknesses, left unfixed so the OOS stays clean:**
  * The MES bot cannot size a trade once ES is above about 7,000 (its 0.5-ATR stop is more than
    the $300 cap), so it did not trade in 2026.
  * After a drawdown, the shrinking 15%-of-buffer cap can make even MNQ trades unsizable
    (visible in the replay), which freezes the account until it recovers.
* **The bot was evaluated as one account.** The bots share the guard (cool-down,
  anti-hedge), exactly as they would live.

### 7.5 Cost of one funded account (OOS, micro costs)

Assumes a 45% pass rate and about 6 months per evaluation:

| Firm | Fee model | Expected fees per funded account |
|---|---|---|
| Topstep 50K | $49/month + $149 activation | ≈ **$800** (+ API $14.50/month) |
| LucidFlex 50K | one-time ~$136 | ≈ **$300** (Rithmic data/API fees per your plan) |

Fees change often; check them before you buy.

Reproduce:
```bash
q22 databento --input "../NQ DATA/glbx-mdp3-20100606-20260709.ohlcv-1m.csv" --root NQ --out data/databento/NQ_c1_1m.csv
q22 databento --input "../ES DATA/glbx-mdp3-20100606-20260709.ohlcv-1m.csv" --root ES --out data/databento/ES_c1_1m.csv
#   (repeat both with --adjust ratio --out data/databento/{NQ,ES}_c1_1m_ratio.csv for the bps model)
q22 study                     # registered costs, in-sample
q22 study --cost bps          # today-calibrated costs, in-sample
q22 cycles && q22 cycles --cost contract   # time-cycles study (Addendum C), IS + OOS
research/run_is_matrix.sh     # engine variants, in-sample
research/run_is_portfolios.sh # portfolio selection, in-sample
q22 backtest -c config/research/frozen_P3_contract.toml --data MNQ=data/databento/NQ_c1_1m.csv \
  --data MES=data/databento/ES_c1_1m.csv --from 2019-01-02 --to 2026-07-09 --trials 30 --label oos_P3_contract
q22 passrate -c config/research/frozen_P3_contract.toml --data MNQ=data/databento/NQ_c1_1m.csv \
  --data MES=data/databento/ES_c1_1m.csv --from 2019-01-02 --to 2026-07-09
```

### 7.6 "Price and time cycles": mostly geometry, one lead

This tests a popular claim (Quarterly Theory / ICT): the day runs in cycles of time, and each
cycle "reaches for" the previous cycle's high or low. Taking that level and **holding** beyond
it is bullish. Taking it and **slipping back inside** is a raid, and the move reverses.

The test was pre-registered before any result was computed (Addendum C in
`research/PREREGISTRATION.md`):
* 6-hour sessions (Asia / London / NY AM / NY PM), 90-minute quarters and 60-minute cycles.
* NQ and ES, IS and OOS, all reported.
* Results are in `results/cycles_{bps,contract}.txt`.

| Claim | What 16 years say | Verdict |
|---|---|---|
| The next cycle reaches the previous high or low | Yes: **79–90%** of transitions. A random path with the same volatility, started at the same spot, does **75–88%**. With a null matched to the previous cycle's range, the excess is +0.5…+1.6 pts on NQ and +1.8…+3.8 pts on ES, in 12/12 cells. | **True, but 96–99% of it is geometry**. A small, consistent "magnet" remains, the size predicted by stop orders clustering beyond prior extremes. |
| Hold above → continuation | "Held at +W" is a coin flip (48–51%). The drift after it is ±0.01 daily ATR, with t ≤ 1.3 in every cell, the same as placebo levels. | **Not supported** |
| Raid → reversal | The drift is ±0.01 ATR, t ≤ 0.75, the same as placebo levels. With an SMT divergence (the other index did not take its level): still no reversal. | **Not supported** |
| Trade it (raid reversal; hold continuation at 2R) | Gross ≈ 0R. Net negative in 46 of 48 cells (both cost models). | **All 6 trials fail** |

Exploratory checks (D-8). Both periods had been seen, so none of these is validated:
* **The time-of-day of highs and lows is the arcsine law, not a cycle.**
  * A random walk run on the intraday volatility clock puts the RTH high in 09:30–10:00 27.3%
    of the time. NQ does it 27.0% of the time.
  * The one real asymmetry is that lows print at the open about 5 points more often, and late
    in the day less often. That is the 2010–26 upward drift.
* **One lead:** NQ takes the previous 6-hour session's high or low *without* ES confirming, and
  holds.
  * Continuation: +0.044 ATR (t 2.5) in IS and +0.042 (t 2.6) in OOS, about 30 events a year.
  * It does not replicate on ES.
  * It is a candidate for forward paper-trading, not a result.
* **After 16:00 ET**, the direction of a take persists, held or not: t 2.3–3.8, replicated.
  It is about 3–4 NQ points, in thin liquidity, inside most firms' flat window. Not traded.

### 7.7 NQ/ES divergence at cycle levels + stacked confirmations: no edge

This was a pre-registered grid (Addendum D) of **1,080 variants**. Each one combines:
* divergence at the previous 6 h / 90 min / 60 min cycle's high or low, faded or followed;
* with or without a 5-minute engulfing confirmation;
* any time, 1–20 minutes after a detected news release, or quiet so far;
* all sessions, or NY only;
* one of 3 stop types (structure, candle, 0.10 ATR);
* one of 5 targets (1R, 1.5R, 2R, 3R, nearest untaken liquidity).

Selection used IS only, needed t ≥ 3, ES replication, a plateau and a Deflated Sharpe ≥ 0.95.
Results are in `results/cycle_smt_is.txt` (`q22 cycle-smt --phase is`).

| | Result |
|---|---|
| Eligible variants | **0**, so nothing was run out of sample |
| Net positive, contract costs (n ≥ 30) | 4 / 898; best t = 0.15 |
| Net positive, today's bps costs (n ≥ 100) | 34 / 720; best t = 1.77, and its ES mirror loses −0.34R |
| Gross R before costs, all variants | **−0.21 … +0.08** |

The confirmations change the cost per trade, not the direction:
* Engulfing lifts net R from −0.48 to −0.35 on average, but gross R goes from −0.004 to −0.036.
* After news, a fade gains about 0.01 ATR for 15 minutes (1–5 NQ points), then the gain
  vanishes.

### 7.8 Strategy Lab — 2,160 strategies, 8 agents (`q22 lab`)

```bash
q22 lab            # → open http://127.0.0.1:8822/lab?token=… in Chrome (EN / FR switch in the header)
q22 factory        # the same run, headless; writes results/factory_<run>.json
```

Eight deterministic Rust agents try to kill each strategy:
* **Scout:** 40 entry ideas from 10 intraday families.
* **Builder:** × 6 filters × 3 stops × 3 targets = 2,160 strategies.
* **Backtester:** runs them on 1-minute NQ, 2010–18.
* **Risk manager:** profitable after costs, max drawdown ≤ 8R.
* **Statistician:** t ≥ 3 and a Deflated Sharpe over 3,276 trials.
* **Devil's advocate:** costs ×2, the same rule on ES, neighbouring parameters, year by year.
* **Judge:** opens the sealed 2019–26 data once.
* **Portfolio manager:** combines survivors and runs a LucidFlex 50K simulation.

A full run takes about 25 s, almost all of it loading 16 years of data. The backtests take about
1 s for 2 million trades. The rules are in Addendum E.

| Agent | Strategies left |
|---|---|
| Backtester (≥ 150 trades) | 2,079 |
| Risk manager | 793 profitable → 18 within 8R drawdown |
| Statistician | **0** (best t = 2.83; ORB-30 and gap fades lead) |
| Judge / Portfolio | 0. OOS was never opened |

**No edge survived.** This is the honest version of "1,989 tested, 1,936 dead, 10 passed". With
3,276 tries, luck alone produces a t of about 2.8, which is exactly where the best strategies sit.

**Round 2** (Addendum F, +24 ideas, 3,456 strategies, 4,572 trials): 1,200 profitable → 54 within
drawdown → **0** through the gates.
* The strongest candidate of the project was "≥ 0.5 ATR from the prior close at 11:00 → follow
  (trend day)", at IS t 3.77. It was given **one** pre-registered OOS test (Addendum G, `q22
  confirm`). NQ 2019–26 gave +0.26 R/trade, t 2.17, +126R. It still **fails**: the bar was 2.58,
  ES is flat and the drawdown is 33R.
* It is a real but modest momentum effect, already covered by the P3 noise breakout, not a new
  edge.

**Round 3** (Addendum H): economic calendar with 135 official FOMC days and the BLS NFP rule,
+14 ideas, 2 new filters, 5,616 strategies and 6,732 trials. **0** single survivors. The
multi-strategy "Portfolio v2" was selected on IS:
* IS: Sharpe 2.27, **0 losing years**.
* OOS 2019–26: Sharpe 0.09, **3 losing years**, max drawdown $3,383, so it **fails**.
* Only the trend-day component held up.
* This is the clearest demonstration in this repo of why the selection period cannot be the test
  period.


**Why zero? (5 whys, Addendum J)**
* The first two runs judged each rule at a fixed $250 per R, and corrected for luck in per-trade
  units across 6,732 trials counted as independent. Both made the bar unreachable.
* Corrected: drawdown became a sizing check (can one MNQ fit a $1,500 drawdown?), and the luck
  correction moved to daily units with **effective** trials. The 5,616 variants behave like 56
  independent bets.
* The verdict is unchanged, now for real reasons:
  * the best signal (11:00 trend day) has an annualised Sharpe of 1.28, under the 1.41 that luck
    produces across 1,172 effective tries;
  * at today's NQ volatility one MNQ is too large for its drawdown on a 50K account.

### 7.9 Multi-market trend following + drawdown control (Addendum I)

```bash
q22 fetch-markets   # 23 ETFs from Yahoo (equity, rates, commodities, FX), 2007→today
q22 trend           # T, T12, vol-target, Grossman–Zhou drawdown control → results/trend.txt
```

| Version | OOS 2017–26 Sharpe | Max DD | Losing years |
|---|---|---|---|
| Trend blend (primary) | 0.02 | 32.7% | 6 of 10 |
| 12-month trend | 0.38 | 39.0% | 3 of 10 |
| + vol target + drawdown control | −0.09 | **12.8%** | 5 of 10 |

* All five versions **fail** the registered bar (Sharpe ≥ 0.5, DD ≤ 25%).
* Drawdown control works as designed: it caps the loss, but it also caps the gain.
* Descriptive, not validated: 12-month trend is almost uncorrelated with the P3 intraday
  portfolio (+0.05). Combined, the Sharpe goes from 0.48 to 0.59, and P3's losing years 2019 and
  2025 turn positive. Only paper trading from now on can confirm it.

### 7.10 Independent sources and their combination (Addendum K, `q22 edges`)

Three new sources pass out of sample on their own (2017/2019 → 2026):
* overnight NQ, 18:01 → 09:29 ET: Sharpe 0.79;
* risk parity across 7 ETFs: 0.81;
* GTAA (Faber): 0.78.

Combined at equal risk with P3 and 12-month trend, scaled to 10% volatility:

| Window | Sharpe | CAGR | Max DD | Losing years |
|---|---|---|---|---|
| 2019–2026 (OOS for the sources) | **1.27** | 19.2% | 12.8% | **0 of 8** |
| 2011–2018 (P3 in-sample) | 0.66 | 6.7% | 14.7% | 2 of 8 |
| **2011–2026 (whole period)** | **1.07** | 13.6% | 12.8% | **1 of 16** (2016, −1.3%) |

* The Sharpe stays between 1.01 and 1.33 whichever component is removed, including with no
  selection at all.
* Only P3 and overnight NQ fit intraday prop rules. The ETF legs need a personal account.
* The next gains need new data types (futures carry, volatility premium, equity factors), not more
  rules on the same prices.


### 7.11 Prop-firm objective (Addenda L–O): measured EV per LucidFlex 50K evaluation

`q22 prop`, `q22 prop-m`, `q22 prop-n`, `q22 prop-o` (and `q22 prop --synthetic`) simulate the
whole LucidFlex 50K lifecycle on real sessions, out of sample 2019–2026:
* evaluation: $127 fee, +$3,000 target, $2,000 EOD-trailing max loss checked intraday through
  MAE, 40% consistency;
* funded: payouts of 5 × $150 days, 50% capped at $2,000, 90% split, floor locked at +$100.

| Iteration | Book (prop-legal, flat by 16:45 ET) | OOS EV / evaluation | Root cause found (5 whys) |
|---|---|---|---|
| L | overnight NQ/ES in fixed contracts (+ VIX variants) | −$62 | dollar risk not normalised |
| M | + session-hold trend on 21 Lucid futures, $-risk sizing | −$6 | daily round-trip cost > slow-premium edge |
| N | event sessions (turn of month, pre-holiday) + overnight | −$45 | one premium (US equity), TOM decayed |
| O | Nasdaq session + barrier-aware sizing (CPPI / Grossman–Zhou) | −$4 (beats flat −$19) | book Sharpe ≈ 0.4: needs independent intraday sources |

* **Synthetic map (`--synthetic`):** a book needs about Sharpe 1.0 at $200–300 daily σ for
  ≈ +$380 per evaluation.
* **Real prop-legal books here reach Sharpe ≈ 0.4.** They earn about $0 ± $100, the same as a
  zero-edge trader.
* **The one leg that held OOS:** pre-holiday NQ sessions (Sharpe 0.57 IS → 0.78 OOS). It is too
  rare to carry an account.
* **Next step needs data this session cannot fetch:** long intraday history for non-equity Lucid
  products (FX, gold, crude).


### 7.12 NQ/ES SMT divergence, every way it is traded (Addenda S–V)

| Test | Command | Result (OOS 2019–2026, costs included) |
|---|---|---|
| 1-minute lead-lag catch-up (S) | `q22 leadlag` | no lead at 1 minute (cross-correlations ±0.04); best rule +0.06 pt (t 0.02) |
| Swing SMT, 5m → daily (T) | `q22 smt` | 15m: 18 a week (ES breaks, NQ holds); "late one follows" short NQ −2.14 pt (t −3.9); 1,008 variants, 0 eligible |
| ICT killzone SMT at PD/ON/Asia/London (U) | `q22 smt-u` | 384 variants, 0 eligible; London primary −$2.85 per micro |
| 22 confirmation layers, stacks, ICT MSS+FVG entries, persistence (V) | `q22 smt-layers` | 3,926 cells, 2 finalists, 0 pass (OOS t −0.08 and 0.86) |

A divergence predicts more movement, not its direction, and no filter built from the same price
data changes that. Worked examples with raw U26 prices are in `results/smt_*.txt`.

Holding NQ against ES in one account (Addendum X, `q22 spread`) cuts the daily risk of one MNQ from
$435 to $168 and leaves nothing to win: 18 variants, all negative after costs.

### 7.13 Crypto arbitrage, with and without break-even (Addenda Y, Z, AM, AQ, AR)

| What is traded | Period | After costs | Break-even |
|---|---|---|---|
| **Price gap between two exchanges** (5 pairs, minute by minute) | 2019–26 | 0 of 60 variants pass. A gap larger than the fees: 1% of the minutes of 2019, **0.001% in 2026** (Binance/OKX). $10,000 on each side made $26 in 2025 and $58 in 2026 | against no stop: worse in 26 comparisons, equal in 4, never better |
| **Spot against perpetual** (Bitfinex/Deribit), above T-bills | 2023–26 | +0.3% a year (t 0.4) | entry only when it pays: +0.1% |
| **Same perpetual on Binance and Bybit**: sold where funding is high, bought where it is low | 2023–26 | net **+3.3% a year**, $665 on $20,000; T-bills paid 4.5% | average trade worse in **12 cases of 12** |
| **Two coins that move together**, one account | 2023–26 | 58% of the trades win, average trade **−0.21%**; pairs drawn at random: −0.25% | average loss 3.5 → 2.7%, win rate 58 → 54%, average trade −0.20% |
| **Gold against gold** (PAXG, XAUT, XAU), one account | 2025-04 → 2026-07 | −2.0% and +1.0% a year; T-bills 3.8% | worse in 2 cases of 2 |

* **The large gaps of the past were locked money**, not income: 98% of the 2020 minutes above costs fall
  in the weeks when OKX had frozen all withdrawals.
* **It is not free of risk.** Worst pair of the third line: SOL during the fall of FTX, −15.6% in eight days.
* **It cannot be done on a prop account**: there is one exchange, no money to tie up, and hedging across
  accounts is banned. Inside one account hedging is allowed, but not to reach the target without risk
  (HyroTrader's terms, §10.2(i)).
* **Why break-even does not help:** it decides when a trade ends, not what the price does next. Losses
  shrink, wins become rarer, and on a gap that closes it leaves just before the payment.
* **Root cause:** arbitrage pays for being cheap and fast. A prop account pays for carrying a risk.

### 7.14 The funding book: a candidate on trial (Addenda AA–AP)

**The idea.** On perpetual contracts, the side in the majority pays the other one every few hours: that
is funding. The book takes the unpopular side: it buys the coins whose funding is lowest and sells those
whose funding is highest, about 35 contracts, as many dollars bought as sold.

**The frozen rule** (Addendum AJ, first run): contracts on both Binance and Bybit, listed 90 days, at
least $5M traded a day, market cap known and above $100M, outside Bybit's Innovation Zone. Buy the 30% with the
lowest seven-day funding, sell the 30% with the highest, weights in inverse proportion to volatility,
seven daily tranches, 0.75% of risk a day, at most 1.9× the balance, out for the day at −3%. Costs
charged: 0.10% of every trade (measured on 45.8 million Bybit trades: 0.058 ± 0.007%).

| Bybit's prices and funding, first run | 2021 (half) | 2022 | 2023 | 2024 | 2025 | 2026 | 2023–26 |
|---|---|---|---|---|---|---|---|
| Net, % of the balance a year | +31.1 | **−16.8** | **−8.8** | +13.3 | +27.5 | +53.6 | **+20.7** |

| One HyroTrader Two-Step evaluation, $100K, $579 | Expected value |
|---|---|
| 2023–26, corrected for bias, four runs | **+$11,428 to +$12,572** |
| the same machine without an edge | +$463 to +$1,696 |
| 2023–26, days in their real order, a start every 5 days | +$17,209 (39% funded) |
| 2021-07–2022 | +$39 |
| 2023 alone | −$90 |
| 2023–26, costs doubled | +$5,537 |
| 2023–26, one payout and never another | +$1,278 |
| 2023–26, funding not credited by the firm | +$3,229 |

**Why it is not proven.**
* **Its days are not independent.** Good and bad stretches last for months: ten quarters lost 45%, the next
  ten won 108%. The t of 2.8 found with independent days is about **2.0** once this is allowed for.
* **Deepest loss from a high:** 42% inside 2023–26, 53.5% since 2021 (fixed size). An account that must
  stop at −10% goes through several evaluations in such a stretch.
* **The payment itself covers little more than the costs** (2023–26: funding +9.3% a year, costs −8.2%).
  Most of the profit, +19.6% a year, came from prices: crowded coins falling behind the others.
* **It was chosen after many tests on the same days** (35 on crypto). With long phases even a book without any
  edge is worth +$3,253 on paper; what counts is the difference.
* **Nothing tried since improves it:** new supply, waiting orders, taker flow, ten documented rankings, equal
  betas, following its phases.

**How it will be judged (Addendum AN, `q22 forward`).** Only days from 2026-12-01 count. At each month's end
from 2027-02-28 to 2029-11-30, with n = the number of days: proven if t ≥ 2.75 × (1095/n)^¼, dead if
t ≤ −2.0, dropped if still open at the end. A book without an edge passes 5% of the time; a book as good as
this one looked, 51%.

```bash
q22 fetch-forward --out data/crypto_new          # once a month, about ten minutes
q22 forward   --data data/crypto_new             # the verdict so far

q22 fetch-forward --now --out data/crypto_new    # today's positions: data up to yesterday…
q22 positions --data data/crypto_new --balance 100000   # …and what the book holds, as a table and positions.csv
```

In a running month the funding of the last days is rebuilt from Binance's premium index: the list then
differs a little by name from the judged one, and collects 97% of the same payment (November 2026).

### 7.15 US shares held at constant risk (Addenda AS, AT)

**The idea.** Shares have paid more than T-bills for a century, as a reward for bearing their falls. Lucid and Topstep
close everything each evening, so that reward was out of reach. HyroTrader allows overnight and weekend
positions and lists SPY (the S&P 500) as a perpetual contract.

**The rule.** Always long. Position = 0.75% of the balance ÷ the size of a usual day (RiskMetrics volatility), at most 1.9×
the balance: large in calm markets, small in nervous ones. Traded when it is 20% off. Out for the day at −3%.
Costs charged: 0.10% of every trade, and the T-bill rate + 1% a year for holding.

| 1926-08 to 2026-10, 36,609 days | Net a year | t (3 required) | Value of a $579 evaluation | Same days without their average |
|---|---|---|---|---|
| **The rule** | **+5.3%** | **3.5** | **+$3,192** | +$1,487 |
| Since 1962, with the real lows of each day | +2.9% | 1.7 | +$1,870 | +$1,044 |
| On real minutes of the S&P future, 2010–26 | +6.7% | 2.6 | +$3,024 | +$337 |
| Holding costs the T-bill + 3% / + 5% | +3.3 / +1.3% | 2.2 / 0.9 | +$2,436 / +$1,784 | +$1,467 / +$1,450 |
| One payout and never another | | | +$325 | +$13 |

* **What an evaluation did:** 41% reached the funded stage, 35% were paid at least once, after 274 days in the middle case.
* **By decade:** from +$1,177 to +$6,283. In nine of ten the shares' own average added to it; not in 1967–76.
* **What holding really cost** (April to November 2026, Binance): 6.6% a year *less* than the T-bill for SPY, 1.1% less for
  QQQ. Eight months only, so the tests keep the T-bill + 1%.
* **Elsewhere, since 1990:** Europe +4.0% a year, Asia without Japan +4.3%, **Japan −0.8%**.
* **Holding only above the ten-month average** cuts the worst losses (2008: −3.0% instead of −18.9%), but evaluations
  are worth less with it since 1977: +$1,822 against +$2,156. In this contract a bad year already has a fixed price, the fee.

**With the funding book of §7.14 in the same account, half of the risk each** (four runs):

| | Funding alone | Both |
|---|---|---|
| Value of an evaluation, 2021-07 to 2026 | +$8,149 to +$12,166 | +$8,737 to +$9,357 |
| Deepest loss from a high | 40 to 54% | **22 to 28%** |
| t over the whole period | 1.8 to 2.0 | 2.3 to 2.4 |
| 2022 | −4 to −17% | **−14 to −20%** |

The two books' days are unrelated, but both lost in 2022. The pair is therefore not adopted; the shares alone are.

**What could still go wrong.** Shares can pay nothing for decades (Japan). Nearly half of the value comes from the
contract. HyroTrader forbids "one-sided all-in bets" (S2.9) and reviews accounts by hand (S2.A6): a steady size with a stop
is not that, but the firm decides. On Bybit, SPY's contract trades about $8M on a weekday ($21M in December 2026); under $5M the
firm calls a market small. If it says so, QQQ trades $25M (`--market QQQ`), but its hundred years were not tested.

```bash
q22 shares-today --balance 100000 --held 60000   # after New York's close: what to hold, and whether to trade
```

### 7.16 The puzzle: five sources, 17 markets, one account (Addenda AU–AY)

**The idea.** One bad stretch loses a prop account, so a single source of profit, however good, is fragile. Funds hold many
that fall at different times. Lucid and Topstep close everything each evening, and most sources need weeks. BrightFunded's
two-step account allows them: +8% then +5%, lost at −8% of the first balance (it never follows profits) or −4% in a day, no
time limit, no consistency rule, no swap with the swap-free option.

| Piece | What it holds | Why it should pay | Sharpe 1976–2026 | since June 2010 |
|---|---|---|---|---|
| SHARES | S&P 500, FTSE, DAX, CAC, Nikkei, ASX, always | paid to those who bear their falls | 0.49 | 0.61 |
| GOLD | gold, always | protection in bad times; no premium above the T-bill is documented | 0.18 | 0.43 |
| NEWS | currencies whose economy improves, against those that worsen (growth, inflation, rates, shares, trade-weighted value) | currencies are slow to take it in | 0.64 | 0.29 |
| VALUE | currencies that are cheap after inflation over five years | trade and prices pull them back | 0.46 to 2011 | **0.04** after |
| COINS | bitcoin and ether, with their trend of 1, 3 and 12 months | a young market with few professionals | 1.01 since 2016 | 0.64 since 2019 |

(One unit of risk each, after costs, every position charged fair interest as in a future.)

**The rule.** One unit of risk per piece, ÷ √5. The pieces' positions are added market by market, and only the sum is traded:
decided at each month's end, traded one full day later, and only when it is more than 20% away. A usual day is 0.75% of the
first balance, less when under 4% is left above the floor. Out for the day at −3%.

| June 2010 – 9 July 2026, after costs | The book | Shares and gold alone |
|---|---|---|
| A year, at 10% volatility | **+9.9%** | +8.0% |
| Sharpe · t (phases allowed for) | **1.02 · 4.00** | 0.81 · 3.32 |
| Deepest loss · worst year | **18.3% · −6.0%** | 20.1% · −11.1% |
| A $562 evaluation ($100K), days as they came / random quarters | **+$6,936 / +$6,561** | +$4,053 / +$4,641 |
| the same, with fair interest charged | **+$6,059 / +$5,798** | +$3,278 / +$4,418 |

| How it holds when things go wrong | Free swap | Fair interest |
|---|---|---|
| no edge at all: what the contract gives to anybody | +$1,748 / +$791 | +$1,841 / +$792 |
| **half of the edge gone** | **+$3,707 / +$2,853** | **+$3,894 / +$2,630** |
| costs × 3 | +$5,969 / +$5,201 | +$5,130 / +$4,517 |
| a dealer who takes 1% a year on every position | | +$4,270 / +$3,554 |
| a dealer who takes 3% | | +$2,041 / +$940, and nothing is left of the edge |

**What adds up, and what saves the account** (`q22 puzzle-layers`; random quarters, every line at the same average risk):

| $100K evaluation after two years, with | Average result | Lost without a payout | Lost in all |
|---|---|---|---|
| the S&P 500 alone | +$3,882 | 32% | 48% |
| six stock indices | +$2,847 | 45% | 64% |
| + gold | +$4,402 | 28% | 41% |
| + economic news | +$3,707 | 25% | 36% |
| + currency value | +$3,643 | 15% | 24% |
| **+ coin trends: the book** | **+$6,657** | **14%** | **24%** |
| the book, sizes that do not shrink in wild markets | +$6,066 | 20% | 33% |
| **the book, no smaller bets near the floor** | +$6,030 | **44%** | **84%** |
| the book, no stop for the day | +$6,713 | 14% | 25% |

Gold and coins bring most of the money. The rule that saves the most accounts is the smaller bet near the floor, and it only
works if the program knows what the account is worth: **always give `--equity`**. The stop for the day shows no gain: days
that bad are rare, and the test counts them at their full loss when they close lower. At full risk the book closed beyond the
firm's 4% on three days in 16 years (12 March 2020, −6.0%). (Over 50 draws of each day's lowest point; the tables above use
one, hence +$6,561.)

* **What an evaluation did in two years** (random quarters; in brackets, half of the edge gone): paid at least once 61% (41%), lost
  without a payout 14% (17%), still open 25% (42%). One in ten was lost after having been paid. First payout after about 187
  weekdays. Those that were paid received $9,980 in the middle case ($6,670).
* **The average hides the spread.** After two years the evaluation in the middle was at +$2,755, and 40% were still below zero. With
  half of the edge gone, the one in the middle was at −$562 (nothing received yet) and 60% were below zero.
* **Above zero** after a day 53% of the time, a month 60%, a year 81%, two years 95%.
* **When shares fall** (their worst fifth of months, −3.8% on average): gold +0.7%, news +0.9%, coins +0.6%, value −0.9%, the book
  −1.1%.
* **Longer:** Sharpe 1.06 since 1997, 1.11 since 1976 (free swap).
* **Checked** with separate code from the raw files: equal to 14 digits on 13,170 days; own version of the contract within
  $200; all markets put on one clock: no worse.

**Which account.** The smallest lots do no harm from $25,000 up: same Sharpe, same share of accounts lost. At $10,000 a third were
lost instead of a quarter. The $25,000 account costs €187 + 10% (about $220) and was worth +$1,240 to +$1,660 on average, depending on
the smallest index order, and +$490 to +$680 with half of the edge gone.

**If that firm says no.** FundedNext's Stellar 2-Step has the same targets, 10% of maximum loss and a swap-free option at +10% ($605 for
$100K), but wants at most 3% of open losses once funded. With the risk cut to a third there, the same book was worth +$2,400 to
+$2,720, and +$1,040 to +$1,060 with half of the edge gone.

**What can go wrong, in order of danger.**
1. **The firm.** Its payouts are its own claim. Its rules forbid "overexposure" without a number (its example: long EUR/USD, GBP/USD
   and AUD/USD together) and systems that "exploit market inefficiencies on a mechanical basis". This book holds up to 17
   positions, in all usually 3.5 times the account and at most 6.9 times (most of it currencies against each other), and against
   the dollar usually 0.35 times, at most 1.8 times. **Ask its support in writing before paying.**
2. **The price of holding.** If the swap-free account hides a fee of 3% a year, the edge is gone. Two weeks of holding show it.
3. **The edge is smaller than measured.** Published effects lose 26 to 58% (McLean & Pontiff 2016). VALUE has earned nothing since
   2010, NEWS almost nothing since 2020 (0.07), coins are fading (Sharpe 1.01 since 2016, 0.40 since 2023), and since 2020 the book earned no more than shares and gold
   alone (Sharpe 0.88 against 1.04).
4. **It was chosen among many tests.** The forward test is the only judge left: looks every half-year from 31 December 2027 to 2031.
   A useless book would pass it 5 times in 100, one with half of the edge 21, one as good as measured 57.

**When to stop:** four accounts lost in a row without a payout. That happens in 0.5% of cases if the edge is what was measured, in 28%
if there is none.

**Left out, and why:** price trends of indices, currencies and commodities (Sharpe −0.41 in 2010–19, +0.19 since), francs and yen as
insurance (they earn only the swap that this firm does not charge), option hedging before the close, calendar months. The rebalancing of pension funds
is on trial on new days only.

```bash
q22 fetch-macro                          # prices, rates and economic data up to yesterday
q22 puzzle-today --balance 25000 --equity 25000     # what to hold, in lots; equity = what the platform shows today
q22 puzzle-today --balance 25000 --equity 25400 --held "GBPUSD=-0.16,XAUUSD=0.01"     # what to change
```
Trade on Tuesday evenings and on the evening of a month's first weekday, about 21:00 to 22:00 in Paris: 15 orders on 4 evenings a month.

### 7.17 FTMO: which instruments, and what to do with them (Addenda AZ–BE)

**The rules that decide** (read on ftmo.com on 28 and 29 December 2026; [objectives](https://ftmo.com/en/trading-objectives/),
[Instant](https://ftmo.com/en/instant-account/), [holding](https://ftmo.com/en/faq/can-i-hold-positions-overnight-or-over-the-weekend/)):
Instant has no evaluation; 3% may be lost in a day and 10% under the highest balance ever reached, and that limit does not come back
after a payout; everything is closed before every break longer than two hours; the best day may be at most 30% of the profit paid.

**Which instruments** (`q22 ftmo-costs`, [`results/ftmo_costs_AZ.txt`](results/ftmo_costs_AZ.txt)). Price of one trade, in and out (spread of
the morning of 29 December 2026 and commission, without slippage), as a share of the instrument's usual day:

| | one trade | usual day | share |
|---|---|---|---|
| **US100** | 0.74 bp | 1.53% | **0.5%** |
| US30, GER40 | 0.5 bp | 0.9 to 1.1% | 0.5% |
| gold | 1.5 bp | 1.85% | 0.8% |
| US500, JP225 | 0.9 to 1.7 bp | 1.0 to 1.9% | 0.9% |
| UK100, AUS200 | 0.8 to 1.1 bp | 0.8% | 1.0 to 1.3% |
| EURUSD, GBPUSD, USDJPY | 0.6 to 0.7 bp | 0.37 to 0.47% | 1.5 to 1.6% |

(The tests below add slippage, half of the spread. US100 bought at 00:05 and sold at 22:45 pays what FTMO showed at those two minutes:
1.34 bp, 3.7 points. The rule that trades between 16:00 and 22:00 pays 1.10 bp, 3.1 points.)

In New York's first two hours (the same day, 15:30 to 17:22 in Paris, 72 readings) the order was the same and US100's lead larger: US100 0.34%,
US30 0.45%, GER40 0.50%, US500 0.8%, JP225 0.9%, gold 1.0%, EURUSD 1.53%, GBPUSD 1.55%, USDJPY 1.6%.

**Forex** is as cheap as an index per dollar traded and moves three to four times less. Three documented families, each before and after
FTMO's costs: by the clock 0.96 → −0.81 (AZ), on the days when somebody must trade 0.99 → 0.33 (BA), the trend of the day 0.48 → −0.61 (BC).
None is proven; the least bad days are Tokyo's payment days, the last London fixing of the month and the Fed's days.

**What to do with US100** (hours of Paris):

1. *Held:* bought at 00:05, sold at 22:45, Monday to Friday. FTMO's US100 opens at 00:05, and that is when its spread was widest (2.9
   points on 30 December 2026). Above 3.1 points, wait until it is back under them, ten minutes at most: waiting that long has cost nothing
   that can be told from luck.
2. *Followed:* looked at every half-hour from 16:00 to 21:30. Bought above its usual noise and above the average price of the day, sold
   below both, otherwise out; out at 22:00
   ([Zarattini, Aziz & Barbon 2024](https://ideas.repec.org/p/chf/rpseri/rp2497.html), with an average price instead of the VWAP).

The two are paid by different people (the fear of owning shares over a day; hedgers who must trade with the move) and their results are
almost independent. After costs, 1 unit of risk each: Sharpe 1.55 in 2010–18, 1.51 in 2019–May 2024, 0.76 since; two years of sixteen
below zero (2016 −1.2%, 2022 −2.0% at 10% volatility). On a broker's own prices since mid-2020: 0.83. The held half is the weak one of late:
0.75 over all the years but 0.02 since June 2024, against 1.22 and 1.15 for the other half.

**What an account was worth** (two years, after the fee; the days in their order / quarters drawn at random):

| | the whole average | half of it | none of it |
|---|---|---|---|
| Instant $100K, $3,202 | +$10,640 / +$9,340 | **+$4,522 / +$3,378** | −$751 / −$807 |
| 1-Step $100K, $533 | +$15,430 / +$12,716 | **+$5,265 / +$4,175** | +$601 / +$403 |
| 2-Step $100K, $577 | +$9,562 / +$8,028 | +$1,741 / +$1,551 | −$427 / −$265 |

With half of the average, 75 to 87 of 100 Instant accounts pay at least once in two years, about a fifth of them within three months; 42 to 53 of
100 1-Step accounts do. Instant is dearer because it sells time, not better terms (Addendum BE).

```bash
q22 instant-today                                              # an Instant of $100K that starts today
q22 instant-today --account 1-step --first 10000 --balance 10180 --highest 10210 --open 27980 --close 27949 --best 95
q22 instant-study                                              # the numbers of this section
```

The first run fetches about 100 MB of public ticks (Exness); the next ones a few MB. `--open` is the price of US100 at 15:30 in Paris, `--close`
that of 22:00 the day before, both from FTMO's platform. **PLAUSIBLE, not proven:** every day used has been seen, US30 failed the same test,
and a verdict on new days needs one to five years. FTMO's spread was read on its page on one day and one night only, 29 and 30 December 2026: US100
1.95 points in the morning, 1.45 at each of 72 readings between 15:30 and 17:22 in Paris, 2.03 at 22:45, 2.93 in the first seconds after 00:05 and
2.2 to 2.9 during the next 17 minutes. With costs twice as large the Sharpe ratio would be 1.00.

### 7.18 Divergences between any two markets: a setup every day, a payment on none (Addendum BF)

One market goes through its last swing low or high, the other does not. Nasdaq with the S&P 500, the Dow and the dollar index; the 21 duos of
seven currency pairs, turned upside down when they usually move in opposite directions ([`results/divergences_BF.txt`](results/divergences_BF.txt),
15-minute candles, 8:00 to 21:00 in Paris; strict: at the day's low or high, in the usual "killzone", with an engulfing candle).

| | US100 with US500 | US100 with the dollar | one linked currency duo | any of the linked duos |
|---|---|---|---|---|
| days with a divergence, since 2019 | 99% | 100% | 100% | 100% |
| days with a strict one | 4% | 7% | 13% | **54%** |
| won, target twice the stop (strict) | 33% (36%) | 35% (41%) | | 35% (38%) |
| needed after FTMO's costs | 40% (42%) | 40% (44%) | | 42% (40%) |
| the same trade at that hour on other days | 34% (37%) | 35% (42%) | | 35% (37%) |
| result after costs, in stops | −0.18 (−0.15) | −0.13 (−0.07) | | −0.19 (−0.05) |

None of the 22 numbers that judge passes; of 390 averages in the whole table 7 end above zero, none with a t above 1.3. The trade in the other
direction loses too. As a filter for the rule that follows US100 (§7.17) the second chart changes nothing: +0.083 against +0.068 units of
risk a trade (t 0.5). Linked currencies do close their gap (AUD/USD with NZD/USD, five minutes, t 10), by a sixteenth of what two trades cost.

**A partner has to be a real one.** The Nasdaq diverges from the dollar index in 41 of 100 breaks, and in 41 of 100 from the dollar index of
*another week*: there is no link that could break. With the S&P 500 it is 27 against 41.

[`tradingview/divergence.pine`](tradingview/divergence.pine) marks these divergences on a chart, shows how strong the link is and hides them when
it is weak. Its text, run candle by candle, finds the same 2,198 divergences as the engine on four pairs of markets; it has not been compiled by
TradingView.

```bash
q22 fetch-dollar                                  # the dollar index every five minutes since 2012, built from five pairs
q22 fetch-cfd --symbol DXY --from 2021-06 --to 2026-11
q22 divergences                                   # the numbers of this section; --check shows data, costs and frequency only
```

## 8. Earlier results on free data (2020–23 index CFDs, BTC)

The data is public and free (see [`data/README.md`](data/README.md)). Costs are always
included: MNQ/MES commission per side plus 1 tick of slippage on every market fill. Fills happen
at the next bar's open. A stop is assumed to fill first when stop and target are both inside one
bar, and a target needs a one-tick trade-through.

### 8.1 Ablation — 11 variants, Deflated Sharpe corrected for 11 trials

The design was pre-registered in `config/research_ablation.toml`: four intraday strategies,
Topstep 50K rules, $250 risk budget, 5-minute bars. Full tables are in
[`results/`](results).

| Variant | NDX 2020-09→2023-09 Sharpe (net $) | S&P 500 same period | NQ 2026-04→09 |
|---|---|---|---|
| All four · gating + adaptive health (the original design) | 0.21 (+$1.5k) | 0.18 (+$1.5k) | −0.90 |
| All four · no gating | 0.77 (+$8.2k) | 0.11 (+$1.2k) | −1.22 |
| **noise_breakout alone · no gating** | **1.26** (+$13.9k, 754 trades, PF 1.30, DSR 0.75) | **1.02** (+$11.5k, 797 trades, PF 1.22, DSR 0.57) | **−1.53** (−$1.1k, 49 trades) |
| noise_breakout alone · gated | 0.92 | 0.43 | −0.95 |
| orb alone | 0.65 | 0.14 | −0.39 (4 trades) |
| last_half_hour alone | −1.50 | −2.22 | +0.93 (13 trades) |
| vwap_reversion alone | 0.10 | −1.13 | +2.52 (15 trades) |

How to read it:
* The noise breakout is the only strategy positive on both 2020-23 indices after costs and
  deflation.
* The S&P 500 period overlaps the paper's own sample (2007–2024), so it is not out-of-sample for
  the idea. Nasdaq-100 is a different index, which makes it a partial replication.
* The 2026 sample is about 110 sessions. Over that span the annualised Sharpe has a standard
  error of about 1.5, so −1.53 sits about 1.9 standard errors below the 2020-23 estimate. That
  is a real warning sign, not proof that the edge has decayed. **Treat the first live months
  as the real test**, starting in `signals` or `assist` mode.
* `last_half_hour` failed on both indices, even though the Gao et al. effect was published.
  Intraday edges decay once they are published (McLean & Pontiff 2016).

### 8.2 Probability of passing — rolling-start evaluations (`q22 passrate`)

A sequential replay only contains 5–12 evaluations in three years. So `q22 passrate` starts a
fresh Topstep 50K Combine **every 5 sessions** and lets the engine trade it until it passes or
fails. Neighbouring runs overlap, so the 95% interval uses the number of *independent* attempts.

| Shipped config | Pass rate (95% CI) | Sessions to pass: median (IQR) | Expected time to a funded account | Expected fees per funded account* |
|---|---|---|---|---|
| MNQ, $250 risk, NDX 2020-23 | **59%** (30–84%, ≈9 independent) | 61 (43–116) ≈ 3 months | ≈ 6.4 months | ≈ $490 (+ API ≈ $590) |
| MES, $250 risk, S&P 2020-23 | **50%** (20–79%, ≈7 independent) | 88 (62–150) ≈ 4 months | ≈ 9.5 months | ≈ $640 (+ API ≈ $780) |

\* Topstep Standard path: $49 per month of Combine plus a $149 activation when you pass. The API
adds $14.50 per month. These figures include the failed attempts (≈ 1/p evaluations per
funded account).

A "failure" here includes q22's own **guard stop**: once less than 25% of the max loss remains,
the guard stops trading, and the study books the evaluation as failed. A human might keep trading
it. Topstep would not yet close it.

**Risk per trade** ([`results/passrate_risk_sweep.txt`](results/passrate_risk_sweep.txt)):

| Risk per trade | Effect |
|---|---|
| ≤ $150 | Starves the strategy: the stops are too wide to size even one micro, so evaluations drag on for 6–17 months. |
| $250–300 | About the same pass rate as $200, about 30 sessions faster. |
| above $300 | Changes nothing: the guard's 15%-of-buffer cap binds. |

**The consistency lock helps.** With the lock: 59% on NDX and 50% on S&P. Without it: 58% and
41%.

### 8.3 Crypto: BTC daily trend on HyroTrader rules

These numbers are for 2014-01→2026-10, hourly bars, HyroTrader 2-step phase 1 ($10k, +10%
target, 10% max loss, 5% daily limit measured from the day's high, stricter than the firm's current
rule: 5% below the equity of 00:00 UTC), 1.5% risk per trade with an exchange-side stop.

| Metric | Result |
|---|---|
| Trades / win rate / PF | 193 / 37% / 1.90 (+0.36R average) |
| Sharpe (daily) | 0.68 |
| Max drawdown | −$550 |
| Passed phase 1 | 99% of decided rolling starts |
| Calendar days to pass (median) | **537 (≈18 months)** |
| Rolling starts still unfinished at the data end | 158 of 446 |

It almost never fails, but it is slow. The deposit ($119 for $10K in December 2026) comes back with
the first payout and there is no time limit, so it can work as a patient side position. It is not a
fast path. On the same rules, a trend book on BTC was worth −$577 per evaluation in 2025–26
(Addendum AA).

The guard caps risk at 15% of the buffer, which is $150 (1.5%). Raising the risk setting further
changed nothing.

### 8.4 What is *not* modelled

* The funded stage: Topstep Express Funded payout rules (changed in April 2026), scaling plans,
  HyroTrader's funded-stage limits (25% margin cap, 2× notional) for the BTC trend of §8.3. The books of
  §7.14 and §7.15 do go through HyroTrader's funded stage: payouts, reset, limits.
* Whether HyroTrader's simulated account credits funding (§9): unconfirmed.
* Queue position and partial fills.
* Real CME futures microstructure. The 2020-23 files are index CFD prices with tick volume, a
  close proxy for MNQ/MES but not the futures themselves. The bundled 2026 file *is* NQ futures.
* News days, unless you list the events (`news_events`).

## 9. Going live (Topstep, Lucid)

The NQ/ES portfolio ships as `config/nq_es_topstep_50k.toml` and `config/nq_es_lucidflex_50k.toml`
(both start in `mode = "signals"`). `config/nq_es_replay.toml` replays it on your Databento
files with no account.

**Topstep:**

1. Run the demo. Read the decision log until every block reason makes sense to you.
2. Buy a 50K Combine and subscribe to the TopstepX API (code `topstep`: $14.50/month). Create an
   API key.
3. Set your credentials (environment variables only, never in config files):
   `export Q22_PROJECTX_USER=… Q22_PROJECTX_KEY=…`
4. Check the config: `q22 check -c config/nq_es_topstep_50k.toml`, then
   `q22 broker-check -c config/nq_es_topstep_50k.toml` (read-only). Add the week's tier-1 news
   times (UTC) to `news_events`.
5. Run it **on your own computer** (no VPS, VPN or cloud). Start with `mode = "signals"` for a
   week, then `assist`, then `auto`.
6. Keep the dashboard tab visible. New entries pause if it has been hidden for 3 minutes.
7. When you restart mid-evaluation, copy the balance and the Maximum Loss Limit level from
   Topstep into `resume_balance` and `resume_threshold`.
8. Kill switch: the dashboard button or Ctrl-C. Both flatten everything when
   `flatten_on_exit = true`.

**Lucid (through Rithmic):**

1. **Conformance (one time).**
   * Ask Rithmic for the R | Protocol API dev kit and pass their conformance test, run on their
     test system.
   * Rithmic then gives you the **app-name prefix** and the production/paper **WebSocket URL**.
   * Without it, Rithmic refuses the login. That is Rithmic's rule, not q22's.
2. **Credentials** (environment only):
   ```
   export Q22_RITHMIC_URL=wss://…  Q22_RITHMIC_SYSTEM="<the system name shown in R|Trader Pro for your Lucid login>"
   export Q22_RITHMIC_USER=…  Q22_RITHMIC_PASSWORD=…  Q22_RITHMIC_APP_NAME=<prefix>:q22
   ```
   Optional: `Q22_RITHMIC_ACCOUNT`, if your login has several accounts.
3. **Read-only check.** `q22 broker-check -c config/nq_es_lucidflex_50k.toml` should list your
   account and front-month bars for MNQ and MES.
4. **Run.** `q22 run -c config/nq_es_lucidflex_50k.toml`.
   * Use `signals` for a week, then `assist`, then `auto`.
   * Every entry is an exchange-side market bracket with the CME automated-order flag.
   * Positions are flat by 15:58 ET, earlier than Lucid's 4:45 PM cut-off.

The Rithmic and Tradovate adapters are tested against message-level unit tests and their
library's documented API. **They have not been run against a live Rithmic or Tradovate server
from this environment**, because no credentials are available here. Do the read-only check, then
paper-trade, before risking an evaluation.

**HyroTrader (terms of 2026-12-14, checked December 2026):**

* **Bots are allowed** when the strategy is your own. For the BTC trend: `config/hyrotrader_btc.toml`,
  `broker = "bybit"`, `bybit_base = "https://api-demo.bybit.com"`, and `Q22_BYBIT_KEY` /
  `Q22_BYBIT_SECRET` in the environment (a trade-only key, no withdrawal permission).
* **For the funding book, check one thing first, for free:** on the trial account, hold a small
  position across 00:00, 08:00 or 16:00 UTC and read the transaction log. If no funding is credited,
  the book is worth about a quarter of the figure above (+$3,229).
* **The limits that matter:** Two-Step daily limit 5% below the equity of 00:00 UTC, One-Step 4%; maximum
  loss 10% and 8%; one day counts for at most 40% of the target; 4 trading days per phase (3 on One-Step);
  coins under $100M of market cap or in the Innovation Zone at most 5% of the balance in all. Once funded: at most 2×
  the balance and 25% of margin, each payout at most 5% of the balance, then the balance starts again.
* **What the firm may do:** passing does not oblige it to offer a funded account, and its reviewers can
  refuse a payout they judge to be gambling. The payer is a company in the British Virgin Islands.

## 10. Dashboard and security

* **Live tab:** KPIs (balance, buffer meter, today's P&L against the loss stop and the profit
  lock, trades), candles with VWAP, entry and exit markers and the stop and target lines,
  position, regime and its features, the strategy table (fit × health → allocation), daily
  equity, the closed trades, and a filterable decision log. With two index instruments it also
  shows the **NQ ↔ ES confirmation panel**: each index's % move since the open, where it sits
  against its noise area, and whether a breakout is confirmed, divergent (skipped) or absent.
  All times are New York time.
* **Backtests tab:** any report in `reports/`: P&L curve, breakdowns by strategy, regime and exit
  reason, prop attempts, trades, and pass-rate studies.
* **Rules tab:** the compliance checklist, firm rules, guard limits and sources.
* **Security:** the dashboard binds to `127.0.0.1` by default. Every API call needs the session
  token printed at start-up (or set `Q22_DASH_TOKEN`). Controls ask for confirmation. There are
  no third-party scripts at runtime: the chart library is vendored, Apache-2.0 with the
  attribution shown.

## 11. Sources

**Strategies and statistics**
* Zarattini, Aziz & Barbon (2024), *Beat the Market: An Effective Intraday Momentum Strategy for
  S&P500 ETF (SPY)*, SSRN 4824172 — https://papers.ssrn.com/sol3/papers.cfm?abstract_id=4824172
* Gao, Han, Li & Zhou (2018), *Market Intraday Momentum*, Journal of Financial Economics —
  https://www.sciencedirect.com/science/article/abs/pii/S0304405X18301351
* Moskowitz, Ooi & Pedersen (2012), *Time Series Momentum*, JFE —
  https://doi.org/10.1016/j.jfineco.2011.11.003
* Bailey & López de Prado (2014), *The Deflated Sharpe Ratio* —
  https://sdm.lbl.gov/oapapers/ssrn-id2507040-bailey.pdf
* McLean & Pontiff (2016), *Does Academic Research Destroy Stock Return Predictability?* —
  https://doi.org/10.1111/jofi.12365

**Time cycles and liquidity levels (section 7.6)**
* Osler (2005), *Stop-loss orders and price cascades in currency markets*, Journal of
  International Money and Finance 24(2) — https://www.newyorkfed.org/research/staff_reports/sr150.html
* Kavajecz & Odders-White (2004), *Technical Analysis and Liquidity Provision*, Review of
  Financial Studies 17(4) — https://doi.org/10.1093/rfs/hhg057
* Andersen & Bollerslev (1997), *Intraday periodicity and volatility persistence in financial
  markets*, Journal of Empirical Finance 4(2–3) — https://doi.org/10.1016/S0927-5398(97)00004-2
* Baltussen, Da, Lammers & Martens (2021), *Hedging demand and market intraday momentum*, JFE
  142(1) — https://doi.org/10.1016/j.jfineco.2021.04.029
* Lévy's arcsine law (1940), where a random walk's maximum falls in time —
  https://en.wikipedia.org/wiki/Arcsine_laws_(Wiener_process)

**US shares at constant risk (section 7.15)**
* Harvey, Hoyle, Korgaonkar, Rattray, Sargaison & Van Hemert (2018), *The Impact of Volatility Targeting*, Journal of
  Portfolio Management — https://people.duke.edu/~charvey/Research/Published_Papers/P135_The_impact_of.pdf
* Moreira & Muir (2017), *Volatility-Managed Portfolios*, Journal of Finance — https://doi.org/10.1111/jofi.12513
* Dimson, Marsh & Staunton, 125 years of shares against bills (summary) —
  https://www.jbs.cam.ac.uk/2025/report-stocks-have-far-outperformed-over-the-past-125-years/
* Faber (2007), *A Quantitative Approach to Tactical Asset Allocation* — https://doi.org/10.3905/jwm.2007.674809; and its
  critic, Zakamulin (2014, 2015) — https://doi.org/10.1057/jam.2014.25 · https://papers.ssrn.com/abstract=2677212
* Hurst, Ooi & Pedersen (2017), *A Century of Evidence on Trend-Following Investing* —
  https://www.aqr.com/insights/research/journal-article/a-century-of-evidence-on-trend-following-investing
* Erb & Harvey (2013), *The Golden Dilemma* (why gold is not held here) — https://www.nber.org/papers/w18706

**Crypto: arbitrage and funding (sections 7.13 and 7.14)**
* Makarov & Schoar (2020), *Trading and arbitrage in cryptocurrency markets*, JFE — https://eprints.lse.ac.uk/100409
* Crépellière, Pelster & Zeisberger, *Arbitrage in the market for cryptocurrencies* —
  https://wiwi.uni-paderborn.de/fileadmin-wiwi/cetar/TAF_Working_Paper_Series/TAF_WP_067_CrepellierePelsterZeisberger2022_rev.pdf
* Schmeling, Schrimpf & Todorov, *Crypto carry*, BIS Working Paper 1087 —
  https://www.bis.org/publications/working-paper-1087-crypto-carry
* He, Manela, Ross & von Wachter, *Fundamentals of Perpetual Futures* — https://arxiv.org/abs/2212.06888
* Zhivkov (2026), *The Two-Tiered Structure of Cryptocurrency Funding Rate Markets*, Mathematics —
  https://www.mdpi.com/2227-7390/14/2/346
* Koijen, Moskowitz, Pedersen & Vrugt, *Carry* (its long good and bad phases) — https://www.nber.org/papers/w19325
* Tadi & Witzany, *Copula-based trading of cointegrated cryptocurrency pairs* — https://arxiv.org/abs/2305.06961
* Fil & Kristoufek, *Pairs trading in cryptocurrency markets* — https://ieeexplore.ieee.org/document/9200323
* OKX's frozen withdrawals (2020) —
  https://coindesk.com/markets/2020/10/16/okex-suspends-withdrawals-says-key-holder-not-available-due-to-cooperation-with-investigation/
* Funding of the gold contracts — https://blockworks.com/insights/ethena-gold-basis
* Every other source is named next to the test it was used for in
  [`research/PREREGISTRATION.md`](research/PREREGISTRATION.md), Addenda Y to AT.

**Prop-firm rules (Topstep, Lucid, Apex: October 2026; HyroTrader: December 2026. Verify before you buy: firms change rules often)**
* Topstep:
  * TopstepX API access — https://help.topstep.com/en/articles/11187768-topstepx-api-access
  * Pricing — https://help.topstep.com/en/articles/14289835-topstep-pricing-and-payment-questions
  * Pricing and activation fee — https://www.fundedfuturesfamily.com/topstep-activation-fee/
  * Consistency rule — https://proptradingvibes.com/blog/topstep-consistency-rule
  * Rule changes and the DLL removal on TopstepX — https://tradecovex.com/guides/topstep-rule-changes-2026
  * VPN/VPS policy — https://proptradingvibes.com/blog/topstep-vpn-policy
  * Automation — https://blog.pickmytrade.io/topstepx-automation-2026/
  * Rules overview — https://www.futureshive.com/blog/topstep-rules-explained
* ProjectX Gateway API —
  https://gateway.docs.projectx.com/docs/api-reference/order/order-place/ ·
  https://gateway.docs.projectx.com/docs/api-reference/market-data/retrieve-bars/
* HyroTrader:
  * General terms — https://www.hyrotrader.com/terms-and-conditions/ · funded agreement —
    https://www.hyrotrader.com/challenge-terms/ · prices — https://www.hyrotrader.com/llms.txt
  * Trading rules — https://www.hyrotrader.com/trading-rules/
  * Daily limit — https://www.hyrotrader.com/faq/rules/how-is-the-5-daily-drawdown-calculated/
  * Bots — https://www.hyrotrader.com/faq/getting-started/can-i-use-a-trading-bot-or-an-ai-agent/
  * Bybit API setup — https://www.hyrotrader.com/faq/bybit-platform/how-to-correctly-set-up-bybit-api-and-why-am-i-getting-an-error-when-connecting-the-api/
  * Reviews — https://cryptoslate.com/prop-firms/hyrotrader-review/ ·
    https://thetrustedprop.com/blogs/hyrotrader-review-2026-rules-fees-payouts
  * Rules overview — https://www.proptradingvibes.com/blog/hyrotrader-rules-overview
* Bybit v5 API — https://bybit-exchange.github.io/docs/v5/position/trading-stop
* Lucid Trading:
  * Rules and automation — https://tradetanto.com/learn/lucid-trading-rules-explained-every-plan-rule-and-limit ·
    https://velotrade.com/blog/lucid-trading-review
  * 50K plans — https://proptradingvibes.com/blog/lucid-trading-50k-account-rules ·
    https://damnpropfirms.com/prop-firms/lucid-trading-rules-payouts/
  * Platforms — https://proptradingvibes.com/blog/lucid-trading-platforms
* Tradovate API access (prop and evaluation accounts not eligible; $25/month add-on) —
  https://support.tradovate.com/s/article/Tradovate-API-Access?language=en_US ·
  https://partner.tradovate.com/api/rest-api-endpoints/authentication/access-token-request
* Rithmic:
  * R | Protocol API — https://www.rithmic.com/apis
  * Conformance requirement — https://blog.pickmytrade.io/rithmic-access-denied-api-access-level-error-fix/
  * `rithmic-rs` Rust client (MIT/Apache-2.0) — https://crates.io/crates/rithmic-rs
* Apex PA automation ban —
  https://support.apextraderfunding.com/hc/en-us/articles/31519788944411-Performance-Account-PA-and-Compliance

**The puzzle (§7.16)**
* Economic news in currencies: Dahlquist & Hasseltoft 2020 — https://econpapers.repec.org/RePEc:eee:jfinec:v:136:y:2020:i:1:p:152-167 ·
  Brooks, Feilbogen, Ooi & Akant 2023 — https://www.aqr.com/Insights/Research/White-Papers/Economic-Trend
* Currency value: Asness, Moskowitz & Pedersen 2013 — https://doi.org/10.1111/jofi.12021
* Gold: Erb & Harvey 2013 — https://doi.org/10.2469/faj.v69.n4.1 ·
  Chicago Fed Letter 464 — https://www.chicagofed.org/publications/chicago-fed-letter/2021/464
* Coins: Liu & Tsyvinski 2021 — https://doi.org/10.1093/rfs/hhaa113
* Effects fade once published: McLean & Pontiff 2016 — https://doi.org/10.1111/jofi.12365
* On trial or left out: Harvey, Mazzoleni & Melone 2025 — https://www.nber.org/papers/w33554 ·
  Baltussen, Da, Lammers & Martens 2021 — https://doi.org/10.1016/j.jfineco.2021.04.029 ·
  Ranaldo & Söderlind 2010 — https://doi.org/10.1093/rof/rfq007 ·
  Keloharju, Linnainmaa & Nyberg 2016 — https://doi.org/10.1111/jofi.12398 ·
  Moskowitz, Ooi & Pedersen 2012 — https://doi.org/10.1016/j.jfineco.2011.11.003
* BrightFunded: rules — https://help.brightfunded.com/en/articles/18450320-2-step-bright-evaluation-rules · prohibited strategies —
  https://help.brightfunded.com/en/articles/9241704-which-strategies-are-prohibited-at-brightfunded · swaps —
  https://help.brightfunded.com/en/articles/9286673-what-are-the-swap-fees · prices — https://brightfunded.com/cfds
* FundedNext: Stellar 2-Step — https://help.fundednext.com/en/articles/17255124 · swap-free —
  https://help.fundednext.com/en/articles/8019806 · the 3% limit — https://help.fundednext.com/en/articles/14702245

**Data**
* Databento GLBX.MDP3 OHLCV-1m (ES and NQ, 2010–2026; your licensed copy, not redistributed) —
  https://databento.com/datasets/GLBX.MDP3
* US, European, Japanese and Asian shares, daily, and the T-bill: Kenneth R. French's data library —
  https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/data_library.html · S&P 500 and SPY prices — Yahoo Finance
* Macro and market data of the puzzle: see [`data/macro/README.md`](data/macro/README.md) (Bank for International Settlements, OECD, central banks,
  Yahoo Finance; gold and silver before 2000: Rob Carver, GPL-3)
* NQ 1-minute 2026 sample (MIT) — https://github.com/getdata-finance/nq-1m-ohlcv-stocks-historical-data
* Index 5-minute 2020-23 (MIT) — https://github.com/TheSnowGuru/Stocks-Futures-Financial-Time-series-Tick-Bar-Data
* BTC hourly — https://github.com/mouadja02/bitcoin-technical-indicators-dataset
* Binance public archive (candles, funding, premium index) — https://data.binance.vision
* Bybit public archive (every trade) — https://public.bybit.com/trading/ · notices —
  https://announcements.bybit.com
* Bybit candles and funding to July 2026 (MIT) — https://huggingface.co/datasets/rogerdehe/klines-bybit
* Market caps: Coin Metrics community data — https://coinmetrics.io · CoinPaprika —
  https://coinpaprika.com · **CoinCodex** — https://coincodex.com (free for non-commercial use, attribution
  required, not to be redistributed: the files stay on your computer)

---

*Research software, not investment advice. Prop-firm evaluations are paid products, and most
traders fail them. Never risk money you cannot afford to lose, and re-read your firm's current
rules before turning on `auto`.*

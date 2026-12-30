# Pre-registration — NQ/ES divergence study (written 2026-10-04, before any result was computed)

This file freezes **what will be tested, how, and what counts as a pass** before the 16-year
Databento data is examined. Anything that is changed after a result is seen gets logged in
§7 with the reason, and every variant ever evaluated counts toward the Deflated-Sharpe trial
count.

## 1. Data and split

* Databento GLBX.MDP3 `ohlcv-1m`, all ES and NQ contracts, 2010-06-06 → 2026-07-09.
  Converted with `q22 databento` into continuous front-month series:
  * roll to the next contract when its volume beats the front's on the previous session;
  * Panama back-adjusted, so point P&L is exact;
  * 65 rolls, 4,144 sessions.
* Only minutes where **both** NQ and ES printed a bar are used.
* **In-sample (IS): sessions 2010-06-07 → 2018-12-31.** All design choices, parameters and
  selection happen here.
* **Out-of-sample (OOS): sessions 2019-01-02 → 2026-07-09.** It is touched **once**, by the
  frozen portfolio. `q22 study` refuses OOS dates unless explicitly forced, and the forced run
  is logged in §7.
* Sessions are CME trading days (roll at 17:00 CT). RTH = 09:30–16:00 ET.

## 2. Execution model (same for every hypothesis)

* A signal on the close of bar *t* fills at the **open of bar t+1** plus 1 tick of slippage.
* The stop and target are resting orders. When both are touched in the same bar, the stop
  fills first. A target fills only on a trade-through of 1 tick. A gap through the stop fills at
  the open, and stops get 1 tick of slippage.
* Every trade is flat by **15:55 ET** (exit at that bar's close, minus slippage). This is
  stricter than both Topstep's 16:10 ET and Lucid's 16:45 ET cut-off.
* Costs per side: MNQ $0.75 commission plus 1 tick ($0.50); MES $0.75 plus 1 tick ($1.25).
  Results are reported in **R** (net of costs) and in **$ per micro contract**.
* At most one trade per hypothesis, side and session (events are counted, not bars).
* The "daily ATR" is ATR(14) of completed Globex sessions; no current-session information is
  used.

## 3. Hypotheses (parameters fixed here)

"X" is the index that sweeps a level and "Y" is the other index. Every hypothesis is tested
for the **bearish** case (highs) and its mirror, the **bullish** case (lows), pooled.

### Family A — SMT / SSMT divergence: sweep in one index, failure in the other → reversal

A sweep happens when X trades through its level by at least 1 tick. Y fails when its high (or
low) since the window start is still on the near side of its own level at that moment. The
confirmation, a market structure shift (MSS), is a 1-minute **close back through the level**
on X within 30 minutes of the sweep. The entry is on the next bar's open.

| id | Levels (per index) | Event window (ET) | Stop | Target |
|---|---|---|---|---|
| A1 | previous session high/low (Globex day) | 09:30–12:00 | traded index's extreme since the window start + 1 tick | 2R, else 15:55 |
| A2 | overnight high/low (18:00–09:30) | 09:30–11:30 | same | same |
| A3 | opening range 09:30–10:00 high/low | 10:00–14:00 | same | same |
| A4 | last 1-min fractal swing (high/low with 10 bars on each side, confirmed 10 bars later), both indices' swings formed within ±5 min of each other | 09:45–15:00 | same | same |

Each of A1–A4 is evaluated with two **legs**:
* `X`: trade the index that swept (fade the sweep);
* `Y`: trade the index that failed, in the reversal direction.

**Null models for family A:**
* the same trigger when **both** indices swept ("confirmed sweep, no SMT");
* a time-matched placebo: the same side, stop distance (in daily-ATR units) and target on 5
  random IS sessions at the same minute.

### Family B — intraday relative value (vol-normalised spread since the RTH open)

`s(t) = (NQ_t − NQ_open)/ATR_NQ − (ES_t − ES_open)/ATR_ES`, where `z = s / σ_s`. `σ_s` is the
standard deviation of the end-of-day `s` over the previous 20 sessions, scaled by √(elapsed
fraction of the session). The event is the first time |z| ≥ 2 between 10:00 and 14:30.

* **B1 reversion:** fade the leader. Legs: short the leader, or long the laggard.
* **B2 momentum:** follow the leader. Legs: long the leader, or short the laggard.
* Stop 0.25 daily ATR; target 0.5 daily ATR (2R); time exit at 15:55.
* Null: the time-matched placebo.

### Family C — lead–lag on 5-minute bars

* **C1:** a 5-minute return of X of at least 2 σ (σ = the 20-session std of 5-minute returns
  at that time of day) while Y moves less than 0.5 σ in the same direction → trade Y in X's
  direction.
* Stop 0.10 daily ATR; exit after 15 minutes or at 2R.
* Window 09:45–15:30, at most one per session per direction. Both directions (NQ→ES, ES→NQ)
  are pooled.

### Family D — cross-index confirmation of intraday momentum

The noise-area breakout (Zarattini et al. 2024, the q22 `noise_breakout` defaults) on index X,
checked at :00/:30 from 10:00.

* **D1:** split the breakouts into *confirmed* (Y is outside its own noise area in the same
  direction) and *divergent* (it is not). Hypothesis: confirmed > divergent in R.
* **D2:** fade divergent breakouts (enter against X), with the stop at the far side of the
  bar's range or 0.25 daily ATR, whichever is wider, and a 2R target.

### Family E — opening-gap divergence

* **E1:** the 09:30 gaps (open versus the previous RTH close, in daily-ATR units) have
  opposite signs and both exceed 0.10. Trade toward the gap fill on the index with the larger
  |gap|.
* Stop: 0.5 × that gap beyond the open. Target: the previous RTH close. Time exit 15:55.

### Family F — reference strategy (not divergence)

* **F1:** `noise_breakout` alone on MNQ and on MES (the q22 default). This shows whether the
  2020-23 CFD result holds on real futures in 2010-18.

**Trial count registered up front:**

| Family | Count |
|---|---|
| A (4 hypotheses × 2 legs) | 8 |
| B (2 × 2 legs) | 4 |
| C | 1 |
| D1 | 1 |
| D2 | 1 |
| E | 1 |
| F (2 instruments) | 2 |
| **Total** | **18** |

Any extra variant adds to this count.

## 4. Pass criteria in IS (all required)

1. n ≥ 100 trades in IS.
2. Net expectancy > 0 R, with t ≥ 2.0 (one-sided p ≈ 0.025) over trades.
3. It beats its null: the paired difference to the time-matched placebo has t ≥ 2.0. For
   family A it must also beat "confirmed sweep, no SMT" in mean R.
4. Net positive in at least 60% of the IS calendar years that contain at least 10 trades.
5. It still makes money with costs doubled.

Survivors are implemented as engine strategies with the exact IS rules. The portfolio is
formed **only** from survivors, plus F1 if F1 passes.

## 5. Portfolio objective (judged once, OOS)

The user's requirement is that *the sum of all bots must be winning with a prop-friendly
drawdown*. Frozen criteria for the OOS run:

* **Net:** combined net P&L > 0, and daily Sharpe > 0.5 after costs.
* **Drawdown:** the max end-of-day drawdown at the chosen size is ≤ 50% of the evaluation's
  max loss ($1,000 for a 50K account with a $2,000 limit).
* **Consistency:** positive in at least 5 of the 7.5 OOS years.
* **Pass rate:** the rolling-start pass rate under Topstep 50K and Lucid 50K rules is reported
  with its confidence interval.

Sizing is set from IS volatility: risk per trade so that the IS 99th-percentile daily loss is
below the guard's daily stop.

## 6. What would falsify the whole program

If no family-A hypothesis beats its null in IS, the conclusion is that NQ/ES SMT, as defined
here, has no measurable edge on 1-minute data in 2010-18. That would be reported as such, and
the portfolio would be built from what does survive. If nothing survives, nothing is traded.

## 7. Deviation log

**D-1 (2026-10-04, after the IS study run): result of the registered families A–E.**
All 15 harness hypotheses fail in IS:

| Family | Net R per trade | Gross R per trade | Placebo t | Yearly profile |
|---|---|---|---|---|
| A (SMT) | −0.33 to −0.52 | −0.07 to −0.02 | −0.1 to +1.4 | 0% of IS years positive |
| B | about −0.12 | | | |
| C1 | −0.34 | | | |
| D2 | −0.08 | | | |
| E1 | n = 21 | | | |

The forward-drift diagnostic shows no SMT information at +30, +60 or +120 minutes (|drift| < 0.01
daily ATR). Logged as **NOT PROVEN / rejected**. File: `results/study_is.txt`.

**D-2: F1 reference fails in IS with the registered cost model.**

| Contract | Net | Gross | Costs | PF |
|---|---|---|---|---|
| MNQ | −$16.4k | +$19.6k | $36.0k | 0.91 |
| MES | −$73.4k | −$38.6k | | |

The per-contract cost ($0.75 plus 1 tick per side) on 2010-18 prices was 3–10× today's cost
relative to price:
* NQ traded at 1,800–7,000 then, against about 25,000 in 2026;
* micro contracts did not exist before May 2019.

**D-3: additional cost model (reported next to the registered one, never instead of it).**
* Ratio back-adjusted data (`q22 databento --adjust ratio`), so percentage moves are exact.
* Costs expressed in basis points of notional, calibrated to 2026 prices:
  * MNQ: $1.25 per side at NQ 25,000 = **0.25 bp per side**;
  * MES: $2.00 per side at ES 6,500 = **0.615 bp per side**.
* The question this answers is *"would the rule be profitable at today's costs, in the market
  conditions of the time?"* Both cost models are always shown.

**D-4: new trials added after seeing D-1/D-2.** They count toward the Deflated-Sharpe trial
count: **18 registered + 4 new = 22**.

| Trial | Rule | Count |
|---|---|---|
| F2 | `noise_breakout` with the paper's own exit (`exit_mode = "checks"`): exit only when a 30-minute check closes back inside max(band, VWAP); protective stop 0.5 daily ATR, which also sizes the trade. MNQ and MES. This is the published rule, not a fitted one. | 2 |
| D1 | `peer_filter` confirm / diverge, evaluated on F2 as well as on F1. | +1 (D1 itself was registered) |
| A1n | "confirmed failed sweep" (both indices sweep the previous-session high/low, then MSS) traded as a reversal. Suggested by the null diagnostic of A1 (+0.06 ATR at +30 min, t = 3.3, n = 198). Data-snooped, so it must also pass OOS to be used. | 1 |

**D-5 (2026-10-04): in-sample engine results and the frozen portfolio.**
Files: `results/is_engine_matrix.txt`, `results/is_portfolios.txt`. IS, today-calibrated
basis-point costs; the registered per-contract costs are shown next to them in those files.

*Single bots:*

| Bot | Sharpe | Max DD |
|---|---|---|
| MNQ `noise_breakout`, resting | 1.23 | −$4.7k |
| MNQ `noise_breakout`, checks | 1.00 | −$2.3k |
| MES `noise_breakout`, checks + confirm | 0.68 | −$2.0k |
| MES `noise_breakout`, resting | 0.13 | |

*D1 (registered): a breakout confirmed by the other index beats a divergent one in all 4
comparisons.*

| Variant | Confirm | Diverge |
|---|---|---|
| MNQ resting | 1.17 | 0.51 |
| MNQ checks | 0.91 | 0.03 |
| MES resting | 0.51 | −0.32 |
| MES checks | 0.68 | −0.17 |

**VALIDATED in IS as a filter. Rejected as a reversal signal** (D2, A-family).

*Portfolios* (6 trials: P1/P2/P3 × risk $150/$250):

| Portfolio | Risk | Sharpe | Max DD | Pass rate | Median sessions to pass |
|---|---|---|---|---|---|
| P3 = MNQ resting+confirm and MES checks+confirm | $250 | **1.16** | −$4.6k (worst day −$557) | 52% (CI 36–68%) | 54 |
| P3 | $150 | 1.13 | | 55% | 97 |
| P2 | $250 | 1.12 | | 38% | |
| P1 | $250 | 0.63 | | | |

ORB was tried as a third bot (2 trials): MNQ Sharpe 0.44, MES −0.67. Rejected.

**Trial count: 30.**

**FROZEN:** P3 at $250 risk per trade (`config/research/frozen_P3_{contract,bps}.toml`).
* It meets the §5 sizing rule: the worst IS day of −$557 is below the guard's daily stop
  ($600).
* It does **not** meet the §5 drawdown criterion at this size: the 8.5-year max DD of $4.6k
  is above $1k. The OOS report will state this plainly, together with the risk per trade
  that would meet it.
* The next and only OOS run is 2019-01-02 → 2026-07-09 with both frozen configs.

**D-6 (2026-10-04): the one OOS run (2019-01-02 → 2026-07-09), frozen P3 at $250.**
File: `results/oos_P3.txt`; reports in `reports/oos_P3_*.json` and `reports/passrate_oos_P3_*.json`.

| | Registered micro costs | bps costs |
|---|---|---|
| Net | +$11,009 | +$14,583 |
| Daily Sharpe | 0.51 | 0.75 |
| PF | 1.14 | 1.22 |
| DSR (30 trials) | 0.24 | 0.51 |
| Max DD | −$2,437 | −$2,737 |
| Worst day | −$461 | −$427 |
| Positive years | 5/8 | 5/8 |
| Topstep 50K rolling pass rate | 45% (CI 22–70%) | 75% (CI 48–91%) |
| Median sessions to pass | 125 | 133 |
| MNQ bot | +$10.6k | +$14.6k |
| MES bot | +$0.4k | −$0.0k |

§5 verdict:

| Criterion | Result |
|---|---|
| Net > 0 | ✓ |
| Sharpe > 0.5 | ✓ (borderline with micro costs) |
| ≥ 5 positive years | ✓ |
| DD ≤ $1k | ✗ |
| DSR ≥ 0.95 | ✗ |

**Label: PLAUSIBLE, not VALIDATED.** About half of the OOS profit comes from 2022; 2025 and 2026 YTD
are flat to negative. Observed defect (not fixed, so the OOS stays clean): the MES bot cannot size
any trade once ES is above about 7,000. Its 0.5-ATR protective stop is then more than the $300 cap
on risk (15% of the buffer), so it took no trades in 2026. The DD criterion would need roughly
$100 of risk per trade (DD scales about linearly), at which size most signals cannot be sized
at all.

**D-7 (2026-10-04): the frozen P3 under Lucid rules (OOS, reporting only — no selection).**
Rolling-start pass rates, 2019-01-02 → 2026-07-09 (`results/oos_P3_lucid.txt`):

| Plan | Micro costs | bps costs | Median sessions to pass |
|---|---|---|---|
| LucidFlex 50K | 45% (CI 22–70%) | 75% (CI 48–91%) | about 125–133 |
| LucidPro 50K | 42% | 71% | |

No parameter was changed.

---

## Addendum C — "time cycles" (written 2026-12-02, before any cycles result was computed)

**Source claim** (a newsletter, "The Matrix Unlocked"): the trading day is delivered in cycles of
time. Each cycle leaves a high and a low, and (C1) the next cycle almost always reaches for one
of them. What price then does there tells who is in control:
* **(C2)** it takes the previous cycle's high and holds above → bullish;
* **(C3)** it takes it and slips back inside → it was a raid, and the move is lower.

Mirror rules apply at the low.

**Cycles.** Times are New York, Globex session 18:00 → 17:00. These are the Quarterly-Theory
partitions:

| Cycle | Boundaries | Confirmation window W |
|---|---|---|
| 6 h | Asia 18–00, London 00–06, NY AM 06–12, NY PM 12–17 | 60 min |
| 90 min | 16 per session (the last one is 30 min) | 15 min |
| 60 min | 23 per session | 10 min |

* Only transitions inside one session are used (no 17:00 break).
* Ratio-adjusted NQ is the primary instrument; ES is the replication.
* Both periods are reported, IS 2010-06 → 2018-12 and OOS 2019-01 → 2026-07. Nothing is
  selected between them.

**Definitions.**
* **Take:** the first 1-minute bar of cycle k that trades through the previous cycle's high (or
  low) by at least 1 tick. If both are taken in the same bar, the cycle is skipped. Only the
  first take per cycle counts.
* **Hold or raid:** the close of the bar W minutes after the take is compared with the level.
  Beyond it = **hold**. Back inside = **raid**. If the cycle ends first, the event is skipped.

**Tests.**
* **C1 reach:** the share of cycles that take the previous high or low, against a *day-swap
  null*. The null replays cycle k's path from a random other day at the same time of day, scaled
  by the ratio of daily ATRs and started at this cycle's open. That keeps realistic ranges and
  the time-of-day volatility, but removes any link to the previous cycle's levels.
* **C2/C3 direction:** the signed forward move after the confirmation bar, in daily-ATR units,
  at +W, +2W and to the cycle end. The sign follows the claim: hold → continuation, raid →
  reversal. *Placebo levels* get the same treatment: the previous high or low shifted by
  ±(10–50%) of the previous cycle's range. If the real levels do no better than placebo levels,
  the "cycle level" adds nothing beyond generic level-crossing behaviour.
* **Trades** (costs as registered, plus the bps model). Entry is the next bar's open after the
  confirmation bar; the exit is at the cycle end, or 15:55 ET at the latest.
  * **Raid reversal:** stop 1 tick beyond the cycle's extreme since the take; target the
    *other* side of the previous cycle's range (the opposite liquidity).
  * **Hold continuation:** stop 0.25 × the previous cycle's range back across the level;
    target 2R.

**Trial count.** 3 cycle lengths × 2 trade types = 6 new trials, on top of the earlier 30.

### Addendum C — results (2026-12-02)

Run with `q22 cycles --cost bps` (primary: ratio-adjusted data) and `--cost contract`. Raw output
is in `results/cycles_{bps,contract}.{txt,json}`. IS has 2,178 sessions and OOS 1,940.

**C1, reach: true as a statement, but nearly all of it is geometry.** The next cycle takes the
previous high or low in 79–90% of transitions. The registered day-swap null (a random day's
path at the same slot, ATR-scaled) does 75–88%. Every one of the 12 cells (3 lengths × 2
instruments × 2 periods) beats that null, by +1.5 to +4.6 points.

**C2 / C3, hold → continuation and raid → reversal: not supported.**
* After a take, "held at +W" is a coin flip: 48–51% in every cell.
* The forward move to the cycle end, signed by the claim, is within ±0.01 daily ATR everywhere.
* None of the 24 cells reaches t ≥ 2 in the claimed direction. The only |t| ≥ 2 is ES 60-min
  IS hold, at −3.66, which is the *wrong* way.
* Placebo levels (shifted ±10–50% of the range) behave the same as the real levels.

**Trades: all 6 registered trials fail.**
* Gross R is within ±0.05 everywhere.
* Net R is negative in 22 of 24 cells (bps model) and in 24 of 24 (contract model).
* The best cell is NQ 6h raid reversal, IS bps: +0.010R, t 0.34.

### D-8 (2026-12-02): exploratory checks added after seeing the registered results

These checks are labelled exploratory. Both periods had already been seen, so nothing here is
validated. Anything worth pursuing needs data after 2026-07-09.

1. **A stricter reach null.** The donor path is scaled by the ratio of the *previous cycles'*
   ranges instead of the daily ATRs, so the null inherits today's intraday volatility
   clustering.
   * The excess shrinks but stays positive in 12 of 12 cells: NQ +0.5 to +1.6 points, ES +1.8 to
     +3.8 points.
   * The real "both levels taken" share drops below the ATR null, but matches the range null,
     so volatility clustering explains it.
   * Verdict: a small, consistent "magnet" effect remains. It is about the size predicted by
     stop orders clustered just beyond prior extremes (Osler 2005). It is too small to trade on
     its own.
2. **Per-slot breakdown with a replication rule.** Each slot is tested on drift to the cycle
   end, in 160 slot-claims (40 slots × hold/raid × NQ/ES). A slot counts only if IS and OOS
   both reach |t| ≥ 2 with the same sign; chance alone gives about 0.2 such slots. Three
   replicate:
   * NQ 06:00–07:00: holds *reverse* (−2.01 / −2.06).
   * NQ 16:00–17:00: holds continue (+3.59 / +2.35).
   * ES 16:00–17:00: raids *continue* (−3.21 / −2.88 on the reversal claim).

   The 16:00–17:00 results are one effect: after the cash close, the take's direction persists
   whether it "held" or not. The drift is about 0.012 ATR (3–4 NQ points) in a thin market. Most
   prop rules require being flat for most of that hour. Not traded.
3. **The ICT / Quarterly-Theory SMT refinement.** Each take is split by whether the other index
   also took *its* previous-cycle level by the confirmation bar.
   * Raid + SMT → reversal: not supported (0 of 6 cells reach t ≥ 2; NQ 60-min IS is −2.92 the
     wrong way). This is consistent with family A.
   * Hold *without* the peer, on NQ 6-hour cycles: +0.044 ATR (t 2.46, n 279) in IS and +0.042
     (t 2.58, n 231) in OOS. It is positive on all three transitions in both periods.
   * The mirror on ES does not replicate in OOS (+0.040, t 1.92 → −0.003, t −0.17).
   * This is the only interesting lead: "NQ breaks the previous session's extreme alone and
     holds". **It is a candidate, not a result.** It needs fresh data.
4. **When the RTH high and low print, against Lévy's arcsine law in volatility time.**
   * The timing is almost exactly what a driftless random walk run on the intraday volatility
     clock predicts. For example, NQ's high falls in 09:30–10:00 in 27.0% of IS sessions, and
     the law predicts 27.3%.
   * One replicated asymmetry: the *low* prints at 09:30–10:00 about 5–6 points more often than
     predicted (NQ 32.4 / 33.8% vs 27.3 / 27.7%; ES 29.5 / 30.1% vs 24.0 / 24.3%). The low prints
     in the last 30 minutes less often (12–15% vs 18–19%).
   * That is the signature of the 2010–2026 upward drift (lows early, highs late), not of a
     time cycle.

**Trial count.** 30 earlier trials + 6 registered cycle trials = 36. The D-8 diagnostics are not
trading rules. If a D-8 candidate is ever traded, its Deflated Sharpe counts at least
36 + 24 (SMT cells) trials, and it must first pass on data after 2026-07-09.

## Addendum D — NQ/ES divergence at time-cycle levels, with stacked confirmations (written 2026-12-03, before any result was computed)

**The request.** Use NQ/ES divergence at time-cycle levels only, and add confirmations until an
edge appears:
* an engulfing candle after the divergence;
* news (a release in the last ~15 minutes, or a quiet day);
* targets at liquidity that has not been taken ("clean" highs and lows);
* several stop types and reward:risk ratios.

Adding filters until something works is the textbook way to manufacture a false edge. So the whole
grid is fixed here, every variant is counted as a trial, selection uses IS only, and at most three
variants see OOS once.

**Event — cycle divergence.**
* Cycles are those of Addendum C: 6 h, 90 min and 60 min.
* Within cycle k, the event is the first 1-minute bar at which exactly one index has traded beyond
  its own cycle k−1 high (or low) by at least 1 tick, cumulatively since the cycle opened, and the
  other has not.
* One signal per cycle at most: the first event that becomes a signal.
* The traded instrument is NQ. Replication swaps the roles and trades ES.

**Direction (2).**
* **REV** (classic SMT): fade the side where the divergence happened, i.e. short at highs and long
  at lows, whichever index led.
* **CONT**: only when the traded index is the leader, trade in the direction of its break.

**Confirmations.**
* **Engulfing (2): off / on.**
  * Off: the signal is the event bar.
  * On: the signal is the first 5-minute candle, clock-aligned and completed within 30 minutes of
    the event and inside the cycle, that engulfs the previous candle's body in the trade
    direction. Its close must not be beyond its open in the wrong direction, and the other index
    must still not have taken its level at the candle's close.
* **News (3): any / post / quiet.** News is detected causally from the data, because no calendar
  is available. A scheduled minute (08:30, 10:00 or 14:00 ET) is a release when its 1-minute NQ
  range is at least 3× the mean 1-minute range of the 30 minutes before it.
  * Post: the signal is 1–20 minutes after a release.
  * Quiet: no release so far in the session at the signal time.
* **Session (2): all / NY.** NY means signals from 07:00 to 15:30 ET.

**Execution.**
* Entry is the next 1-minute open after the signal.
* The exit is the stop, the target or 15:55 ET, whichever comes first.
* There are no overlapping trades within a variant: a signal is skipped while the previous trade
  is open.

**Stops (3).** Every stop is widened to at least 0.03 × daily ATR.
* **STRUCT**: 1 tick beyond the traded index's extreme between the event bar and the signal bar.
* **CANDLE**: 1 tick beyond the confirmation candle (the 5-minute engulfing candle, or the event
  bar when engulfing is off).
* **ATR**: 0.10 × daily ATR.

**Targets (5).**
* 1R, 1.5R, 2R and 3R.
* **LIQ**: the nearest *untaken* level in the trade direction at least 1R away. Candidate levels
  are the highs and lows of today's completed cycles at the same cycle length, plus the previous
  session's high and low. A level counts as untaken if nothing has traded through it since it
  formed. If there is no such level, there is no trade.

**Grid.** 3 × 2 × 2 × 3 × 2 × 3 × 5 = **2,160 variants**. The trial count for the Deflated Sharpe
is 2,160 + 36 earlier = 2,196.

**Selection (IS 2010-06 → 2018-12 only).** A variant is *eligible* only if all of these hold:
1. n ≥ 100 trades;
2. net mean R > 0 under **both** cost models, with t ≥ 3.0 under the contract model (the
   multiple-testing hurdle of Harvey, Liu & Zhu, 2016);
3. at least 60% of years with ≥ 10 trades are positive;
4. net R > 0 with costs ×2;
5. ES replication (same variant, roles swapped) has net R > 0;
6. plateau: the median net R of its 15 stop × target siblings is > 0;
7. Deflated Sharpe (per-trade Sharpe, 2,196 trials, using the variance of Sharpe ratios across
   the grid) is ≥ 0.95.

If nothing is eligible, the answer is "no edge" and nothing is run out of sample. Otherwise, the
(at most) 3 eligible variants with the highest IS t go to OOS once.

**OOS pass (2019-01 → 2026-07):** net R > 0 under both cost models; t ≥ 2.4 under the contract
model (Bonferroni over 3); ES replication > 0.

**Caveat.** Addendum C already looked at OOS cycle statistics in aggregate, though not at this
grid. The only untouched data starts after 2026-07-09.

A *confirmation ladder* (base → +engulfing → +news → +liquidity target, at STRUCT stop and 2R) is
reported descriptively for IS.

### Addendum D — results (2026-12-03)

**D-9: a counting error, not a design change.** The grid above is 3 × 2 × 2 × 3 × 2 × 3 × 5 =
**1,080** variants, not 2,160 (an arithmetic slip when writing). The code ran exactly the
registered grid. The Deflated Sharpe uses 1,080 + 36 = 1,116 trials.

Run with `q22 cycle-smt --phase is`; raw output in `results/cycle_smt_is.{txt,json}`. The run
took 35 s on 2,178 IS sessions.

**Selection: 0 eligible variants, so there is no OOS run.**
* Under contract costs, 4 of 898 variants (with n ≥ 30) are net positive. None reaches t ≥ 2; the
  best is +0.017R at t 0.15.
* Under the bps model, 34 of 720 variants with n ≥ 100 are positive. The best is
  `90m|Cont|raw|Quiet|Ny|Atr|3R` at +0.048R, t 1.77, with its ES mirror at −0.34R. That is below
  the best-of-720 expected from noise alone.
* **Gross R (before any cost) lies between −0.21 and +0.08 across all 720 variants.** The
  confirmations do not create a directional edge; they only change how much cost each trade
  carries:
  * Engulfing: average gross −0.036R vs −0.004R without it. Its better net R comes from fewer
    trades with wider stops.
  * ATR stop: gross +0.001R. The same cost effect.
  * Liquidity target: gross −0.008R, against −0.018 to −0.022R for the fixed 1–3R targets.
  * Post-news: gross +0.010R, on very small samples.

**D-9 (exploratory): post-news divergences.** The grid tested news poorly. The first divergence
of a cycle usually happens *before* 08:30, so post-news filters left only 6–69 trades. A direct
check looked at the first NQ/ES divergence at previous-cycle levels within 20 minutes after each
detected release (192–259 events per cycle length, IS).
* A fade gains +0.003 to +0.017 ATR at +15 minutes in all 6 rows (t 0.36–1.97).
* That is gone by +30 to +60 minutes.
* It amounts to a knee-jerk reversal worth about 1–5 NQ points: smaller than costs and slippage
  right after a release.

## Addendum E — Strategy Lab: 2,160 strategies through 8 agents (written 2026-12-07, before any result was computed)

**Inspiration.** A reel ("8 AI agents hunt for ideas, build the backtests and try to kill them")
with a dashboard reading 1,989 tested, 1,936 dead and 10 passed. Here the 8 agents are
deterministic Rust components (`q22-research::factory`, run by `q22 lab`). The gates are fixed
below and cannot be tuned from the UI. The UI chooses only the cost model and a seed; the seed
affects nothing but the prop simulation's start dates.

**Data.**
* NQ 1-minute, continuous front month. The `bps` model (primary) uses ratio-adjusted prices;
  the `contract` model uses Panama.
* ES is used for the peer filter and the replication.
* IS: 2010-06-07 → 2018-12-31. OOS: 2019-01-02 → 2026-07-09.

**Scout: 40 entry ideas.** At most one trade per strategy per day. A signal is set on a 1-minute
close; entry is the next open; the latest exit is 15:55 ET. In every idea, *follow* means trading
in the direction of the move and *fade* means against it.

| Idea | Signal |
|---|---|
| ORB 5 / 15 / 30 / 60 min × follow / fade (8) | First close outside the opening range, until 15:00 |
| Prior-day high/low × follow / fade (2) | First RTH trade through the prior day's high or low, until 15:00 |
| Overnight high/low × follow / fade (2) | Same, for the Globex overnight high or low |
| Gap ≥ 0.15 / 0.30 ATR × follow / fade (4) | Signal on the 09:30 bar |
| Noise band k = 0.5 / 1.0 × follow / fade (4) | RTH open ± k·ATR·√(elapsed/390), checked at :00 and :30 from 10:00 to 15:00 |
| TWAP deviation k = 0.20 / 0.35 ATR × follow / fade (4) | Close vs the time-weighted mean since 09:30, from 10:00 to 15:00 |
| Late momentum at 14:00 / 15:00 × follow / fade (4) | The sign of the move since 09:30 at that time |
| Cycle break 60 / 90 min × follow / fade (4) | First take of the previous cycle's high or low, 09:30–15:00 |
| NQ/ES divergence at prior-day or OR-30 levels × follow-leader / fade (4) | One index takes the level and the other has not |
| 15-minute burst ≥ 0.25 / 0.40 ATR × follow / fade (4) | From 10:00 to 15:00 |

**Builder.** Each idea is crossed with:
* 6 filters: none, peer agrees, peer disagrees (the other index's move since 09:30 has the same
  or opposite sign), low vol, high vol (ATR/price vs the median of the prior 250 sessions), and
  with the 20-day trend;
* 3 stops: 0.10, 0.25 or 0.50 × daily ATR;
* 3 targets: 1R, 2R, or none (time exit).

That gives 40 × 6 × 3 × 3 = **2,160 strategies**. The trial count for the Deflated Sharpe is
2,160 + 1,116 earlier = **3,276**.

**Gates (IS), applied in this order.** The funnel reports every gate.

| Agent | Gate | Rule |
|---|---|---|
| Backtester | trades | n ≥ 150 |
| Risk | positive | net mean R > 0 |
| Risk | drawdown | max drawdown of cumulative R ≤ 8R ($2,000 at $250 per R) |
| Statistician | t3 | t ≥ 3 |
| Statistician | dsr | Deflated Sharpe ≥ 0.95 (per-trade SR; variance of SR across the grid; 3,276 trials) |
| Devil's advocate | costs2 | mean R with costs ×2 > 0 |
| Devil's advocate | es | the same rule traded on ES, NQ as peer: mean R > 0 |
| Devil's advocate | plateau | median mean R of the 9 stop × target siblings > 0 |
| Devil's advocate | years | ≥ 60% of years with ≥ 10 trades are positive |

**Judge.** Up to 5 survivors by IS t, at most one per idea family, open OOS once. A finalist
passes if mean R > 0 and t ≥ 2.33 (one-sided 1%, Bonferroni over 5).

**Portfolio.** OOS passers are combined at 1R each.
* LucidFlex 50K simulation: $250 per R, +$3,000 target, $2,000 end-of-day trailing drawdown.
* Starts are rolled every 5 sessions over OOS.

**Honesty caveat.** Several families (noise band, cycles, NQ/ES divergence) were already examined
on OOS in Addenda A–D. OOS is therefore *not* untouched for them. Data after 2026-07-09 is.

### Addendum E — results and D-10 (2026-12-07)

**D-10: fixes from an independent code review, made after the first run.**
* The reviewer found **no look-ahead** in any of the 10 rules, the filters or the day context.
* Fixes applied:
  * Level breaks must be *fresh*: the previous bar was still inside the level (prior-day,
    overnight, cycle).
  * A bar that breaks both sides is skipped (cycle, SMT).
  * A flat peer or a flat 20-day trend counts as neither up nor down.
  * The volatility filters need a full 250-session history.
  * The LucidFlex simulation now reports unfinished evaluations separately.
* Both the first run (`results/factory_20261207_171816.json`) and the corrected run are kept.
  Neither has a survivor, so the fixes could not have been chosen to rescue a result.
* Documented, not changed:
  * Gaps and prior-day levels are measured on the Globex session, not RTH.
  * The time exit is the close of the 15:55 bar.
  * The vol filter under `--cost contract` uses Panama prices (the primary `bps` run uses ratio
    data).

**Result (bps, corrected).** 2,160 tested → 2,079 with ≥ 150 trades → 793 profitable after
costs → 18 within 8R drawdown → **0** with t ≥ 3 (the best is 2.83, ORB-30 fade). The Deflated
Sharpe benchmark is 0.19 per trade. The sealed OOS was not opened.

## Addendum F — Strategy Lab round 2: 24 new ideas (written 2026-12-07, before any round-2 result was computed)

**The request** was "add more strategy ideas until we find an edge". Each round adds trials, so
the bar rises: every round-2 strategy counts in the Deflated Sharpe, and the gates of Addendum E
stay exactly the same. Round 2 is **one** pre-registered round. A round 3 would need its own
addendum, with its trials added on top.

**New ideas**, each traded follow or fade (24 ideas; signals at or after 09:30; no look-ahead):

| Family | Idea | Signal | Documented in |
|---|---|---|---|
| calendar | Turn of month | Last trading day and first 3 trading days of the month; signal at the 09:30 bar, long (follow) or short (fade) | Lakonishok & Smidt 1988; McConnell & Xu 2008 |
| overnight_ret | Overnight move ≥ 0.25 / 0.50 ATR | Sign of (09:30 open − 18:00 open), at 09:30 | Overnight vs intraday returns (Lou, Polk & Skouras 2019) |
| prev_last_hour | Prior day's 15:00 → 16:00 move | Sign, at 09:30 | Intraday momentum spill-over (Gao et al. 2018) |
| nr7 | Day after an NR7 (prior Globex range is the narrowest of 7) | First close outside the 30-min opening range, until 15:00 | Crabel 1990 |
| inside_day | Day after an inside day | Fresh break of the prior day's high or low, until 15:00 | Crabel 1990 |
| prev_day_move | Prior day close-to-close ≥ 1.0 ATR | Sign, at 09:30 | Short-term reversal / continuation |
| open_reversal | The 09:30 → 10:00 move | Sign, at 10:00 | Opening-period reversal |
| small_or | 30-min opening range < 0.25 ATR | First close outside it, until 15:00 | Volatility contraction → expansion |
| prev_close_dev | At 11:00 / 13:00, price ≥ 0.5 ATR from the prior close | Sign, at that time | Mean reversion toward the prior close |
| late_momentum | The move since 09:30, at 15:25 | Sign, held to 15:55 | Last-half-hour momentum (Gao et al. 2018; Baltussen et al. 2021) |

**Size.** 24 ideas × 6 filters × 3 stops × 3 targets = 1,296 new strategies. The run evaluates all
64 ideas (3,456 strategies). The Deflated Sharpe trial count is 1,116 (A–D) + 2,160 (E) +
1,296 (F) = **4,572**. Gates, judge and portfolio are unchanged.

### Addendum F — result (2026-12-07)

Round 2 result (bps, `results/factory_20261207_173543.json`):
* 3,456 tested → 3,051 with ≥ 150 trades → 1,200 profitable after costs → 54 within 8R drawdown
  → **0** past t ≥ 3 and the Deflated Sharpe (benchmark per-trade SR 0.236 for 4,572 trials).
* **Verdict under the registered gates: no edge.**

The strongest candidate of the whole project is **"≥ 0.5 ATR from the prior close at 11:00 →
follow, hold to 15:55"** (a trend day).
* IS: t = 3.77, positive in 9 of 9 years, many positive siblings.
* It was killed by the drawdown gate (27.8R) and the Deflated Sharpe (0.02).
* Some *fade* siblings are also positive (best t 1.88), so part of the effect is "afternoons
  trend after a big morning", not only direction.

## Addendum G — one confirmatory OOS test of the trend-day candidate (written 2026-12-07, before its OOS was computed)

**This deviates from Addendum E**, which opens OOS only for strategies that survive every gate.
The candidate's 2019–2026 performance has never been computed. Exactly two variants are tested,
once:
* **G1** (best IS t): spec 3143, "≥0.5 ATR from prior close @11:00 follow · ES agrees · stop 0.10
  ATR · time exit".
* **G2** (prop-sized: the smallest IS drawdown among t ≥ 2 siblings with time exit): spec 3173,
  "… · high vol · stop 0.25 ATR · time exit".

**Pass** (Bonferroni over 2, one-sided 1%): OOS mean R > 0 with t ≥ 2.58, under both cost models,
and the same rule on ES > 0.

Even a pass would be *one confirmed candidate*, not a deployable bot. It would also need:
* paper trading on data after 2026-07-09;
* prop sizing that keeps its drawdown under the account's limit.

A fail closes this idea. It is not tuned further.

### Addendum G — result (2026-12-07), run once with `q22 confirm --ids 3143,3173`

Raw output: `results/confirm_G.{txt,json}`. **Both fail. The idea is closed.**

* **G1** stayed profitable out of sample, but not strongly enough:
  * NQ OOS (bps): +0.262 R/trade, t 2.17, n 482, +126R total, 6 of 8 years positive. Half of the
    total comes from 2024–2026.
  * The bar was t ≥ 2.58. The same rule on ES is flat (+0.034R, t 0.28; −0.007R under contract
    costs).
  * Max drawdown is 32.6R. At $250/R that is far beyond a $2,000 prop limit. A size that fits
    would be about $60/R.
* **G2** (prop-sized): NQ OOS +0.097R, t 1.27; ES +0.046R. FAIL.

**Interpretation.** The trend-day effect on NQ decays out of sample (from +0.50R to +0.26R) but
does not vanish, and it does not transfer to ES. That fits a real but modest intraday-momentum
effect, the one our P3 noise breakout already harvests. It does not fit a new, independent edge.
It stays dead by the rule written before the test. If it is ever revisited, it must be on data
after 2026-07-09 (paper trading).

## Addendum H — round 3 (economic calendar) and a multi-strategy portfolio (written 2026-12-07, before any round-3 result was computed)

**Calendar data. These are the only dates used, and all were public in advance.**
* **FOMC:** 135 *scheduled* decision days, 2010–2026. They were scraped from the Federal
  Reserve's own pages (fomchistorical20xx.htm and fomccalendars.htm) into
  `data/calendar/fomc.csv`. Unscheduled meetings, conference calls and notation votes are
  excluded.
* **NFP (Employment Situation):** the BLS rule, i.e. the third Friday after the reference week
  (the Sunday–Saturday week containing the 12th), moved to the previous session if that Friday
  is not a trading session.
  * It is validated (reporting only) against the NQ 08:30 bar.
  * The rule misses the shutdown delays of 2013 and 2025. They are not patched, because patching
    them would use the price reaction.
* **CPI and other releases:** not available. bls.gov and FRED are blocked from this environment.

**New ideas** (14), each follow or fade:

| Idea | Signal | Exit | Source |
|---|---|---|---|
| FOMC pre-announcement drift | FOMC day, 09:30 bar, long (follow) / short (fade) | **13:55** | Lucca & Moench 2015 |
| FOMC post-statement | FOMC day 14:30: sign of the 13:59 → 14:30 move | 15:55 | Post-announcement drift |
| Day after FOMC | Next session's 09:30 bar: sign of the FOMC-day 14:00 → 16:00 move | 15:55 | |
| NFP-day ORB30 | NFP day, first close outside the 30-min opening range | 15:55 | |
| NFP open | NFP day, 09:30 bar: sign of (09:30 open − 08:29 close) | 15:55 | |
| Eve of NFP | Session before NFP, 09:30 bar, long / short | 15:55 | Pre-announcement positioning |
| Event-day trend | FOMC or NFP day, ≥ 0.5 ATR from the prior close at 11:00 | 15:55 | Addendum G |

**Two new filters** apply to every idea: *event day* (FOMC or NFP today) and *no event* (neither).
That makes 8 filters.

**Size.** 78 ideas × 8 filters × 3 stops × 3 targets = 5,616 strategies. New trials:
5,616 − 3,456 = 2,160. Deflated Sharpe trial count: 4,572 + 2,160 = **6,732**. The single-strategy
gates and the judge are unchanged.

**Multi-strategy portfolio (the "Portfolio manager v2"). Selection uses IS only.**
1. **Component candidates:** IS n ≥ 100, mean R > 0 (bps), t ≥ 2.5, ES replication > 0,
   plateau > 0, ≥ 70% positive years. There are no drawdown or per-strategy DSR gates here: the
   portfolio is judged as a whole.
2. **Greedy diversification:** go through candidates by descending IS t. Add one if its family is
   not yet used and its IS daily R correlation with every selected component is ≤ 0.30. Stop at 8.
3. **Weights:** inverse IS daily R volatility, normalised so that the IS portfolio max drawdown is
   $1,500 (the LucidFlex trailing limit is $2,000). These weights are frozen.
4. **OOS, once:** daily P&L in dollars per year, annual Sharpe, t of the daily mean, max
   drawdown, number of losing years, and a LucidFlex 50K rolling-start pass rate.
5. **Pass:** OOS mean daily P&L > 0 with t ≥ 2.0, and OOS max drawdown ≤ $2,000.
6. **Reported regardless of pass or fail:** losing years. "No losing year" is a goal, not a gate.
   With an annual Sharpe S, P(losing year) ≈ Φ(−S), so zero losing years over 7.5 years with
   about 90% confidence needs S ≈ 2.2.

### Addendum H — result (2026-12-07), `results/factory_20261207_224557.json`

**Calendar check (reporting).** 128 FOMC sessions inside the data and 193 rule-based NFP
sessions. 88% of NFP sessions show an 08:30 spike, against 28% of other Fridays. The misses are
mostly holiday-shifted releases and the 2025 shutdown.

**Single strategies.** 5,616 tested → 3,861 with ≥ 150 trades → 1,511 profitable → 77 within
drawdown → **0** through the gates (6,732 trials; benchmark per-trade SR 0.367). The calendar
ideas are too rare to judge: 31–52 IS trades each. The best is the *fade* of the FOMC-morning
drift (n 31, t 3.67), the opposite sign of Lucca & Moench, which is consistent with that drift
fading after its publication.

**Portfolio v2.** 15 candidates → 5 components (trend-day 11:00, event-day gap fade, no-event
ORB-30 fade, late momentum, overnight-move fade).

| | IS 2010–18 (selection) | OOS 2019–26 (once, frozen weights) |
|---|---|---|
| Total | +$29,661 | +$1,001 |
| Annual Sharpe | 2.27 | 0.09 (t 0.25) |
| Max drawdown | $1,500 (by construction) | $3,383 |
| Losing years | **0 of 9** | **3 of 8** (2019, 2024, 2025) |
| LucidFlex pass rate | — | 15% of resolved attempts |

**FAIL.** Only the trend-day component kept its sign out of sample (+0.26R, t 2.17); the others
went to about zero or below. This shows numerically what a selected in-sample portfolio is worth:
choosing 5 of 5,616 by in-sample t produces a no-losing-year backtest that does not persist.

## Addendum I — multi-market trend following + drawdown control (written 2026-12-08, before any data was downloaded)

**Why.** Addendum H showed that "no losing years" needs a portfolio Sharpe near 2. Diversifying
across *markets*, not across more rules on NQ/ES, is the documented route: Moskowitz, Ooi &
Pedersen 2012; Hurst, Ooi & Pedersen 2017.

**Data.** Yahoo Finance daily *adjusted* closes of 23 liquid ETFs, used as proxies for the
matching CME/ICE (micro) futures. Yahoo's continuous futures (`GC=F` …) are *not* used: they are
not back-adjusted, so their roll gaps would fake trend returns.

| Class | Tickers |
|---|---|
| Equity | SPY QQQ IWM EFA EEM EWJ VNQ |
| Rates | TLT IEF TIP |
| Commodities | GLD SLV USO UNG DBA DBB CORN |
| Currencies | FXE FXY FXB FXA FXC UUP |

* IS: 2008-01-02 → 2016-12-30. OOS: 2017-01-03 → latest.
* The parameters below are textbook values, fixed here. Nothing is selected on IS, so IS and OOS
  are both reported as checks.

**Strategy T (primary).**
* Each Friday close, signal_i = the mean of sign(return over 21, 63 and 252 trading days), which
  lies in [−1, +1].
* Weight w_i = signal_i × (σ_asset / σ̂_i), with σ̂_i the 60-day EWMA volatility (annualised) and
  σ_asset = 10% / √N_active.
* Weights apply from the *next* day's return (no look-ahead).
* Costs: 5 bps of traded notional.

**T12 (secondary, reported).** The same with the 252-day signal only.

**Money management (overlays on T, all pre-set; "avoid drawdown" means cap it at a cost in
return, never "prevent" it).**
* **VT, volatility targeting:** scale the whole book by min(2, 10% / realised 60-day portfolio
  volatility of the unscaled book). Source: Moreira & Muir 2017; Harvey et al. 2018.
* **DD, Grossman–Zhou drawdown control:** exposure × max(0, 1 − DD_t / 20%), where DD_t is the
  drawdown from the high-water mark at the previous close. A 20% cap. Source: Grossman & Zhou
  1993.
* **VT+DD:** both together.

**Reported for every version, IS and OOS:** CAGR, volatility, Sharpe, max drawdown, Calmar,
losing calendar years, correlation with NQ daily returns, and the per-class contribution. Also a
prop translation: the size at which the OOS max drawdown would equal $2,000 on a 50K account, and
the profit at that size.

**Pass (OOS):** Sharpe ≥ 0.5 and max drawdown ≤ 25%. Losing years are reported, not gated.

### Addendum I — result (2026-12-08), `q22 fetch-markets && q22 trend` → `results/trend.{txt,json}`

Data: 23 ETFs, 2007-01-03 → 2026-12-07 (CORN from 2010). No split artefacts; the only daily
moves beyond ±25% are real (USO in March and April 2020, SLV on 2026-01-30).

| Version | IS 2008–16 CAGR / Sharpe / maxDD / losing yrs | OOS 2017–26 CAGR / Sharpe / maxDD / losing yrs | Verdict |
|---|---|---|---|
| T (primary) | 2.7% / 0.25 / 23.4% / 3 of 9 | −0.9% / 0.02 / 32.7% / 6 of 10 | FAIL |
| T12 | 2.1% / 0.21 / 32.8% / 4 of 9 | 5.6% / 0.38 / 39.0% / 3 of 10 | FAIL |
| T+VT | 3.8% / 0.38 / 17.9% / 2 of 9 | 0.3% / 0.08 / 26.0% / 5 of 10 | FAIL |
| T+DD | −0.3% / 0.01 / 16.7% / 5 of 9 | −0.3% / −0.24 / 4.3% / 8 of 10 | FAIL |
| T+VT+DD | 2.0% / 0.27 / 13.4% / 2 of 9 | −0.4% / −0.09 / 12.8% / 5 of 10 | FAIL |

* Realised volatility of T is 16%, above the 10% target, because the assets are positively
  correlated. VT corrects it to 11%.
* The drawdown overlays did cap drawdowns (32.7% → 4.3–12.8% OOS) but removed the return with
  them.
* This sample is a known weak era for trend following (2011–2019). The method's long-run
  evidence (Hurst, Ooi & Pedersen 2017) is not contradicted, but it is not confirmed here either.

**Descriptive only (post hoc: T12 is the best of 5 OOS versions):** T12 vs the frozen P3
intraday portfolio, OOS weekly.
* Correlation +0.05.
* With trend sized to P3's dollar volatility ($12.3K notional), the combined annual Sharpe is
  0.59, against 0.48 for P3 alone.
* P3's losing years 2019 (−$1,104) and 2025 (−$799) become +$1,222 and +$1,032; 2026 to date is
  −$334.
* This illustrates the √N diversification math. It is **not** a validated result. Only data
  after 2026-12-08 can confirm it (paper trading).

## Addendum J — 5-whys diagnosis of "0 of 5,616 passed" and a corrected method (written 2026-12-08, before the corrected run)

**Facts from round 3** (`results/factory_20261207_224557.json`):
* Of 1,511 profitable strategies, the 8R drawdown gate removed 1,434 *before* their t-stat was
  looked at.
* Of the 76 strategies with t ≥ 2, 73 failed that gate; their median drawdown is 18.9R.
* 4 strategies reached t ≥ 3, all 11:00 trend-day variants with a per-trade SR of 0.15–0.21.
* The Deflated Sharpe benchmark was a per-trade SR of 0.367. A strategy with 300 trades would need
  t = 6.4 to beat it, and one with 2,000 trades t = 16.4.

**The 5 whys.**
1. *Why did nothing pass?* Every strategy died at the drawdown gate or at t ≥ 3 / DSR.
2. *Why the drawdown gate?* It measures drawdown in R at a fixed 1R per trade over 8.5 years. Any
   strategy with a small edge and many trades builds 15–40R of drawdown, so the gate tests
   *sizing* (how many dollars per R), not edge. A prop account can size down.
3. *Why the DSR?* It was computed on **per-trade** Sharpe ratios, which are not comparable across
   strategies with 30 to 2,000 trades (Bailey & López de Prado require one frequency). It also
   counted 6,732 trials as independent, while the 9 stop × target siblings of one entry and
   filter share the same trades. Both inflate the benchmark.
4. *Why were the gates built that way?* Prop sizing ($250/R) was folded into selection, and the
   DSR was implemented in trade units for speed. A t ≥ 3 hurdle and the DSR also both penalise
   the same multiple testing.
5. *Root cause.* The pipeline judged each rule as a whole prop account at a fixed size, with a
   luck correction in the wrong units. Underneath that, a market fact remains: gross R before
   costs lies between −0.21 and +0.08 across the grid. Most rules carry no edge, and no method
   change alters that.

**Corrections (applied to the same grid, same data, same split).**
* **D-gate → sizing gate.** Size per strategy is usd_per_R = $1,500 / IS max drawdown in R. It
  passes if that is at least the risk of **one MNQ contract** at its stop
  (stop × today's NQ daily ATR × $2). Otherwise it cannot be traded small enough.
* **DSR in daily units.** Each strategy's daily R series on IS days (0 on days without a trade)
  gives its daily SR, skew and kurtosis. var(SR) is taken across strategies with ≥ 30 trades.
* **Effective trials.** Average the daily series of each idea × filter cell (624 cells). Then
  N_eff = (Σλ)² / Σλ² of their correlation matrix, which equals N² / Σᵢⱼ cᵢⱼ². Add the 1,116
  earlier trials, counted as independent (conservative).
* All other gates (trades, positive, t ≥ 3, costs ×2, ES, plateau, years) and the judge
  (OOS t ≥ 2.33) are unchanged.

**Caveat.** The 11:00 trend-day idea has already been tested on OOS (Addendum G: t 2.17, fail).
If a variant of it reaches the judge, its OOS is *not* a clean test.

### Addendum J — result (2026-12-08), `results/factory_20261208_015237.json`

**Still 0 survivors, now for the right reasons.**
* **Effective trials.** The 624 idea × filter cells behave like **56** independent bets. With the
  1,116 earlier trials that gives 1,172 effective trials, against 6,732 nominal. The luck
  benchmark falls from an impossible t of 6–16 to a daily Sharpe of 0.0887, **1.41 annualised**.
* **The best signal** (11:00 trend day, ES agrees) has an IS annualised Sharpe of **1.28**: just
  below what the luckiest of 1,172 noise strategies would show. DSR is 0.30 (it was 0.00 in
  per-trade units).
* **Sizing.** At today's NQ ATR (694 points), one MNQ risks $139 at a 0.10 ATR stop. A $1,500
  drawdown budget allows only $54 per R for that strategy (27.8R of drawdown). It cannot be
  traded small enough on a 50K prop account. 13 of the 1,511 profitable strategies are sizable;
  none of those has t ≥ 3.
* The corrected method is now the default in `q22 factory` and `q22 lab`.

## Addendum K — iteration 1 after the RCA: independent, documented return sources (written 2026-12-08, before any K result was computed)

**Root cause addressed (Addendum J, why 5):** NQ price-only intraday rules carry ≈ 0 gross edge.
Iteration 1 therefore tests *other sources of return*, each with textbook parameters fixed here:

| Id | Source | Rule | Data · IS / OOS | Documented in |
|---|---|---|---|---|
| K1 | **Overnight-session drift** | Long NQ from the first bar at or after 18:01 ET to the close of the 09:29 ET bar, every session; bps costs, both sides. *Prop-compatible:* it opens and closes inside one Globex session. | NQ 1-min · 2010-18 / 2019-26 | Cliff, Cooper & Gulen 2008; Kelly & Clark 2011; Lou, Polk & Skouras 2019 |
| K1-ES | The same on ES (replication) | | ES 1-min | |
| K2 | **Risk parity** | Monthly inverse-60-day-volatility weights on SPY, EFA, EEM, TLT, IEF, TIP, GLD; whole book scaled to 10% volatility (leverage ≤ 2) | ETFs · 2008-16 / 2017-26 | Qian 2005; Asness, Frazzini & Pedersen 2012 |
| K3 | **GTAA (Faber)** | Monthly, equal weight on SPY, EFA, IEF, VNQ, GLD, each held only if its price is above its 10-month (210-day) average; otherwise cash at 0% | ETFs · 2008-16 / 2017-26 | Faber 2007 |
| K4 | **Turn of month** | Long QQQ from the close of the last trading day before the turn to the close of the 3rd trading day of the month | ETFs · 2008-16 / 2017-26 | Lakonishok & Smidt 1988; McConnell & Xu 2008 |

* **Costs:** 5 bps of traded notional for the ETF strategies; `BPS_TODAY` for K1.
* **Pass per source (OOS):** Sharpe ≥ 0.5, t ≥ 2.0, and for K1 ES > 0 too.
* **Combination K\* (fixed now, no fitting):**
  * all K sources that pass, plus the P3 intraday portfolio (already validated) and T12 trend
    (*post hoc* from Addendum I, flagged);
  * each scaled to equal risk by its own trailing 60-day volatility (causal), summed, and scaled
    to 10% volatility;
  * evaluated on 2019-01-02 → 2026-07-09, which is out of sample for every component except the
    T12 choice.
* **Goal (reported, not gated):** combined annual Sharpe ≥ 1.0 and no losing year.
* **Loop rule:** after each iteration, a 5-whys on the shortfall decides the next pre-registered
  iteration. Stop when the goal is met or no documented source remains to test with available
  data.

### Addendum K — result (2026-12-08), `q22 edges` → `results/edges_K.{txt,json}`

**Single sources, OOS.**

| Source | OOS Sharpe | t | Max DD | Verdict |
|---|---|---|---|---|
| K1 overnight NQ | 0.79 | 2.19 | 28.7% | **PASS** |
| K1 overnight ES (replication) | 0.62 | 1.72 | | positive |
| K2 risk parity | 0.81 | 2.54 | 24.5% | **PASS** |
| K3 GTAA | 0.78 | 2.45 | 11.5% | **PASS** |
| K4 turn of month | 0.39 | 1.23 | | FAIL |

These are the first OOS passes after P3.

**Bug found and fixed in the combination (log).** Days before a source's own history were filled
with 0 instead of "no data". P3 (which starts in 2019) therefore got a near-zero volatility and a
huge weight in early 2019, which showed as a −1.7% 2019 even though four of five components rose
that year. They are now NaN.

**K\* (P3 + T12 + K1 + K2 + K3, equal risk, 10% vol target), 2019-01 → 2026-07:**
* Sharpe **1.27** (t 3.52), CAGR 19.2%, realised volatility 14.6%, max drawdown 12.8%, **0 losing
  years of 8**.

**Robustness, 2019–2026.** Sharpe stays between 1.01 and 1.33 whichever component is removed. With
no selection at all (all six sources, K4 included) it is 1.33. OOS selection does not explain the
result.

**Before 2019 the same recipe is weaker** (2011–2018, P3 in-sample there): Sharpe 0.66, with
losing years 2015 (−3.1%) and 2016 (−5.7%).

**Whole period 2011–2026, K\* recipe:**
* Sharpe **1.07**, t 4.26, CAGR 13.6%, max drawdown 12.8%, **1 losing year of 16** (2016, −1.3%).
* By year: 2011 +4.0 · 2012 +14.0 · 2013 +13.6 · 2014 +12.6 · 2015 +2.4 · 2016 −1.3 · 2017 +25.8 ·
  2018 +2.1 · 2019 +34.8 · 2020 +39.0 · 2021 +6.0 · 2022 +15.8 · 2023 +16.6 · 2024 +19.1 ·
  2025 +17.6 · 2026 (to Jul) +2.9.

**Caveats:**
* T12 was a post-hoc choice.
* P3 is in-sample before 2019.
* The ETF legs (K2, K3, T12) are multi-day holdings with leverage up to 2×. They are not allowed on
  intraday prop accounts and need a personal brokerage or futures account.
* Only P3 and K1 (18:01 → 09:29, inside one Globex session) fit prop rules.

**5 whys on the remaining shortfall (it informs the next iteration):**
1. *Why a losing year and a Sharpe near 1, not higher?* Weak 2015–2016 and 2018.
2. *Why weak then?* Stocks, bonds and commodities fell or stalled together, and the trend legs
   whipsawed.
3. *Why does that hurt the whole book?* K1, K2 and K3 all carry traditional long-asset premia
   (correlations 0.31–0.72), so the book has about 3 independent sources, not 5: market premia,
   trend and intraday.
4. *Why not more independent sources?* The data available here gives no futures curves (carry),
   no options or volatility term structure, and no single-stock data (equity factors).
5. *Root cause:* **breadth of independent data.** The next gains come from new data types, such as
   futures carry, volatility risk premium or equity factors, not from more rules on the same
   prices.

## Addendum L — iteration 2: the prop-firm objective and VIX data (written 2026-12-08, before any L result was computed)

**Owner's goal (2026-12-08):** several strategies that, traded together, are *profitable on a prop
firm*. **5 whys on K\* against that goal:**
1. *Why is K\* not the answer?* Its Sharpe 1.07 comes mostly from ETF legs (K2, K3, T12).
2. *Why does that matter?* LucidFlex requires being flat by 16:45 ET. Multi-day holdings are
   impossible, so only P3 and K1 can be traded there.
3. *Why not just trade P3 + K1?* Nobody has measured what they earn *under the firm's rules*.
   Sharpe is the wrong yardstick: a prop account pays like an option (loss capped at the fee,
   payouts capped per cycle).
4. *Why has it never been measured?* The simulator so far (`factory::lucid`) only models the
   evaluation: no consistency rule, no funded phase, no payouts, no fees, no intraday drawdown.
5. *Root cause:* **the objective was wrong.** Measure expected dollars per evaluation bought, under
   the real rules, and add independent information (VIX) to the prop-compatible sources.

**Rules modelled (LucidFlex 50K; third-party summaries of Lucid's help centre, Nov 2026,
proptradingvibes.com and phidiaspropfirm.com):**
* **Evaluation:**
  * fee $127;
  * target +$3,000;
  * EOD-trailing max loss $2,000, locking at +$100 once an EOD balance ≥ +$2,100;
  * consistency 40%: best day ≤ 40% of profit when passing;
  * DLL off.
* **Funded:**
  * same max loss and lock;
  * no consistency rule;
  * payout cycle = 5 days of at least $150 each, with net cycle profit > 0;
  * request min(50% of profit, $2,000), only if ≥ $500;
  * split 90%;
  * after the first payout the floor locks at +$100;
  * at most 5 payouts, then stop (live-account upside ignored, which is conservative).
* **Breach is checked intraday.** The overnight leg uses its worst bar low (MAE). P3 uses
  min(0, its day P&L), because only its daily P&L is stored (an approximation, flagged).
* **Costs, per side:** $0.75 commission plus 1 tick slippage (MNQ $0.50, MES $1.25).
* **Flat by 16:45 ET:** every leg below is.

**Sources (micro contracts):**

| Id | Rule | Documented in |
|---|---|---|
| L0 | P3 intraday, existing daily $ P&L (risk $250/trade) | this project, Addendum B/H |
| L1 | K1 overnight long, 18:01 → 09:29 ET, 1 MNQ (L1e: 1 MES) | Cliff, Cooper & Gulen 2008 |
| L2 | L1 sized by VIX: contracts = round(n · min(2, (V̄/VIXₜ₋₁)²)), V̄ = IS median VIX | Moreira & Muir 2017 (volatility-managed portfolios) |
| L3 | L1 only when VIX < VIX3M at the prior close (term structure in contango) | Johnson 2017 (JFQA); hypothesis for equity drift, flagged |
| L4 | L1 only after a negative prior RTH session (09:30 → 16:00) | Boyarchenko, Larsen & Whelan 2023 (RFS, "The Overnight Drift") |

* **Data:** ^VIX, ^VIX3M, ^VIX9D and ^VVIX daily from Yahoo, fetched once and committed.
* **Pass per variant:** OOS Sharpe ≥ 0.5, t ≥ 2.0, *and* L2/L3/L4 must beat L1's Sharpe in IS
  *and* in OOS.
* **Prop book:**
  * the micro counts per leg come from a fixed grid (P3 ∈ {0,1}, MNQ ∈ {0..4}, MES ∈ {0..4}),
    with passing variants replacing L1;
  * the grid point is chosen by **max EV per evaluation on IS 2010–2018**;
  * it is then **reported on OOS 2019–2026**, starting a new evaluation every 5 trading days.
* **Goal (gated):** OOS EV per evaluation > 0 after fees, in both halves of the OOS
  (2019–22, 2023–26).

### Addendum L — result (2026-12-08), `q22 prop` → `results/prop_L.{txt,json}`

**Overnight variants (1 micro, $ P&L, Panama prices, $0.75/side + 1 tick):**

| Variant | IS SR | OOS SR | OOS t | ES OOS SR | Verdict |
|---|---|---|---|---|---|
| L1 always | 0.25 | 0.63 | 1.74 | 0.37 | FAIL (t < 2 in dollars; it passed in % terms in K) |
| L2 VIX-managed | 0.08 | 0.45 | 1.26 | 0.08 | FAIL (OOS max DD $6.4k vs $9.6k) |
| L3 VIX < VIX3M | −0.09 | 0.45 | 1.25 | 0.20 | FAIL |
| L4 after down RTH | 0.17 | 0.68 | 1.89 | 0.26 | FAIL (IS below L1) |

P3 in dollars: IS (its selection period) −0.13, OOS 0.51.

**Prop book (L1 used):** chosen on IS = 2 MNQ + 4 MES, no P3.
* EV per evaluation: IS **−$13**, OOS 2019–26 **−$62**, 2019–22 −$96, 2023–26 −$62.
* Pass rate 14%; ≥ 1 payout in 4%.
* Across all 49 grid points, OOS EV: median −$50, max +$133.
* **Goal: NOT MET.**

**D-L1 (diagnostic, after the result):** a 750-session account life does not change the sign (IS −$46,
OOS −$47).

**D-L2 (diagnostic): `q22 prop --synthetic`.** EV map for i.i.d. Gaussian daily P&L under the same
rules.
* At Sharpe 1.0 and $200–300 daily σ, EV is about +$380 per evaluation (250 sessions).
* At Sharpe 0.5 it is about +$180.
* The payout structure is option-like, so a real Sharpe-0.6 book should be *positive*. It is not.

**5 whys:**
1. *Why EV < 0 when theory says about +$200 at this Sharpe?* Real books fail the evaluation 86% of
   the time against about 63% for Gaussian P&L of the same Sharpe and size.
2. *Why more failures?* Losses cluster (2020, 2022), and the overnight hold's worst open loss is
   far larger than its close-to-close loss, so the $2,000 trailing limit is hit intraday.
3. *Why are the clusters so large in dollars?* Positions were fixed in contracts. Dollar risk per
   contract moved ×4–5 over the sample as NQ rose from ~2,000 to ~25,000 and VIX regimes changed, so
   the same 2 MNQ is ~$250/day σ in 2017 and ~$900 in 2022.
4. *Why fixed contracts?* The registered grid sized in contracts and chose them on IS, when
   contracts were cheap. IS-optimal size is the wrong scale for OOS.
5. *Root cause:* **dollar risk was not normalised**, and the book had one premium (US equity
   overnight drift, NQ ≈ ES). Fix: size every leg to a constant dollar risk budget from trailing
   volatility, and add prop-tradable legs from other asset classes.

## Addendum M — iteration 3: dollar-risk sizing + session-hold trend legs on Lucid futures (written 2026-12-08, before any M result was computed)

**Data:** Yahoo daily bars for the continuous front futures.
* **Verified for ES=F on 2026-06-04:** open = Globex 18:00 open (7,539.75 = Databento raw), close
  = settlement (~16:00 ET for ES, earlier for metals and energy).
* So open → close of a bar is **one session, one contract, flat before 16:45 ET**: a legal
  LucidFlex trade with no roll gap.
* Bars are dropped when O = H = L = C, when OHLC is missing, or when |C/O − 1| > 15%.

**Products (Lucid's official list, help article 11508978, Aug 2026). Micro where one exists:**

| Product | Yahoo source | $ per point | Tick ($) | Commission per side ($) |
|---|---|---|---|---|
| MES | ES=F | 5 | 1.25 | 0.50 |
| MNQ | NQ=F | 2 | 0.50 | 0.50 |
| M2K | RTY=F | 5 | 0.50 | 0.50 |
| MYM | YM=F | 0.5 | 0.50 | 0.50 |
| MGC | GC=F | 10 | 1 | 0.80 |
| SIL | SI=F | 1,000 | 5 | 1.60 |
| MCL | CL=F | 100 | 1 | 0.50 |
| QG | NG=F | 2,500 | 12.5 | 1.30 |
| HG | HG=F | 25,000 | 12.5 | 2.30 |
| PL | PL=F | 50 | 5 | 2.30 |
| 6E | 6E=F | 125,000 | 6.25 | 2.40 |
| 6J | 6J=F | 12.5M | 6.25 | 2.40 |
| 6A | 6A=F | 100,000 | 5 | 2.40 |
| 6B | 6B=F | 62,500 | 6.25 | 2.40 |
| 6C | 6C=F | 100,000 | 5 | 2.40 |
| 6S | 6S=F | 125,000 | 6.25 | 2.40 |
| ZC | ZC=F | 50 | 12.5 | 2.80 |
| ZS | ZS=F | 50 | 12.5 | 2.80 |
| ZW | ZW=F | 50 | 12.5 | 2.80 |
| LE | LE=F | 400 | 10 | 2.80 |
| HE | HE=F | 400 | 10 | 2.80 |

* **Slippage:** 1 tick per side.
* **Commissions:** Lucid's official figures. The overnight legs now also use $0.50 per side.
* **Treasuries are not on Lucid's list and are excluded.**

**Legs:**
* **M1 — overnight NQ and ES (K1 rule)**, sized each session to a dollar budget B:
  * contracts = round(B / σ̂), where σ̂ is the trailing 20-session standard deviation of the
    1-contract P&L, known before entry;
  * capped at 10.
* **M2 — trend, session hold** (Moskowitz, Ooi & Pedersen 2012; Hurst, Ooi & Pedersen 2017):
  * each product held long or short from the 18:00 open to settlement;
  * direction = sign of its 252-session roll-free return (Σ log C/O, so no roll gaps), known at
    the previous session;
  * contracts = round(B_t / σ̂) per product, same σ̂ rule, so a product whose one contract is
    riskier than 2·B_t simply is not traded;
  * MAE from that session's low (long) or high (short).
* **P3:** available with k ∈ {0, 1}.

**Per-leg report:** IS (2001 or the first bar → 2018) and OOS (2019 → 2026-07) Sharpe of the 1-unit
dollar series, for information only.

**Book:**
* grid B_overnight ∈ {0, 100, 200, 300} $, B_trend ∈ {0, 25, 50, 75, 100} $ per product,
  P3 ∈ {0, 1};
* **chosen by max EV per LucidFlex 50K evaluation on IS 2010-06 → 2018**, with the same
  simulator, 250-session life and a start every 5 sessions;
* **reported once on OOS**, then for 2019–22 and 2023–26.

**Goal (gated):** OOS EV > 0 in both halves. Same 5-whys loop if not met.

### Addendum M — result (2026-12-08), `q22 fetch-futures && q22 prop-m` → `results/prop_M.{txt,json}`

**D-M1 (data check before use):** Yahoo ES=F against Databento, 2010–2026.
* The open equals the Globex 18:00 open on 90–92% of sessions from 2013 on (about 50% in
  2010–12, where the roll dates differ).
* The open→close return correlates **0.976–0.996 every year** with the true 18:00 → 16:00
  session return.

**Result:**
* Chosen on IS: P3 + trend at $25 per product, no overnight leg.
* EV per evaluation: IS **+$54**, OOS 2019–26 **−$6**, 2019–22 **+$60**, 2023–26 **−$108**.
* Book $ Sharpe: IS −0.19, OOS 0.50.
* OOS EV over the 39 grid points: median −$63, max +$35.
* **Goal: NOT MET.**

**Diagnostic (after the result), gross vs cost of the session-hold trend, 2010–2026:**

| Product | Gross SR | Cost drag (SR) |
|---|---|---|
| MNQ | +0.44 | 0.09 |
| MES | +0.29 | 0.30 |
| MYM | +0.24 | 0.23 |
| MGC | +0.06 | 0.21 |
| SIL | −0.29 | 0.29 |
| MCL | −0.13 | 0.30 |
| QG | +0.28 | 1.45 |
| 6E | −0.15 | 0.37 |
| 6J | +0.31 | 0.43 |
| ZC | +0.12 | 1.19 |
| LE | +0.43 | 0.82 |

* Early Yahoo data with stale bars gave tiny σ̂ and hit the 10-contract cap. That made several
  legs' IS numbers (PL, 6B, ZC) much worse than costs alone explain. It does not change the
  conclusion, since the gross Sharpe is already below the cost drag.

**5 whys:**
1. *Why NOT MET?* The trend legs lose money, so the book Sharpe stays ≤ 0.5.
2. *Why do they lose?* Gross session-hold trend earns 0.06–0.44 Sharpe, but the forced daily round
   trip costs 0.09–1.45.
3. *Why a round trip every day?* LucidFlex requires being flat by 16:45 ET, so a "held" position is
   re-bought each session (commission + 2 ticks).
4. *Why is that cost so large relative to the edge?* Slow premia (trend, risk parity) earn about
   0.01–0.03 σ per day, spread evenly over months. Fixed per-contract costs are 0.006–0.09 σ per
   session at prop-sized positions.
5. *Root cause:* **under a daily-flat rule, a source survives only if its edge per session is
   large compared with one round-trip cost.** The edge must be concentrated in time (specific
   sessions or hours), not spread over months. Next: event-concentrated sessions.

## Addendum N — iteration 4: event-concentrated equity sessions (written 2026-12-08, before any N result was computed)

**Data:**
* NQ/ES 1-min Databento (Panama prices, exact $), MNQ/MES at $0.50/side + 1 tick.
* NYSE trading days = dates of SPY.csv.

**Legs (all long, all flat before 16:45 ET):**

| Id | Sessions | Hold | Documented in |
|---|---|---|---|
| N1 | Turn of month: last NYSE day of the month and the first 3 NYSE days | full session, 18:01 → 15:59 ET | Lakonishok & Smidt 1988; McConnell & Xu 2008 |
| N2 | Pre-holiday: the NYSE day before a weekday NYSE holiday | full session, 18:01 → 15:59 | Ariel 1990; Lakonishok & Smidt 1988 |
| N3 | Overnight drift on every *other* session (no overlap with N1/N2) | 18:01 → 09:29 | Cliff, Cooper & Gulen 2008 |
| P3 | as before | RTH | |

*Overlap note:* N1 is related to the factory's intraday `TurnOfMonth` rule (RTH only, failed). Here
the hold includes the overnight part, where the drift is documented. This is counted as a new
trial.

**Sizing:** contracts = round(B / σ̂), where σ̂ is the trailing 20-session σ of that instrument's
1-contract P&L for the same hold window, computed on *all* sessions (so sparse legs have a current
estimate). Cap 10. NQ and ES each get budget B.

**Grid:** B_event (N1 + N2) ∈ {0, 100, 200, 300, 400}, B_on (N3) ∈ {0, 100, 200, 300},
P3 ∈ {0, 1}.
* Chosen by **max LucidFlex 50K EV on IS 2010-06 → 2018** (same simulator, 250-session life,
  start every 5 sessions).
* Reported once on OOS 2019–26 and in both halves.

**Goal (gated):** OOS EV > 0 in both halves. Per-leg Sharpe IS/OOS reported for information.
Micro contracts did not exist before May 2019, so the IS uses micro economics hypothetically
(flagged).

### Addendum N — result (2026-12-08), `q22 prop-n` → `results/prop_N.{txt,json}`

**D-N1 (bug, fixed before reading the result as final).** The combined book listed only the
sessions where a leg traded. For sparse legs, a "250-session" account therefore lived about 4
years, and the Sharpe was annualised on traded sessions. `prop::sessions` now takes the full
session calendar, with flat sessions as 0.
* Re-running M with the fix gives the same numbers: its legs trade daily and P3's file has
  every date.
* The first N printout (+$461 IS, 38 attempts) is void.

**Legs at a $100 budget (NQ / ES), Sharpe:**

| Leg | IS SR (NQ / ES) | OOS SR (NQ / ES) | OOS t (NQ) |
|---|---|---|---|
| N1 turn of month | 0.33 / 0.18 | 0.13 / −0.03 | |
| N2 pre-holiday | 0.57 / 0.25 | **0.78** / 0.52 | 2.12 |
| N3 overnight, other days | 0.07 / −0.58 | 0.28 / 0.11 | |
| (ref) full session, every day | 0.46 / 0.05 | 0.42 / 0.01 | |

**Book:**
* Chosen on IS: events only, B = $400.
* EV per evaluation: IS +$222, OOS 2019–26 **−$45**, 2019–22 −$14, 2023–26 −$112.
* Book OOS Sharpe 0.29.
* Grid OOS EV: median −$3, max +$148.
* **Goal: NOT MET.**

**Data attempt (log):** Dukascopy's free FX/gold minute datafeed (datafeed.dukascopy.com) is
refused at this session's egress. Yahoo intraday history is 730 days only. No long intraday
history is reachable for non-equity Lucid products.

**5 whys:**
1. *Why NOT MET?* The book's OOS Sharpe was 0.29. Turn of month, which is 48 of the ~57 event
   sessions a year, decayed after 2018. That is consistent with post-publication decay of
   anomalies (McLean & Pontiff 2016, −58% on average). Only pre-holiday held up.
2. *Why is EV worse than its Sharpe implies?* Full-session holds carry their intraday MAE, and TOM
   sessions come 4 in a row, so losses cluster and breach the trailing $2,000.
3. *Why can't other markets diversify it?* No long intraday history for other Lucid products is
   reachable, and their daily-data legs lose to the round-trip cost (M).
4. *Why does a single premium at Sharpe 0.3–0.6 lose money when Gaussian theory says it should
   earn?* Every leg takes the same dollar risk whether the account has $1,900 or $100 of room
   left. Tail sessions near the floor end accounts that a smaller position would have kept.
5. *Root cause:* **sizing ignores the account's barriers** (plus the data limit in 3, which cannot
   be fixed here). Fix: barrier-aware sizing.

## Addendum O — iteration 5: barrier-aware sizing (written 2026-12-08, before any O result was computed)

**Book (fixed by IS Sharpe only; flagged because the legs' OOS is already known from N):**
* long 1-contract-unit MNQ full session (18:01 → 15:59 ET) every session;
* weight 2 on N1/N2 event sessions, 1 otherwise;
* ES excluded (IS SR 0.05).
* Because the legs' OOS is known, **the test is paired**: the same book with and without the
  policy.

**Policy (Grossman & Zhou 1993 drawdown control; Black & Perold 1992 CPPI):**
* at each session start, cushion = balance − current floor (evaluation and funded);
* budget Bₜ = min(B_max, κ · cushion);
* contracts = round(w · Bₜ / σ̂), where σ̂ is the trailing 20-session σ of the 1-contract
  full-session P&L; cap 10.

**Grid, chosen on IS by LucidFlex 50K EV:** κ ∈ {0.05, 0.10, 0.15, 0.20, ∞ (= flat B_max)},
B_max ∈ {100, 200, 300, 400}.
* The κ = ∞ row is the no-policy baseline.
* Same simulator: 250-session life, start every 5 sessions, full session calendar.

**Gates:**
1. The IS-chosen policy beats the IS-chosen flat baseline in OOS EV.
2. OOS EV > 0 in both halves.

### Addendum O — result (2026-12-08), `q22 prop-o` → `results/prop_O.{txt,json}`

| | IS EV | OOS EV | 2019–22 | 2023–26 |
|---|---|---|---|---|
| Policy chosen on IS (κ 0.20, B_max $400) | +$10 | **−$4** | −$12 | −$29 |
| Flat chosen on IS (B $200) | +$81 | −$19 | −$19 | −$21 |

* **Gate 1 (policy beats flat OOS): PASS**, narrowly.
* **Gate 2: NOT MET.**
* Every one of the 20 grid points lies between −$127 and +$81 IS and −$127 and +$34 OOS.
* The book behaves like the zero-edge Gaussian trader of D-L2 (about $0 ± $100).

**5 whys:**
1. *Why ≈ $0?* The book's Sharpe is about 0.4. At that level real tails cancel the option value
   of the payout structure.
2. *Why only 0.4?* It holds one premium, Nasdaq long in session. Iterations L–O sliced and resized
   that same premium.
3. *Why not add independent intraday sources?* The only intraday history here is NQ/ES.
4. *Why not fetch more?* Dukascopy's feed is refused, and Yahoo keeps 730 days. The free
   HistData.com minute archive (FX majors, XAU, XAG, WTI, 2000 →) is the remaining public source.
5. *Root cause (unchanged since K, now quantified):* **breadth of independent intraday data.**
   D-L2 says per-account Sharpe ≈ 1.0 (EV ≈ +$380) needs about 4–6 uncorrelated sources of
   Sharpe ≈ 0.4–0.5. Next: download HistData FX/metals and test the documented FX time-of-day
   effect (Ranaldo 2009; Breedon & Ranaldo 2013), which is independent of equity premia.

## Addendum P — multi-account scaling with copy trading (written 2026-12-15, before any P result was computed)

**Origin:** the owner asked to combine the strategy above with the video "Comment passer de 0 à 5M$
de capital en trading prop firm" (Tilen Nagy, youtu.be/Epxb1tf0XUo).
* Its transcript could not be read here: YouTube blocks transcript requests from this cloud IP,
  and the page text is rendered by JavaScript.
* This addendum tests the method the title names, not claims taken from the video:
  * buy evaluations;
  * copy one strategy to every live account;
  * reinvest payouts into new evaluations;
  * scale the number of accounts.

**Simulation (`q22 prop-scale`):**
* Strategy: the Addendum O book (MNQ full session, weight 2 on event sessions), with the IS-chosen
  barrier policy κ 0.20, B_max $400. Each account sizes from **its own** cushion. Copying sends the
  same signal to every account; the contract counts differ.
* LucidFlex 50K rules as in L.
* Cash starts at $1,000. Each session, while cash ≥ $127 and live accounts < cap, one evaluation
  is bought. It starts trading at the next session.
* Payouts × 90% go to cash; an account ends at a breach or after its 5th payout.
* Caps on live accounts (evaluations + funded): 5, 10, 20. Lucid's own limit is not verified, so
  these are parameters.
* Windows: IS 2010-06 → 2018 and OOS 2019 → 2026-07.

**Reported:** final cash, total fees, total payouts, peak live accounts, worst cash drawdown, and
funded account-months.
* **Illustration of the arithmetic (not a test):** the same process on synthetic Gaussian units of
  Sharpe 0, 0.5, 1.0 and 1.5.

**Gate:** OOS final cash > $1,000 (more money out than in) in both OOS halves at every cap.

**D-P1 (bug found in the first run, fixed before the result was read as final):** an account whose
cushion is too small for the policy to size even 1 contract stopped trading, and stayed "live"
forever, holding a slot. That froze every run once all slots were taken, and made the synthetic
medians identical. Fix: an account sized to 0 contracts for 20 sessions in a row is abandoned
(counted as a breach). The O results (250-session life) are unaffected in sign; this only matters for
unlimited lives.

**Prohibited and not simulated:** opposite positions across accounts ("hedging" between
accounts), which Lucid's rules restrict. It is not an edge in any case, since the firm keeps the
fees on the losing side.

### Addendum P — result (2026-12-15), `q22 prop-scale` → `results/prop_P.{txt,json}`

**Registered single paths** (κ 0.20 / $400, $1,000 start, buy as soon as cash allows; cash end):

| Window | Cap 5 | Cap 10 | Cap 20 |
|---|---|---|---|
| IS 2010–2018 | $74 | $120 | $26 |
| OOS 2019–2022 | $6,384 | $119 | $119 |
| OOS 2023–2026 | $54,210 | $104,710 | $199,622 |

**Gate: FAIL.** The outcome depends on the start date. It ranges from ruin to +$200k, and is
ruin in 2019–22 at caps 10 and 20.

**D-P3 (diagnostic): rolling starts every 21 sessions, 2-year runs, $1,000 bankroll.**
* Registered policy: runs ending above $1,000 are 4–8% IS and 0–9% OOS. The median end is $111
  (the bankroll spent and every account lost) in every case.
* D-P2 flat $200 budget: 2–9% of runs end above $1,000.

**D-P4 (diagnostic): one evaluation per 21 sessions at most (staggered).**
* 13–16% of runs end above $1,000 IS, 0–9% OOS. Medians stay at $111.
* Synthetic Gaussian books under the same process (flat 1 contract, cap 10):
  * median end $111 at every Sharpe from 0 to 1.5;
  * the 90th percentile is $66k at Sharpe 0.5 and $199k at Sharpe 1.5.

**5 whys:**
1. *Why does scaling to many accounts fail?* In most start dates the bankroll is spent on
   evaluations that all fail.
2. *Why do they all fail?* Copy trading puts the **same daily P&L** in every account. N accounts
   are one bet × N, not N bets, so they pass or breach together.
3. *Why doesn't staggering fix it?* It spreads entry dates, but each account still has EV ≈ $0
   (Addendum O). More accounts at EV ≈ 0 only add fees and variance.
4. *Why can single paths show +$200k?* Strong one-directional periods (2023–26 Nasdaq) make every
   copied account pay at once. That is the survivor path a "0 → $5M" story shows. Across start
   dates the median is ruin.
5. *Root cause:* **account scaling multiplies an edge; it cannot create one.** Copying a book with
   Sharpe ≈ 0.4 across accounts gives a lottery: median ruin, rare large wins. The binding
   constraint is still per-account Sharpe ≥ ≈1.0 from independent sources (Addendum O). Only then
   does scaling (staggered, cash reserve, cap) turn a positive per-account EV into income.

## Addendum Q — the video's own rules: aggressive evaluation, conservative funded, waves (written 2026-12-15, before any Q result was computed)

**Source:** transcript pasted by the owner (Tilen Nagy, "Comment passer de 0 à 5M$ de capital en
trading prop firm").

**Rules extracted (timestamps):**
* **V1 (6:07–6:15):** "le scaling… ne crée pas un edge… ça exploite l'edge que tu as déjà"
  (scaling doesn't create an edge; it exploits the one you already have). Same conclusion as P.
* **V2 (6:23–10:15, 16:05–17:37):** buy challenges in batches; failures are part of the
  calculation; judge the whole operation's return, not challenge by challenge.
* **V3 (12:09–15:22, 31:03):** maximum risk allowed in the evaluation (he used 4% per trade,
  firms accept 2–3%). The evaluation is a coin flip ("pile ou face"), so pass or fail it fast.
* **V4 (31:38–33:19):** funded = "gros pivot". Low risk (0.25–1% per trade), the goal is to keep
  the account for years.
* **V5 (27:03–28:14):** never trade every challenge at once. Use waves of 3 accounts (1 master + 2
  copies); the next wave starts when this one is resolved.
* **V6 (19:07–22:54):** his worked example.
  * FTMO 100K at €439.
  * "Average" trader passes 12% → €3,658 per funded account. Edge trader passes 26% → €1,688.
  * 2% payouts (€2,000).
  * Break-even at the 3rd payout (average) or the 1st (edge).
  * The pass rates and the number of payouts are *assumed*, not measured. Q measures them.
* **V7:** diversify across firms (firm-closure risk); budget you accept to lose. These are not
  simulated, since there is one firm's rules here.

**Why V3 + V4 can matter mathematically:** with little or no edge, bold play maximises the chance
of reaching a target before a barrier, and timid play maximises survival once there is something
to keep (Dubins & Savage 1965). The LucidFlex 40% consistency rule limits bold play: no single day
may exceed 40% of the profit when passing. The simulator enforces it.

**Test (`q22 prop-q`):**
* **Strategy:** the O book (MNQ full session, weight 2 on event sessions). It is the best
  prop-legal book, with EV ≈ $0. The rules are tested *on top of* it.
* **Two-phase flat sizing:**
  * evaluation budget B_e ∈ {200, 400, 700, 1000, 1500} $/session;
  * funded budget B_f ∈ {50, 100, 150, 200, 300};
  * contracts = round(w·B/σ̂), cap 40 micros (Lucid's maximum);
  * an account sized to 0 contracts for 20 sessions is abandoned (D-P1);
  * life 500 sessions, start every 5 sessions.
* **Choice:** on IS 2010-06 → 2018 by EV per evaluation. Reported on OOS 2019 → and on both halves.
* **Baseline:** the same-budget single-phase rule (B_e = B_f), chosen on IS the same way.
* **Waves (V5):** bankroll $1,000.
  * Each wave buys 3 evaluations ($381), all copying the book.
  * The next wave is bought when every evaluation of the current wave has passed or failed.
  * Funded accounts keep running (cap 10).
  * Rolling starts every 21 sessions, 2-year runs, compared with buying as cash allows.

**Gates:**
1. OOS EV per evaluation > 0 in both halves.
2. Two-phase beats single-phase OOS.
3. Wave bankroll ends above $1,000 in ≥ 50% of OOS rolling runs.

### Addendum Q — result (2026-12-15), `q22 prop-q` → `results/prop_Q.{txt,json}`

**V3: aggressive evaluation lowers the pass rate.**
* IS pass rate: 26% at B_e $200, 21% at $400, 14–15% at $700–1,500.
* EV per evaluation falls with B_e at almost every B_f.

**V4: very low funded risk does not pay.**
* B_f $50 is the worst column (−$66 to −$29 IS).
* Lucid pays only after 5 days of at least $150, which are rare at $50 of daily risk.

| IS-chosen rule | IS EV | OOS EV | Pass | ≥ 1 payout | 2019–22 | 2023– |
|---|---|---|---|---|---|---|
| Two-phase B_e $200 / B_f $300 | +$69 | **+$14** | 33% | 16% | −$25 | +$132 |
| Single-phase B $150 | +$46 | **+$57** | 39% | 28% | +$67 | +$23 |

**V5 waves, $1,000 bankroll, rolling 2-year runs:**

| | Waves of 3: ends > $1,000 | Waves of 3: mean end | Buy at once: ends > $1,000 | Buy at once: mean end |
|---|---|---|---|---|
| IS | 23% | $1,259 | 8% | $1,250 |
| OOS | 20% | $1,266 | 6% | $1,030 |

* Medians are $111 everywhere (bankroll spent and lost).
* Waves keep money for later attempts and triple the share of winning runs. They do not change
  the median.

**Gates:**
1. EV > 0 in both OOS halves for the two-phase rule: **NOT MET**.
2. Two-phase beats single-phase: **FAIL**.
3. Waves end above $1,000 in ≥ 50% of OOS runs: **FAIL**.

**Noted, not a pass:** the single-phase B $150 baseline has OOS EV +$57, positive in both halves
(+$67, +$23). This is the first such result in L–Q. But it was picked from 9 budgets on IS.
Its 275 OOS attempts overlap (a start every 5 sessions, 500-session lives), giving roughly 7–8
independent lives, with EV sd ≈ $400. So the standard error is about $150, and +$57 is not
distinguishable from 0. Candidate for forward paper-testing only.

**The video's worked example (V6) against measurement:**
* His arithmetic is right: €439 / 0.26 = €1,688 and €439 / 0.12 = €3,658 per funded account.
* It assumes every funded account reaches its payouts. Measured on LucidFlex with the best book
  here, P(≥ 1 payout | passed) is 16/33 = 48% (two-phase) or 28/39 = 72% (single-phase). The
  payout is capped at $2,000.
* **The funded phase, not the evaluation, is where the money is lost.**

**5 whys:**
1. *Why NOT MET?* Aggressive evaluations pass less often, and two-phase sizing loses in 2019–22.
2. *Why does "pile ou face" (bold play) fail?* LucidFlex is built against it. The 40% consistency
   rule needs at least 3 good days, and the trailing max loss is breached intraday (MAE). A large
   size reaches the floor before the target. FTMO's static 10% drawdown with no consistency rule
   (the firm in the video) is friendlier to it; that firm is not simulated here.
3. *Why doesn't "very low risk once funded" help?* Lucid's payout rule needs 5 days of at least
   $150. The low end of 0.25–1% risk rarely produces them, so payouts never come.
4. *Why do waves help only the mean?* They preserve bankroll for more attempts. Each attempt
   still has EV ≈ $0–60, so the distribution stays a lottery with a slightly positive mean.
5. *Root cause:* the video's own V1. These are **allocation rules**: they redistribute outcomes
   across accounts and time, and cannot replace the per-account edge (Sharpe ≈ 1+) that is
   missing (Addenda O, P).

## Addendum R — NQ **and** ES together: granularity-aware sizing (written 2026-12-15, before any R result was computed)

**Owner's request:** use the NQ and ES data from the repository (`NQ DATA/`, `ES DATA/`, raw Databento
GLBX ohlcv-1m, 2010-06 → 2026-07).
* These are the files every addendum already used, through `q22 databento` → `data/databento/*_c1_1m.csv`.
* ES was dropped from O–Q because its legs had IS Sharpe ≈ 0.

**Problem noticed after Q (hypothesis, measured below before the test):**
* Dollar budgets are rounded to whole contracts. 1 MNQ held 18:01 → 15:59 now has a daily σ of
  roughly $500–650.
* So budgets of $150–300 round to **0 contracts** on most recent sessions.
* Q's single-phase "+$57" may therefore come mostly from 2019–2022, when NQ was cheaper. Its
  2023– figure would rest on few trades.
* 1 MES (≈ $300–350/day) is the smallest equity unit available; mixing it with MNQ fixes the
  granularity.

**Book R:** each session, choose integer (c_NQ, c_ES) with c ∈ 0..6 to minimise
|σ_combo − w·B|, where:
* σ_combo = √(c_N²σ_N² + c_E²σ_E² + 2ρ·c_N·c_E·σ_N·σ_E);
* σ is the trailing 20-session σ of each 1-contract full-session P&L, and ρ the trailing
  60-session correlation, both known before the session;
* w = 2 on turn-of-month and pre-holiday sessions (as in O), else 1;
* hold 18:01 → 15:59 ET; costs $0.50/side + 1 tick;
* MAE = c_N·MAE_N + c_E·MAE_E (conservative).

**Comparison:** NQ-only with the same rule (c_ES = 0).

**Grid:** single-phase B ∈ {150, 200, 300, 400, 600} (single phase, since Q found it beats
two-phase).
* Chosen on IS 2010-06 → 2018 by LucidFlex 50K EV, 500-session life, start every 5 sessions.
* OOS 2019 → 2026-07 and both halves.
* Waves-of-3 bankroll test as in Q.

**Also reported:** the share of sessions traded per year, NQ-only vs NQ+ES, at the chosen B.

**Gates:**
1. OOS EV per evaluation > 0 in both halves.
2. NQ+ES beats NQ-only in OOS EV at their IS-chosen B.

### Addendum R — result (2026-12-15), `q22 prop-r` → `results/prop_R.{txt,json}`

**Granularity, measured.** Daily σ of 1 contract held 18:01 → 15:59:

| | 2012 | 2019 | 2022 | 2024 | 2026 |
|---|---|---|---|---|---|
| MNQ | $50 | $146 | $503 | $423 | $740 |
| MES | $56 | $111 | $302 | $209 | $315 |

**NQ-only at B $150 (Q's "+$57") barely traded recently.** Share of sessions with ≥ 1 contract:
100% to 2019, 64% in 2021, 36% in 2024, 23% in 2025, 12% in 2026. **Q's single-phase result is a
granularity artefact.** Its accounts mostly idled after 2021, so it is withdrawn as a candidate.
The IS EV differs from Q's +$46 (−$7 here) because R picks the integer count closest to the target
σ (Q rounded B/σ̂) and needs 60 sessions of warm-up.

**NQ + ES, granularity-aware (trades 92–100% of sessions in every year, mostly 1 MES now):**

| Book | Chosen B | IS EV | OOS EV | 2019–22 | 2023– | Book $ Sharpe IS / OOS |
|---|---|---|---|---|---|---|
| NQ only | $150 | −$7 | +$57 | +$67 | +$23 | 0.43 / 0.71 (mostly flat after 2021) |
| **NQ + ES** | $200 | −$23 | **−$23** | −$18 | −$30 | 0.26 / 0.37 |

* Waves of 3 with the NQ + ES book, $1,000 bankroll: 11% of IS runs and **0% of OOS runs** end above
  $1,000.
* **Gate 1: NOT MET. Gate 2: FAIL.**

**5 whys:**
1. *Why NOT MET?* Traded every session at the intended risk, the equity book loses $23 per
   evaluation OOS (Sharpe 0.37).
2. *Why did NQ-only look positive?* It could not size 1 MNQ inside a $150–300 budget after 2021, so
   it sat out most sessions. Idle accounts cannot breach. The "edge" was not trading.
3. *Why is the properly traded book ≈ 0?* It holds the US equity premium in session, Sharpe
   0.3–0.4. LucidFlex needs about 1.0 (D-L2).
4. *Why does adding ES not diversify?* NQ and ES correlate about 0.9, and ES's in-session premium
   is smaller (IS Sharpe 0.05). Same bet, less return.
5. *Root cause (confirmed with both index datasets):* **NQ and ES together contain one premium.**
   The missing ingredient is independent sources (other asset classes' intraday data), not sizing,
   scaling or account-management rules.

## Addendum S — NQ/ES lead-lag "catch-up" (SMT-style divergence), minute by minute (written 2026-12-15, before any S result was computed)

**Owner's hypothesis:** NQ and ES move in tandem. When one is late (the owner: "NQ is often the one
that is late"), the other's move predicts that the late one will follow.
* Addendum D tested divergence only at time-cycle levels with confirmations. This tests the
  general catch-up on every RTH minute.

**Prior evidence (stated before the test):** lead-lag between index futures is documented at
horizons of seconds and below, and is arbitraged quickly (Kawaller, Koch & Koch 1987; Hasbrouck
2003 on E-mini price discovery). At 1-minute bars, a residual effect is possible but likely
smaller than costs. This is a hypothesis to measure, not an assumption.

**Part 1 — who leads (RTH 09:30–16:00, consecutive minutes only, by year):**
* corr(r_ES[t], r_NQ[t+k]) and corr(r_NQ[t], r_ES[t+k]) for k = 0, 1, 2, 3 minutes;
* own autocorrelation at lag 1.
* If NQ lags, corr(r_ES[t], r_NQ[t+1]) > corr(r_NQ[t], r_ES[t+1]).

**Part 2 — tradable catch-up rule:**
* Divergence z = R_ES(L)/σ_ES − R_NQ(L)/σ_NQ, where R(L) is the point change over the last L
  minutes and σ the trailing 60-minute σ of 1-minute changes.
* **Trade NQ (the late one):** z > +Z (ES ran ahead up) → long NQ at the next bar's open, held H
  minutes; z < −Z → short.
* **Mirror (ES late):** trade ES on −z.
* Grid: L ∈ {1, 3, 5, 15}, Z ∈ {1.5, 2, 3}, H ∈ {1, 5, 15}, so 36 rules per instrument.
* Entries 09:35–15:45 only, no overlapping trades.
* **Costs per round trip:** MNQ 1.0 point ($0.50/side commission + 1 tick/side); MES 0.7 point.

**Selection:** best rule per instrument by IS (2010-06 → 2018) net t-stat. Reported once on OOS
(2019 → 2026-07). Gross and net mean per trade in points, so the size of the effect vs costs is
visible.

**Gate:** OOS net mean > 0 with t ≥ 2, *and* the IS-chosen rule for the other instrument is also
net positive OOS (replication).

### Addendum S — result (2026-12-15), `q22 leadlag` → `results/leadlag_S.{txt,json}`

**Part 1 — who leads (RTH, about 98,000 minutes a year):**
* Same-minute correlation of NQ and ES is 0.76–0.95.
* One minute later, both directions are ±0.00–0.04 in every year: ES→NQ from −0.033 to +0.030,
  NQ→ES from −0.037 to +0.026. Neither index leads the other at 1-minute resolution.
* "NQ is late" is not visible in these data.

**Part 2 — catch-up rule:**
* **NQ late (MNQ):**
  * IS gross per trade is −1.76 to +0.03 points; NQ does *not* catch up on average.
  * Net of the 1-point cost, every one of the 36 rules loses (t −2.2 to −80).
  * The IS-best rule (L 15, Z 3, H 15): OOS 114 trades, gross +1.06 pt, **net +0.06 pt, t 0.02**.
* **ES late (MES):**
  * IS gross is −0.14 to +0.12 points against a 0.7-point cost.
  * IS-best rule OOS: net −0.93 pt, t −1.45.
* **Gate: FAIL.**

**5 whys:**
1. *Why does the catch-up lose?* The move it bets on (gross 0 ± 0.2 points) is smaller than one
   round trip (0.7–1 point).
2. *Why is there no catch-up after a divergence?* The late index has usually already caught up
   inside the same minute (same-minute correlation 0.9). What remains a minute later is noise.
3. *Why so fast?* NQ and ES are tied by arbitrage. Index-arbitrage and market-making algorithms
   realign them within milliseconds (price discovery in E-minis: Hasbrouck 2003). A lead exists at
   sub-second scale, not at the scale a 1-minute bar, or a human, can trade.
4. *Why do charts seem to show "NQ late"?* Chart divergences are mostly visible at swing highs and
   lows (SMT). That level-based version was Addendum D (no edge). Memorable cases where the late
   one followed are remembered; the many where it didn't are not.
5. *Root cause:* **the NQ–ES tandem is enforced faster than we can trade it.** The divergence
   carries no information left for us, and this confirms R: NQ and ES give one premium and no
   independent signal at 1-minute or slower horizons.

## Addendum T — SMT divergence at swing points on 5m → daily bars; "does the late index follow?" (written 2026-12-15, before any T result was computed)

**Why.** The owner: "try with other time units, on 15 min we can see a lower low on ES and not on
NQ".
* S tested *lead-lag of returns* on 1-minute bars. That is a different object from a structural
  divergence, where one index breaks a swing low and the other does not.
* Over 15 minutes to a day, NQ (tech-heavy) and ES (broad) can travel different distances: their
  correlation is about 0.9, not 1.
* **Already tested, counted as prior trials:**
  * D: divergence at time-cycle levels, events on 1-minute bars; gross −0.21R to +0.08R.
  * Factory `Smt`: prior-day and 30-minute opening-range levels.
* **Not yet tested:** swing-point SMT on 5m, 15m, 30m, 1h, 4h and daily bars, and whether the
  holder later breaks its own level ("the late one follows").

**Bars.** Built from the aligned 1-minute NQ/ES data, clock-aligned inside the Globex session:
* 5, 15, 30, 60 and 240 minutes (240 = 18:00, 22:00, 02:00, 06:00, 10:00, 14:00 ET);
* daily = the whole session.

**References (prior bars only), for each instrument x:**
* **N4 / N12:** the lowest low (highest high) of the previous 4 / 12 bars.
* **SW (swing):** the most recent fractal swing low (high) of the *sweeper*.
  * A swing is lower than 2 bars on each side, confirmed before bar t, at most 64 bars back.
  * It must still be intact (not traded through) until t.
  * The holder's reference is its own extreme over the swing bar ± 1, also intact until t.

**Events at bar t (lows; highs mirrored):**
* **SMT divergence:** the sweeper's low < its reference − 1 tick, *and* the holder's low ≥ its
  reference (for SW, held since the swing).
* **Both swept** (context): both break.
* **Reclaim** (confirmation variant): the sweeper also closes back above its reference.
* Sweeper = ES with holder = NQ (the owner's case), and the mirror (NQ sweeps, ES holds).

**Part A — facts:**
* Events per week by timeframe and year, for each sweeper.
* The share of sweeps that are divergences rather than both-swept.
* Which index is the holder more often.
* 5 examples on 15m from 2026-06-16 → 07-09, where Databento prices are the raw U26 contracts and
  match a chart.

**Part B — does the holder follow?**
* P(holder breaks its own reference within H = 1, 2, 4, 8 bars, same session | divergence).
* Compared with control bars where neither index broke its reference, matched on the holder's
  distance to its reference in ATR units (buckets 0–0.25, 0.25–0.5, 0.5–1, 1–2, > 2). ATR is the
  mean range of the previous 14 bars.

**Execution:**
* Entry at the first 1-minute open after bar t.
* Exit at the close of bar t + H, or at 16:44 ET, whichever is first. Same session only (daily:
  next session's open → 16:44, H = 1).
* Non-overlapping within a variant.
* **Directions:**
  * **REV** (ICT reading): long after a low divergence, short after a high one.
  * **FOLLOW** (owner's reading): bet that the holder catches up, short after a low divergence.
* **Costs per round trip:** MNQ 1.0 point, MES 0.7 point.

**Part C — the two primary tests, fixed here (reported whatever the grid shows):**
* Common definition: 15m, SW reference, ES sweeps and NQ holds, trade NQ (the holder),
  H = 4 bars (1 hour), lows and highs pooled, no reclaim.
* **H1 FOLLOW:** short NQ after an ES lower low that NQ did not make (long after the high mirror).
* **H2 REV:** the opposite.
* **Pass:** net > 0 in IS *and* OOS net > 0 with t ≥ 2.

**Part D — exploratory grid:**
* Intraday: 5 TF × 3 refs × 2 sweepers × 2 traded (holder or sweeper) × 4 H × 2 directions ×
  2 confirmations = 480.
* Daily: 3 × 2 × 2 × 1 × 2 × 2 = 48.
* **528 variants.** Sides are pooled with the sign convention above.
* **Eligible (IS 2010-06 → 2018):**
  * n ≥ 100;
  * net t ≥ 3.0 (Harvey, Liu & Zhu 2016);
  * the mirror variant (sweeper roles swapped) net > 0 IS.
* At most 3 eligible variants (highest IS t) go to OOS once.
* **OOS pass:** net > 0, t ≥ 2.4, mirror OOS net > 0.
* Any pass goes to the LucidFlex simulator.

### Addendum T — result (2026-12-15), `q22 smt` → `results/smt_T.{txt,json}`

**D-T0 (counting error, not a design change).** The grid as defined is 5 × 3 × 2 × 2 × 4 × 2 × 2 =
960 intraday variants + 48 daily = **1,008**, not 528 (the same arithmetic slip as D-9). The code ran
exactly the defined grid.

**Part A — the owner is right that divergences exist, and they are frequent.**

| Timeframe, swing reference | ES breaks, NQ holds | NQ breaks, ES holds | Both break |
|---|---|---|---|
| 15m | **18.2 per week** | 21.7 per week | 34–35 per week |
| 1h | 4.8 per week | 5.5 per week | |
| 4h | 1.4 per week | 1.5 per week | |

* About 35–40% of swing breaks are divergences on every timeframe.
* **NQ is not more often the late one:** ES holds slightly *more* often than NQ, on every
  timeframe. NQ has the higher beta, so it breaks levels first more often.
* 5 chart-checkable examples (15m, U26 raw prices) are in `results/smt_T.txt`.

**Part B — does the late index follow?**
* *As a touch, yes.* After "ES breaks, NQ holds" on 15m swing, NQ breaks its own low within 1 hour
  in **50.5%** of cases, against 40.2% expected from matched control bars. On 1h the figures are
  48.8% vs 36.3%.
* **D-T1 (diagnostic added after seeing B):** the holder's range over the next 4 bars is 25–50%
  above matched controls. Examples: 15m SW, ES breaks: 2.63 vs 2.01 ATR IS, 2.53 vs 2.11 OOS. 1h:
  3.13 vs 2.06.
* The extra "follow" is the market **moving more in both directions** after a divergence. It is
  not directional catch-up. On 4h it reverses: there the holder breaks its level *less* often than
  controls and the range is slightly smaller.

**Part C — primary tests** (15m swing, ES breaks and NQ holds, trade NQ for 1 hour, cost 1 pt):

| Test | IS gross | IS net (t) | OOS gross | OOS net (t) | Verdict |
|---|---|---|---|---|---|
| H1 FOLLOW (short NQ after an ES lower low) | −0.13 | −1.13 (−9.35) | −1.14 | **−2.14 (−3.90)** | FAIL |
| H2 REV (long NQ) | +0.13 | −0.87 (−7.23) | +1.14 | **+0.14 (0.26)** | FAIL |

* NQ drifts slightly *up* after an ES lower low that NQ did not make. That is the ICT reversal
  direction, but it is worth +0.04 ATR (1.1 pt OOS), about the cost of a round trip.

**Part D — 1,008 variants:**
* 52 net-positive in IS; best IS net t 2.38; **eligible (t ≥ 3 + mirror > 0): 0**, so nothing
  goes to OOS.
* **Closest to an effect (not significant, flagged):** 4h, ES breaks a swing and NQ holds, trade NQ
  in the reversal direction.
  * Gross is positive in both periods: IS +1.75 to +2.86 pts (t 2.0–2.1), OOS +5.1 to +8.2 pts
    (t 1.5).
  * About 1.4 events a week.
  * Its mirror (NQ breaks, ES holds, trade ES) is ≈ 0 in both periods.
  * Over 1,008 trials this is within what luck produces.

**5 whys:**
1. *Why no tradable edge?* After a 15m SMT, the holder's average 1-hour move is about +0.04 ATR in
   the reversal direction, below one round-trip cost. Betting that it "follows" loses $4.3 per MNQ
   per trade OOS.
2. *Why doesn't "NQ follows" pay, although NQ breaks its low more often (50% vs 40%)?* Breaking the
   low is usually a quick sweep inside a bigger two-way move (+25–50% range), often followed by a
   bounce (example 2 in the output: +219 points). A touch is not a trend.
3. *Why does the divergence carry no direction?* At 40 per week on 15m, it is mostly the ordinary
   residual between two indices correlated about 0.9 (NQ's extra tech beta). A pattern that
   frequent cannot carry much information each time.
4. *Why does 4h look different?* Rarer, larger divergences (the broad market breaks, tech does not)
   may reflect real relative strength. But it does not clear the multiple-testing bar, and its
   mirror shows nothing.
5. *Root cause:* **SMT divergence is real and frequent, and it predicts *more movement*, not *which
   way*.** A directional futures trade cannot monetise "it will move more, either way" after costs.
   That is consistent with R and S: NQ and ES share one premium, and their divergence is mostly
   noise around it.

## Addendum U — ICT-style SMT at session liquidity in the NY AM killzone (written 2026-12-15, before any U result was computed)

**Why.** Practitioners use SMT at *liquidity levels* in *killzones*, not at every swing. Levels
already tested: D (time cycles); factory (prior-day RTH and 30-minute opening range, intraday
rules). Not tested: Asia, London and overnight highs and lows inside the NY AM killzone.

**Levels (per session, both instruments, fixed before the window):**
* **PD:** previous RTH high/low (09:30–16:00).
* **ON:** overnight 18:00 → 08:30.
* **AS:** Asia 20:00 → 00:00.
* **LO:** London 02:00 → 05:00.

**Window:** NY AM killzone 08:30 → 11:00 ET, on 5-minute bars.

**Event (per level, per side, per day):**
* The first 5m bar in which exactly one index trades beyond its level by ≥ 1 tick (the sweeper).
* The other (the holder) must not have taken its own level at any time since the level formed,
  including that bar.
* No event if both take it in the same bar, or if either took it before 08:30.
* Reclaim = the sweeper's 5m close is back inside its level.

**Execution:**
* Entry at the first 1-minute open after the event bar.
* Exit after 30, 60 or 120 minutes, or at 15:59 ("rest of day").
* Non-overlapping within a variant.
* Directions REV / FOLLOW as in T. Costs MNQ 1.0 pt, MES 0.7 pt.

**Grid:** 4 levels × 3 sweepers (ES, NQ, either) × 2 traded (holder, sweeper) × 4 exits × 2
directions × 2 confirmations = **384**.

**Primary test:** LO, either sweeper, trade the holder, REV, 60-minute exit, no reclaim.
* **Pass:** IS net > 0 and OOS net > 0 with t ≥ 2.

**Grid selection:**
* IS n ≥ 100, net t ≥ 3.
* Mirror: for ES/NQ sweepers, the swapped sweeper is net > 0 IS; for "either", the ES-only *and*
  NQ-only versions are net > 0 IS.
* Top 3 go to OOS once: net > 0, t ≥ 2.4, mirror OOS net > 0.

### Addendum U — result (2026-12-15), `q22 smt-u` → `results/smt_U.{txt,json}`

**Events (first SMT per level, side and day, in the 08:30–11:00 ET killzone, 5m candles, 4,144
sessions):**

| Level | Events | Per week | NQ takes, ES holds | ES takes, NQ holds |
|---|---|---|---|---|
| PD (previous-day RTH) | 780 | 0.94 | 421 | 359 |
| ON (overnight) | 3,491 | 4.21 | 2,145 | 1,346 |
| AS (Asia) | 805 | 0.97 | 529 | 276 |
| LO (London) | 1,650 | 1.99 | 1,069 | 581 |

* **NQ is the one that takes liquidity first far more often, and ES is the one that "lags",** the
  opposite of the owner's prior. Same direction as in T.
* The sweeper closes back inside its level (reclaim) on 42–49% of events.

**Primary** (London, either sweeper, trade the holder, 60 min, $ per micro contract):

| Direction | IS gross | IS net (t) | OOS gross | OOS net (t) |
|---|---|---|---|---|
| REV | +$1.99 | −$1.01 (−1.16) | +$0.09 | **−$2.85 (−0.67)** |
| FOLLOW | | −$4.99 | | −$3.03 |

**FAIL.**

**Grid, 384 variants:**
* 55 net-positive IS; best IS t (n ≥ 100) 1.57; **eligible: 0**.
* Gross per trade (holder, REV) ranges from −$13 to +$5 per micro contract across levels and exits,
  against $2–3.50 of cost, with no consistent sign between IS and OOS.

**5 whys:**
1. *Why no edge at session liquidity either?* After the first killzone SMT at Asia, London,
   overnight or previous-day levels, the holder's move averages a few dollars per micro contract.
   The sign is not stable between 2010–18 and 2019–26.
2. *Why unstable?* Taking session liquidity during 08:30–11:00 is an everyday event (8 a day
   across levels), and the index that takes it first is mostly the higher-beta NQ (61–66%).
3. *Why does that carry no direction?* As in T, a divergence marks extra movement around a level,
   not which side wins. The level, the killzone and the reclaim filter select *when* to look,
   but do not add an informed side.
4. *Why do practitioners see it work?* Charts show the divergences that reversed. On average across
   7,000 killzone events, those that did not reverse cancel them out.
5. *Root cause (now confirmed at 1-minute lags, 5m → daily swings, cycle levels, opening-range
   levels, prior-day levels and ICT session liquidity):* **NQ/ES divergence contains no
   directional information that survives costs.** Same root cause as R/S/T: NQ and ES are one
   premium with noise between them.

## Addendum V — confirmation layers on top of SMT divergences: a fixed, mechanical search (written 2026-12-15, before any V result was computed)

**Request.** Starting from T and U (raw divergences carry no direction), add confirmation layers or
complementary patterns, and iterate until one combination passes. **Pass (owner's gate):** net per
trade > 0 **and t ≥ 3.0 in both** IS 2010-06 → 2018 and OOS 2019 → 2026-07, costs included.

**Guard against manufacturing an edge.** Stacking filters until something passes is how false
edges are made. So:
* the whole search below is fixed **now** and runs mechanically in one pass;
* selection uses **IS only**;
* at most **10 finalists** are looked at OOS;
* OOS numbers of every other cell are printed only at the end, for transparency, and select
  nothing.
* With t ≥ 3.0 required OOS (one-sided p ≈ 0.0013 per look), the chance that one of 10 null
  finalists passes is about 1.3%.
* Anything tried after this run, having seen OOS, is labelled exploratory and cannot pass.

**Base events** (both sweepers, lows and highs):
* **E15 / E60 / E240:** swing-point SMT on 15m / 1h / 4h bars, definition T-SW.
* **EKZ:** first killzone SMT at PD / ON / Asia / London levels, definition U.
* Decision at the close of the event bar; entry at the next 1-minute open.

**Contexts:** base (4) × traded instrument (NQ = MNQ, ES = MES) × direction (REV, FOLLOW) ×
exit (4) = **64**.

**Exits:**
* **X1 time:** E15 60m, E60 120m, E240 240m, EKZ 60m.
* **X2:** end of session (16:44 ET).
* **X3:** stop 1 tick beyond the traded instrument's event-bar extreme on the losing side (at
  least 0.03 × daily ATR away); target 2R; time cap 16:44.
* **X4:** same stop, target the "opposite liquidity" of the traded instrument since the reference
  formed (REV long: highest high since the reference start; FOLLOW short after a low divergence:
  lowest low since the reference start − 1 tick; mirrored for highs). Time cap 16:44. No trade if
  the target is not beyond entry.
* Stop and target are checked on 1-minute bars; if both fall in the same minute, the stop counts.
* Non-overlapping trades within a context.
* **Costs per round trip:** MNQ 1.0 pt ($2.00), MES 0.7 pt ($3.50). Results in points and $ per
  micro contract.

**Confirmation layers** (all causal, known at the decision time; "aligned" is relative to the
trade direction):

| # | Layer | Values |
|---|---|---|
| 1 | Sweeper | ES / NQ |
| 2 | Side | lows / highs |
| 3 | HTF trend: price vs EMA20 of completed 4h closes | aligned / counter |
| 4 | Daily trend: price vs SMA20 of prior session closes | aligned / counter |
| 5 | Intraday trend: price vs the session's 18:00 open | aligned / counter |
| 6 | Volume: sweeper's event-bar volume ≥ 1.5 × its 20-bar average | yes / no |
| 7 | Volume profile: sweeper's extreme outside the previous RTH value area (70%, 1-tick bins, volume spread evenly over each minute's range) | outside / inside |
| 8 | VIX prior close, IS terciles | low / mid / high |
| 9 | Daily ATR(14) vs its 60-session median | expanding / contracting |
| 10 | Session of entry: Asia 18:00–02:00, London 02:00–08:30, NY AM 08:30–11:00, lunch 11:00–13:30, PM 13:30–16:44 | 5 |
| 11 | Weekday | Mon–Fri |
| 12 | Premium/discount vs the previous session's range (long in the lower half, short in the upper half) | aligned / not |
| 13 | Unfilled 1h FVG of the trade direction (formed in the last 5 sessions) touched by the event bar | yes / no |
| 14 | Sweeper excess beyond its level, in TF ATR, split at the IS median | small / large |
| 15 | Holder distance from its level, in TF ATR, split at the IS median | near / far |
| 16 | Level age (bars since the swing / level formed), split at the IS median | young / old |
| 17 | Swing bases: equal lows/highs (another sweeper swing within 0.1 TF ATR in the prior 64 bars). EKZ: level type PD / ON / AS / LO | 2 / 4 |
| 18 | Reclaim (sweeper's event bar closes back inside) | yes / no |
| 19 | FOMC or NFP session | yes / no |
| 20 | Multi-timeframe stack: a same-side SMT on the next higher TF (E15 ← 1h within 4h; E60 ← 4h within 8h; E240 ← daily within 2 sessions; EKZ ← 15m within 60 min) | yes / no |

**Round 1 (single layers):** every context × every layer value (about 3,000 cells).

**Round 2 (stacking):** in each context, a greedy search.
* Start unfiltered. At each depth add the layer value that maximises IS net t, keeping
  IS n ≥ 150 non-overlapping trades.
* Depth 1 to 3. Each depth's best is recorded.

**Round 3 (ICT entry model, REV only):** after the divergence, wait up to 12 lower-timeframe bars
(E15 → 5m, E60 → 15m, E240 → 1h, EKZ → 1m) for a market-structure shift on the traded instrument.
* **MSS:** an LTF close beyond the extreme of the 6 LTF bars ending at the event bar, with
  displacement: the MSS bar's range ≥ 1.5 × the mean of the 20 prior LTF ranges.
* The sweep extreme must not be exceeded before the MSS.
* **Entries:**
  * A = market at the next minute after the MSS bar.
  * B = limit at the MSS FVG's near edge (candle 1 high for longs), if a 3-candle FVG forms
    around the MSS bar. It waits up to 12 LTF bars.
* **Stop:** 1 tick beyond the sweep extreme of the traded instrument (at least 0.03 × daily ATR).
* **Targets:** 2R, or opposite liquidity as X4. Time cap 16:44.
* 4 bases × 2 instruments × 2 entries × 2 targets = **32 contexts**. Each runs unfiltered, plus
  greedy stacking to depth 2.

**Finalists:**
* All cells from rounds 1–3 with IS n ≥ 150, IS net > 0 and IS t ≥ 3.0.
* Ranked by IS t, top 10 (at most) go to OOS once.
* **PASS:** OOS net > 0 and OOS t ≥ 3.0.

**Report:**
* The table of layers with per-trade net (pts and $ per micro) and t.
* For each finalist: worked examples with exact times and raw prices. U26 contracts
  (2026-06-16 → 07-09) where available; else the then-front contract's raw prices
  (Panama − offset), with its symbol.
* The frequency per week.
* A 5-whys on the final result. If none passes, the closest result, ranked by min(IS t, OOS t).

### Addendum V, rounds 1–3 — result (2026-12-15), `q22 smt-layers` → `results/smt_V.{txt,json}`

**Events:**

| Base | Events | Per week IS | Per week OOS |
|---|---|---|---|
| E15 | 32,186 | 38.9 | 38.7 |
| E60 | 8,331 | 10.5 | 9.6 |
| E240 | 2,010 | 2.6 | 2.2 |
| EKZ | 6,726 | 8.5 | 7.7 |

3,295 cells were evaluated. VIX IS terciles: 13.57 / 17.47.

**Baselines (no filter):** 58 of 64 contexts are net-negative IS. Typical net is −$2 to −$4 per micro
contract, at t −3 to −46.

**Round 1 (single layers):** across 54 layer values × 64 contexts, **one** cell reaches IS t ≥ 2:
Friday, E15 FOLLOW NQ X2, t 2.12 IS, −0.49 OOS. No layer value is helpful in more than 1 context
of 64.

**Round 2 (greedy stacks to depth 3):** the best IS t is 3.27.

**Round 3 (ICT MSS entry model):**
* No unfiltered context is significantly positive IS. The best are E60 REV NQ MSS-FVG 2R
  (+$2.54, t 1.17) and E240 REV NQ MSS market 2R (+$1.05, t 0.26).
* Stacks reach at most IS t 2.38.

**Finalists (IS n ≥ 150, net > 0, t ≥ 3.0): 2 of 3,295 → OOS once:**

| Finalist | IS net (t) | OOS net (t) | Verdict |
|---|---|---|---|
| E15 REV NQ X2, lows + Tuesday + 4h trend counter | +$19.62 (3.27) | −$2.18 (−0.08) | **FAIL** |
| E60 FOLLOW ES X2, VIX mid + ATR expanding + no reclaim | +$20.01 (3.10) | +$14.27 (0.86) | **FAIL** |

**Closest (post hoc, uses OOS, a description only):** E240 FOLLOW NQ X2 + Friday + P/D not aligned,
IS +$7.76 (t 1.45) and OOS +$40.24 (t 1.62).

**Note on the null:** the maximum IS t expected from about 3,300 correlated tries under no edge is
around 3.5. The observed 3.27 is what luck alone produces, and neither finalist replicates.

## Addendum V, round 4 — layers from the owner's list not yet tested (written 2026-12-15, before any round-4 result was computed)

**What's left untested.** The owner listed order blocks and "distance/duration between the two
breaks". Rounds 1–3 tested FVGs (not order blocks) and static distances (excess, holder distance,
level age), but not *persistence*. ICT "macro" windows refine the killzone timing. Round 4 adds
them under the same gate.
* Its OOS looks are counted on top of rounds 1–3: at most 10 more.
* Combined false-pass risk for 20 null looks at t ≥ 3.0 is about 2.7%.

**New layers:**
* **21 — Order block (1h, traded instrument, formed in the last 5 sessions, first retest):**
  * Bullish OB = a down-close 1h candle followed by a 1h candle that closes above its high with
    range ≥ 1.0 × the mean of the 20 prior 1h ranges. Zone = [low, high] of the down candle.
  * Not touched since formation until the event bar, which trades into it (low ≤ zone top).
    Bearish mirrored.
  * Aligned with the trade direction: touched / none.
* **22 — ICT macro window** for the entry minute: 08:50–09:10, 09:50–10:10, 10:50–11:10,
  13:10–13:40, 15:15–15:45 ET. Values: in / out.

**New entry family — persistence ("duration"):** the divergence must still hold one event-TF candle
later.
* The holder has not broken its level by the close of the next candle: next 15m/1h/4h candle;
  next 5m candle for EKZ, same session.
* Entry at the next minute after that candle. The stop uses the extremes of both candles.
  Features are recomputed at the new decision time.

**Search:**
* **4a:** the 64 original contexts.
  * Single layers 21 and 22 (all values).
  * Greedy stacks to depth 3 over all 22 layers. A stack identical to a rounds 1–3 cell is
    skipped.
* **4b:** the 64 persistence contexts (4 bases × 2 instruments × 2 directions × 4 exits).
  * Unfiltered, plus greedy stacks to depth 2 over all 22 layers.
* **Selection:** IS only, n ≥ 150 non-overlapping trades.
* **Finalists:** IS net > 0 and t ≥ 3.0, top 10 by IS t → OOS once.
* **PASS:** OOS net > 0 and t ≥ 3.0.

### Addendum V, round 4 — result (2026-12-16), same run (`results/smt_V.{txt,json}`, 3,926 cells in total)

**Round 4a — new single layers (best context by IS t):**

| Layer value | Best context | IS net (t) | OOS net (t) |
|---|---|---|---|
| Order block touched | E240 REV NQ X1 | +$1.67 (0.59) | +$20.81 (1.35) |
| Order block none | | (0.27) | |
| Macro window in | | (0.77) | |
| Macro window out | | (0.84) | |

* No context reaches IS t ≥ 2 with any new value.
* Greedy stacks over all 22 layers end at the same stacks as round 2: the new layers are never
  the best addition.

**Round 4b — persistence (the divergence still holds one candle later):**
* All 64 unfiltered contexts are between −$9.11 and +$3.14 per micro IS, and none is significant.
* The best persistence stack reaches IS t 2.56.

**Round-4 finalists: 0 new cells reach IS t ≥ 3.0, so no OOS look.**

**Total over Addendum V: 3,926 cells, 2 finalists, 0 passes.**

**Closest (post hoc, uses OOS, a description only):** E15 REV NQ, ICT MSS entry with an FVG limit, 2R
target, VIX mid + daily ATR expanding.
* IS: n 174, +1.98 pt ($3.96), t 1.96.
* OOS: n 119, +10.21 pt ($20.43), t 2.05.
* 0.31 trades a week.
* It fails t ≥ 3 in both periods, and choosing it used OOS.

**Example check.** The worked examples were checked against the raw outright contracts in
`NQ DATA/` and `ES DATA/` (NQU6/ESU6); candle extremes, swing levels, entry, stop and target fills
all match to the tick. Examples whose reference swing formed before the 2026-06-16 roll print
roll-adjusted (Panama) reference levels and are not exact on a U26 chart. Only fully-U26 examples
are quoted in the report.

**5 whys — why no confirmation layer turns SMT into an edge:**
1. *Why did nothing pass?* The two best IS results (t 3.27 and 3.10, both three-filter stacks) are
   what luck produces from about 3,900 tries (expected maximum ≈ 3.5). Out of sample they give
   t −0.08 and 0.86.
2. *Why do layers not create direction?* After a divergence the next move is roughly symmetric
   (T, D-T1). Filtering a symmetric distribution by features unrelated to its sign selects random
   subsets, whose IS winners are noise.
3. *Why are trend, volatility, time, volume, FVG, order blocks, persistence and liquidity levels
   unrelated to the sign?* They are all computed from the same public NQ/ES prices and volumes, at
   horizons where these markets are close to a martingale after costs. Gross R is about 0 across
   D, T, U, the factory and here.
4. *Why do stacked confluences look convincing on charts?* With 3–4 conditions there is always a
   recent streak of winners somewhere. The large losers are forgotten (finalist 1's OOS example:
   −742 points in one trade).
5. *Root cause:* **the divergence carries no directional information, and conditions built from
   the same public price data cannot add any.** Stacking them multiplies the chances of a lucky
   in-sample fit, not the edge. A real edge needs information that is not already in NQ/ES prices
   (order flow, options positioning, other markets) or a structural cost advantage.

## Addendum W — what the prop contract is worth with no market analysis at all (written 2026-12-27, before any W result was computed)

**Question (owner):** if technical, fundamental, quantitative and order-flow analysis are all
removed, where can an edge on a prop firm come from? Without analysis there is no forecast. What
is left is the **contract**:
* the loss is capped at the fee;
* payouts are 90% of profits, capped per cycle;
* rules (trailing max loss, 40% consistency, 5 days of ≥ $150) set the shape of the payoff.

**Test:** extend D-L2 (`q22 prop --synthetic`) downward.
* A trader with no skill who still pays costs has a slightly *negative* Sharpe. For example,
  1 MNQ round trip a day at $2 against $300 of daily σ costs about 0.11 of annual Sharpe; 4 round
  trips cost about 0.42.
* Rows Sharpe −0.5 and −0.25 are added to the existing 0 … 3 rows. Same seed, so the existing rows
  reproduce exactly.
* σ columns $100–$800; LucidFlex 50K rules; 250- and 750-session lives; 4,000 accounts per cell.

**Fee sensitivity:** exact, with no simulation. The fee is paid once per evaluation and does not
change the path, so EV(fee′) = EV($127) + ($127 − fee′). Discounts quoted by third-party pages:
$69 (coupon, DLL on) and $63.50 (50% code).

**Reported, not gated:** the region of (Sharpe, σ, fee) where EV > 0, and the real-data gap. Real
books did $100–200 worse than Gaussian books of equal Sharpe (L, O, R), because of tails and
intraday MAE.

### Addendum W — result (2026-12-27), `q22 prop --synthetic` → `results/prop_W_synthetic.txt`

The existing rows (Sharpe 0 … 3) reproduce D-L2 exactly.

**EV per LucidFlex 50K evaluation at the $127 list price, 250-session life (pass rate in
brackets):**

| Annual Sharpe | σ $150/day | σ $300/day | σ $600/day |
|---|---|---|---|
| −0.50 (pays costs, no skill) | −$106 (9%) | −$26 (19%) | **+$23 (23%)** |
| −0.25 | −$92 (13%) | **+$9 (23%)** | **+$67 (25%)** |
| 0.00 (no skill, no costs) | −$67 (18%) | **+$60 (27%)** | **+$115 (28%)** |

With a 750-session life: Sharpe −0.5 → +$38 at σ $600; −0.25 → +$13 at σ $300.

**Fee arithmetic (exact):** at a $69 coupon price, every cell gains +$58. Examples: Sharpe −0.25 /
σ $300 → +$67; Sharpe 0 / σ $300 → +$118. The real-data O book (−$4 at $127) → +$54.

**Reading:**
* For a Gaussian P&L, the contract is a call option on noise. The trader's downside is capped at
  the fee, the upside is paid out, and EV *rises with variance* even at a slightly negative Sharpe.
* That is the arithmetic behind the "maximum risk in the evaluation" advice (Q, V3).
* It does not survive our real data at list price. Real books (L, O, R) did $100–200 worse than
  Gaussian books of equal Sharpe, because of fat tails, volatility clustering and the intraday
  check of the trailing limit. At σ $600/day the $2,000 limit is only about 3.3 daily σ.

**5 whys — where a no-analysis edge on a prop firm can come from:**
1. *Why can there be any edge without analysis?* Not from forecasting. From the contract: capped
   loss (the fee), shared upside (payouts).
2. *Why does that convexity have positive value?* The firm, not the trader, absorbs losses beyond
   the fee. With enough variance the expected payouts exceed the fee even at Sharpe −0.25
   (Gaussian).
3. *Why does it vanish in real data?* Real P&L has fat tails and clusters. The trailing limit is
   checked intraday, the consistency rule caps the best day, and payouts are capped per cycle.
   These rules clip exactly the right tail that the option value needs.
4. *Why are the rules designed that way?* The firm prices the contract so the average customer
   loses. Industry data: about 7% of accounts reach a payout. It also bans the arbitrage that
   would lock the option value in: hedging across accounts or firms, HFT, microscalping.
5. *Root cause:* **without analysis, the only edge is in the contract's terms relative to its
   price.** It is positive only where the fee is low (discounts), the rules clip the tail less, the
   trader's costs and behaviour keep Sharpe near zero, and the firm pays. It is thin and fragile,
   and the firm can reprice it at any time.

## Addendum X — NQ/ES relative value inside ONE account (pairs / spread trading) (written 2026-12-27, before any X result was computed)

**Why.** The owner asks for "arbitrage / correlation of two instruments", at a prop firm that
allows it.
* **Lucid's rules** (help article 11404734, "Prohibited: Hedging", Nov 2026):
  * hedging across accounts, across users and "between different firms or funded platforms" is
    banned, including correlated instruments across accounts ("long ES in one account and short
    NQ in a separate account");
  * but "You can go long / short different contracts in the same account."
* So a long/short MNQ–MES spread in a **single** account is the legitimate form of the idea.
  Cross-account or cross-firm versions are out of scope (prohibited).

**Spread unit:** 1 MNQ against k MES, with k = round(β), clamped to 1..4.
* β = cov/var of the 1-contract session P&Ls (18:01 → 15:59 ET) over the previous 60 sessions,
  known before the session. This makes the spread roughly market-neutral.
* Spread value inside a session: X = 2·(NQ − NQ_open) − 5k·(ES − ES_open), in $.
* **Costs per spread round trip:** MNQ 1 pt ($2) + k × MES 0.7 pt ($3.50).
* Prop-legal: flat by 16:44 ET, every leg on Lucid's product list.

**Hypotheses (18 variants, fixed now):**
* **X1 — intraday mean reversion (pairs trading; Gatev, Goetzmann & Rouwenhorst 2006):**
  * z = (X − mean)/sd of X over the last W minutes of the same session;
  * entries 09:35–15:30 ET: short the spread when z > Z, long when z < −Z;
  * exit when z crosses 0, or after 60 minutes, or at 15:59;
  * W ∈ {30, 60, 120}, Z ∈ {2, 3} (6 variants).
* **X2 — relative intraday momentum** (the market version: Gao, Han, Li & Zhou 2018):
  * the sign of X from the 18:00 open to T ∈ {10:00, 11:00, 12:00} ET;
  * hold the spread from T to 15:59 in that direction (MOM) or against it (REV);
  * 6 variants.
* **X3 — daily relative momentum** (industry momentum; Moskowitz & Grinblatt 1999):
  * the sign of the spread's summed session P&L over the previous N ∈ {1, 5, 20} sessions;
  * hold the spread 18:01 → 15:59, MOM or REV;
  * 6 variants.

**Gate (owner's):** net $ per trade > 0 **and t ≥ 3.0 in both** IS 2010-06 → 2018 and OOS
2019 → 2026-07. Selection by IS only; every variant's OOS is reported.

**Also reported:**
* the spread's risk profile against 1 MNQ alone, by period: daily $ σ, worst day, share of days
  worse than −$1,000;
* NQ–ES daily correlation by year.

**If a variant passes:** its session P&L, with intraday MAE, goes through the LucidFlex 50K
simulator (as in L–R).

### Addendum X, part 4 — "inversely correlated" hedges and FX pairs (written 2026-12-27, before any X4 result was computed; added after the owner's messages)

**Owner's messages:**
* "use assets who are inversly correlated so the arbitrage can works"
* "like NQ and US index"
* "or maybe on forex with inversely correlated pairs"

**Premise to test:** a position combining inversely correlated assets is a **hedge**, not an
arbitrage.
* Arbitrage needs two prices bound by a contract (ES vs MES; EUR/USD × USD/CHF vs EUR/CHF, which
  is triangular arbitrage). Those gaps last microseconds (Kozhan & Tham 2012, *Management
  Science*), and FTMO and others ban latency arbitrage.
* A hedge with futures earns roughly the residual's drift minus costs. The test measures whether
  the hedge improves risk-adjusted returns enough to pay its costs.

**Data:** Yahoo daily continuous futures; session hold = open (18:00 ET) → settlement, flat before
16:45 ET.
* Bars are dropped only if OHLC is invalid or O = H = L = C. **The 15% move filter of Addendum M is
  NOT applied**: real shocks such as 2015-01-15 (SNB) must stay.
* **D-X1 (log):** that filter removed 2015-01-15 from Addendum M's 6S leg.
* Dollar P&L per contract: MNQ (NQ × 2), 6E (× 125,000), 6S (× 125,000), 6J (× 12,500,000),
  MGC (GC × 10).
* **Round-trip costs per session (Lucid):** MNQ $2.00; MGC $3.60; 6E / 6S / 6J $17.30 (2 × ($2.40
  + 1 tick)).

**X4a — "NQ against the dollar":**
* Long 1 MNQ every session (the NQ in-session premium).
* Hedged with the minimum-variance amount of 6E (the DXY mirror; DX itself is not on Lucid's
  list), 6J (yen, the safe haven) or MGC (gold).
* Hedge ratio h = −cov/var over the previous 60 sessions, fractional, which is the best case
  because integer contracts can only do worse.
* Cost = 1 MNQ round trip + |h| hedge round trips.
* **Reported:** daily correlation by year; Sharpe and worst day, hedged vs unhedged, IS and OOS.

**X4b — FX "inversely correlated pairs":**
* EUR/USD vs USD/CHF: "long both" = long 6E + short 6S at equal notional, which is synthetic
  long EUR/CHF.
* Both directions reported. Long EUR/CHF is the carry direction (EUR rates ≥ CHF rates in most
  of the sample).
* **Reported:**
  * correlation of EUR/USD and USD/CHF daily moves;
  * residual σ vs 6E alone;
  * worst session (2015-01-15);
  * net $ per session, t, IS and OOS.

**Windows:** IS 2010-06-07 → 2018-12-31; OOS 2019-01-02 → 2026-12-07 (daily data runs to there).

**Gate (owner's):** net > 0 and t ≥ 3.0 in both periods.

### Addendum X — result (2026-12-27), `q22 spread` → `results/spread_X.{txt,json}`

**Spread unit:** 1 MNQ against k MES; mean k 1.33 over 3,935 sessions. NQ–ES daily correlation
0.79–0.96 every year.

**Risk profile — the hedge works as risk reduction:**

| | 1 MNQ alone, IS | Spread, IS | 1 MNQ alone, OOS | Spread, OOS |
|---|---|---|---|---|
| Daily σ | $92 | $39 | $435 | $168 |
| Worst day | −$680 | −$288 | −$2,791 | −$1,012 |
| Days below −$1,000 | 0% | 0% | 1.9% | 0.05% |

**X1–X3, 18 variants: all fail. Every one is net-negative in both periods.**
* Gross per trade is −$1.92 to +$1.92 per spread against $5.5–$9 of two-leg costs.
* Net −$3.65 to −$8.72, t −1.8 to −102.
* Mean reversion (X1) trades up to 46 times a week and pays the spread costs each time.

**X4a — "NQ against the dollar / safe havens": all fail.**
* Correlation with NQ is weak and unstable: 6E −0.25 to +0.53; 6J −0.46 to +0.14; MGC −0.34 to
  +0.30.
* The minimum-variance hedge is only 0.06–0.27 contracts per MNQ, so 0 whole contracts on most
  days.
* Hedging lowers net Sharpe in 5 of 6 period × asset cells. The exception is 6J IS (0.40 → 0.50),
  which reverses OOS (0.46 → 0.28).

**X4b — EUR/USD vs USD/CHF (correlation −0.37 to −0.98 by year): fails both ways.**
* Long both = synthetic long EUR/CHF: net −$51.70 per session IS (t −2.49), −$43.01 OOS (t −4.48).
  Two-leg costs are about $38 a session.
* Worst session **−$27,081 on 2015-01-15** (SNB removed the 1.20 floor), about 13 times
  LucidFlex's whole $2,000 max loss.
* Short both: −$23.52 IS, −$26.35 OOS.

**Gate: no variant passes.**

**5 whys:**
1. *Why did every spread and hedge fail?* The gross gain per trade (about ±$2 for NQ/ES; negative
   for EUR/CHF) is smaller than the cost of trading two legs ($7–9 for MNQ + MES; about $38 for
   6E + 6S).
2. *Why is the gross gain about zero?* The hedge removes the common factor. What remains (tech vs
   broad market; EUR vs CHF) has no predictable direction at these horizons: X1–X3 test it both
   ways, and both signs are about 0.
3. *Why doesn't inverse correlation create an arbitrage?* A hedge cancels risk and expected return
   together. Futures cost nothing to hold, so a near-perfect hedge earns about 0 before costs.
   True arbitrage needs prices bound by a contract (ES/MES, triangular FX), and those gaps close
   in microseconds (Kozhan & Tham 2012). Prop firms ban latency arbitrage.
4. *Why is the hedge also dangerous?* Correlations are unstable (6J vs NQ swings from −0.46 to
   +0.14; EUR/USD vs USD/CHF from −0.98 to −0.37). When the link breaks, the "hedged" book takes
   the whole shock (SNB 2015: −$27,081 per unit). On a prop firm, lower variance also *lowers* the
   contract's option value (W).
5. *Root cause:* **correlation is a risk tool, not a source of return.** Relative-value positions
   inside one account carry no premium here and pay costs twice. The only version that would
   "lock" a profit (opposite positions across accounts or firms) is explicitly prohibited (Lucid
   11404734) and is not riskless: the $3,000 target is larger than the $2,000 max loss.

### Corrections to Addenda V and X (logged 2026-12-27)

* **V, baselines:** the text says "58 of 64 contexts are net-negative IS". Recounting the table in
  `results/smt_V.txt` gives **62 of 64** (only E60 FOLLOW NQ X2 and E240 REV NQ X1 are positive).
  The conclusion is unchanged, slightly stronger.
* **X, why 3:** "those gaps close in microseconds (Kozhan & Tham 2012)". That paper supports "short
  lived and risky to execute", not a figure in microseconds. The figure is withdrawn.

## Addendum Y — crypto arbitrage between two exchanges, with "break-even" (written 2026-12-27, before any price was downloaded)

**Request.** "Try crypto arbitrage between two exchanges with break-even so this reduces the loss
even if the winrate is still low." Two readings of break-even, both tested:
* **break-even entry:** trade only if the gap exceeds the costs;
* **break-even stop:** once the trade is ahead, move the stop to entry.

**Evidence before the test.**
* Makarov & Schoar (2020, JFE): large recurring gaps across exchanges in 2017–18, mostly across
  countries with capital controls.
* Crépellière, Pelster & Zeisberger (2022/23): opportunities shrank greatly after April 2018.
* Bitfinex removed maker and taker fees for everyone on 2025-12-17 (company blog): one leg of an
  arbitrage has cost nothing since then.

**Data.** Public 1-minute candles, volume > 0 only (no stale prices), to 2026-12-26 23:59 UTC. Same
quote currency on both sides of every pair, so no stablecoin risk hides in the gap.

| Pair | A | B | From |
|---|---|---|---|
| Y-USDT | Binance BTC/USDT | OKX BTC/USDT | 2019-01-01 |
| Y-USDT-ETH (replication) | Binance ETH/USDT | OKX ETH/USDT | 2019-01-01 |
| Y-ZERO | Bitfinex BTC/USDT | Binance BTC/USDT | 2019-03-11 |
| Y-USD1 | Bitfinex BTC/USD | Bitstamp BTC/USD | 2017-01-01 |
| Y-USD2 | Coinbase BTC-USD | Bitstamp BTC/USD | 2017-01-01 |

**Costs (entry tier, today's schedules applied to all years).**
* Taker fees: Binance 0.10%, OKX 0.10%, Bitstamp 0.40%, Coinbase 0.60%, Bitfinex 0.20% before
  2025-12-17 and 0 after.
* Plus 1 bp of slippage per leg.
* Candles are *trade* prices, not quotes: the bid–ask spread is only covered by that 1 bp, so
  results are optimistic.

**Execution.**
* Capital sits on both exchanges beforehand.
* Gap g(t) = 10⁴·(P_A − P_B)/mid at the minute close, if both exchanges traded in that minute.
* A signal at the close of minute t is executed on both at the open of the next minute, which must
  exist on both.
* The dear side is sold, the cheap side bought: market-neutral.

**Two ways to realise the gap:**
* **ROUND TRIP (4 fees):** close when the gap has converged (≤ 0 in trade orientation, at a
  minute close, executed at the next open), or after 24 h.
  Net = gap at entry − gap at exit − 2·(fee_A + fee_B) − 4 bp.
* **ONE-WAY (2 fees):** the executed gap is kept and the coins are later moved back by transfer.
  Net = gap at entry − (fee_A + fee_B) − 2 bp. Withdrawal fees and transfer time are ignored: the
  best case possible.

**Break-even entry:** enter when |g| > m × (costs of that mode), m ∈ {1, 1.5, 2}.

**Break-even stop (ROUND TRIP only):** 1R = the entry gap.
* M0: no stop.
* M1: stop when the gap has widened by 1R.
* M2: M1, plus after +0.5R the stop moves to the entry gap (exit when the gap is back at entry).
* Stops are checked at minute closes and executed at the next open.
* Reported: win rate, average win, average loss, net per trade, for M0 / M1 / M2 on the *same*
  signals.

**Variants:** 5 pairs × (3 one-way + 3 × 3 round trip) = **60**.

**Windows and gate (owner's):** net > 0 and t ≥ 3.0 in both IS and OOS, with n ≥ 30 in each.
* IS 2019 → 2022, OOS 2023 → 2026-12-26.
* 2017–18 is reported apart for the USD pairs, as history: it cannot pass.
* **Zero-fee era** (Y-ZERO and Y-USD1 only): 2025-12-17 → 2026-12-26, split at 2026-06-20; the same
  gate on the two halves.
* t uses daily sums of trade P&L (days with ≥ 1 trade), because trades within a day share the same
  episode.

**Also reported for each pair and year:** the median and 99th percentile of |g|, the share of
minutes above cost, and the **break-even cost**: the total fee at which the one-way version stops
making money.

**If something passes:** repeat it with one extra minute of delay on both legs before calling it an
edge, then the capital needed and $ per month at $10,000 per exchange.

### Addendum Y, part 2 — does a break-even stop help? (written 2026-12-27, while the candles were downloading, before any Y result was computed)

The owner's claim is general: break-even "reduces the loss even if the winrate is still low". It is
tested where nothing else interferes: the **same entries**, with and without it.

* **BE-crypto (costs set to zero):** all 5 pairs; entry when |g| > 10 bp; M0 / M1 / M2 as above.
  IS and OOS.
* **BE-NQ (a real stop/target trade):**
  * entries = every 15m swing SMT (definition T-SW), reversal direction, 1 MNQ;
  * stop 1 tick beyond the event candle (at least 0.03 × daily ATR), target 2R, out at 16:44 ET;
  * versions: no break-even; stop to entry after +1R; stop to entry after +0.5R;
  * if +1R (or +0.5R) and the entry price are touched in the same minute, the stop is not yet
    considered moved: it is active from the next minute;
  * net of the 1.0-point round trip. A break-even exit still pays it.
* **Reported:** win rate, average win, average loss, net per trade, and the paired difference
  (with − without) with its t-statistic.
* **Expectation stated beforehand:** if price has no drift, no stop rule changes the average result
  before costs. Break-even should shrink the average loss *and* the number of winners, leaving the
  net unchanged within noise. On a converging gap it should hurt, because it closes trades that
  would have converged.

## Addendum Z — funding carry between two exchanges (written 2026-12-27, before any Z result was computed; only pair Y-ZERO of Addendum Y had been read)

**Why.** A price gap between exchanges must be won in a race. Funding carry is the other
market-neutral trade between two exchanges, and it is a documented *premium*: leveraged longs pay
shorts (Schmeling, Schrimpf & Todorov, "Crypto carry", BIS WP 1087: above 10% a year on average,
with margin and liquidation risk). This repository measured it on Binance only
(`results/06_carry_funding.md`: 30.6% in 2021, 5.1% in 2025, 1.3% in the first part of 2026).

**Trade.** Long BTC spot on Bitfinex (BTC/USD), short the same amount of BTC-PERPETUAL on Deribit.
* Costs per side of the switch: Bitfinex 20 bp before 2025-12-17, 0 after; Deribit 3.5 bp taker
  (its official standard tier); 1 bp slippage per leg.
* Capital: 1.2 × notional (spot in full, 20% margin on the short).
* **Yardstick: the 13-week T-bill** (^IRX). Capital that is not deployed earns it, and every result
  is the *excess* over it. A hedged trade that does not beat T-bills is not an edge.
* P&L per day = funding received − change of the perpetual's premium over spot − costs.

**Rules, decided daily at 00:00 UTC from the previous 7 days of funding (annualised), fixed now:**
* **Z0** always on.
* **Z1** on while funding > T-bill yield.
* **Z2 (break-even entry)** on when funding > T-bill yield + all costs spread over 30 days; off when
  below the T-bill yield.

**Windows and gate:** excess return > 0 and t ≥ 3.0 in both 2019-05 → 2022 and 2023 → 2026-12-26.
The zero-fee era (from 2025-12-17) is reported apart. Also per year: funding, T-bill, excess, worst
day, drawdown.

**Not modelled, stated as risks:** the failure of either exchange (FTX, November 2022: withdrawals
halted, then bankruptcy), liquidation of the short in a sharp rally if margin is not topped up,
taxes.

### Addendum Y, part 3 — does break-even help on a prop evaluation? (written 2026-12-27, before it was computed)

Part 2 showed that break-even leaves the average NQ trade unchanged. A prop evaluation depends on
the *path*, so the same average could still pass more or less often.
* **Trader:** at most one trade a session: the first 15m SMT reversal (as in part 2) entered between
  09:30 and 15:30 ET. 2R target, out at 16:44.
* **Size:** MNQ contracts = max(1, round($300 / (stop distance × $2))), cap 40; $2 round trip per
  contract.
* **Versions:** no break-even; stop to entry after +1R; after +0.5R. Same entries.
* **Account:** LucidFlex 50K rules as in Addendum L ($127 fee, 250-session life, a start every 5
  sessions), with the worst open loss of each trade checked against the trailing limit.
* **Reported:** pass rate, share with ≥ 1 payout, EV per evaluation, 2010–18 and 2019–26.
* **Expectation stated beforehand:** no version makes a no-edge entry profitable. Break-even lowers
  variance, and Addendum W found that lower variance lowers the value of an evaluation when there is
  no edge, so I expect it not to help.

### Addendum Y — result (2026-12-27), `q22 crypto-arb`, `q22 break-even` → `results/crypto_Y.*`, `results/break_even_Y.*`

**Data checks.**
* OKX: from 2023 (BTC) and 2021 (ETH) on, its official monthly files were used instead of the API.
  132,983 minutes present in both are identical.
* An independent recomputation of Y-ZERO for 2026 gives the engine's numbers exactly (507,860
  minutes, median gap 0.91 bp, 173 trades, +12.4 bp, 88% wins).

**Verdict: 0 of 60 variants pass; 0 of 24 pass the zero-fee era.** Best variant of each pair:

| Pair (cost, one way) | Best variant | 2019–22: n, net bp, t | 2023–26: n, net bp, t | Gate |
|---|---|---|---|---|
| Binance/OKX BTC (22 bp) | one-way > 1.5× | 33,556, +44.8, 5.1 | 70, +57.8, **2.2** | fail |
| Binance/OKX ETH (22 bp) | one-way > 1.5× | 24,146, +41.0, 4.5 | 127, +81.1, **1.8** | fail |
| Bitfinex/Binance BTC (12 bp today) | one-way > 1.5× | 1,721 (128 days), +48.7, **1.8** | 305, +25.6, 3.4 | fail |
| Bitfinex/Bitstamp BTC (42 bp today) | one-way > 1.5× | 132,003, +216.9, 11.1 | 1,396, +49.6, **1.7** | fail |
| Coinbase/Bitstamp BTC (102 bp) | one-way > 1.5× | 249, +202.8, **2.3** | **17**, +119.8, 2.6 | fail |

* One-way is the best case: it ignores the withdrawal fee, the transfer time and the risk that the
  transfer is refused. Its win rate is near 100% *by construction*, because the gap is still there a
  minute later (57.8 → 57.6 bp on Binance/OKX).
* Round trips (4 fees, no transfer): **45 of 45** have n < 30 after 2023, or lose. (Corrected on
  2026-12-27: this line first said 41 of 45; a recount of `results/crypto_Y.json` gives 45.)

**Share of minutes in which the gap exceeds the one-way cost:**

| | 2019 | 2020 | 2021 | 2022 | 2023 | 2024 | 2025 | 2026 |
|---|---|---|---|---|---|---|---|---|
| Binance/OKX BTC | 1.00% | 7.22% (freeze) | 0.094% | 0.004% | 0.009% | 0.004% | 0.007% | 0.001% |
| Bitfinex/Bitstamp BTC | 34.7% | 0.89% | 0.13% | 0.18% | 0.21% | 0.04% | 0.05% | 0.57% |
| Coinbase/Bitstamp BTC | 0.03% | 0.03% | 0.02% | 0.003% | 0.001% | 0% | 0.004% | 0% |

**Why the best-looking numbers are not an edge.**
* **D-Y3.** 98% of the 2020 Binance/OKX minutes above cost lie between 2020-10-16 and 11-26: OKX had
  frozen all withdrawals. The gap was the price of being locked in, and it closed the day
  withdrawals reopened. One-way "profits" of that window could not be collected.
* Without it, the BTC round trip (> 1.5× costs, no stop) gives 71 trades in 2019–22 (+55.7 bp,
  t 4.3) and only 9 in 2023–26: the gate's n ≥ 30 fails because the trade has become extinct.
* Since 2023 there are 20 days with a BTC gap above 33 bp between Binance and OKX, mostly 1–3
  minutes during crashes. In 2026: two single minutes.

**D-Y1, money** (one-way, at most one trade an hour, $10,000 a side, $20,000 in total), > 1.5× costs:

| | 2020 | 2021 | 2022 | 2023 | 2024 | 2025 | 2026 |
|---|---|---|---|---|---|---|---|
| Binance/OKX BTC | $22,827 (freeze) | $762 | $94 | $692 | $309 | $26 | $58 |
| Binance/OKX ETH | $14,317 (freeze) | $895 | $441 | $871 | $197 | $154 | $75 |
| Bitfinex/Binance BTC (free leg since 12/2025) | $1,448 | $360 | $155 | $458 | $35 | $154 | $86 |

| Bitfinex/Bitstamp BTC | $2,599 | $1,572 | $1,181 | $498 | $189 | $364 | $997 |
| Coinbase/Bitstamp BTC | $437 | $359 | $10 | $211 | $164 | $79 | $0 |

T-bills at 4.33% pay about $866 a year on the same $20,000. Only Bitfinex/Bitstamp in 2026 reaches
that, and its three best days make $928 of the $997.

**D-Y4 (added after reading those days): the remaining gaps are locked dollars again.**
* The 2026 gaps are on 20–21 November and 4–7 December (827 minutes above 42 bp on 21 November,
  1,018 on 5 December).
* On 5 December Bitfinex's *own* BTC/USD price was 51 bp above its own BTC/USDT price, while its
  BTC/USDT matched Binance within 2 bp and Coinbase matched Bitstamp within 1 bp. So a dollar held
  at Bitfinex was worth about 0.5–0.7% less than a dollar elsewhere. I found no published reason.
* The large 2017–19 gaps are the same thing at scale: Bitfinex customers waited weeks for dollar
  withdrawals (CoinDesk), and Bloomberg reported bitcoin $300 dearer there. The table's "$208,790 in
  2019" is dollars that could not be withdrawn, not income.

**D-Y2, ceiling:** with *zero* fees on both legs in the zero-fee year, a gap above 10 bp leaves
+1.8 / +2.6 bp at the next trade (halves 1 / 2). Half a basis point of slippage per leg brings the
year to about $0.

**Break-even stop.**

| Same entries, with and without | Win rate | Average loss | Net per trade | Difference (t) |
|---|---|---|---|---|
| NQ 2019–26, 12,866 trades: none | 33.1% | −15.00 pts | −1.29 pts | |
| … stop to entry after +1R | 25.5% | −10.84 | −1.30 | −0.01 (−0.1) |
| … stop to entry after +0.5R | 17.2% | −7.12 | −1.26 | +0.03 (0.2) |
| NQ 2010–18, 14,380 trades: none / +1R / +0.5R | 34.5 / 25.5 / 17.4% | −4.08 / −3.06 / −2.30 | −1.08 / −1.07 / −1.10 | t 0.5 / −0.4 |
| Bitfinex/Binance gaps, 0 fees, 36,501 trades: none → break-even | 71.9 → 64.8% | −7.51 → −7.19 bp | +4.87 → +3.65 bp | −1.23 (−31.1) |

* On trades without drift it changes nothing but the shape: smaller losses, half the winners.
* On a gap that converges it hurts: it closes trades that would have come back.
* **Part 3, LucidFlex 50K, one trade a day, 2019–26:** pass rate 12% without, 9% (+1R), 14% (+0.5R);
  EV −$102, −$112, −$104 per evaluation. No useful difference. 2010–18: 1% and −$127 for all.

**5 whys (Y).**
1. *Why does nothing pass?* Since 2021 a gap larger than the fees is almost extinct: 0.001% of the
   minutes of 2026 on Binance/OKX, against 1% in 2019.
2. *Why did the gaps shrink?* Others close them first. In the zero-fee year a gap above 10 bp at the
   minute close leaves 2 bp at the next trade.
3. *Why do some gaps last for hours or weeks?* Because the money cannot leave: OKX's withdrawal
   freeze, Bitfinex's dollars. That gap is a payment for being locked in, not a free lunch.
4. *Why does break-even not repair it?* It decides when a trade ends, not what price does next.
   Losses get smaller and winners fewer in the same proportion; on a converging gap it closes the
   trade just before it pays.
5. *Why can no exit rule help?* Because the expected gain per trade is set by the entry. Where it is
   zero, every exit rule leaves it at zero minus costs.

**Root cause:** price arbitrage pays for speed or for locked-up money, and the owner has no reason to
be paid for either. **Next:** the other trade between two exchanges is paid for *bearing a risk*,
not for speed: funding carry (Addendum Z, registered before any of its results).

### Addendum Z — result (2026-12-27), `q22 carry` → `results/carry_Z.*`

Excess return over the 13-week T-bill, per year, on capital (1.2 × notional):

| Rule | 2019–22 | t | 2023–26 | t | Zero-fee era | 2026 | Gate |
|---|---|---|---|---|---|---|---|
| Z0 always on | +6.08% | 3.2 | +0.29% | 0.4 | −2.65% | −2.90% | **fail** |
| Z1 while funding > T-bill | +6.35% | 5.4 | −0.65% | −1.0 | −0.76% | −0.76% | **fail** |
| Z2 break-even entry | +7.20% | 6.6 | +0.14% | 0.3 | −0.64% | −0.76% | **fail** |

* Funding received on the notional: 16.5% in 2021, 10.3% in 2024, 5.4% in 2025, **1.5% in 2026**,
  against T-bills at 3.8% in 2026.
* The break-even entry does what it should: it avoids most of the bad years (2022: −3.92% → −0.36%;
  2026: −2.90% → −0.76%). It cannot create funding that nobody pays.
* Worst day of Z0: −4.94% (March 2020), when the perpetual and spot came apart.

**5 whys (Z).**
1. *Why does it fail?* After 2022 the funding only just matches the T-bill.
2. *Why is funding low?* It is what leveraged buyers pay, and it follows their appetite: 16.5% in the
   2021 boom, 1.5% in 2026. BIS WP 1087 describes the same driver ("trend-chasing" small investors).
3. *Why not wait for the next boom?* Z2 does exactly that and still nets +0.14% (t 0.3) since 2023:
   switching costs 2.3% a year.
4. *Why not use it on a prop firm?* It needs both legs on two exchanges with real money; prop firms
   ban hedging across accounts and pay on simulated fills.
5. *Why do all market-neutral ideas (S, T–V, X, Y, Z) end at zero?* They remove the only thing that
   paid in this whole study: being exposed to a persistent trend or risk premium.

**Root cause:** a hedged trade has no premium left for a slow trader. What did survive in this
repository is directional: the BTC daily trend (README 8.3), too slow at its registered size but
almost never failing. **Next (Addendum AA):** crypto trend following, widened from one coin to a
portfolio as documented by Zarattini, Pagani & Barbon (2025), on the rules of a crypto prop firm with
a *static* drawdown and no time limit.

## Addendum AA — crypto trend portfolio on a crypto prop firm (written 2026-12-27, before any daily candle or funding file was downloaded)

**Why.** Root cause of Y and Z: hedged trades have no premium left. The directional premium with the
best documentation in crypto is trend following:
* Zarattini, Pagani & Barbon (2025, Swiss Finance Institute RP 25-80, full text read): long-only
  Donchian ensemble. Net of 10 bp, 2015-01 → 2025-03-19: top-20 portfolio Sharpe 1.57, CAGR 18%,
  volatility 9%, max drawdown 11%; Bitcoin alone Sharpe 1.56, CAGR 30%, max drawdown 19%.
* Liu & Tsyvinski (2021, RFS): time-series momentum in cryptocurrency.
* This repository's own BTC daily trend (README 8.3).

**Why it may fit a prop firm when nothing else did.** Lucid's drawdown trails and forces a flat
close every day, which is the opposite of what a slow strategy needs. HyroTrader's Two-Step has no
time limit and lets positions run.

**Honesty about the sample.** The paper's data covers our windows up to 2025-03-19. Only
**2025-03-20 → 2026-12-26 (21 months) is truly out of sample.** It is reported on its own.

**Data.** Binance spot, daily candles (UTC), *every* USDT pair ever listed, delisted ones included
(803 pairs, 262 of them no longer trading): no survivorship bias. Funding: Binance's public archive
of USDT perpetual funding, because the firm only offers perpetuals. The paper ignores funding.
* Where a coin had no perpetual yet: 0.01% per 8 hours (the exchange default, 10.95% a year).
* From 2020 on, a coin is eligible only if its perpetual existed.

**Strategy, exactly as in the paper:**
* For each n in {5, 10, 20, 30, 60, 90, 150, 250, 360} days: long when the close is the highest close
  of n days; the stop is the mid-point of the n-day closing range and only moves up; out when the
  close is at or below it.
* Weight of each of the 9 models: min(25% / 90-day volatility, 200%); the coin's weight is their mean.
* **P1:** BTC only. **P2:** the top 20 coins by 30-day median dollar volume, chosen at each month
  end, equal capital (1/N if fewer than 20 qualify).
* Eligible: ≥ 365 days of history, median volume ≥ $2M a day. Dropped during the month if it falls
  below $1M, or if the median daily move is < 0.5%.
* Excluded: stablecoins, fiat, wrapped or staked coins, gold tokens, leveraged tokens.
* Rebalancing for volatility only beyond 20% of the target; signal changes at once.
* **Costs: 10 bp of every trade** (Bybit taker 5.5 bp per HyroTrader's FAQ, plus 4.5 bp slippage)
  and the funding. Trades at the close that gives the signal (24-hour market).
* A price history restarts after more than 3 missing days, or if the price jumps more than 3× across a
  gap (redenominations, reused tickers such as LUNA).

**Account: HyroTrader Two-Step, $100,000.**
| Rule | Value | Source |
|---|---|---|
| Targets | +10%, then +5% | official |
| Maximum loss | 10% of the initial balance, static, on equity | 10% official; "static" from reviews |
| Daily loss | 5% of the initial balance, from equity at 00:00 UTC, open P&L included | official |
| Best day | profit above 40% of the target in one day does not count | official |
| Trading days | 4 per phase, each with a closed trade ≥ 5% of the balance that moved ≥ 1% | official |
| Time limit / overnight | none / allowed | official |
| Own bots | allowed | official |
| Split, refund | 80%, fee returned with the first payout | official |
| Fee | $579 | two reviews |
| Payout cap | 5% of the balance per request | two reviews |
| Total position | ≤ 1× the initial balance (the stricter of two reviews) | reviews |

**Simulation choices (all conservative):**
* Limits are checked against a day on which *all* coins hit their low at the same moment.
* Targets count only at the daily close.
* Three idle days between stages. Closing and reopening the book at each stage and payout is paid,
  as are the qualifying trades.
* Payout when profit reaches 5% at a close, or at month end if it is ≥ 1%. Anything above 5% is lost.
* Horizon: 730 days per attempt.

**Size:** multiple k of the paper's weights, k ∈ {0.5, 1, 1.5, 2, 2.5, 3, 4}. The pair (P, k) with the
highest EV per evaluation on **2019–2022 only** is the one tested afterwards. The full grid is shown.

**Measurement.** (a) Real history: a start every 5 days whose 730 days fit in the window. (b)
Stationary bootstrap of the window's days (mean block 20 days, 4,000 paths). (c) Uncertainty: the
history itself resampled 300 times; the share of resampled histories with EV > 0.

**Gates:**
1. *Owner's gate:* daily net P&L > 0 with t ≥ 3.0 in both 2019–22 and 2023–26.
2. *Goal:* EV per evaluation > 0 after fees on 2023–26, in (a) and in both halves of (b).
3. *Honest test:* EV > 0 in (b) on 2025-03-20 → 2026-12-26.

**The goal counts as met only if 2 and 3 both hold.** Also reported: a trailing instead of a static
10%, costs doubled, one extra day of delay, and the replication of the paper's single-coin table.

**Expectation stated beforehand:** Sharpe below the paper's (funding, later years); probably
positive on 2019–24; uncertain after 2025-03.

### Addendum AA — result (2026-12-27), `q22 crypto-trend` → `results/crypto_trend_AA.{txt,json}`

**The engine is checked twice.**
* Replication of the paper (Sharpe, ours / paper): SOL 1.68 / 1.68, PEPE 1.48 / 1.48, AVAX 1.57 / 1.49,
  DOT 0.59 / 0.60, NEAR 1.13 / 1.02, UNI 0.43 / 0.33, AAVE 0.38 / 0.43. (BTC and ETH start in 2017
  here, in 2015 in the paper.)
* A separate Python program working from the raw files gives the same daily series: net, volatility and
  t agree to three decimals in all three windows, for both books.

**The strategy (k = 1, funding and costs paid), a year:**

| Window | P1 BTC: net, Sharpe, t | P2 top 20: net, Sharpe, t |
|---|---|---|
| 2019–22 | +16.7%, 1.14, 2.29 | +7.4%, 0.88, 1.77 |
| 2023–26 | +9.8%, 0.66, 1.32 | +5.0%, 0.68, 1.37 |
| 2023–24 | +25.5%, 1.42, 2.01 | +10.9%, 1.28, 1.81 |
| 2025–26 | **−6.0%, −0.57** | −1.0%, −0.17 |
| after the paper (2025-03-20 →) | **−3.6%, −0.35** | +0.3%, 0.05 |

**The account.** Chosen on 2019–22: P1, k = 0.5. EV per $579 evaluation:

| Window | Real history (a) | Bootstrap (b) | EV > 0 in resampled histories (c) |
|---|---|---|---|
| 2019–22 (IS) | +$8,522 | +$3,746 | 90% |
| 2023–26 | **+$1,612** | **+$985** | 74% |
| 2023–24 | | +$7,821 | 97% |
| 2025–26 | | **−$577** | 2% |
| after the paper | | **−$573** | 2% |

**Gates: 1 FAIL** (t 2.29 and 1.32, needed 3.0). **2 FAIL** (2025–26 negative). **3 FAIL.** The goal is
not met. It is nevertheless the first book in this repository with a positive out-of-sample EV on real
prop-firm rules, and doubling the costs or adding a day of delay changes little (+$794, +$919).

**5 whys.**
1. *Why does it fail?* In 2025–26 the attempts neither win nor finish: 0% funded.
2. *Why not?* The book lost 6% a year, and at k = 0.5 it moves the account by only about 0.3–0.4% a day.
3. *Why so little?* The size was chosen for its drift in 2019–22, and the paper's rule is flat or
   small most of the time. With no drift, 730 days are not enough to reach +10% at that speed.
4. *Why does that matter?* Because this contract pays for *movement*: the loss is capped at the fee, the
   gain is not. Diagnostic (Gaussian days, no costs, same account): with **zero** edge, EV is −$468 at
   0.3% a day but **+$2,238 at 1.0% a day**; with a Sharpe of −0.5 it is still about +$500 at 1%.
   Addendum W found the same mechanism at Lucid, 30 times smaller: there the drawdown trails and the
   fee is large compared with it.
5. *Why did the design miss it?* It carried the paper's portfolio into the account instead of building
   the book for the account: constant risk near 1% a day, low costs, a stop inside the daily limit.

**Root cause:** the edge that survives here is in the contract, and the book did not use it.
**Next (Addendum AB):** a book designed for the contract, with random directions as the control.

## Addendum AB — a book built for the contract (written 2026-12-27, before any AB result was computed)

**Hypothesis.** HyroTrader's Two-Step pays for movement: the trader's loss is capped at the fee, gains
are paid. A low-cost book kept near constant risk therefore has a positive EV per evaluation **even
with no market edge**, and a documented trend rule may add to it. This is not a claim about
predicting prices.

**What was already seen:** AA's results, so the long-only trend's returns for 2019–2026 are known
(good to 2024, negative after). Not seen: any constant-risk, long/short, always-long or random book.

**Terms, now confirmed on HyroTrader's own pages** (`llms.txt` price list; FAQ on payouts): $579 for
$100K, deposit refunded with the first payout, 10% + 5% targets, 5% daily, 10% maximum loss, 40% rule,
4 + 4 days, profit per payout request capped at 5% of the balance ("request a payout once your profit
reaches 5%, then keep trading toward the next one"). Five reviews: the 10% floor is static and the
balance resets after a payout. Funded positions ≤ 2× the balance; I keep 1×.

**Book.**
* BTC, or BTC + ETH at equal risk (perpetuals; Binance spot minutes as prices, real funding).
* At each 00:00 UTC: position = direction × σ* / σ̂, where σ̂ is the RiskMetrics volatility of daily
  returns (λ = 0.94) and σ* the wanted daily volatility of the account. Sum of positions ≤ 1× the
  balance. Traded when the direction changes or the size is off by more than 20%.
* **Stop:** when the account is 3% of the balance below its high of the day (minute closes), close
  everything at the next minute's open and stay out until 00:00 UTC. The firm's limit is 5%, so this
  holds whether the firm measures from the start or from the high of the day.
* Costs: 10 bp per trade; 20 bp on a stop. Shorts receive funding only where it is known.

**Directions:**
* **T1:** long while ≥ 5 of the 9 Donchian models of Addendum AA are long, otherwise flat.
* **T2:** sign of (long models − short models); the short models are the exact mirror image.
* **T3:** always long.
* **Placebo:** random direction, changing as often as T2 does. 200 random books.

**Grid:** 2 coin sets × 3 directions × σ* ∈ {0.5, 0.75, 1.0, 1.25, 1.5}% = **30 books**.
**Choice, on 2019–2022 only:** the highest EV in the *worse* of its two halves (2019–20, 2021–22). AA
showed that a choice based on one regime's drift does not carry over.

**Account simulation:** as in AA (limits checked on the minute path; targets at the daily close; idle
days; closing costs; 730 days).

**Gates:**
1. *The contract:* the average EV of the placebos at σ* = 1.0% is > 0 in 2019–22, 2023–24 and 2025–26.
2. *The goal:* the chosen book has EV > 0 (a) on real history 2023–26, and (b) in bootstrap on
   2023–24, on 2025–26 and after 2025-03-20.
3. *Prudence:* over 2023–26 it stays > 0 with costs doubled, with a trailing 10% floor, and with the
   daily limit measured from the day's high.

**The goal counts as met only if 2 and 3 both hold.** Reported whatever happens: the EV if only one
payout is ever received, the share of payouts that could be refused before EV reaches zero, the share
of resampled histories with EV > 0, the owner's t ≥ 3 test on the daily P&L, the median time, all
account sizes, and the same book on the firm's One-Step and Core programmes.

**Expectation stated beforehand:** placebos positive but well below the Gaussian +$2,238, because of
fat tails, funding and costs; the t ≥ 3 test fails, since no price edge is claimed.

### Addendum AB — result (2026-12-27), `q22 crypto-contract` → `results/crypto_contract_AB.{txt,json}`

**Registered result: gates 1, 2 and 3 all pass. It is the first book in this repository to do so.**

| Gate | Measured | |
|---|---|---|
| 1. Random directions at σ* = 1% | +$1,497 … +$2,157 in 2019–22, 2023–24 and 2025–26 | pass |
| 2a. Chosen book, real history 2023–26 | **+$271** (funded 26%) | pass, barely |
| 2b. Bootstrap 2023–24 / 2025–26 / after the paper | **+$3,483 / +$751 / +$1,876** | pass |
| 3. Costs doubled / trailing floor / daily limit from the high | +$1,496 / +$1,465 / +$2,057 (all three: +$982) | pass |

* Chosen on 2019–22: **T2, long/short trend, BTC + ETH, σ* = 0.75% a day.**
* The book: Sharpe 1.04 (t 2.09) in 2019–22, **0.25 (t 0.50) in 2023–26**. The owner's t ≥ 3 test fails,
  as expected beforehand.
* 2023–26 attempts: 35% funded, 27% receive at least one payout, a median of 332 days to the first.
* If only one payout is ever received: +$169.
* The EV is > 0 in 89% of resampled histories (2023–26).
* One-Step ($749): +$2,913. Core ($349): +$1,248.

**Checks made after the result (not registered):**
1. A separate Python program working from the raw files gives the same daily P&L (largest difference
   8 × 10⁻⁹), the same 20 stops, and the same EVs within sampling error.
2. **A book with no edge, measured properly** (a new random direction for every attempt) earns
   **+$907** per evaluation in 2023–26 (+$756 in 2019–22, +$944 in 2025–26). The registered placebo
   average is too high: each random book was resampled from its own lucky or unlucky history, and EV is
   convex in the Sharpe.
3. The same convexity flatters T2. **Bias-corrected EV: +$1,066** in 2023–26, +$342 after the paper.
4. T2 beats 100% of the 200 random books in 2019–22 (where it was chosen), but only **72% in 2023–26,
   51% in 2025–26** and 61% after the paper.
5. Timing luck: with the daily decision moved to each of the 24 hours, the 2023–26 EV is positive 24
   times out of 24 (+$1,203 … +$4,415, mean +$2,735). 00:00 UTC is a below-average hour.
6. The contract demands a closed trade every 30 days. T2 left 12 longer gaps in 8 years (longest 68
   days), so a small close-and-reopen is needed. Not modelled; it costs about 0.01% of the balance.

**The contract itself, now read in full** (HyroTrader Terms, updated 2026-12-14, and Demo Funded Trader
Agreement):
* Confirmed: static floor at 90%; daily limit 5% from the 00:00 UTC equity; balance reset after each
  payout; 5% cap per request; no minimum interval and no maximum number of requests; ≤ 2× notional and
  ≤ 25% margin when funded; own bots allowed; all trading is simulated.
* **Prohibited (§10.2(g)): "any strategy that in the Provider's reasonable and good-faith view does not
  reflect genuine trading skill and instead exploits the mechanics of the Challenge."** Rewards can then
  be forfeited (§10.3), and on mere suspicion the account can be made smaller (§10.6A, clause 7.11).

**My verdict: the goal is not claimed.** About +$907 of the +$1,066 is what a coin flip earns under this
contract, and that is precisely the income the firm may refuse. A strategy has to be worth paying
because its signal works. Books with random or arbitrary directions are withdrawn as candidates.

**5 whys.**
1. *Why not claim it?* Out of sample the trend book cannot be told apart from chance, so its payouts
   would rest on the contract's asymmetry.
2. *Why can it not be told apart?* Sharpe 0.25 over four years is t = 0.5.
3. *Why so low?* One rule on two coins that point the same way 77% of the time is about one bet at a time.
4. *Why only one bet?* I took the firm to be a crypto-only venue and tested only the market's direction.
   Its contract allows 800+ USDT perpetuals, among them gold, silver, oil, SPY, QQQ and IWM, and it
   allows hedging inside one account.
5. *Why does that matter?* The information ratio grows with skill × √(number of independent bets)
   (Grinold 1989). With a small skill per bet, breadth is the only documented lever left.

**Root cause:** one bet instead of a portfolio of independent, documented premia.
**Next (Addendum AC):** several of them in one account, and each has to beat *random portfolios*, not
only the fee.

## Addendum AC — four independent documented premia in one account (written 2026-12-27, before any perpetual price, hourly candle or ETF high/low was downloaded)

**Hypothesis.** Root cause of AB: one bet. Four documented premia with different drivers, at equal risk
in one account, give a signal that is *better than random portfolios*, and with it an EV that does not
rest on the contract's asymmetry.

| Sleeve | Rule (nothing chosen by me on these data) | Source |
|---|---|---|
| **S1 crypto trend** | book T2 of Addendum AB: BTC and ETH, sign of (long − short) of the 9 Donchian models | Zarattini, Pagani & Barbon 2025; AB |
| **S2 crypto momentum** | cross-section: return over the past 7 days *excluding the last day*; long the top 30%, short the bottom 30% | Luo 2025 (Edinburgh thesis, ch. 3): +1.09% a week before costs, t 3.26, 2020-01 → 2023-07; Liu, Tsyvinski & Wu 2022 (JF) for the 30/40/30 split |
| **S3 crypto carry** | cross-section: average funding of the past 7 days; long the lowest 30%, short the highest 30% | Luo 2025: lowest minus highest basis +2.66% a week before costs, t 9.54; Koijen et al. 2018 (JFE) "Carry"; Vine 2026 (practitioner): 7-day funding, terciles, weekly, net Sharpe 0.7 |
| **S4 trend on other markets** | the rule of S1 on metals (GLD, SLV), oil (USO, BNO) and US indices (SPY, QQQ, IWM), equal risk per group | Moskowitz, Ooi & Pedersen 2012 (JFE); the firm lists perpetuals on exactly these: gold, silver, WTI, Brent, SPY, QQQ, IWM |

**What was already seen.** S1's results for every year (AB). For S3, Vine's yearly Sharpes (2023 −0.57,
2024 0.45, 2025 1.17, early 2026 4.26, on 30 of today's coins). For S2, a remark that crypto momentum
was weak in 2025–26. For S4, Addendum I: a *different* trend rule on 23 ETFs, Sharpe 0.02–0.38 in
2017–26. Not seen: any result on perpetual prices, on a point-in-time universe, or of the four together.
Luo's sample ends in 2023-07.

**Data.** Binance's public archive of USDT perpetuals (935 contracts, delisted ones included): daily
candles, hourly candles and every funding payment. ETFs: Yahoo daily open/high/low/close and adjusted
close. T-bill: Federal Reserve H.15 series already used in Addendum Z.

**Universe of S2 and S3.** At each month end, the 50 perpetuals with the largest median daily dollar
volume over 30 days, provided that: listed ≥ 90 days; median volume ≥ $5M a day (below it the firm calls
a coin "low-cap" and limits it to 5%); the coin also trades on Binance spot; not a stablecoin, index,
gold token or wrapped coin (list of Addendum AA). If a contract disappears, it is closed at its last
price.

**Construction.**
* S2, S3: equal weights, half long and half short. One seventh of each book is renewed every day and held
  for 7 days (overlapping portfolios; Hoffstein, Faber & Braun 2020), so no weekday is chosen.
* S1, S4: position ∝ 1 / RiskMetrics volatility (λ = 0.94).
* Each sleeve is scaled to a daily volatility of σ*/√4, using the RiskMetrics volatility of its own past
  returns. **σ* = 0.75% of the balance a day, AB's choice, not re-chosen.** Sum of positions ≤ 1.9× (the
  contract allows 2×).
* Trades at the daily close (00:00 UTC; the ETFs at their own close), when a position is off by more
  than 20% of its target or changes side. Funding is paid by whoever holds the contract at that time.
* **Costs: 10 bp of every trade** (Luo also uses about 0.1%), 20 bp on a stop. S4 financing: longs pay
  the T-bill rate + 1% a year, shorts receive the T-bill rate − 1%.
* Daily stop as in AB: 3% of the balance below the day's high → everything closed until 00:00 UTC.
* Intraday path: hourly. The worst point of an hour is the lowest of: its close, all coins at their low,
  all coins at their high. S4's worst: every market at its worst price of the day at the same moment.

**Account.** HyroTrader Two-Step $100K, $579, rules as in the contract read under AB, simulated as in AB.

**Periods.** 2020-07-01 → 2022-12-31 (first check); **2023-01-01 → 2026-11-30 (the test)**, with its halves
2023–24 and 2025–26, and 2025-03-20 → end. December 2026 funding is not published yet.

**Random books (the control).** 1,000 books with the same construction, sizes, costs and turnover: random
ranks in S2 and S3, random directions in S1 and S4 changing as often as the real ones.

**Gates.**
1. *Skill:* over the test period the net Sharpe is higher than that of 95% of the random books, and it is
   positive in both halves.
2. *Goal:* EV per evaluation > 0 on real history 2023–26 and in bootstrap on 2023–24, 2025–26 and after
   2025-03-20.
3. *Prudence:* 2023–26 EV > 0 with costs doubled, with a trailing floor, and with the daily limit
   measured from the day's high.
4. *Not just the contract:* the bias-corrected EV of 2023–26 exceeds the EV of a no-edge book (a fresh
   random book for every attempt).

**The goal counts as met only if all four hold.** Also reported: each sleeve alone and year by year, their
correlations, the owner's t ≥ 3 test, leave-one-out, and the measured funding of the gold, silver, oil
and index perpetuals.

**Expectation stated beforehand:** S3 positive, S2 weak after costs, S4 around 0.3, total Sharpe 0.6–1.0;
gate 1 needs about 0.85, so it is more likely to fail than to pass.

### Addendum AC — implementation notes (2026-12-27, after the download, before any return, score or result was computed)

* **Correction:** the T-bill series is Yahoo's 13-week T-bill index (^IRX), the one Addendum Z uses, not
  the Federal Reserve's H.15 as written above.
* **Data:** 935 contracts, 717,637 daily candles; 257 contracts enter the universe (3,151,676 hourly
  candles); 380,847 contract-days of funding. The monthly files miss 247 contract-days (mostly
  26–28 February and 1–2 April 2022); all 247 were found in the archive's daily files. Hourly and daily
  extremes agree on every contract-day but one (INJ, 2023-08-16, 1.3%).
* **Tickers used twice** (PUMP 2025-07-10, LIT 2025-12-23) and redenominations (BNX 2023-02-22) count as a
  new listing: the 90 days start again. Rule: more than 4 days without trades, or 2–4 days and a price
  ratio outside 1/3…3 (Addendum AA's rule).
* **Stop fill:** the worse of the hour's close and the stop level. The ETF sleeve's hour is unknown, so a
  stopped account keeps its loss of that day and never a gain.
* **Unknown funding:** a long pays 0.03% a day, a short receives nothing.
* **Random ranks:** each coin gets the score of a random partner from the same month's universe and keeps
  it while both are members, so ranks move as slowly as the real ones.

### Addendum AC — result (2026-12-27), `q22 crypto-premia` → `results/crypto_premia_AC.{txt,json}`

**Goal not met: gates 1 and 2 fail, 3 and 4 pass.** Run once.

| Net Sharpe (t) | 2020-07 → 2022 | 2023–26 | 2023–24 | 2025–26 |
|---|---|---|---|---|
| S1 crypto trend | +1.54 (2.4) | +0.17 (0.3) | +0.81 | −0.48 |
| S2 crypto momentum | +0.51 (0.8) | −0.20 (−0.4) | −0.13 | −0.28 |
| **S3 crypto carry** | **+1.48 (2.4)** | **+0.75 (1.5)** | **+0.93** | **+0.57** |
| S4 metals, oil, indices | −0.11 (−0.2) | +0.07 (0.1) | −0.72 | +0.88 |
| **The book** | **+1.52 (2.4)** | **+0.17 (0.3)** | **+0.44** | **−0.10** |

* **Gate 1, skill: FAIL.** The book beats 99.9% of 1,000 random books in 2023–26, but 2025–26 is negative.
  *Caveat on the control:* the random books paid 13.2% of the balance a year in costs against 9.2% for the
  book, so about 0.25 of their Sharpe gap is turnover, not information.
* **Gate 2, goal: FAIL.** EV per $579 evaluation: real history 2023–26 **−$215** (30% funded, 9% paid);
  bootstrap +$3,142 (2023–24), +$974 (2025–26), +$1,328 (after 2025-03-20).
* **Gate 3, prudence: PASS.** Costs doubled +$203, trailing floor +$854, daily limit from the high +$1,913
  (all three together −$101).
* **Gate 4, not just the contract: PASS.** Bias-corrected EV +$1,041 against −$467 for no-edge books.
* The four sleeves are uncorrelated as hoped (−0.06 … +0.12). Largest sum of positions 1.98×, 23 stop days.
* No sleeve reaches the owner's t ≥ 3 in both periods.
* **Funding really paid by longs** on the firm's other markets: gold +12.0% a year (355 days), silver +18.6%,
  WTI −25.2%, Brent −26.5%, SPY −2.6%, QQQ +2.3%, IWM +0.2%. The model (T-bill + 1%) was too kind to gold
  and silver longs and too harsh to oil longs.

**Independent check.** A Python version written from the registration text (`check_ac.py`, not in the
repository) gives the same daily results to 4·10⁻⁸, the same 23 stops, and EVs within the bootstrap error.

**Post hoc: where carry's money comes from** (raw book, 50% long and 50% short, % a year):

| | 2020 | 2021 | 2022 | 2023 | 2024 | 2025 | 2026 | 2023–26 |
|---|---|---|---|---|---|---|---|---|
| Funding received | +17.6 | +15.7 | +12.3 | +10.3 | +5.8 | +10.4 | +18.7 | **+11.1** |
| Price result | +45.5 | +59.7 | −13.7 | +2.4 | +11.1 | −2.2 | +3.3 | +3.7 (t 0.55) |
| Costs | −4.4 | −4.5 | −3.9 | −4.1 | −4.8 | −4.6 | −4.3 | −4.5 |

**5 whys.**
1. *Why was the goal missed?* The book's Sharpe since 2023 is 0.17 and its real history loses money.
2. *Why so low with four uncorrelated premia?* Three of the four earned nothing after costs. Averaging one
   working sleeve with three empty ones halves it: without S2 and S4 there is little left to diversify.
3. *Why did three earn nothing?* Before costs they still had a Sharpe of 0.32–0.38 in 2023–26; costs took 0.15
   to 0.5 of it.
4. *Why does carry survive its costs?* Because it is **paid in cash**. Its funding income was positive in all
   seven years. Its price result since 2023 is noise.
5. *Root cause:* I diversified across **predictions**, and what lasts is a **payment**. The three other
   sleeves need prices to keep moving as they did before publication. Leveraged longs keep paying funding
   whether or not a paper about it exists.

**What limits carry itself:** 15 coins against 15 give 13% of price noise a year around an income of
11.1 − 4.5 = 6.6%. Its good Sharpe on these 50 coins has now been seen, so it proves nothing further here.

**Correction (2026-12-27, found while running Addendum AS).** On a stopped day the engine took the 3% of the stop *and* the ETFs' whole loss of that day: the same loss twice.
With the loss counted once (`results/crypto_premia_AC_corrected.txt`): 2023–26 Sharpe +0.33 instead of +0.17 (t 0.66), 2025–26 +0.11 instead of −0.10, EV on real history +$77 instead of −$215, bootstrap +$2,628. **The four gates then pass, by a hair.**
A t of 0.66 proves nothing, and the lesson below stands: without carry the book's Sharpe is −0.32. Books without ETFs (AD to AR) are unchanged to the last digit. AC stays closed: its coins were not yet held to the contract's whole low-cap clause, which AD to AJ do with carry alone, at four times this Sharpe.

**Contract read again for the next step.** (a) The low-cap rule (S2.A5) is tighter than modelled in AA–AC:
**5% of the balance in total**, not per coin, for all coins with a market cap below $100M, or $0.5–5M of daily
volume, or in the Innovation Zone. AC applied only the volume part. (b) No limit on the number of positions.
(c) Strategies that rely on an "absence of funding cost" are banned and the platform shows live funding
rates, so funding seems to apply, but **no page found says that a demo account is credited with it**. This
must be confirmed by the firm in writing before any carry book is worth a fee.

**Next (Addendum AD):** only the paid premium, on every coin the contract really allows, judged first on
coins no test has touched.

## Addendum AD — only the premium that is paid, on every coin the contract allows (written 2026-12-27, before any market cap, or any hour or funding rate of the new coins, was downloaded, and before any return outside AC's universe was computed)

**Hypothesis.** Root cause of AC: funding is a payment and lasts; predictions do not. Carry's income should
therefore appear on coins that no test has touched, and spreading the book over more coins should cut its
price noise.

**The rule is sleeve S3 of AC, unchanged:** average funding of the past 7 days; long the lowest 30%, short the
highest 30%; equal weights, half long and half short; one seventh renewed every day; daily close.
σ* = 0.75% a day, sum of positions ≤ 1.9×, 3% stop below the day's high, 10 bp a trade, 20 bp on a stop.
Nothing is chosen on these data.

**Coins allowed by the contract (S2.A5).** At each month end: listed ≥ 90 days; 30-day median volume ≥ $5M;
**market cap ≥ $100M**; the coin also trades on Binance spot; not in AA's exclusion list. A coin that falls
below $100M or $5M is closed that day. Market cap: Coin Metrics' community API (estimated market cap, daily,
as of each date). A value counts only if the same source's price is within 10% of Binance's close that day;
gaps up to 7 days keep the last value; a coin without a value is not allowed.

**Two universes.**
* **NEW:** allowed coins that were *not* in AC's universe that month. This is the test of the hypothesis.
* **ALL:** every allowed coin. This is the book for the account.

**Periods.** 2020-07-01 → 2022-12-31 (first check; NEW starts when it has 10 coins); 2023-01-01 → 2026-11-30
(the test), its halves 2023–24 and 2025–26, and 2023-08-01 → end (after the sample of Luo's thesis).

**Random books:** 1,000 per universe, random partner's rank as in AC. Because AC's control traded more than the
book, they are compared **both after and before trading costs**.

**Gates.**
1. *Skill, on NEW:* in 2023–26 the Sharpe beats 95% of the random books after costs and before costs, and the
   net Sharpe is positive in both halves.
2. *Goal, on ALL:* EV per evaluation (HyroTrader Two-Step $100K, $579) > 0 on real history 2023–26 and in
   bootstrap on 2023–24, 2025–26 and after 2023-08-01.
3. *Prudence, on ALL:* EV 2023–26 > 0 with costs doubled, with a trailing floor, with the daily limit measured
   from the day's high.
4. *Not just the contract, on ALL:* bias-corrected EV > EV of no-edge books.

**The goal counts as met on history only if all four hold.** Reported besides: t against the owner's 3.0, year
by year, funding and price parts, the number of coins, and the EV **if the firm credits only half of the
funding, or none** (the contract does not say).

**Observation only (less than a year of data, so no gate): "one account, the same gold twice".** The firm
allows hedging inside one account, so the one arbitrage it permits is between two contracts on the same
asset. Gold has three on Binance: XAU, PAXG and XAUT perpetuals. Every day at 00:00 UTC: long the contract with
the lowest average funding of the past 7 days, short the one with the highest, 0.95× each, 10 bp a trade.
Already seen: XAU longs paid 12% a year.

**Expectation stated beforehand:** NEW earns its funding but pays part of it back in price; net Sharpe about
0.5; gate 1 more likely to pass than to fail; ALL around 0.8, EV positive on history.

### Addendum AD — implementation notes (2026-12-27, after the downloads, before any AD score, return or result was computed)

* **Market caps:** 415 of 483 coins with a perpetual and a spot pair have a verified value (578,923
  coin-days; 2,755 were rejected by the price check).
* **Survivorship danger:** the 68 coins without a value are often dead or renamed ones (LUNC, BNX, COCOS,
  VIDT …), and leaving them out could flatter carry. The whole test is therefore repeated with market caps
  ignored (volume rule only, 200 random books). It is a check, not a gate.
* **Coins:** 88 to 167 contracts allowed a day from 2021 on (83 in 2026), 38 to 118 of them new. NEW starts
  30 days after it first has 10 coins, because its size needs 30 days of its own returns.
* **Hours:** 7,833 contract-months; the monthly files miss 133 contract-days, all found in the daily files.
* **Funding credit:** what the book owes is always paid in full; only what it is due is multiplied by 1, ½ or 0.
* The refactoring left AC's output identical, byte for byte.

### Addendum AD — first result VOID, and correction 1 (2026-12-27, written before the corrected data were fetched or used)

**First run (kept in `results/carry_book_AD_first.*`): all four gates passed, and I do not accept it.** NEW:
net Sharpe +1.49 in 2023–26 (t 2.95); ALL: +1.85 (t 3.67), bias-corrected EV +$18,607. The registered
survivorship check broke it: with market caps ignored, ALL falls from +1.85 to +0.95, and 2025–26 from +2.60
to +0.84.

**Why.** Two different things were mixed in "no verified market cap":

| Coins that may be held (volume ≥ $5M) | ALL, net Sharpe 2023–26 | 2025–26 | NEW, 2023–26 |
|---|---|---|---|
| Known cap ≥ $100M (as registered) | +1.85 | +2.60 | +1.49 |
| Known cap ≥ $100M **or unknown** | **+1.18** | +1.60 | +0.97 |
| Everything | +0.95 | +0.84 | +0.69 |

The step from the third line to the second is the contract's own rule, applied with what was known that day:
legitimate. **The step from the second to the first is not:** whether Coin Metrics covers a coin today depends
on what became of it. About two thirds of the improvement was a look into the future.

**Correction 1.** The missing values are fetched from a second public source, CoinCodex (price, volume and
market cap of listed and dead coins), with the same price check (within 10% of Binance's close). Then the same
four gates are evaluated, unchanged. **This result replaces the first one whichever way it goes.** Coin-days
still unknown stay forbidden as registered, and the opposite bound (allowed) is reported next to it; if the
two bounds disagree on a gate, the gate counts as failed.

**Fragility tests, named now:**
(a) *one day late:* every trade is made a full day after its signal;
(b) *without the best coins:* the ten coins that earned the most in 2023–26 are removed and the book is rebuilt;
(c) *squeezes:* the worst day of the book, and the worst single coin, measured against the 5% daily limit.

### Addendum AD — correction 1, coverage (written after the download, before any result on the filled data)

* The void run missed a market cap on 31,388 coin-days of 90 coins (contracts traded enough and on spot).
  CoinCodex filled 24,674 of them and CoinPaprika (free for the last 365 days) most of the rest.
  **5,184 coin-days of 39 coins are still unknown** (TON 685, LINA 681, PHB 544, RONIN 309 …).
* Every asset with the coin's ticker was tried, and the price check (10%) picked the right one.
* Both bounds are run in full: unknown = forbidden (base), unknown = allowed. A gate must hold under both.

### Addendum AD — corrected result (2026-12-27), `q22 carry-book` → `results/carry_book_AD.{txt,json}`

**All four gates pass, under both bounds.** It replaces the void run. The owner's own statistical gate (t ≥ 3.0
in *both* periods) is **not** met.

| Net of costs | 2020-07–2022 | 2023–2026 | 2023–24 | 2025–26 |
|---|---|---|---|---|
| NEW, unknown caps forbidden: Sharpe (t) | +0.69 (0.9) | **+1.38 (2.7)** | +1.02 (1.5) | +1.74 (2.4) |
| NEW, unknown caps allowed | +0.75 (1.0) | +1.38 (2.7) | +1.03 | +1.74 |
| ALL, unknown caps forbidden | +1.28 (2.0) | **+1.69 (3.3)** | +1.01 (1.4) | +2.38 (3.3) |
| ALL, unknown caps allowed | +1.33 (2.1) | +1.62 (3.2) | +0.95 (1.3) | +2.29 (3.2) |

* **Gate 1, skill on coins no test had used:** NEW beats 100% of 1,000 random books in 2023–26, after and before
  costs, and 97.5% / 99.8% of them in the two halves. Its correlation with AC's 50 coins is +0.09.
* **Year by year, ALL, net:** 2020 +35.7% (half year, annualised), 2021 +34.4%, **2022 −3.1%, 2023 +3.8%**,
  2024 +24.4%, 2025 +41.4%, 2026 +26.0%. Two weak years in a row.
* **Gate 2, the account** (ALL, one evaluation at $579): real history +$22,501; bootstrap 2023–24 +$7,169, 2025–26
  +$32,691, after 2023-08 +$22,764. Bootstrap 2023–26: funded 82%, paid 77%; median 183 days to funded, 224 to
  the first payout.
* **Gate 3, prudence:** costs doubled +$7,625; trailing floor +$12,771; daily limit from the high +$16,387; all
  three +$5,438; a single payout ever +$1,668.
* **Gate 4:** bias-corrected EV +$16,935 against +$934 for books with no edge.
* **Where it comes from, 2023–26:** funding +17.4% a year, price about +14.7%, costs −8.2%.
* **If the firm does not credit funding, the edge is gone:** 50% credited +$6,228; **0% credited +$1,209, about
  what a book with no edge gets.**

**Fragility:** one day late +1.47 (NEW +1.30); without its ten best coins +0.86 and EV +$6,482; worst open loss of
a day −3.17% of the balance against a limit of 5%; worst single coin −2.32% (WAVES, +57% in a day). Market caps
ignored: +0.95, EV +$5,491.

**Checks.** A separate Python program finds the same daily results to 5·10⁻⁸, both bounds, same stop days. 150
random contract-months of the original files (4,403 days of funding, 4,548 daily candles, 86,256 hours) match the
data without a difference. On 202 coin-days that have both sources, CoinCodex and Coin Metrics agree (median ratio
1.00) and put 3% of them on different sides of $100M.

**Against my expectation:** I had written "NEW about 0.5, ALL around 0.8". Both are twice that. A result better
than expected deserves more suspicion, not less.

**The contract's trading days (S1.A4):** a day counts only if a trade worth ≥ 5% of the balance is closed after a
move of ≥ 1%. The book's positions are about 1.7% each, so **it never makes one by itself**: four separate trades
of 5% are needed in each phase. The simulator already charges their costs; their own result (about ±0.1% of the
balance each) is left out.

**5 whys — why is this not yet a reason to pay the fee?**
1. *Why not?* The test uses Binance's contracts; the account trades on Bybit.
2. *Why does it matter?* Most of the gain is funding, and each exchange sets its own.
3. *Why is Bybit's funding not in the test?* Its API refuses this location, and I stopped there.
4. *Why stop there?* I had taken the API for the only source.
5. *Root cause:* **a source I had not looked for.** Bybit openly publishes an archive of the days on which each
   contract traded, dead ones included, and Tardis.dev serves the first day of every month free of charge.
→ Addendum AE.

## Addendum AE — the same book on Bybit, where the account trades (written 2026-12-27, before any Bybit funding rate, price or contract calendar was read; only the names of the folders and the sizes of 14 files had been seen)

**Question.** Does book ALL of Addendum AD earn on Bybit what it earns on Binance?

**Data.**
* *Calendar:* https://public.bybit.com/trading/, one file per contract and day. It says which contracts existed on
  which day. Names are matched to Binance's (1000X, X1000, renamed tickers) and accepted only if the price agrees
  within 3% on the sample days.
* *Sample:* Tardis.dev's free files (`derivative_ticker`), the first day of each month from 2023-01 to 2026-11:
  47 days fixed by the calendar, not by me. For every position ALL held that day: Bybit's funding between
  00:00 and 24:00 UTC (the last rate shown before each payment) and the price at both ends.

**Part 1, coverage:** share of ALL's positions, by weight, with a Bybit contract trading that day, 2023–26.

**Part 2, income:** on the 47 days and the positions that exist on both, R = funding earned at Bybit's rates /
funding earned at Binance's, for the same positions. Its 5% lower bound comes from resampling the 47 days 10,000
times. Also: the difference in the book's price result between the two exchanges.

**Part 3, the account again:** AD's rule, only on coins with a Bybit contract that traded on each of the last
seven days and the next one (delistings are announced). The signal is still Binance's funding, which anyone can
read. Funding received is multiplied by min(1, lower bound of R); funding owed is paid in full.

**Gates.**
1. Coverage ≥ 90%.
2. Lower bound of R ≥ 0.75.
3. The price result on Bybit is not significantly worse (t of the daily difference > −2).
4. The four gates of AD hold again in part 3, under both market-cap bounds.

**If all hold,** the goal is met on history on the exchange the account really uses. One thing then remains that no
data can settle: whether the firm credits funding to a demo account.

**Expectation stated beforehand:** coverage 85–95%, so gate 1 is uncertain; R between 0.8 and 1.0, because traders
who arbitrage funding keep the exchanges close; no difference in price.

### Addendum AE — amendment 1 (2026-12-27, written after seeing file names and sizes only; no Bybit price, volume or funding rate had been read)

**Tardis is dropped.** It answered that the account had "reached its data transfer limit", to be retried after 20
days. Its files were not downloaded.

**Better source found:** `rogerdehe/klines-bybit` on Hugging Face (MIT licence): full history of Bybit's USDT
perpetuals, delisted ones included, daily and hourly candles of 700 contracts and funding rates of 707. **The
test therefore uses every day instead of 47.** It is one person's upload, so it is checked against sources
that do not depend on it:
* *prices:* random contract-days rebuilt from the trades in Bybit's own archive;
* *funding:* random contract-hours of an independent recording of Bybit's live ticker (`pjpjq/bybit-oi-ws-data*`).

**The danger is the same as in AD:** the upload has 700 contracts, Bybit's archive names 1,185. What is missing may be
what died. Bybit's own calendar says which contract traded on which day, so nothing can vanish silently. Where
the contract traded and the upload has no data, two bounds are run: (i) Binance's price and funding stand in,
(ii) the coin is forbidden. **A gate must hold under both, and under both market-cap bounds: four runs.**

**Book on Bybit:** AD's rule and σ*, on coins that AD allows **and** that have a Bybit contract which traded on each
of the last seven days and the next one (Bybit's calendar) **and** a 30-day median volume ≥ $5M on Bybit too
(the contract does not say whose volume counts, so the stricter reading is used). Result of each position:
**Bybit's daily close, Bybit's hourly prices, Bybit's funding rates.** Costs unchanged. The signal remains
Binance's funding of the past 7 days. NEW and ALL as in AD.

**Changes to the parts:** part 2 (R) uses all days of 2023–26 on AD's positions that exist on both exchanges, its
lower bound from 10,000 block resamples (mean block 20 days). Part 3 uses Bybit's own rates, so no factor R is
applied. The four gates keep their wording.

**Reported, no gate:** the same book with Bybit's own funding as the signal.

### Addendum AE — implementation notes (2026-12-27, after the download, before any AE return, ratio or result was computed)

* **The upload is not free of survivorship.** The book used 366 contracts since 2020; 364 names exist on Bybit, and
  **87 of them are not in the upload**, mostly dead ones (LUNA, FTT, SRM, EOS, MATIC, BNX, TON …), although its card
  says "incl. delisted". Bybit's calendar kept them visible: 116,574 of 432,471 contract-days have no price or no
  funding rate in the upload. They are the "holes" of the two registered bounds.
* **Its funding rates stop between 14 and 16 July 2026** (its prices do not). **Deviation:** the bound that forbids
  the holes is evaluated to 2026-07-14, since after that every coin would be forbidden. In the other bound, the
  last 4½ months use Bybit's prices with Binance's funding.
* **Names:** nine contracts are called differently on Bybit. 2,605 contract-days were refused by the price check;
  97,067 were accepted by name alone, because the upload has no price to compare.
* **Upload against Bybit's own trades:** 140 random contract-days, the same close every time (largest gap 0.0 bp);
  volume ratio 1.00 (5%–95%: 0.96–1.03).
* **Upload against the independent recording:** only 19 random payments could be matched (12 contracts, March to June
  2026; the recording is sparse, and its July part is private). Median gap 0.02 bp, largest 0.09 bp,
  correlation 0.9992.
* The volume rule on Bybit needs 15 known days out of 30. Without them, the coin must have traded on Bybit on all 30 days,
  and Binance's volume decides.

### Addendum AE — result (2026-12-27), `q22 carry-book --bybit` → `results/carry_bybit_AE.{txt,json}`

**Three gates of four pass; gate 4 fails, so by the registered rule the goal is not established on Bybit.**

1. **Coverage: PASS.** 98.6% of the book's positions in 2023–26 had a Bybit contract that day.
2. **Funding: PASS.** On the same positions Bybit paid **84%** of what Binance paid (R = 0.838, 90% range 0.797–0.871):
   +13.2% a year against +15.8%.
3. **Price: PASS.** Difference −0.11% a year (t −0.6).
4. **AD's four gates in all four runs: FAIL.** In the two runs where the upload's holes are forbidden, NEW's Sharpe
   in 2023–24 is −0.01 where it had to be above 0.

| Unknown caps / holes in the upload | ALL 2023–26 (halves) | NEW 2023–26 (halves) | EV, bias-corrected (no edge) | Skill, goal, prudence, not just the contract |
|---|---|---|---|---|
| forbidden / Binance stands in | **+0.97** (+0.31, +1.69) | +1.08 (+0.10, +2.05) | +$7,305 (+$267) | PASS PASS PASS PASS |
| forbidden / forbidden | +1.31 (+0.91, +1.85) | +1.00 (**−0.01**, +2.00) | +$10,242 (+$861) | **FAIL** PASS PASS PASS |
| allowed / Binance stands in | +1.02 (+0.24, +1.86) | +1.22 (+0.24, +2.18) | +$8,233 (+$286) | PASS PASS PASS PASS |
| allowed / forbidden | +1.34 (+0.93, +1.90) | +0.98 (**−0.01**, +1.94) | +$10,543 (+$813) | **FAIL** PASS PASS PASS |

**First run in detail (ALL):** t 1.9 in 2023–26. Year by year, net: 2021 +32.7% (half year, annualised),
**2022 −25.7%**, 2023 +1.7%, 2024 +7.4%, 2025 +9.8%, 2026 +40.2%. Largest drawdown 39.7%. Account: real history
+$3,005 (35% of evaluations funded); bootstrap 2023–26 +$7,671 (58% funded, 51% paid at least once), 2023–24
+$2,906, 2025–26 +$18,163; costs doubled +$3,154; costs, trailing floor and daily limit from the high together
+$2,157; one payout only +$874. **Funding credited at 50%: +$3,390; at 0%: +$1,314.**
Reported without a gate: one day late +0.97 (NEW +1.07); ranked on Bybit's own funding +0.75 (NEW +1.20).

**Checks.** The Bybit side was rebuilt from the raw files by a separate Python program: 432,471 contract-days,
no difference. The books agree to 6·10⁻⁸ in all runs, except 20 days of October 2022 in the third run: REEF stood
exactly on the 20% re-trading line on 2022-10-10 and rounding decided. No gate is touched.

**5 whys**
1. *Why does it fail, and why +0.97 where AD had +1.69?* One change at a time (diagnosis, ALL, first run):

| Step | 2023–26 | 2022 | Positions |
|---|---|---|---|
| AD on Binance | +1.69 | −0.19 | 107 |
| only coins listed on Bybit | +1.64 | +0.19 | 106 |
| with Bybit's prices | +1.63 | +0.16 | 106 |
| with Bybit's funding | +1.48 | +0.14 | 106 |
| **30-day volume ≥ $5M on Bybit** | **+0.97** | **−1.67** | **65** |

2. *Why that volume rule?* It is the firm's: its page "Bybit Demo Compliance Rules" says "verify the asset's 24h
   trading volume **on Bybit**. If it is below $5M or listed in the Innovation Zone, treat it as low-cap"
   (https://www.hyrotrader.com/faq/bybit-platform/bybit-demo-compliance-rules-/, read after the run). **The stricter
   reading was the right one, so AD's +1.69 is not available under this contract.**
3. *Why do fewer coins hurt so much?* The funding part is positive every year (+4.8% to +11.9% of the raw book); the
   price part is noise (+47.9, −27.3, −1.3, +13.6, +4.9, +24.2%), and it grows as coins disappear.
4. *Why so much noise from single coins?* LUNA alone cost 12.4% in 2022: its funding became very negative **while it
   collapsed**, so the rule kept buying it, with the same weight as a calm coin.
5. *Root cause:* **the book is weighted by number of coins, not by risk.** The most violent coin gets the most risk,
   and most of it exactly when it is falling apart.
→ Addendum AF.

**Also learned from the firm's pages.** Its own platform "simulates: order book depth, market impact of large orders,
commission fees" (https://www.hyrotrader.com/faq/hyro-platform/slippage-and-pnl-explained/): **funding is not in the
list.** It offers a free 7-day trial "on similar rules", on which the credit of funding can be seen before paying.

## Addendum AF — the same book, weighted by risk (written 2026-12-27, before any return of the re-weighted book was computed)

**One change, from the root cause of AE.** Inside each half of the book, a coin's weight is proportional to
**1 / its volatility** instead of being equal. The volatility is the one already used everywhere here: RiskMetrics,
λ = 0.94, on daily closes of the exchange traded, taken on the day the position is chosen and kept for its seven days.
Each half still adds up to 50%. No other number changes, and none is tuned.

**Why this is not an invention for the occasion:** scaling positions by inverse volatility is standard in the carry and
trend literature (Moskowitz, Ooi & Pedersen 2012, *Time series momentum*; Baz et al. 2015, *Dissecting investment
strategies in the cross section and time series*; Koijen, Moskowitz, Pedersen & Vrugt 2018, *Carry*, equalise risk
across asset classes).

**What makes it weaker evidence than AD:** the idea comes from a loss I have seen (LUNA, 2022), on data already used
with equal weights. 2023–26 contains no LUNA, so an improvement there is a fair sign, not a proof.

**Runs:** the same four as AE, on Bybit's data and under the firm's volume rule; and AD's two bounds on Binance.

**Gates.**
1. AD's four gates in all four runs on Bybit (skill on NEW in both halves, goal, prudence, not just the contract).
2. The change helps in general: net Sharpe of ALL in 2023–26 above the equal-weight book in all six runs.
3. The owner's own bar on the first run: t ≥ 3.0 in 2023–26. **Reported as a gate because this is at least the
   fifteenth crypto test:** the best of fifteen books without any edge would reach t ≈ 1.7 on average and pass 2.7
   one time in twenty.

**If 1 and 2 hold but 3 fails:** positive expected value, not proven. **If 1 fails:** the goal is not met.

**Expectation stated beforehand:** Sharpe on Bybit +1.1 to +1.3; gate 2 likely, gate 1 even odds, gate 3 unlikely.

### Addendum AF — implementation notes (written before the run)

* `q22 carry-book --by-risk [--bybit]`. The only change is `premia::long_short_by`: inside each half, weight ∝ 1/σ of
  the coin on the day the position is chosen. The selection (highest and lowest 30% of funding), the 7 daily tranches,
  the 0.75% daily risk target, the 1.9× cap, the 3% daily stop and the costs are the same code as AD and AE.
* σ: RiskMetrics, λ = 0.94, started on the first 30 returns after a listing. A missing daily price is skipped and does
  not erase σ. A coin whose σ is unknown gets the average weight of its side.
* The random books used for "skill" and "no edge" go through the same function, so they are weighted by risk too:
  only the signal differs between them and the book tested.

### Addendum AF — result (2026-12-27), `q22 carry-book --bybit --by-risk` and `--by-risk` → `results/carry_risk_AF*.{txt,json}`

**Gates 1 and 2 pass, gate 3 fails (t = 2.73, 3.0 needed). By the registered rule: positive expected value, not proven.**

| Run | ALL 2023–26, equal weights → by risk (t) | NEW 2023–26 (halves) | EV, bias-corrected (no edge) | AD's four gates |
|---|---|---|---|---|
| Bybit 1: unknown caps forbidden, holes filled | +0.97 → **+1.38 (2.73)** | +1.21 (+0.19, +2.26) | +$11,284 (+$618) | PASS ×4 |
| Bybit 2: forbidden, holes forbidden | +1.31 → +1.51 (2.84) | +1.21 (**+0.03**, +2.35) | +$12,178 (+$1,729) | PASS ×4 |
| Bybit 3: allowed, holes filled | +1.02 → +1.44 (2.84) | +1.21 (+0.13, +2.31) | +$12,120 (+$641) | PASS ×4 |
| Bybit 4: allowed, holes forbidden | +1.34 → +1.53 (2.87) | +1.18 (**+0.06**, +2.29) | +$12,459 (+$1,743) | PASS ×4 |
| Binance, unknown caps forbidden | +1.69 → +2.30 (4.55) | +1.80 (+0.99, +2.61) | +$25,425 (+$1,169) | PASS ×4 |
| Binance, unknown caps allowed | +1.62 → +2.36 (4.67) | +1.86 | +$26,331 (+$998) | PASS ×4 |

**Gate 1 passes by a hair:** it asks NEW to be above zero in both halves, and 2023–24 gives +0.03 to +0.19. That is not
evidence of skill in 2023–24; it is only not a loss.

**First run in detail (ALL):** net by year 2021 (half) +31.1%, 2022 −16.8%, 2023 −8.8%, 2024 +13.3%, 2025 +26.3%, 2026
+53.6%. Largest drawdown 42.1%. Account: real history +$16,626 (39% funded and paid); bootstrap 2023–26 +$11,884 (69%
funded, 61% paid), 90% range +$2,912 … +$25,328; **2023–24 +$2,332, 2023 alone −$90**, 2025–26 +$38,435. Costs doubled
+$5,401; costs, trailing floor and daily limit from the high together +$3,867; one payout only +$1,266; funding credited
at 50% +$6,495, at 0% +$3,147. One day late: Sharpe +1.44.

**Checks.** A separate Python program, written from the registration, gives the same daily results to 7·10⁻⁸ in the
three runs recomputed (Bybit 1 and 4, Binance), with the same stop days.

**5 whys**
1. *Why t 2.7 and not 3?* Because 2023–24 earned +2.3% a year; nearly everything comes from 2025–26 (+39.3%).
2. *Why that difference?* Where the money comes from, % of the balance a year, first run, ALL:

| | 2021-07–22 | 2023–24 | 2025–26 | 2023–26 |
|---|---|---|---|---|
| funding received | +11.2 | +7.4 | +11.2 | **+9.3** |
| costs | −7.4 | −8.8 | −7.5 | **−8.2** |
| **what is left of the payment** | +3.8 | **−1.4** | +3.7 | **+1.1** |
| price moves | −4.5 | +3.7 | +35.6 | +19.3 |

   **This corrects AC, AD and AE.** I wrote that funding "is a payment and lasts". True (t = 36 for the payment itself),
   but almost none of it reached the account: the profit came from the price moves, the part that does not last.
3. *Why do costs take 88% of the payment?* The book trades 20% of the balance every day. Funding is worth 6.5% a year
   per unit of exposure, so one round trip (0.20%) is repaid after 11 days, and a position is held about 15.
4. *Why held so briefly?* 12% of the coins chosen leave the outer 30% the next day, and are then sold.
5. *Root cause:* **the same line is used to enter and to leave.** Of those coins only 2% a day have really changed side
   (crossed the median). The others still pay, and are sold anyway.
→ Addendum AG.

## Addendum AG — enter in the outer 30%, leave at the median (written 2026-12-27, before any return of this book was computed)

**One change to AF.** Each day's selection keeps a memory: a coin is bought when its funding is in the lowest 30% (sold
short in the highest 30%), as before, and it stays selected **until it crosses the median**, instead of leaving as soon
as it is out of the 30%. Everything else is AF's code: weights 1/σ inside a side, each side 50%, seven daily tranches,
0.75% daily risk, 1.9× cap, 3% stop, costs 0.10% per trade.

**Source and parameter.** Novy-Marx & Velikov (2016), *A Taxonomy of Anomalies and Their Trading Costs*, Review of
Financial Studies 29(1), section 5.1, read on the author's page
(https://mysimon.rochester.edu/novy-marx/research/ToAatTC.pdf): the "buy/hold spread" is generally superior to the two
other cost techniques they test; over 23 anomalies it cuts turnover by 41% and costs by 42%. They use a 10%/20% rule for
mid-turnover strategies and **a hold range of 50% for high-turnover ones**. This book is a high-turnover one, so the hold
range is 50%. **It is their number, and the only value that will be tried.**

**What had been seen when this was written:** the turnover, the two percentages of leaving coins (12% and 2%) and
everything in AF. No return, funding or cost of the new book.

**Runs:** the four on Bybit and the two on Binance.

**Gates.**
1. **What is left of the payment** (funding received minus costs, price moves excluded): above zero in 2023–24 and in
   2025–26, and t ≥ 3 over 2023–26, in all four runs on Bybit. *This is the gate that matters: it tests the part that lasts.*
2. AD's four gates in all four runs on Bybit.
3. Net Sharpe of ALL in 2023–26 above AF's in all six runs.
4. The owner's bar on the first run: net t ≥ 3.0 in 2023–26. This is at least the sixteenth crypto test; without any
   edge, sixteen independent tries would reach 3.0 about one time in fifty.

**If 1, 2 and 4 hold:** the goal's first strategy is established on past data, subject to the firm crediting funding.
**If 4 fails:** still "positive, not proven". **If 1 fails:** the payment does not survive costs in this account, and what
is left is a bet on price moves.

**Expectation stated beforehand:** costs from 8% to 3.5–5% a year; what is left of the payment +2% to +5%; net Sharpe on
the first run +1.4 to +1.7; gate 1 likely, gate 4 even odds.

### Addendum AG — implementation notes (written before the run)

* `q22 carry-book --by-risk --until-median [--bybit]` → `results/carry_patient_AG*.{txt,json}`. One code path for AD to
  AG: `premia::long_short` takes the share at which a coin leaves (0.30 = at once, 0.50 = at the median).
* The memory is the previous day's selection, before the seven tranches. A coin that is no longer allowed, no longer in
  the month's list, or without a score that day leaves at once, as before, and has to come back through the 30%.
* The median: ⌊n/2⌋ coins on each side; if n is odd, the coin in the middle belongs to neither side.
* "Left of the payment", per day = funding received − all costs (stops included), as booked by the simulator. "Price
  moves" = the rest of the net result. Every report of this family now prints both.
* The random books have the same memory: they go through the same function.
* Gate 3 compares with AF's book recomputed inside the same run, not with a file.

### Addendum AG — result (2026-12-27), `q22 carry-book --by-risk --until-median [--bybit]` → `results/carry_patient_AG*.{txt,json}`

**Gates 1, 3 and 4 fail, gate 2 passes. By the registered rule: the payment does not survive the costs in this account, and
what is left is a bet on price moves.** My forecast (costs from 8% to 3.5–5%) was wrong.

| Run | Left of the payment 2023–26 (t); 2023–24, 2025–26 | Net Sharpe 2023–26 (t), AF → AG | EV, bias-corrected (no edge) |
|---|---|---|---|
| Bybit 1 | +1.5% a year (3.9); **−0.4%**, +3.5% | +1.38 → +1.48 (**2.92**) | +$13,349 (+$950) |
| Bybit 2 | +1.6% (4.0); **−0.1%**, +3.9% | +1.51 → **+1.49** (2.80) | +$11,728 (+$1,602) |
| Bybit 3 | +1.7% (4.5); **−0.7%**, +4.3% | +1.44 → +1.52 (3.00) | +$13,034 (+$783) |
| Bybit 4 | +2.0% (4.9); **−0.1%**, +4.7% | +1.53 → **+1.50** (2.81) | +$11,632 (+$1,700) |
| Binance, two bounds | — | +2.30 → **+2.28**; +2.36 → **+2.33** | +$26,378; +$27,259 |

First run, ALL, % of the balance a year: 2021-07–22 payment +10.3 − costs 5.9 = +4.4 (t 5.6), price moves **−10.5** (t −0.9);
2023–24 +6.5 − 7.0 = −0.4, price +9.9 (t 1.0); 2025–26 +10.4 − 6.8 = +3.5 (t 6.0), price +29.9 (t 2.9). Net by year: 2021 (half)
+22.0, 2022 −20.3, 2023 +2.4, 2024 +16.6, 2025 +25.2, 2026 +42.5. Account: real history +$7,194 (40% paid); bootstrap 2023–24
+$4,948, 2025–26 +$29,985, 2021-07–22 +$159; funding not credited +$3,467; one payout only +$1,441.
**Decision between AF and AG: none is better** (AG wins two runs of six). AF stays the reference, being the simpler one.

**Checks.** The separate Python program agrees to 6·10⁻⁸ in the two runs recomputed (Bybit 1, Binance caps allowed), same stops.

**5 whys**
1. *Why does nothing remain in 2023–24?* Received 6.5%, paid 7.0% in costs.
2. *Why did costs fall by 16% only, where the paper saves 42%?* A position lives 23 days instead of 19. The paper's signals
   are computed on months of prices; a coin's funding rank wanders across the median within weeks.
3. *Why did the payment fall as well?* The coins kept longer are those that pay less: 5.5% a year per unit of exposure
   instead of 6.5%.
4. *Why is the payment so thin to begin with?* The most "expensive" 30% pay 11.8% a year, when the exchange's standard rate
   (0.01% every 8 hours) is already 10.95%. Only the other side, coins whose sellers pay, is really special (−15.0%).
5. *Root cause:* **a signal that lives three weeks cannot carry a cost of 0.20% per round trip.** The same thing killed the
   arbitrage between exchanges (Y), the spot–perpetual carry (Z) and this payment: what is certain is priced at its cost.
→ The next source must be **slow** (it changes over a year, not over weeks) and **not funding**. Addendum AH.

## Addendum AH — a slow second source: new supply, alone and together with AF (written 2026-12-27, before any return of this signal was computed)

**Why.** AG's root cause: a signal that lives three weeks cannot carry the costs. This one is measured over a year and has
nothing to do with funding.

**The effect, and who documented it.**
* Stocks: companies that issue shares do worse, companies that buy them back do better. Pontiff & Woodgate (2008), *Share
  Issuance and Cross-sectional Returns*, Journal of Finance 63(2) (https://ideas.repec.org/a/bla/jfinan/v63y2008i2p921-945.html);
  McLean, Pontiff & Watanabe (2009), Journal of Financial Economics 94(1): the same in 41 countries, small and large firms
  (https://ideas.repec.org/a/eee/jfinec/v94y2009i1p1-17.html). Fama and French call it one of the most robust anomalies.
  **Against it:** the first paper finds nothing before 1970.
* Coins: Guo (2026), *Token Supply and the Cross-Section of Cryptocurrency Returns*, SSRN 6636258: over 252,211 coin-weeks
  of 3,333 coins, faster growth of the circulating supply predicts lower returns, mostly **between** projects. Working paper,
  not peer-reviewed; I could read the abstract only (SSRN refuses automated reading), so its horizon is unknown to me.
* Mechanism: the newly unlocked coins belong to teams and early investors who paid very little for them. The dates are public.

**I am not blind here, and it has to be said.** That "low float" coins fell in 2024 was in the press, and I have looked at
the names this signal selects (SUI, ARB, WLD, ENA, TIA… against BNB, MKR, UNI, ETH) to check that they make sense. The
fairest window is therefore the one **after the warning was public**: Binance Research, "Low Float & High FDV", 17 May 2024
(https://cointelegraph.com/news/binance-urges-small-medium-projects-high-fdv-trend) → window from **2024-06-01**.

**Signal, fixed.** Supply of a day = market cap ÷ Binance spot close. M = its median over the last 7 days (at least 4 known).
Signal = ln( M(t) / M(t − 365) ). One year, as in the stock papers; no other horizon will be tried. A coin with less than a
year of known supply is not ranked. If the price moves by more than ×3 in a day while the market cap does not (ratio
between 1/2 and 2), the coin was redenominated and its history restarts: one case in the data (QUICK, 2023-07-21).

**Seen beforehand, no return among it:** 22 to 83 coins a day can be ranked, 85–90% of those allowed; 98% of the chosen coins
are still in their 30% the next day (funding: 88%); median growth +9% a year, 5% of the coins above +135%; rank correlation
with funding −0.05.

**Books.** Same machine as AF for everything else: outer 30%, 1/σ weights inside a side, seven daily tranches, 0.75% daily
risk, 1.9× cap, 3% stop, 0.10% costs, funding as paid on Bybit, contract rules on low caps.
* **ISSUE**: long the coins with the least new supply, short those with the most.
* **BOTH**: ISSUE and AF's funding book, half of the risk each, in one account.

**Runs.** Bybit with holes filled, Bybit with holes forbidden, and Binance. (An unknown market cap means no signal, so the other
bound of AE–AG does not apply; AF's half uses "unknown forbidden".)

**Gates.**
1. **ISSUE alone has skill**, in both Bybit runs: better than 95% of 1,000 random books in 2023–26, before and after costs, and
   net above zero in 2023–24 and in 2025–26.
2. **BOTH passes the account tests**, in both Bybit runs: EV above zero on the real history and in the bootstraps of 2023–24,
   2025–26 and after 2024-06-01; still above zero with costs doubled, with a trailing floor, and with the daily limit from the
   high; bias-corrected EV above that of random pairs.
3. **The owner's bar**, in both Bybit runs: BOTH has net t ≥ 3.0 in 2023–26 **and** net above zero in 2021–22.
4. **Together is better**: net Sharpe of BOTH above AF's in 2023–26, in all three runs.

**If all four hold:** the goal is met on past data — two independent strategies, together positive at the owner's bar.
**If 1 fails:** new supply is not a source here, and it is dropped. **If only 3 fails:** better, still not proven.
At least the seventeenth crypto test: without any edge, t ≥ 3 would appear about one time in fifty.

**Expectation stated beforehand:** ISSUE alone, net Sharpe +0.5 to +1.2 in 2023–26 and about zero in 2021–22; correlation
with AF 0 to 0.3; BOTH +1.4 to +1.9. Gate 1 likely, gate 3 less than even odds because of 2022.

### Addendum AH — implementation notes (written before the run)

* `q22 issuance` → `results/issuance_AH.{txt,json}`. Signal: `premia::supply_growth`; ranking, weights, tranches, sizing, stop
  and costs: the functions of AF, unchanged.
* BOTH: each book is brought to 0.75% ÷ √2 of daily risk on its own volatility (as in AC), then the two are added in one
  account; opposite positions in the same coin net out before trading. It starts on the first day both are sized.
* Random pairs: each of the two strategies gets its own draw of partners.
* The account report of AD to AH is one function (`Data::evaluate`), which now also prints the bootstrap of the whole
  history of a book. That line is reported, it is no gate.
* Reported without a gate: everything one day late; the supply known only 30 days late; ISSUE without its ten best coins.

### Addendum AH — result (2026-12-27), `q22 issuance` → `results/issuance_AH.{txt,json}`

**Gates 1, 3 and 4 fail, gate 2 passes. By the registered rule: new supply is not a source here, and it is dropped.** I had
written that gate 1 was likely; it was not even close in the first run.

| Run | ISSUE alone, net Sharpe 2023–26 (t); 2023–24, 2025–26 | Better than … of 1,000 random books | AF alone → BOTH, net Sharpe (t) | EV of BOTH, bias-corrected (no edge) |
|---|---|---|---|---|
| Bybit 1 | +0.29 (0.6); **−0.35**, +0.96 | **77%** (before costs 71%) | +1.38 (2.73) → **+1.28** (2.53) | +$11,108 (+$1,300) |
| Bybit 2 | +0.69 (1.3); +0.11, +1.52 | **92%** (90%) | +1.51 (2.84) → **+1.49** (2.81) | +$12,882 (+$2,061) |
| Binance | **−0.18** (−0.4); −1.11, +0.76 | **44%** (42%) | +2.30 (4.55) → **+1.45** (2.86) | +$11,201 (+$2,162) |

ISSUE by year, first Bybit run, net % of the balance: 2022 +22, 2023 **−21**, 2024 +10, 2025 +21, 2026 +7. After 2024-06-01, once
the "low float" warning was public: +0.89 (t 1.4), +1.48 (t 2.2), Binance +0.47 (t 0.7). Correlation with the funding book:
+0.09 to +0.15. Without its ten best coins: −0.43, +0.21, −0.57. Account, BOTH, first run: whole history from 2021-08-31 EV
+$7,608; 2023 alone −$545.

**A tempting number, and why it is not used.** With the supply known only 30 days *late*, ISSUE does better (+0.75 and +1.06)
and BOTH reaches t 3.3 and 3.5, above the owner's bar. This line was registered as reported, not as a gate. A signal that
improves by 0.4 when it gets a month older shows how large its noise is, not a better signal; choosing it now would be
choosing the winner after the race.

**Checks.** The separate Python program (signal rebuilt from the two raw files) agrees to 5·10⁻⁸ in the three runs, same stops.
The AF line inside this report reproduces AF's own Sharpes in the three runs.

**5 whys**
1. *Why is the pair no better than AF alone?* New supply adds less return than it takes away by halving AF's share.
2. *Why does it earn so little?* Its sign changes from year to year, and ten coins of 2023–26 make all of it.
3. *Why does it depend on so few coins and years?* The signal moves once a year and only 22 to 83 coins can be ranked: the same
   names stay for months. Five years of it are about five looks at the question; the stock papers have thousands of companies
   over decades.
4. *Is it at least a hidden, known bet?* In part: "long Bitcoin, short the average coin" explains 31% and 38% of its daily
   variation in 2023–26 (52% and 56% in 2025). It is not simply "old against young": rank correlation with age −0.29, with market cap
   0.00. For AF the same regression explains 5% and 7% only: the market is **not** what keeps AF's t below 3, and hedging it
   would not help.
5. *Root cause:* **AG and AH are the two ends of one trade-off.** A fast signal pays its profit away in costs; a slow one gives too
   few independent bets to be told from luck. With the coins this contract allows, another ranking of the same coins cannot
   escape it. What can still change is the *price of a bet*: every result since AD charges 0.10% per trade, a market order.
→ Measure what the same trades cost when they are done patiently, on Bybit's own trades. Addendum AI.

## Addendum AI — what the funding book's trades really cost, patiently (written 2026-12-27, before any fill or cost was computed; only the format of three Bybit trade files and the number and size of the book's trades had been seen)

**Why.** AH's root cause: another ranking of the same coins cannot escape the trade-off between costs and proof. The price of a
trade can still be wrong. Every result since AD charges **0.10%** of the traded amount: Bybit's taker fee (0.055%) plus 0.045%
that I assumed for the spread and slippage. It was meant to be prudent; it was never measured.

**What is documented, for and against.**
* For: Frazzini, Israel & Moskowitz (2018), *Trading Costs* (https://papers.ssrn.com/abstract=3229719): 1.7 trillion dollars of
  real trades by one manager cost about a tenth of what earlier studies assumed, because the orders wait and provide
  liquidity.
* **Against:** Albers, Cucuringu, Howison & Shestopaloff (2025), *The Market Maker's Dilemma* (https://arxiv.org/abs/2502.18625):
  232,897 real waiting orders on Binance's Bitcoin perpetual. The easier an order is filled, the worse the price moves
  afterwards. Part of the fee saved comes back as a loss.
* Bybit's fees for a waiting order and a market order: 0.020% and 0.055% (HyroTrader's own page gives the same).

**Data.** Bybit's public record of every trade (https://public.bybit.com/trading/): time, price, size, and who was the
impatient side. Files start at 00:00 UTC, which is when the book trades.

**Sample.** The trades of AF's book, ALL, first Bybit run (53,200 trades since 2021-07; median $400–$950 on a $100K account, 95%
below $2,500, so they move no price). Drawn at random in proportion to their size, with a fixed seed: **4,000 from 2023-01-01 to
2026-11-29, and 2,000 from 2021-07-01 to 2022-12-31.** Trades on days when Bybit's close is not in the upload cannot be measured:
they are counted and left out. Closing trades of the 3% stop are not in the sample: they keep their 0.20%.

**Two ways to trade, fixed now, no other will be tried.** Both start at 00:01:00 UTC (one minute to compute and send). Cost =
(price obtained ÷ the 00:00 close that the backtest uses − 1), signed, plus the fee. Whatever the price does while the order
waits is therefore counted.
* **MARKET**: the price of the first trade made by an impatient trader on our side after 00:01:00, fee 0.055%.
* **PATIENT**: a waiting order at the best price on our side (deduced from the last trade: its price if the seller was impatient
  and we buy, one tick below if the buyer was). Every minute it moves towards the market if the market has gone, never away. The new
  price counts one second later. **It is filled only when somebody trades at a strictly worse price than ours**, which cannot
  happen in a real order book before ours is filled. Fee 0.020%. Not filled at 01:01:00: a market order, fee 0.055%.
* Nobody trades on our side within five minutes: the last price plus 0.05%, and the fee.

**What the book is then charged:** the *upper end of the 95% interval* of the PATIENT cost, one figure for each of the two
periods (errors grouped by day).

**Gates.**
1. **Patience pays**: in 2023–26 PATIENT costs less than MARKET, t ≥ 3 (same trades, grouped by day), and the figure charged is
   below 0.10% in both periods.
2. **The owner's bar**: with these costs, AF's book ALL has net t ≥ 3.0 in 2023–26 **and** net above zero in 2021-07–2022, in all four
   Bybit runs.
3. **The account**: the gates AF already passes (skill on the coins of NEW, expected value, prudence) still pass, in all four runs.

**If all three hold:** the bar is met on past data, on the exchange, coins, prices, funding, rules and trading costs of the account.
**If 1 fails:** 0.10% was right and nothing changes. **If only 2 fails:** better, still not proven, and the past cannot say more:
the only honest judge left is new data.

**What this cannot prove.** It is the same history as AF: a lower cost raises t without a single new observation. It is at least
the eighteenth crypto test. How the firm's demo engine fills a waiting order is unknown; the rule above is the strictest one
the real order book allows.

**Expectation stated beforehand:** MARKET 0.08%, PATIENT 0.05% (0.02% of fee and 0.03% of bad luck in being filled), charged
0.065%. AF's costs from 8.2% to about 5.3% a year, t from 2.73 to about 3.1 in the first run, 2021–22 slightly above zero. Gate 1
likely, gate 2 about even odds.

### Addendum AI — implementation notes (written before the run)

* `q22 patience` → `results/patience_AI.{txt,json}`; the rules of the two orders are in `q22-research/src/patience.rs`, with a test for
  each sentence of the registration. The orders come from the simulator itself (`premia::simulate_with`), so they are the
  book's own.
* Drawn with replacement; an order drawn twice counts twice, and all orders of a day are grouped when the error is computed.
* Bybit's files run **backwards until the end of 2021** (last trade first): these are read whole and turned round; the others are
  read until 01:06:05 only.
* Reference price: Bybit's daily close of the history of AE, in the contract's own unit. Price step: the smallest gap between
  two prices seen in the 66 minutes. If nobody has traded before 00:01, the waiting order starts one step from the close.
* The four books are charged with the figure of 2023–26 everywhere, except in the check of 2021-07–2022, which uses that period's
  own figure. "Costs doubled" doubles the new figure. The four extra 5% trades per phase that the contract requires keep
  paying 0.10%.
* Reported without a gate: results by side, year and volume of the coin.

### Addendum AI — result (2026-12-27), `q22 patience` → `results/patience_AI.{txt,json}`

**Gates 1 and 2 fail, gate 3 passes. By the registered rule: patience does not pay, 0.10% stays the reference, nothing changes.**
45,827,153 trades of other people read in 4,197 contract-days; 4,610 of the 6,000 orders could be measured.

| Cost of a trade, % of the amount (± 95%) | MARKET, as registered | PATIENT | saved by waiting (t) | charged |
|---|---|---|---|---|
| 2021-07–2022 | 0.039 ± 0.016 | 0.100 ± 0.020 | **−0.061 (−9.7)** | **0.119** |
| 2023–2026 | 0.036 ± 0.008 | 0.057 ± 0.010 | **−0.021 (−6.7)** | 0.066 |

99.9% of the waiting orders were filled, half of them within 0.5 and 0.2 minutes.

| AF's book ALL at these costs | 2023–26: Sharpe (t), before → after | 2021-07–2022, net a year | Bar | Account's four gates |
|---|---|---|---|---|
| Bybit 1 | +1.38 (2.73) → +1.55 (**3.08**) | −1.9% | FAIL | PASS |
| Bybit 2 | +1.51 (2.84) → +1.67 (**3.14**) | +3.4% | PASS | PASS |
| Bybit 3 | +1.44 (2.84) → +1.61 (**3.18**) | −1.6% | FAIL | PASS |
| Bybit 4 | +1.53 (2.87) → +1.69 (**3.17**) | +3.4% | PASS | PASS |

First run: EV +$13,281 against +$1,156 for books without an edge; whole history from 2021-07 +$7,161; 2020-07–2022 +$178; 2023
alone +$92; only one payout ever received +$1,450; funding not credited at all +$4,186.

**My measure of MARKET was wrong, in its favour.** "The first trade by an impatient trader on our side after 00:01" happens when the
price suits that side: in the sample the next buyer pays 0.021–0.026% *less* than the next seller receives, which no order book allows
at one moment. Measured again after the run (**not registered**), with the price that stood at 00:01 (last trade, one price step of
spread): **0.058 ± 0.007%** in 2023–26 and **0.070 ± 0.014%** in 2021–22; taking the worst of three prices, 0.074 and 0.096%. Waiting then
saves nothing in 2023–26 (−0.001% against us, t −0.3) and costs 0.029% more in 2021–22 (t 4.5): **gate 1 fails with either measure.**

**A tempting number, and why it is not used.** Charged with the upper end of that second measure (0.065% and 0.084%), the four runs
have t 3.09, 3.16, 3.20 and 3.19 and all four are above zero in 2021-07–2022: the bar would be met. But the measure was built after seeing the
result, the first run is above zero by +0.2% a year (t 0.02), and the prudent version (0.081% and 0.110%) gives t 2.93, 3.01, 3.04 and
3.04 with two runs below zero again. Honest reading: **the evidence sits exactly at the bar, and the choice of a cost between 0.065%
and 0.10% decides on which side it falls.** That is not proof.

**My expectation was wrong** on gate 1 ("likely"): I expected 0.03% of bad luck in being filled, it was 0.034% to 0.064%. The charged
figure (0.065% expected, 0.066% found) and t (3.1 expected, 3.08 found) were right for 2023–26.

**Checks.** A separate Python program recomputed the 4,610 orders from the stored trades (largest difference 5·10⁻¹⁰) and the four books at the
charged cost (5·10⁻⁸ a day). 24 of the 4,197 files, drawn at random and downloaded again, are identical to the stored ones trade by trade,
in both directions of time.

**5 whys**
1. *Why does waiting not pay?* It saves 0.035% of fee and gets a price that is 0.034% (2023–26) or 0.064% (2021–22) worse.
2. *Why a worse price?* A waiting order is filled when the market comes through it, that is, when it is already losing. This is the
   dilemma of Albers et al. on Binance, seen here on 292 coins: no free lunch.
3. *Why does the bar still fail, although t is above 3 in the four runs?* Because of 2021-07–2022: about zero (−1.9% to +5.1% a year)
   whatever the cost.
4. *Why can no further work on this book change that?* This is at least the nineteenth crypto test on the same six years, and the seventh on this
   book. What is left to choose is a cost figure, and it moves t from 2.7 to 3.2.
5. *Root cause:* **the readable past of these coins is used up.** Every book since AC has the same first line, "listed for at least 90
   days". The only past that no test has read is what this line throws away: the first months of each contract.
→ Addendum AJ. The funding book itself is frozen as it is; from here only days that do not exist yet can judge it.

## Addendum AJ — the funding book under the whole low-cap clause (written 2026-12-27, before any return of the corrected book was computed; only Bybit's notices had been read, and listings counted)

> **Corrected on 2026-12-27 (Addendum AN): the t values below take the days for independent. The book moves in phases of months; allowing for them, t is about 2.0, not 2.8.**

**The idea that AI's root cause pointed to, refused before any test.** The only unread past is the first 90 days of each contract, and
there is a documented effect there: the median token loses 30% over holding periods of 1 to 24 months after its first listing
(Momtaz 2021, *The Pricing and Performance of Cryptocurrency*, https://www.paulmomtaz.com/other-publications/2020-02-23_5-cryptocurrency/).
Against it: overpricing of this kind disappears once short selling is possible (Garfinkel, Hsiao & Hu, *Disagreement and returns: the case of
cryptocurrencies*, https://www.biz.uiowa.edu/faculty/jgarfinkel/pubs/crypto_divop.pdf). The contract closes the question. Clause S2.A5
(https://www.hyrotrader.com/challenge-terms/): an asset is low-cap if **any one** of three things is true: market cap below $100M; typical
24-hour volume between $0.5M and $5M; or it is "listed in the Innovation Zone (**newly listed coins**)". All low-cap assets together may not
exceed 5% of the initial balance, leverage included. A book of new listings cannot be traded there. No return was read.

**What this uncovered in the funding book.** Of the three tests of that clause, AD to AI apply two. Bybit has an Innovation Zone **for
perpetual contracts** since 2024-09-10 (https://announcements.bybit.com/en/article/bybit-launches-innovation-zone-for-high-risk-perpetual-trading-blte678d983426a5664/),
where the taker fee is **0.11% instead of 0.055%** (https://www.bybit.com/en/help-center/article/FAQ-Perpetual-Trading-Innovation-Zone), and a contract can
stay there long after its 90th day: VVV, USELESS, XDC and ten others left it on 2026-10-20 only. AF may therefore have held contracts
that the firm counts as low-cap, a breach that can end the funded phase, and paid half their fee.

**Audit of the rest of the contract** (funded agreement, Schedules 1 and 2, read again in full). Daily limit from the equity at 00:00 UTC, floor of 10%,
40% of the target per day, 4 counted days per phase, 5% per payout, 80% split, 2× notional and 25% of margin (funded phase only; the book
stays below 1.9× always), one closed trade every 30 days, hedging inside one account: modelled since AA. No martingale: position size does
not depend on past results. Also read: automation is allowed for one's own strategy (S2.5); "strategies whose expected value depends
on the Trader bearing no downside" are prohibited (S2.9), so the positive EV of books **without** an edge, measured since AB, is not a plan.
The Innovation Zone is the only clause that was missing.

**The zone, day by day.** From the site's own sitemap, all 717 English notices about perpetual contracts since 2024-09-01. A contract is in the zone
from the day it is listed there, or moved there, until the day it moves to the main board, as each notice says. Checks already made on the
notices alone: 238 contracts have been in the zone; 43 of the 44 exits have their entry; the 13 contracts promoted in October 2026 were all in
the zone before. The one exit without an entry (AVAAI) is taken as in the zone since its first day.

**One change to AF, imposed by the contract:** a contract in the zone at the close of day *t* is not allowed that day. It cannot enter, and is closed if
held. Same four runs on Bybit, 0.10% per trade, 1,000 random books, everything else unchanged. **Whatever the result, this version
replaces AF**, because it is the only one the contract allows.

**Gates.**
1. **The account:** AD's four gates (skill on NEW, goal, prudence, not just the contract) in all four runs.
2. **The owner's bar:** net t ≥ 3.0 in 2023–26 and net above zero in 2021-07–2022, in all four runs.

**If 1 fails:** the claim of a positive expected value under the firm's rules is withdrawn. **If 1 holds and 2 fails:** AF's status is unchanged
(positive expected value, not proven), and this version is the one that is frozen for the test on days that do not exist yet.

**Reported without a gate:** contract-days removed; what the zone's contracts had earned inside AF; the result since 2024-09-10; and the strictest
reading of "newly listed coins": every contract that has been on Bybit for less than 365 days forbidden.

**Expectation stated beforehand:** 5 to 10% of the contract-days since September 2024 disappear; Sharpe of the first run from +1.38 to
+1.2–1.3 (t 2.4 to 2.6); gate 1 passes three times out of four; gate 2 fails.

### Result of Addendum AJ (2026-12-27; `q22 fetch-zone`, `q22 zone`, `results/zone_AJ.{txt,json}`)

**Gate 1 PASS in the four runs, gate 2 FAIL. The funding book survives the whole clause, and stays "positive expected value, not proven".**

**The calendar.** The Rust command read 1,346 notices instead of the 717 selected by hand (it also takes changes of leverage or tick size): 239 stays in the
zone, 43 ended, one exit without an entry (AVAAI). The two readings, Rust and Python, differ on six contracts, all explained: 1000CAT and
1000NEIROCTO left on 2024-10-31 (my hand-added lines had no exit), HPOS10I's notice is dated one day before the listing, three contracts have
a Chinese name and a Latin one. All 74 contracts of the book that first traded after the zone opened have a notice that says where they were listed.

**How much of the book was in the zone: 21 of 61,694 contract-days (0.03%), not the 5 to 10% I expected.** AWE for 20 days and DOLO for one day, −0.7% in
all. The reason: the zone's contracts trade 0.2 to 1.6 M$ a day (median), so the clause's volume test, applied since AD, already excluded them. The
others are not on Binance's spot market, or were less than 90 days old.

| Run | with the zone (AF), 2023–26 | without it, 2023–26 | 2021-07–2022, net a year | EV bias-corrected | no edge | account | bar |
|---|---|---|---|---|---|---|---|
| 1 | Sharpe +1.38, t 2.73 | **+1.40, t 2.77** | −0.7% | **+11,428 $** | +663 $ | 4 of 4 | FAIL |
| 2 | +1.51, t 2.84 | +1.51, t 2.85 | +4.3% | +12,227 $ | +1,598 $ | 4 of 4 | FAIL |
| 3 | +1.44, t 2.84 | +1.44, t 2.86 | −0.5% | +12,156 $ | +463 $ | 4 of 4 | FAIL |
| 4 | +1.53, t 2.87 | +1.54, t 2.89 | +4.3% | +12,572 $ | +1,696 $ | 4 of 4 | FAIL |

First run, by year: 2021 (half) +31.1%, 2022 −16.8%, 2023 −8.8%, 2024 +13.3%, 2025 +27.5%, 2026 +53.6% (annual rates); largest drawdown 42.1%. EV by period: 2021-07–2022
+39 $, 2023 alone −90 $, 2023–24 +2,332 $, 2025–26 +39,245 $. Costs doubled +5,537 $, three prudence rules together +3,958 $, one payout only +1,278 $, no
funding credited +3,229 $.

**Reported without a gate: no contract with less than 365 days on Bybit.** t 3.20, 3.18, 3.41 and 3.18 in 2023–26: above the bar in the four runs. **Not usable**: it was
registered without a gate, and the same book lost at a rate of 25 to 36% a year in the six months of 2022 when it first had enough contracts. It is one more example of what a
filter chosen after the fact can do.

**Checked:** a separate Python program, with its own calendar of the zone, gives the same four books within 5·10⁻⁸ a day and the same 21 contract-days.

**5 whys.**
1. *Why is the owner's bar still missed?* t is 2.77 to 2.89 instead of 3.0, and 2021-07–2022 brought nothing.
2. *Why is t stuck there?* One premium with a net Sharpe of 1.4 needs 4.6 years to reach t = 3.0; there are 3.9.
3. *Why not improve the book on that past?* Every change since AE was read on the same 3.9 years. The 365-day filter shows it: the bar is passed where the filter is looked at,
   and missed badly where it is not.
4. *Why does everything hang on one premium?* Of the four premia of AC, three brought nothing after costs, and AH's new supply neither. The account carries one bet, and one bet's bad years
   (2022, 2023) are the account's.
5. *Why was no second one found?* The ones tried were trend, momentum, other assets and supply. **None was chosen because it is documented on perpetual contracts, among large coins, and after 2022,
   net of costs.** That is the root cause on the research side. On the evidence side it is AI's: only days that do not exist yet can prove the funding book.

→ Two things follow. The funding book is **frozen as in this addendum** and its new days are judged by a rule written beforehand. And the search for a **second, independent premium** starts from what
the literature documents on perpetuals after 2022: with t near 2.8 for the first, a second one at equal risk with t ≥ 1.45 and no correlation is enough for t = 3.0 together.

## Addendum AK — a second premium documented on perpetual contracts: net taker flow (written 2026-12-27, before any return of this signal was computed; its coverage, turnover and overlap with other rankings had been measured)

**Where it comes from.** AJ's root cause: no second premium had been chosen *because* it is documented on perpetual contracts, among large coins, and recently. Three candidates
were read; two are refused without a test.
* **CTREND**, the trend factor made of 28 technical signals (JFQA, https://www.cambridge.org/core/journals/journal-of-financial-and-quantitative-analysis/article/trend-factor-for-the-cross-section-of-cryptocurrency-returns/4C1509ACBA33D5DCAF0AC24379148178):
  refuted. With its errors corrected, the Sharpe falls from 2.08 to 0.01, and among the 100 largest coins it loses after costs (Pang & Wang, November 2026, https://arxiv.org/pdf/2611.01951).
* **Net taker flow in dollars.** Luo (Edinburgh thesis, 2025, chapter 3, https://era.ed.ac.uk/bitstream/handle/1842/43608/Luo2025.pdf?isAllowed=y&sequence=1) tests 170 rankings on Binance's perpetuals, 2019–2023.
  Two families explain all 63 that work: the basis (our funding book) and dollar volume. The strongest of the second is dollars bought minus dollars sold by takers over 7 days:
  +1.39% a week between extreme fifths (t 5.9), before costs and re-traded every eight hours. The same quantity counted in coins predicts nothing (t 0.27). My measurements, without any return, say why:
  net flow is negative 85 to 97% of the time, depending on the year, so in dollars the ranking is mostly **a ranking by size**: rank correlation −0.63 with volume and −0.46 with market cap, XRP and DOGE short 99% of the
  days. The premium of small coins comes from micro-caps of no economic weight (Fieberg, Liedtke & Zaremba 2024, https://www.sciencedirect.com/science/article/abs/pii/S1057521924001509), which the contract forbids. Reported, not judged.
* **Net taker flow against the coin's own habits.** Anastasopoulos, Gradojevic, Liu, Maynard & Tsiakas (*Order flow and cryptocurrency returns*, Journal of Financial Markets 2026,
  https://www.sciencedirect.com/science/article/pii/S1386418126000029; working version https://www.efmaefm.org/0EFMAMEETINGS/EFMA%20ANNUAL%20MEETINGS/2025-Greece/papers/OrderFlowpaper.pdf): ln(bought) − ln(sold), divided by its own
  30-day deviation, 82 coins, spot, over 300 exchanges. Weekly, extreme fifths, February 2020 to June 2022: **+1.61% a week (t 2.13)**, alpha over market, size and momentum +1.44% (t 2.02), Sharpe 1.68, before costs.
  My measurements: neutral to volume (+0.14) and market cap (+0.14), some momentum inside (+0.37 with the past week's return), **no overlap with the funding book (+0.08)**. This one is tested.

**Evidence against it, stated beforehand.** A t of 2.1 on 28 months is weak. Daily, the same sort earns −0.03% (t −0.19). On 15-minute bars, aggressive flow is followed by a reversal within hours (https://arxiv.org/pdf/2608.21888). I found nothing
published after 2022 for this measure. And it contains some momentum, which earned a net Sharpe of −0.20 in 2023–26 in AC.

**What I had seen when choosing, and why the choice is not blind.** No return of either measure. But I know, from outside these files, that bitcoin beat most coins in 2023–25, and this measure is long BTC on 95% of the days, ETH on
91%. Its profit could be that one standing bet. Gate 1 therefore also requires that **more than half of FLOW's profit before costs in 2023–26 come from changes in its positions**, not from its average positions (the
split of Koijen, Moskowitz, Pedersen & Vrugt, *Carry*, 2018, https://www.nber.org/papers/w19325).

**Data.** Column "taker buy quote volume" of Binance's daily candles of the perpetuals (https://data.binance.vision): 572,443 contract-days from 19,068 monthly files; the 247 days they miss come from the daily files. One impossible
value (QNT, 2023-09-20, net above volume): that window has no value. Every coin-day of the book has a flow.

**Signal.** At each daily close: F = ln(dollars bought by takers over 7 days ÷ dollars sold by takers over 7 days) ÷ standard deviation of the last 30 daily values of the same log ratio. Highest = long, lowest = short.
**Book FLOW:** exactly AJ's machine: same coins, outer 30%, weights in 1/volatility, seven daily tranches, 0.75% a day, at most 1.9×, 3% daily stop, 0.10% per trade, funding as Bybit paid it, Bybit's prices, no
Innovation Zone. **Book BOTH:** the frozen funding book and FLOW in one account, half of the risk each (0.75%/√2), as in AC and AH. Four Bybit runs as in AJ, 1,000 random books each.

**Gates, all in the four runs.**
1. **FLOW alone has skill.** In 2023–26 its Sharpe beats 95% of the random books after and before costs; net above zero in 2023–24, in 2025–26 and since 2024-01-01 (after both samples); and more than half of its profit before costs comes from
   changes in its positions.
2. **The account.** BOTH passes AD's gates 2 to 4 (goal, prudence, not just the contract).
3. **The owner's bar.** BOTH: net t ≥ 3.0 in 2023–26 and net above zero in 2021-07–2022.
4. **Better together.** The net Sharpe of BOTH in 2023–26 is above the funding book's alone.

**If all pass**, BOTH replaces the funding book as the frozen system. **If 1 fails**, FLOW is dropped and no other window, horizon or scaling of it is tried. **If 1 passes and 3 or 4 fails**, the funding book stays as it is and FLOW is
followed beside it on the days to come. This is at least the 21st test on crypto data: a 5% gate alone passed by one of 21 useless ideas is a 66% event, which is why gate 1 alone proves nothing.

**Reported without a gate:** every trade one day late; the flow in dollars, alone and with funding; 7-day momentum on the same coins; FLOW without its ten best coins.

**Expectation stated beforehand:** gate 1 passes one time in five, all four one time in ten. FLOW's net Sharpe in 2023–26 near +0.3, and BOTH below the funding book alone.

### Result of Addendum AK (2026-12-27; `q22 fetch-flow`, `q22 flow`, `results/flow_AK.{txt,json}`)

**Gate 1 FAIL, gate 2 PASS, gate 3 FAIL, gate 4 FAIL. Net taker flow is dropped. The funding book stays alone.**

| Run | FLOW alone, 2023–26 | since 2024 | random books beaten, after / before costs | profit before costs 2023–26 | of which standing positions | BOTH, 2023–26 | funding alone |
|---|---|---|---|---|---|---|---|
| 1 | Sharpe +0.27, t 0.54 | +0.46 | 97.8% / 94.7% | +57% | **+60%** | +1.29, t 2.55 | +1.40, t 2.77 |
| 2 | +0.74, t 1.39 | +0.75 | 98.2% / 97.1% | +70% | **+63%** | +1.37, t 2.58 | +1.51, t 2.85 |
| 3 | +0.31, t 0.62 | +0.48 | 97.9% / 95.5% | +58% | **+60%** | +1.33, t 2.62 | +1.44, t 2.86 |
| 4 | +0.73, t 1.38 | +0.74 | 98.4% / 95.9% | +70% | **+63%** | +1.39, t 2.62 | +1.54, t 2.89 |

* **The condition on standing positions did its work.** It alone decides runs 2 and 4; runs 1 and 3 fail without it (net below zero in 2023–24). FLOW was long BTC, SOL, TRX, ETH and BNB and short XRP, SHIB and
  PEPE nearly all the time, and that alone earned everything. **Changes in flow, which is what both studies say predicts returns, earned −3 to +7% in 3.9 years**, for 8% a year of costs. Without its ten best coins its Sharpe is −0.26 to −0.54.
* **Nothing is left beside the funding book.** Regressed on it, FLOW keeps −0.1 to +4.5% a year in 2023–26 (t −0.02 to +0.58).
* **The account with BOTH** passes its gates (EV bias-corrected +9,847 to +11,717 $ against +412 to +1,612 $ without an edge), but less well than the funding book alone (+11,428 to +12,572 $).
* **Not a gate, and not a way back in:** over the whole history BOTH is smoother (t 2.69 to 2.91 against 2.30 to 2.60; largest loss 31 to 34% against 39 to 54%). That comes from FLOW's +22 to +26% a year in 2021-07–2022, two thirds of which (to June 2022) is inside the
  sample in which the effect was discovered.
* **Reported:** flow in dollars, the thesis's strongest signal: Sharpe −0.51 to −0.72 in 2023–26. 7-day momentum on the same coins: −0.63 to −0.75. Every trade one day late costs BOTH 0.07 to 0.18 of Sharpe.
* **New about the funding book itself:** only 20 to 22% of its profit before costs in 2023–26 comes from standing positions. It is not a bet on a few coins.

**Checked:** a separate Python program, written from the registration, gives FLOW, BOTH and the funding book within 6·10⁻⁸ a day in the four runs, the same stops (19/20/20/20 and 14 each) and the same shares of standing positions. 60 monthly
files drawn at random from Binance's archive agree with the flow file to half a cent. Expectation: right (FLOW near +0.3 in the two long runs, BOTH below the funding book).

**5 whys.**
1. *Why does FLOW fail?* All its profit in 2023–26 comes from who it always held, none from what the signal said.
2. *Why did two studies find the opposite?* Their samples end in June 2022 and in 2023. On my data the signal still earned a Sharpe of +1.5 to +1.9 in 2021-07–2022, and −0.10 to +0.36 in 2023–24. Published effects fade: on
   stocks, returns are 26% lower out of sample and 58% lower after publication (McLean & Pontiff 2016, https://doi.org/10.1111/jofi.12365).
3. *Why do they fade so completely here?* The volume bought by takers is a public column of every candle, and 50 to 100 large coins can be traded at 0.1% by anyone. Nobody is obliged to go on paying for that information.
4. *Why did trend, momentum, new supply and flow all end the same way?* They are all **forecasts** from public figures. The funding rate is something else: the price that the crowded side **pays**, by contract, to stay in its position.
5. *Why did I look for a second forecast, then?* Because each time I picked "what predicts returns" instead of "what somebody has to pay for". **Root cause: the only source that lasted is a payment for taking the other side of a crowd; a second one must also
   be paid by someone, by contract or by need, for a risk other than the funding book's.**

→ The candidates of that kind that a crypto account can reach: insurance (option sellers are paid for volatility) and forced sellers at known dates (unlocks of insiders' tokens). Before any test: does the contract allow them, is the payment documented, and can the data be reached?

## Addendum AL — is there any second source left? Three paid ones refused, ten documented rankings tested at once (written 2026-12-27, before any return of these rankings was computed)

**Part 1: sources that someone pays for (AK's root cause). None can be used on this account.** No return was computed.
* **Insurance (selling options).** Forbidden: "Spot, USDC-margined perpetuals, COIN-M futures, **options** and the EUR/USD pair are not permitted" (funded agreement, Schedule 1, https://www.hyrotrader.com/challenge-terms/). It has also earned
  nothing since 2024 on DVOL (https://bryanvine.github.io/alpha-research/paper1.html; one author, not reviewed).
* **Forced sellers (buying after liquidations).** Too small where it is measured: on BTC, moves above 5% in an hour push the perpetual only 0.1 percentage point past spot (Gornall, Rinaldi & Xiao, AEA 2026, https://www.aeaweb.org/conference/2026/program/paper/ByyFEfr4),
  and on 183 pairs the reversal after aggressive flow is worth 1.3 bp a trade against 5 bp of the cheapest costs (https://arxiv.org/pdf/2608.21888). Returns from providing liquidity come from small, inactive pairs (Bianchi, Babiak & Dickerson,
  https://www.riksbank.se/globalassets/media/rapporter/working-papers/2022/no.-413-trading-volume-and-liquidity-provision-in-cryptocurreny-markets.pdf), which the low-cap clause excludes. And the contract bans it: S2.1 (exploiting the "absence of real liquidity
  constraint in the simulation"), S2.2 ("strategies that rely on unrealistic fills, unlimited depth, absence of slippage").
* **Insiders' unlocks.** Three small studies disagree: −15% over 60 days but "not trading it yet" (https://medium.com/coinmonks/i-backtested-shorting-token-unlocks-heres-why-i-m-not-trading-it-yet-42e237d40d9a); three quarters of the fall shared by coins without an unlock,
  −1.9% in 8 days, absent in 2024 (https://github.com/neonatofrancesco/onchain-research); 52 events (Kim 2026, https://papers.ssrn.com/sol3/papers.cfm?abstract_id=6632838). Calendars as they were known at the time are not public. The yearly version, new supply, failed in AH.

**Part 2: everything else that is documented for these coins and that daily figures can compute, in one batch.** AK concluded that forecasts from public figures fade. Instead of taking them one by one, which would end in a lucky one, all are tested
at once with a bar for ten tests.

| Ranking | Long | Documented by |
|---|---|---|
| MOM3W | highest three-week return | Liu, Tsyvinski & Wu 2022 (https://www.nber.org/papers/w25882) |
| SMALL | smallest market cap | same |
| QUIET | lowest dollar volume (30-day median) | same; Luo 2025 |
| CALM | lowest volatility over 30 days | Lee & Wang, JFQA (https://www.scheller.gatech.edu/directory/research/finance/lee/pdf/crypto_variance_leewang_5feb2024.pdf); Kwok et al. 2023 (https://sydney.edu.au/news-opinion/news/2023/11/01/huge-crypto-study-finds-high-risk-doesnt-equal-reward.html) |
| WILD | highest volatility over 30 days | the opposite: Jia, Liu & Yan 2021 (https://ideas.repec.org/a/eee/finlet/v39y2021ics1544612320303135.html) |
| MAX | highest single-day return of the last 30 days | Li, Urquhart, Wang & Zhang 2021 (https://ideas.repec.org/a/eee/finana/v77y2021ics1057521921001630.html) |
| SKEW | lowest skewness over 30 days | Jia, Liu & Yan 2021 |
| ILLIQ | highest Amihud ratio over 30 days (mean of absolute return ÷ dollar volume) | Zhang & Li 2023 (https://ideas.repec.org/a/wly/ijfiec/v28y2023i1p472-492.html) |
| REVERT | lowest return of the last day | Zaremba et al. 2021 (https://ideas.repec.org/a/eee/finana/v78y2021ics1057521921002349.html) |
| FOLLOW | highest return of the last day | same: "the handful of largest and most tradeable coins exhibit daily momentum" |

**Machine:** exactly AJ's (coins, outer 30%, 1/volatility, seven tranches, 0.75% a day, costs 0.10%, Bybit, no Innovation Zone), four runs. Windows need every daily return inside them. Each ranking alone, then with the funding book, half of the risk each.

**Gates, in the four runs.**
1. **Alone:** net t ≥ **2.58** in 2023–26 (5% shared by ten one-sided tests), and net above zero in 2023–24 and in 2025–26.
2. **With the funding book:** net t ≥ 3.0 in 2023–26, net above zero in 2021-07–2022, and a net Sharpe above the funding book's.
3. Whatever passes 1 and 2 then goes through the account's gates with 1,000 random books.

**If nothing passes 1**, the family "rankings from daily public figures" is **closed on these days**: no other window, sign, or combination of these signals will be tried on them, and the funding book stays alone until new days judge it.

**Reported:** Sharpe before and after costs by period, share of standing positions, what is left once regressed on the funding book. Ten useless rankings would give a best t of about 1.5.

**Expectation stated beforehand:** nothing passes gate 1 (nine chances in ten). Best net t near 1.5 to 2, probably CALM or FOLLOW.

**Implementation notes (before the run).** `q22 rankings` (`rankings_cli.rs`), `premia.rs`: `Ranking`, `rank`, `Score::Given`. Daily returns come from Bybit's closes (Binance's where Bybit's are unknown), dollar volume and funding signal from Binance, market caps as in AJ.
A 30-day window needs 30 returns in a row; a coin without its score is not ranked that day. "Beyond the funding book" is the intercept of a regression of the ranking's daily net result on the funding book's.
**Not fully blind.** Three results already published in this file bear on some of the ten: the 7-day momentum of the same coins had a net Sharpe of −0.63 to −0.75 in 2023–26 (AK), which speaks against MOM3W; the flow in dollars, whose ranking follows small and quiet coins
(rank correlation −0.63 with volume, −0.46 with market cap), had −0.51 to −0.72 (AK), which speaks against SMALL and QUIET; the coins' own momentum of Addendum AC had −0.20. The other six are blind.

**Result (run once, 2026-12-27, `results/rankings_AL.txt`): nothing passes. Gate 1 FAIL ×10, gate 2 FAIL ×10; nothing goes to the account.** 2023–26, runs 1 / 2 / 3 / 4:

| Ranking | net t alone (2.58 needed) | Sharpe before costs | costs a year | net t with the funding book |
|---|---|---|---|---|
| MOM3W | −1.18 / −0.77 / −1.21 / −0.75 | −0.21 / −0.02 / −0.22 / −0.01 | 5.8% | 1.83 / 2.03 / 1.83 / 2.05 |
| SMALL | −2.11 / −2.59 / −2.13 / −2.59 | −0.91 / −1.25 / −0.93 / −1.24 | 2.0–2.3% | 0.69 / 0.66 / 0.73 / 0.67 |
| QUIET | −1.95 / −1.97 / −1.74 / −1.81 | −0.75 / −0.83 / −0.66 / −0.72 | 3.4–3.6% | 0.81 / 1.18 / 1.15 / 1.16 |
| CALM | −0.01 / +0.20 / −0.07 / +0.23 | +0.18 / +0.27 / +0.15 / +0.28 | 2.4–2.8% | 1.91 / 2.20 / 1.87 / 2.17 |
| WILD | −1.07 / −1.03 / −1.01 / −1.00 | −0.35 / −0.38 / −0.32 / −0.36 | 2.4–2.9% | 1.63 / 1.95 / 2.00 / 1.89 |
| MAX | −1.60 / −1.77 / −1.59 / −1.81 | −0.56 / −0.70 / −0.55 / −0.72 | 3.5–3.8% | 1.49 / 1.29 / 1.55 / 1.30 |
| SKEW | −0.25 / **+0.62** / −0.51 / +0.58 | +0.29 / +0.73 / +0.17 / +0.71 | 6.0–6.5% | 1.99 / 3.02 / 1.93 / 3.01 |
| ILLIQ | −1.65 / −1.73 / −1.43 / −1.68 | −0.66 / −0.74 / −0.54 / −0.71 | 2.7–2.9% | 0.88 / 1.28 / 1.42 / 1.38 |
| REVERT | −3.37 / −2.90 / −3.58 / −2.93 | −0.30 / −0.20 / −0.40 / −0.22 | 20.5–21.6% | −0.11 / 0.59 / −0.18 / 0.63 |
| FOLLOW | −2.26 / −2.27 / −2.03 / −2.31 | +0.24 / +0.11 / +0.35 / +0.09 | 20.3–21.5% | 0.99 / 0.83 / 1.37 / 0.83 |
| *funding book alone* | *2.77 / 2.85 / 2.86 / 2.89* | | | |

* **The nearest miss is SKEW:** beside the funding book its t passes 3.0 in runs 2 and 4 (Sharpe +0.09 and +0.06 above the book alone), but it stays at 1.9–2.0 in runs 1 and 3 and lost money in 2021–22 in all four, alone and with the book.
* **Every other ranking makes the funding book worse**, by 0.34 to 1.53 of Sharpe.
* Before costs the ten t run from −2.3 to +1.4, about what ten useless rankings give. SMALL, QUIET and ILLIQ lose through standing positions (−114 to −158%): small coins kept falling behind large ones.
* **My forecast of a best t between 1.5 and 2 was wrong:** I forgot that costs pull all ten down. The conclusion (nothing passes) was right.

**Checked:** a separate Python program, written from the registration, gives the same Sharpe, t, yearly results, standing shares and regressions in the 40 cases, within 0.00001.

**A correction to Part 1.** "And the contract bans it" says too much. Buying after a crash is allowed; what S2.1 and S2.2 ban is living on fills that a real market would not give, which is what a simulated crash offers.

**What else was looked at, without computing a return.** *Open interest and long/short ratios* (free, on Binance's archive): three searches found no study showing that they rank future returns; testing them without one would be fishing. *Probability-sorted portfolio* (Zhang, Ji, Ma & Cao 2026,
https://ideas.repec.org/a/eee/phsmap/v700y2026ics0378437126006473.html): machine learning whose inputs and costs are behind a paywall, and a mix of the signals closed below. *Cross-cryptocurrency predictability* (Guo, Sang, Tu & Wang 2024, https://ideas.repec.org/a/eee/dyncon/v163y2024ics0165188924000551.html):
minute-by-minute trading; the newest measure of such effects, on 15 minutes, is 1.3 bp a trade against 5 bp of the cheapest costs.

**5 whys.**
1. *Why does nothing pass?* After costs no ranking earns more than a Sharpe of +0.33 in 2023–26; one of ten tests needs about +1.3.
2. *Why so little?* The best before costs are +0.73, +0.35 and +0.28, and costs take 2 to 22% a year.
3. *Why so little even before costs, when the papers report large premiums?* They sorted hundreds to thousands of coins, tiny ones included, mostly before 2022. The contract leaves 44 to 107 large contracts, where anybody can compute the same figures from a free file.
4. *Why not go where the premiums were found?* The low-cap clause allows 5% of the balance for all small coins together, and they cost more to trade.
5. *Why keep looking on these days, then?* Because each failure left the impression that the next idea might be the right one. With this batch, 31 crypto tests have used the days of 2021–26: one more success on them would prove little, one more failure teaches little.
   **Root cause: what is missing is no longer an idea, it is days that no test has seen.**

→ **The family "rankings from daily public figures" is closed on these days.** Next: judge the frozen funding book on future days only, with a rule written down before the first of them is read.

## Addendum AM — funding arbitrage between two exchanges, with and without break-even (written 2026-12-27, before any difference between the two exchanges' rates was computed for this test)

**Why now.** The funding book must wait for new days (AL). Meanwhile one part of the owner's request ("crypto arbitrage between two exchanges with break-even") has not been tested. Y traded price gaps and Z spot against perpetual. The form in use today is the **same perpetual on
two exchanges: bought where funding is low, sold where it is high.** The price cancels out, the difference between the two payments remains.

**Documented.** Zhivkov 2026 (https://www.mdpi.com/2227-7390/14/2/346): 26 exchanges, 749 contracts, **eight days**; 17% of the gaps exceed 0.20%, but of the 20 best pairs 8 win and 12 lose, +$22 on average for $10,000 a side, because the gap reverses before it has paid the costs.
He, Manela & Ross (https://arxiv.org/abs/2212.06888): rates of different exchanges move together (0.74).
**What is known from this file:** Bybit pays 84% of what Binance pays on the funding book's positions (AE), so an average gap exists.

**This cannot be done in a prop account.** One account trades on one exchange, and hedging one account against another is banned (S2.A4 b, S2.3). It is judged as the owner's own money, against T-bills, like Y and Z.

**Data (on disk).** 275 contracts with both exchanges' funding and closes, 301,365 contract-days, to 2026-07-14, when the upload's Bybit rates stop.

**Rule.** Every day at 00:00 UTC, for each contract that traded on Bybit on each of the last seven days and trades the next one, with a 30-day median volume ≥ $5M on both exchanges:
* d = average daily funding of Binance minus Bybit over the last **1, 3 or 7 days**;
* **enter** when |d| × 7 ≥ the round trip's cost (a week of the same gap pays for the trade), short on the dearer exchange, long on the other;
* **exit** when d changes sign, or when the contract can no longer be traded;
* 20 places, the largest |d| first, each 1/20 of the capital **on each side** (all places taken: 2× the capital in all);
* **costs 0.065% of every trade** (AI: 0.058 ± 0.007%), four trades per pair: **0.26% per round trip**; check at 0.10%.

**With break-even:** once the pair's result, exit costs included, has reached +0.13% of its amount, it is closed as soon as it falls back to zero or below at a daily close; the contract can come back only after its |d| has been below the entry level.

**Six variants (three windows, with and without break-even). Gate:** in 2023-01-01–2026-07-14, return above T-bills with t ≥ 3.0, and above zero in 2023–24 and in 2025–26.

**Reported:** by period and year, funding, price and costs separately; number of trades, win rate, average win, average loss, average trade, with and without break-even; dollars a year on $20,000 (as in Y); worst day, largest loss of a pair.
**Not measurable here:** an exchange that fails or freezes withdrawals (FTX, OKX in Y), one leg closed by force while the other stays, money tied up on both sides.

**Expectation stated beforehand:** all six fail; win rate 35 to 45%, average trade below zero after costs; break-even cuts the average loss **and** the win rate, and does not improve the average trade.

**Implementation notes (before the run).** `q22 funding-arb` (`funding_arb_cli.rs`), engine and five tests in `funding_arb.rs`. Closes are the last trades of each exchange at 00:00 UTC; a payment made at 00:00 belongs to the day that ends. A pair is held only while both closes, both rates and at least
15 of the last 30 daily volumes on Bybit are known; if a figure is missing the next day, the pair is closed at its last known result. The first day in the book is 2021-06-30 (first result 2021-07-01). Gone, reversed and break-even exits are counted.

**Result (run once, 2026-12-27, `results/funding_arb_AM.txt`): all six variants FAIL.** 2023-01-01–2026-07-14, costs 0.26% per round trip:

| Gap averaged over | Break-even | above T-bills a year (t) | net a year = funding + price − costs | trades | win rate | average win / loss | **average trade** |
|---|---|---|---|---|---|---|---|
| 1 day | no | −8.43% (−13.8) | −3.91% = 9.27 − 0.53 − 12.66 | 3,454 | 23% | +0.57 / −0.27% | **−0.077%** |
| 1 day | yes | −8.66% (−14.8) | −4.14% | 3,478 | 22% | +0.56 / −0.27% | **−0.081%** |
| 3 days | no | −3.24% (−5.9) | +1.28% = 7.86 − 0.87 − 5.71 | 1,562 | 38% | +0.78 / −0.36% | **+0.068%** |
| 3 days | yes | −3.46% (−6.5) | +1.05% | 1,573 | 36% | +0.77 / −0.35% | **+0.057%** |
| 7 days | no | −1.20% (−2.4) | **+3.32%** = 6.89 − 0.65 − 2.93 | 804 | 48% | +1.17 / −0.48% | **+0.311%** |
| 7 days | yes | −1.34% (−2.9) | +3.17% | 816 | 44% | +1.19 / −0.43% | **+0.292%** |

* **It is a real arbitrage, and it pays less than a T-bill.** The 7-day variant earns +3.32% a year before the comparison (t +6.7): **$665 a year on $20,000**, where T-bills paid 4.5%. By year, above T-bills: 2021 (half) **+11.8%**, 2022 −0.6%, 2023 −3.7%, 2024 +1.9%, 2025 −0.6%, 2026 −3.4%
  (net in 2026: +0.24%, $47 a year).
* **Break-even makes the average trade worse in 12 of 12 cases** (three windows, two cost levels, 2021-07–2022 and 2023–26): the average loss shrinks (0.48 → 0.43%), the win rate too (48 → 44%), and the average trade goes from +0.311 to +0.292%.
* **At 0.10% per trade** the 7-day variant is 2.8% a year below T-bills.
* **It is not free of risk.** Worst pair: SOL, 9–17 November 2022 (FTX), **−15.6%**. At midnight on 10 November SOL stood at $11.70 on Binance and $10.61 on Bybit; both exchanges' own archives show the gap, which lasted about ten hours.
* Amounts are at most 2× the capital (1.35× on average). Doubling them would double +3.32%, and also the +0.24% of 2026 and the losses above; nothing here measures an exchange that fails or a leg closed by force.

**Checked:** a separate Python program, written from the registration, gives the 12 daily series within 5·10⁻¹⁰, the same trades and averages.
**Expectation:** right on the gate and on break-even; wrong on the average trade, which I expected below zero (it is above zero with 3 and 7 days, but too small).

**5 whys.**
1. *Why do all six fail?* The best one collects 6.9% a year, leaves 3.6% in costs and price gaps, and T-bills paid 4.5% for doing nothing.
2. *Why is the gap so small?* Because it is watched: 11.8% above T-bills in 2021, below them in four of the five years since.
3. *Why not react faster?* A one-day gap collects more (9.3%) but reverses within days, and trading it costs 12.7%.
4. *Why does break-even not help?* It closes a pair when the price gap has widened, which is when the pair has most to regain. It turns some large losses into small ones and as many winners into nothing.
5. *Why can arbitrage not reach the owner's goal, even when it works?* Its profit is a percentage of **money tied up** on two exchanges. A prop account has no money to tie up: it lends a **loss limit**, on one exchange, and forbids the second leg.
   **Root cause: a prop account pays for carrying a risk well; arbitrage is the art of carrying none.** What suits it is a premium earned for a risk, sized to the loss limit: the funding book, still the only candidate, still unproven.

→ Next: the rule that will judge the funding book on days nobody has seen, written before the first of them is read.

## Addendum AN — the forward test: how the funding book will be judged on days that nobody has seen (written 2026-12-27, before any December 2026 rate, signal, position or result of the book was read)

**Why.** AL's root cause: what is missing is days that no test has seen. AM's: the funding book is still the only candidate that suits a prop account. Its past stands just under the owner's bar (t 2.77 to 2.89) after 32 crypto tests; no further work on those days can settle it.

**What is judged.** The book of Addendum AJ, first run, frozen: perpetuals of Binance that also trade on Bybit, chosen at each month's end (listed 90 days, 30-day median volume ≥ $5M on both, market cap known and ≥ $100M, outside the Innovation Zone); bought: the 30% with the lowest seven-day funding, sold: the 30%
with the highest; weights 1/volatility; seven daily tranches; 0.75% a day; at most 1.9×; 20% band; out for the day at −3%; costs 0.10% (0.20% on a stop). **Changing any of these restarts the clock.**

**On which data.** The same public archives, from **2026-12-01**. The upload with Bybit's own rates stopped in July 2026: where it has nothing, Binance's price and rate stand in, and **only 80% of the funding received is credited** (Bybit paid 84% of Binance's in AE, 90% range 80 to 87%); all of what is owed is charged.

**The rule.** At each month's end from day 90 (2027-02-28) to 2029-11-30, with n = the number of new days and t = the t of their average daily net result, **the past not counted**:
* **PROVEN** if t ≥ 1.92 × (1095/n)^¼ (3.59 on day 90, 3.01 on day 182, 2.53 on day 365, 2.12 on day 731, 1.92 at the end);
* **DEAD** if t ≤ −1.5;
* otherwise **OPEN**. The first of the two events decides. Still open on 2029-11-30: not proven, the book is dropped.

**What this rule can do** (its 34 looks simulated with the daily results of 2023–26, their average replaced):

| The book's true Sharpe | proven (median day) | dead | still open after three years |
|---|---|---|---|
| 0 (no edge) | **5%** (640) | 36% | 59% |
| 0.35 | 12% (670) | 22% | 66% |
| 0.7 | 27% (670) | 13% | 60% |
| 1.0 | 44% (670) | 8% | 48% |
| 1.4 (as measured) | 69% (609) | 4% | 27% |
| 2.0 | 92% (487) | 2% | 6% |

A rule that adds the new days to the past and asks for t ≥ 3.0 was rejected: it would declare a useless book proven 37% of the time, because the past already carries it to the edge.

**What it does not promise.** Three years are not enough to see a small edge: at a true Sharpe of 0.7, the most likely end is "still open". A faster proof does not exist for one book of this volatility; anybody who offers one is counting the past twice.

**Tool:** `q22 forward`. It first recomputes 2020–26 and shows that the book is still AJ's, then judges the new days. The same function can be run from an older date (`--from`), as an example, not as evidence.

**Expectation stated beforehand:** returns fall by 26 to 58% outside the sample that made them known (McLean & Pontiff 2016, https://doi.org/10.1111/jofi.12365), and this book was chosen after about twenty other tests. I expect a true Sharpe near 0.7: about one chance in four of a proof, one in eight of a death, and otherwise an open question.

### Correction of Addendum AN (2026-12-27, still before any December 2026 rate, signal, position or result of the book was read)

**How the error showed.** Tried as an example from 2023-12-01, the rule above said DEAD on 2024-02-29, just before the book's best years. On the first of each month from 2021-07 to 2025-11, 53 real starts, it says dead 28 times (every start from 2021-11 to 2024-02), proven 21 times (every start from 2024-03 on), open 4 times.
A rule whose verdict depends on the month it starts is measuring phases, not the book.

**What was wrong: it takes the days for independent.** My simulation used blocks of 10 days. The book moves in phases of months. Variance of its results over q days ÷ q × variance of a day (1 = independent days; in brackets, what shuffled days reach 5% of the time):

| | 10 days | 30 | 60 | 90 | 180 |
|---|---|---|---|---|---|
| 2021-07–2026-11 | 1.10 (1.12) | 1.21 (1.25) | **1.46** (1.38) | **1.73** (1.51) | **2.74** (1.75) |
| 2023–2026-11 | 1.09 (1.13) | **1.28** (1.27) | **1.66** (1.41) | **2.05** (1.50) | **3.39** (1.81) |

By quarter, % of the balance: 2021 Q3 +5, +10 | 2022 −3, −4, −4, −6 | 2023 +4, −4, −8, −1 | 2024 −17, −2, **+14, +18** | 2025 **+14**, 0, **+9, +4** | 2026 **+20, +16, +2, +11** (two months). A quarter resembles the next (correlation +0.46). **Ten quarters lost 45% in all, then ten won 108%.**
It is documented for carry: its bad and its good stretches ("drawdowns" and "expansions") last (Koijen, Moskowitz, Pedersen & Vrugt, https://www.nber.org/papers/w19325).

**What it changes, first for Addendum AJ.** Its t of 2.77 to 2.89 (2023–26) took the days for independent. Allowing for the phases (Newey & West, lag of 90 days) it is **2.01 to 2.05**; with whole quarters 1.73 (15 quarters), and 1.57 since 2021 (21 quarters). A useless book of the same shape reaches 2.77 in 2.9% of cases,
not 0.28%. "Just under the bar" was too kind: **the evidence is about t = 2.** The same holds for every t given for this book since Addendum AD.

**And for the rule.** With phases of 90 days it would call a useless book proven in **17 to 19%** of cases, not 5%.

**The corrected rule.** Same book, same data, same looks (month ends from 2027-02-28 to 2029-11-30), same first event:
* **PROVEN** if t ≥ **2.75** × (1095/n)^¼ (5.14 on day 90, 4.31 on day 182, 3.62 on day 365, 3.04 on day 731, 2.75 at the end);
* **DEAD** if t ≤ **−2.0**; otherwise **OPEN**; still open on 2029-11-30: not proven, dropped.

| The book's true Sharpe (phases of 90 days) | proven (median day) | dead |
|---|---|---|
| 0 (no edge) | **5%** (821) | 34% |
| 0.7 | 24% (762) | 19% |
| 1.0 | 35% (701) | 13% |
| 1.4 (as measured) | 51% (640) | 8% |
| 2.0 | 76% (548) | 3% |

Error with phases of 180 days: 6%; with independent days: 0.7%. **Even a book as good as this one looked has one chance in two of being proven in three years.**

**What an evaluation is worth when the phases are kept** ($579, contract of Addendum AA, plug-in values, 2023–26; a separate Python program that gives +$12,044 where Rust gives +$12,058 with the usual blocks of 20 days):

| Blocks | the book | the same book with its average removed | EV above zero in resampled histories |
|---|---|---|---|
| 20 days | +$12,044 | +$1,619 | 100% |
| 90 days | +$14,513 | **+$3,253** | 99% (90% range +$2,184 … +$32,581) |
| 180 days | +$16,440 | +$3,660 | 100% |

The expected value stays positive, and that says less than it seems: **with long phases, even a book without any edge has a positive expected value on paper**, since the fee caps the loss while a lucky phase is paid several times. The firm's terms (S2.9) exclude strategies that live on this, and no firm can stay in business if
the model is right for everybody. What counts is the difference between the two columns, and it rests on ten good quarters.

## Addendum AO — are the phases of the funding book those of the altcoin market? The same book with equal betas on both sides (written 2026-12-27, before the book's link with the market was measured or any of its results was computed)

**5 whys of Addendum AN.**
1. *Why is the evidence only t = 2?* The profit comes in phases: ten quarters lost 45%, the next ten won 108%.
2. *Why would a book with as many dollars bought as sold move in phases?* Equal dollars cancel the market only if both sides follow it equally.
3. *Why would they not?* The coins with the highest funding are those that leveraged buyers crowd into: they should rise more in a rally and fall more in a slump. The book sells them. And weights in 1/volatility put much of a side in BTC or ETH whenever they are in it, which move less than the others.
4. *Why does it matter?* If so, the good phase since July 2024 is partly a fall of altcoins that the book was short of, not the payment I thought I was measuring. For carry in general, bad stretches coincide with market-wide episodes (Koijen, Moskowitz, Pedersen & Vrugt, https://www.nber.org/papers/w19325).
5. *Why was it not seen?* No addendum measured the book's link with the altcoin market.
   **Root cause to test: an unhedged market exposure.**

**The remedy, one variant.** Frazzini & Pedersen (*Betting against beta*, https://www.nber.org/papers/w16601): bring both sides to the same beta.
* Market: the equal-weighted daily return of the contracts the book may hold (chosen the day before).
* Beta of a contract: slope of its daily returns on the market's over the last 60 days (at least 40 known, otherwise 1), shrunk as in the paper: 0.6 × slope + 0.4.
* After every close, the long side and the short side of AJ's book are each multiplied by a constant such that their betas are equal and the total size is unchanged. Nothing else moves: same coins, same tranches, 0.75% a day, 1.9×, costs, stop.

**Measured in AJ's four runs**, original and hedged: result by period and by quarter; Sharpe; t for independent days, and **t allowing for phases (Newey–West, 90 days)**; variance ratio over 90 days; correlation with the altcoin market and with BTC, by day and by quarter; value of an evaluation.

**Gates.**
1. *The cause:* in the four runs, 2023–26, the variance ratio over 90 days falls to 1.5 or less (it is 2.05).
2. *The owner's bar:* t allowing for phases ≥ 3.0 in 2023–26, and a net result above zero in 2021-07–2022, in the four runs.
3. *Which book is judged on future days:* the hedged one takes the place of AJ's in Addendum AN only if gate 1 passes and its phase-proof t is higher in both periods in the four runs. No December day has been read, so the clock loses nothing.

This is the 33rd crypto test and these days have been read many times: a pass on gate 2 would be a reason to judge the hedged book on new days, not a proof.

**Expectation, stated beforehand:** the book is short of the altcoin market (correlation by quarter around −0.5), hedging takes away part of the phases and part of the profit; gates 2 and 3 fail.

**Implementation notes (before the run).** `q22 even-betas` (`betas_cli.rs`); `market`, `beta`, `even_betas` in `premia.rs`, `newey_west_t`, `variance_ratio` in `phases.rs`, all with tests. Prices are the book's (Bybit's, Binance's in the holes). Quarters count when they have more than 80 days. The betas are recomputed after
every close, so the sides are resized a little every day; the 20% band of the frozen book decides what is traded.

**Result (run once, 2026-12-27, `results/betas_AO.txt`): gates 1, 2 and 3 FAIL.** 2023–26, first run (the other three say the same):

| | bought at a beta of | sold at a beta of | net a year | t, days independent | **t, phases allowed for** | variance ratio 90 d | 2021-07–2022 |
|---|---|---|---|---|---|---|---|
| AJ's book | 0.94 | 0.98 | +20.7% | 2.77 | **2.01** | 2.05 | −0.7% |
| equal betas | 0.94 | 0.98 | +19.7% | 2.66 | **1.91** | 2.10 | −3.3% |

* **My hypothesis was wrong.** The two sides already had the same beta. Evening them out changes almost nothing (the two books' days have a correlation of 0.97), and takes a little from both the result and the t.
* The book's link with the altcoin market is weak: correlation −0.22 by day, −0.21 by quarter (BTC −0.17 and −0.35) in 2023–26.
* **Where the good phase is:** in 2023–24 the book received 7.4% of funding a year, paid 8.8% of costs and gained 3.7% on prices; in 2025–26, 11.2%, 7.5% and **36.2%**. The payment is steady; the price part comes in phases.
* The deepest loss from a high, positions sized on the initial balance, is **53.5% of the balance over the whole history** (2022-02-06 to 2024-05-29) and 42.1% inside 2023–26 (2023-01-24 to 2024-05-29), the figure given in AJ: an account that must stop at −10% goes through several evaluations in such a stretch. *(Corrected 2026-12-27: this line first said that the two figures differed by compounding. They differ by period; with compounding they are 42.9% and 35.2%. Recomputed from AJ's daily results.)*

**Checked:** a separate Python program (its own market, betas, weights and simulation) gives both books within 5·10⁻⁸ a day in the four runs, and the same t.
**Expectation:** right on gates 2 and 3, wrong on the cause (I expected a correlation of −0.5 by quarter and a book short of the market).

**5 whys.**
1. *Why did hedging change nothing?* There was nothing to hedge: 0.94 against 0.98.
2. *Why did I expect a gap?* I thought of coins with a high funding as nervous ones. Weights by 1/volatility (Addendum AF) had already taken that away.
3. *Then where do the phases come from?* From prices of crowded coins against uncrowded ones: +3.7% a year in 2023–24, +36.2% in 2025–26, while the funding hardly moved.
4. *Can that be removed?* Not by a hedge: it is the premium itself.
5. *Then what can be done with a premium that comes in phases?* Wait long enough (Addendum AN), or follow them.
   **Root cause: the phases belong to the premium.**

### Measured next, without a gate: is the book better after it has done well? (written before computing it)

Premia in stocks are: 0.52% a month on average after a year of gains, 0.02% after a year of losses (Ehsani & Linnainmaa, *Factor momentum and the momentum factor*, https://www.nber.org/papers/w25551); after one good month too (Arnott, Clements, Kalesnik & Linnainmaa). In crypto it holds for some premia only, those of size and volatility
(Fieberg, Liedtke, Metko & Zaremba 2023, https://ideas.repec.org/a/taf/quantf/v23y2023i12p1853-1869.html).
* For the frozen book (first run, always held on paper): average net result of a day when the sum of the 365 days before it is above / below zero, then of the 30 days before it; number of changes of state; difference and its t allowing for phases.
* Value of an evaluation started on each fifth day, on the real days that follow (at most 365 of them), by state on the day it starts.
* **This cannot be a test.** I have already seen the quarters above, and a state that lasts a year changes a handful of times in five years. It can only say whether the documented rule fits: it would then be a rule of prudence for the day one buys an evaluation, not evidence for the book.
* **Expectation:** better after a good year and after a good month, with fewer than ten changes of state for the year, and a t under 3 for both.

**Measured (2026-12-27; first run, the third run in brackets):**

| State before the day | days | average result a year | changes of state | difference, t allowing for phases | an evaluation bought in that state, followed for 365 real days |
|---|---|---|---|---|---|
| after a good year (365 days) | 813 | **+33.9%** (+34.9) | 18 | +2.30 (+2.36) | 89 starts: +$12,756, paid 82% |
| after a bad year | 801 | −1.8% (−1.8) | | | 161 starts: +$5,346, paid 34% |
| after a good month (30 days) | 1,126 | **+33.1%** (+30.4) | 90 | +3.80 (+2.57) | 162 starts: +$7,967, paid 54% |
| after a bad month | 823 | −10.4% (−5.3) | | | 155 starts: +$4,311, paid 26% |

The documented rule fits. For the year there is in truth one long bad stretch (2022-10 to 2024-11) and one long good one (since 2024-12), which proves nothing. For the month, two books that are almost the same give 3.8 and 2.6: the figure is fragile. Expectation: right on the direction and on the small number of real changes for the
year (18, most of them of one day around zero), wrong on the first run's month (3.8, above 3).

## Addendum AP — the funding book held only after it has done well on paper (written 2026-12-27, before the results of such a book were computed)

**Why.** AO's root cause: the phases belong to the premium, so they can only be followed. In a prop firm's evaluation, waiting is free (no time limit; one small trade closed every 30 days keeps the account), while the bad stretches are what kills evaluations.

**Rule.** The paper book is AJ's, always held, with its costs. After every close, the account holds exactly the same positions if the sum of the last **L** daily results on paper is above zero, and nothing otherwise. **Two values, both from the papers above: L = 30 days (one month) and L = 365 days (one year).** Nothing is held until L results exist.
Everything else is frozen: 0.75% a day, 1.9×, 0.10% on everything traded (going in and out included), stop at −3%.

**Measured in the four runs**, against AJ's book on the same days: result, share of days in the market, t for independent days and allowing for phases, variance ratio, by period and by quarter; value of an evaluation (blocks of 20 and 90 days, with and without the average; real history).

**Gates, for each L.**
1. *The owner's bar:* t allowing for phases ≥ 3.0 in 2023–26 and a net result above zero before 2023, in the four runs.
2. *Useful to the account:* in the four runs, 2023–26, an evaluation is worth more than with the book always held, after taking away what the same book is worth without its average (blocks of 90 days).
3. If a value of L passes gate 2 and has a higher phase-proof t than the book always held in both periods in the four runs, it becomes a **second candidate** of the forward test (Addendum AN), and the 5% of error is shared between the two.

**What a pass would not mean.** I had seen the quarters, then the table above, before writing this: these days cannot confirm the rule, only show what it costs and whether it is worth judging on new days. No December day has been read.

**Expectation, stated beforehand:** L = 30 keeps the result of 2023–26 with fewer days in the market (t for phases around 2.5), loses part of it to going in and out, and improves 2021–22 a little; L = 365 has a higher t than AJ's in 2023–26 thanks to one long pause. Gate 1 fails for both, gate 2 passes for at least one.

### Result of Addendum AP (run once, 2026-12-27; `q22 follow`, `results/follow_AP.{txt,json}`)

**Gates: 30 days: 1 FAIL, 2 PASS, 3 FAIL. 365 days: 1 FAIL, 2 FAIL, 3 FAIL. Neither becomes a second candidate; the forward test keeps its single book.**

| 2023–26, t allowing for phases | run 1 | run 2 | run 3 | run 4 |
|---|---|---|---|---|
| always held | 2.01 | 2.01 | 2.02 | 2.05 |
| after a good month | 3.11 | 3.72 | **2.60** | 3.54 |
| after a good year | 3.36 | 2.43 | 3.38 | 2.46 |
| **before 2023, net a year** (from 2021-07-31): always held | −1.7% | +2.9% | −1.4% | +2.9% |
| after a good month | +1.0% | **−6.6%** | +1.8% | **−6.6%** |
| after a good year (from 2022-07-01; always held −19 to −33%) | −18.3% | −27.2% | −17.3% | −27.2% |

* What an evaluation is worth above the same book without its average (2023–26, blocks of 90 days): always held +$11,486 / +13,203 / +11,843 / +13,620; after a good month **+$18,387 / +22,690 / +13,654 / +21,696**; after a good year +15,660 / +12,114 / +16,663 / +12,570. The deepest loss of 2023–26 falls from 40–43% to 10–14% (month) and 10–17% (year).
* **Checked:** a separate Python program gives the eight books within 5·10⁻⁸ a day, and the same t.
* **Expectation:** right on gate 1 (fails for both) and gate 2 (passes for one); wrong on two points: the month's t was higher than I said (2.6–3.7, I said 2.5), and before 2023 it is worse in two runs, not "a little better".

**5 whys.**
1. *Why does the monthly rule fail?* Before 2023 it loses 6.6% a year in two runs out of four, where the book always held makes 2.9%; and 2023–26 is under 3 in the third run.
2. *Why does it look so good in 2023–26 then?* Because of 2023–24 only: the days it stays out had lost 21 to 28% there. In 2025–26 the days it stays out had **gained** 3.5 to 20.7%.
3. *Why only there?* The link of one month's result with the next is +0.24 to +0.31 in 2023–24, but +0.01 to +0.04 in 2021–22 and −0.06 to −0.09 in 2025–26. The papers say the same: in crypto, only the premia of size and volatility follow themselves (Fieberg et al. 2023), and carry is neither.
4. *Why did I want to follow the phases at all?* Because the book makes one long bet: five and a half years hold two or three phases, whatever the number of days.
5. *Why does it make one long bet?* Funding is a slow signal: the same coins stay crowded for weeks, and what they do next depends on one crowd.
   **Root cause: too few independent bets.** A rule about phases cannot be judged on two phases; no more rules will be put on this book. What is missing beside it is a source made of **many short bets that do not depend on one another**, each large enough to pay for its two trades.

## Addendum AQ — arbitrage inside ONE account: two coins that move together, with and without break-even (written 2026-12-27, before any pair was formed or any return of one was computed)

**Why.** AP's root cause: too few independent bets. And the owner asked for arbitrage, "correlation of two instruments" and break-even: between two exchanges it cannot be done on a prop account (AM), but **buying one coin and selling another in the same account can** (HyroTrader allows hedging inside one account). It has not been tested on coins.

**Documented, and the sources disagree:**

| Study | Market | Result after costs |
|---|---|---|
| Tadi & Witzany, https://arxiv.org/abs/2305.06961 | 20 Binance perpetuals, hourly, 2021-01–2023-01, 3 weeks of formation, 1 of trading | +25 to +37% a year, Sharpe 0.5 to 1.0, at 0.04% per trade |
| Tadi & Kortchemski, https://arxiv.org/abs/2109.10662 | BitMEX, 39 weeks | Sharpe 6.6 to 7.9, but 26 to 35% of the profit is the exchange's rebate on waiting orders |
| Fil & Kristoufek 2020, https://ieeexplore.ieee.org/document/9200323 | coins, distance method | −0.07% a month on daily prices, +11.6% on 5-minute prices; "highly sensitive" to costs |
| Pindza & Mba 2026, https://doi.org/10.3934/QFE.2026016 | 10 Binance perpetuals, hourly, 2021–2023 | negative: average trade +0.15% before costs, −0.12% of costs, −0.18% of funding |
| Vine 2026 (not refereed), https://bryanvine.github.io/alpha-research/paper3.html | 210 pairs that passed the test in the past | lose afterwards **even before costs** (Sharpe −0.87) |

**Rule (nothing of it was chosen on this file's results).** Contracts: those the frozen book may hold (AJ, first run), Bybit's prices. Every Monday 00:00 UTC:
* *Formation:* the last 504 hourly closes (three weeks). *Trading:* the 168 hours that follow (Tadi & Witzany). At most **20 pairs** (Gatev, Goetzmann & Rouwenhorst 2006), a contract in one pair only.
* **Cointegration:** ln A on ln B (Engle–Granger, both directions, the stronger kept), Dickey–Fuller test with one lag on the residual, kept under −3.35 (5%) with a slope between 1/3 and 3, the most negative first. Gap = residual ÷ its deviation in formation.
* **Distance:** the 20 pairs with the smallest sum of squared differences between prices divided by their first value; equal dollars. Gap = difference of the two logs since Monday 00:00 ÷ the deviation of the difference in formation (as in Gatev et al.).
* **Enter** when |gap| ≥ 2: sell the dear one, buy the cheap one. **Leave** when the gap crosses zero, at the end of the week, or when a contract may no longer be traded. A decision taken at an hour's close is **carried out at the next hour's close** (one hour late: a last price that is out of date would otherwise invent a profit, Vine).
* **Costs 0.10%** of everything traded (0.20% of the pair's size per round trip); funding of both sides, a day's funding shared over its 24 hours.
* **With break-even:** once the result, exit costs included, has reached half of the way to the target, the pair is closed as soon as it is back to zero or below at an hourly close; it can be opened again only after |gap| < 2.
* Size: each pair the same risk (1 ÷ its daily deviation in formation); the book at 0.75% a day (as AF), 1.9× at most.

**Four variants** (cointegration, distance; with and without break-even), 2021-07-01 to 2026-11-30, AJ's first run. The three other runs only if a variant passes.

**Gates.**
1. *The owner's bar:* t allowing for phases (Newey–West, 90 days) ≥ 3.0 in 2023–26, and a net result above zero in 2021-07–2022.
2. *Beside the funding book* (half of the risk each): t allowing for phases higher than the funding book's alone in both periods.

**Reported:** by period: trades, win rate, average win, average loss, average trade, before costs, funding, hours held, exits by reason; the owner's question, trade by trade: does break-even improve the average trade? The cost at which the average trade would be zero; the same without the hour of delay; the same rules on pairs drawn at random (100 draws);
liquid pairs against less liquid ones; value of an evaluation.

**Expectation, stated beforehand:** the four variants fail. Average trade before costs between −0.1% and +0.2% of the pair's size, below zero after costs; random pairs do about as well; break-even cuts the average loss and the win rate and does not improve the average trade. This is the 35th test on these days.

**Implementation notes (before the run).** `q22 coin-pairs` (`coin_pairs_cli.rs`), engine and four tests in `coin_pairs.rs`. The contracts are the frozen book's members that may be held at the Sunday's close and have their 504 hourly closes (Bybit's; Binance's in the holes). Both rules measure the gap on logs. A pair is also closed at the daily close after
which one of its contracts may no longer be held. A break-even exit is decided at an hour's close and carried out an hour later, like the others; half of the way is counted from the gap at which the pair was opened. The book's scale comes from its own past days, costs included, and applies to a whole day; the 1.9× limit uses the largest size open in the last
30 days; the 3% daily stop is not applied, the days concerned are counted. Unknown funding: what is bought pays 0.03% a day, what is sold receives nothing.

### Result of Addendum AQ (run once, 2026-12-27; `q22 coin-pairs`, `results/coin_pairs_AQ.{txt,json}`)

**The four variants FAIL both gates, by far.** 282 weeks, 67 contracts to choose from on average. In % of the pair's size, both sides together; 2023–26:

| | trades | win rate | average win / loss | before costs (price + funding) | costs | **average trade** | the book, a year | t, phases allowed for |
|---|---|---|---|---|---|---|---|---|
| cointegration | 4,966 | 58% | +2.11 / −3.49% | **−0.01%** | −0.20% | **−0.211%** | −29.3% | −4.61 |
| with break-even | 5,537 | 54% | +1.94 / −2.68% | 0.00% | −0.20% | **−0.199%** | −31.7% | −5.31 |
| distance | 4,440 | 58% | +1.97 / −3.16% | **−0.01%** | −0.20% | **−0.207%** | −25.5% | −3.72 |
| with break-even | 4,853 | 53% | +1.85 / −2.52% | +0.01% | −0.20% | **−0.188%** | −27.7% | −4.00 |
| *pairs drawn at random* (first rule; the second gives −0.240) | | | | −0.05% | −0.20% | *−0.249%* (90% of draws −0.37 to −0.09) | | |

2021-07–2022: average trade −0.191, −0.255 with break-even, −0.246, −0.298 with break-even; random pairs −0.275 and −0.062 (90% of draws −0.46 to −0.06 and −0.32 to +0.20).

* **More than half of the trades win, and there is nothing to win:** the gains are smaller than the losses, before costs it adds up to zero. Even free of any cost, nothing would remain (the cost at which the average trade makes nothing: between −0.05% and +0.01% of what is traded).
* **Choosing the pairs with a test on the past does no better than drawing them.** Liquid pairs do no better than the others (−0.003 and −0.005%; +0.024 and −0.025%). Trading at once instead of an hour later adds 0.03 to 0.07%, a third of the costs at most.
* **Break-even, once more:** the average loss falls (3.49 → 2.68%), the win rate too (58 → 54%), and the pair is free to trade again: 9 to 12% more trades, each at 0.20%. Average trade: worse in 2021–22, better by 0.01 to 0.02% in 2023–26. Week by week, the sum changes by −0.58% of a pair (t −1.25) and −0.28% (t −0.89) over the whole period: no help.
* An evaluation is worth −$561 to −$577, that is, the fee is lost.

**Checked:** a separate Python program (its own regressions, tests, choice of pairs and trades) finds the same 24,779 trades, except one opened an hour later because of a rounding; daily results within 10⁻⁷ (6·10⁻⁵ for that one).
**Expectation:** right on the gates, on the average trade before costs, on random pairs. Wrong on one point: in 2023–26 break-even does improve the average trade, by 0.01 to 0.02%.

**5 whys.**
1. *Why do the pairs lose?* The average trade makes nothing and costs 0.20%.
2. *Why nothing, when 58% win?* A gap that closes brings 2%, one that widens until Sunday takes 3.5%: that is what two prices without a link do.
3. *Why no link, when the test found one?* 67 contracts make 2,211 pairs; at 5%, more than a hundred pass by luck alone every Monday, and 20 are kept. Drawing lots does as well.
4. *Why does the gap not close by itself?* Nothing forces two different coins to be worth the same. The same coin on two exchanges, or a contract and its coin, can be delivered against each other; these two cannot.
5. *Why not use the gaps that are forced to close?* They need money on two exchanges (Y, AM) or the coin itself (Z), which a prop account does not have.
   **Root cause: a gap that nothing forces to close is not an arbitrage, it is two bets.** The question that remains: in ONE account, are there two contracts on **the same thing**?

## Addendum AR — the same thing twice on one exchange: gold against gold, ETH/BTC against ETH and BTC (written 2026-12-27, before any price or rate of these contracts was read, except the published averages below)

**Why.** AQ's root cause: only a gap that something forces to close is an arbitrage. In one Bybit account there are contracts on the same thing: **gold three times** (PAXG since 2022-03, XAUT since 2025-04-03, XAU since 2026-03-09), and **ETHBTC** (since 2024-06-07) beside ETH and BTC.

**Not for a prop account.** HyroTrader allows hedging inside one account (§10.2A(a), S2.A4(a)), but forbids "opening opposing positions in the same or a substantially correlated instrument within a single Trading Account in order to neutralise risk while satisfying an activity, volume, trading-day or **profit requirement**" (§10.2(i); S2.3 says the
same). Selling gold against gold to reach the target without risk is what this sentence describes. **Whatever the result, it will not be proposed for an evaluation.** It is measured as the owner's own money, like Y, Z and AM. (The funding book is another matter: different coins, a real risk, a deepest loss of 42 to 54%.)

**Documented.** Average funding a year, April 2025–April 2026: PAXG 5.8%, XAUT 12.4% (Blockworks Advisory, https://blockworks.com/insights/ethena-gold-basis), or 3.6% and 5.1% (Kairos, quoted there): a gap of 1.5 to 6.6% a year between two contracts on the same metal.

**Data.** Bybit's own hourly prices and funding (`rogerdehe/klines-bybit`), to 2026-07-14.

**Measured (no gate: a one-off analysis).**
1. Funding a year of each contract; moves of the price gap: deviation a day, largest gap, worst day.
2. AM's rule as it is: sell the contract that pays the most, buy the one that pays the least, when the average gap of the last **7 days** pays for the round trip in a week; and a slower one: **30 days**, paid in a month. Out when the average changes sign. 0.065% per trade: 0.26% per round trip for gold, 0.39% for ETHBTC (three contracts). With and without break-even (as in AM: from +0.13%).
3. A year, one side = the capital, against T-bills; t; trades, win rate, average trade.
**Expectation:** a funding gap of 2 to 6% a year on gold, after costs about what T-bills pay; next to nothing on ETHBTC; break-even does not help. Fifteen months of gold cannot prove anything.

**Result (run once, 2026-12-27; a separate one-off program, printed figures only).** Bybit, to 2026-07-14.

| what is sold against what is bought | period | average gap of funding a year | price of the pair a day | rule | net a year | T-bills | trades, win rate, average trade |
|---|---|---|---|---|---|---|---|
| gold (PAXG, XAUT, XAU) | 2025-04 → 2026-07 | XAUT–PAXG −1.0%, XAU–PAXG −5.1%, XAU–XAUT −2.0% | ±0.11 to 0.14% (worst −1.18%) | 7 days | **−2.00%** | 3.83% | 8, 38%, −0.316% |
| | | | | 7 days, break-even | −2.16% | | 8, 25%, −0.341% |
| | | | | 30 days | **+0.97%** | 3.81% | 5, 80%, +0.232% |
| | | | | 30 days, break-even | −1.67% | | 11, 9%, −0.182% |
| ETHBTC against ETH and BTC | 2024-06 → 2026-07 | +5.2% | ±0.14% (worst −0.51%) | 7 days | +1.51% | 4.12% | 10, 60%, +0.315% |
| | | | | 7 days, break-even | +0.95% | | 11, 36%, +0.179% |
| | | | | 30 days | **+6.37%** | 4.08% | 3, 67%, +4.291% |
| | | | | 30 days, break-even | +6.16% | | 4, 50%, +3.114% |

* **Gold against gold loses to T-bills** by 2.8 to 6.0 points a year. The gap of funding changes sign too often: XAUT–PAXG paid −3.9, −3.3, +1.3, +3.3 and −3.2% a year in the five quarters since April 2025.
* **ETHBTC did pay, for one year.** Net +12.4% a year until 2025-07-14 (t 2.4 above T-bills), +0.2% since. The gap was +10.0, +12.0, +7.7, +6.2% a year in the first four quarters, then +0.5, −1.7, +0.9, +0.7. Two costs are not in these figures: levelling three contracts whose prices move apart (up to 1.5% a year at 0.065%), and the spread of a contract that trades about 1 million dollars a day.
* **Break-even made the result worse in four cases out of four.**
* On Bybit XAUT paid 4.7% a year from April 2025 to April 2026: near Kairos's 5.1%, far from Blockworks's 12.4%.

**Expectation:** wrong on both. Gold paid less than I thought, ETHBTC more, for a year. Right on break-even.

**5 whys.**
1. *Why does gold against gold not pay?* The gap is small (1 to 5% a year on average) and changes sign, and each change costs 0.26%.
2. *Why is it small?* The same metal on the same exchange: one account and no transfer are enough, so many can close it.
3. *Why did ETHBTC pay for a year?* The contract was new, and small: about a million dollars a day. It stopped in the summer of 2025.
4. *Why does it always end like this?* Y: the gaps between exchanges fell from 7% of the minutes in 2020 to 0.001% in 2026. Z: spot against perpetual pays what T-bills pay since 2023. AM: two exchanges, 3.3% a year. AR: the same. What carries no risk is taken by those with the lowest fees and the fastest machines.
5. *What is left to somebody without these?* Being paid for a risk that others do not want.
   **Root cause: arbitrage pays for being cheap and fast; we are neither. A prop account pays for carrying a risk.**

**The search for arbitrage ends here**: across exchanges (Y), spot against perpetual (Z), funding across exchanges (AM), pairs of coins (AQ), the same thing twice (AR). Break-even made the average trade worse in 12 cases out of 12 in AM and 4 out of 4 here; in AQ it moved it by hundredths of a percent, up in 2023–26 and down in 2021–22. No rule passed its gate thanks to it.

## Addendum AS — the oldest premium: US shares, held at constant risk in the account that lets them be held, alone and next to the funding book (written 2026-12-27, before any return, funding rate of a share contract on Bybit, or value of an evaluation was computed for it)

**Why.** AR's root cause: a prop account pays for carrying a risk. The best documented payment for a risk is that of shares, and this file never offered it to a prop account, because Lucid and Topstep want everything closed each evening (Addendum K: "the ETF legs … need a personal account").
**HyroTrader does not:** overnight and weekend positions are allowed, and SPY, QQQ, gold, silver and oil are on its list as USDT perpetuals ("SPY for the S&P 500 … plus more than 60 other ETFs"). AC tested them with a trend rule, long and short. Never simply held.

**Documented.** Harvey, Hoyle, Korgaonkar, Rattray, Sargaison & Van Hemert 2018 (https://people.duke.edu/~charvey/Research/Published_Papers/P135_The_impact_of.pdf): US shares since 1926, Sharpe 0.40 held as they are, **0.48 to 0.51 at constant risk**. Moreira & Muir 2017 (JF) say the same. Stocks against bills over 125 years and many countries:
UBS Global Investment Returns Yearbook (https://www.jbs.cam.ac.uk/2025/report-stocks-have-far-outperformed-over-the-past-125-years/).
**Gold is left out:** its long-run real return is close to zero and lower after a high real price (Erb & Harvey 2013, https://www.nber.org/papers/w18706). It is no documented premium, and I know that it rose a lot in 2023–26. **Bonds are left out:** TLTUSDT trades 0.09 M$ a day on Bybit. SPYUSDT trades 7.6 M$ on a weekday (median of 90 days; 21 M$ in December), QQQUSDT 25 M$.

**The book SHARES.** Always long the US market. Position = wanted risk ÷ RiskMetrics volatility (λ 0.94), at most 1.9× the balance; traded when it is 20% away from its target; out for the day at −3%; 0.75% of risk a day; 0.10% per trade (0.20% on a stop). The settings of AJ, nothing chosen here.
**What a long pays:** the T-bill rate **+ 1% a year** (AC's rule; the return used counts dividends, because a fair funding rate is the bill rate minus the dividend).

**Data.** Return of the whole US market above bills, daily, 1926-07-01 to 2026-10-30 (Kenneth French's library). Lows and highs of the day: S&P 500 since 1962 (Yahoo); before, only the close is known. With the funding book: SPY's own prices, 2021-07 to 2026-11, in the same simulation (AC's engine), Bybit's prices and funding, AJ's four runs. BOTH = half of the variance each (AC, AH, AK).

**Gates.**
1. **The premium, after the contract's costs:** t ≥ 3.0 over the hundred years, phases allowed for (Newey–West, 90 days).
2. **The account:** an evaluation ($579, contract of AA, blocks of 90 days) is worth more than its fee, and more than with the same book without its average, over the hundred years **and in at least 8 of the 10 decades** (1927–36 … 2017–26).
3. **Together:** in the four runs the t of BOTH, phases allowed for, is above the funding book's over 2021-07 to 2026-11, above 3.0 in 2023–26, and BOTH does not lose in 2021-07–2022.

**1 and 2 pass:** SHARES is the first source in this file with that much evidence behind it. **3 passes as well:** BOTH becomes a second frozen candidate, judged on new days by AN's rule, with its own clock. **3 fails on the 3.0 only:** BOTH is followed without replacing the funding book. **1 or 2 fails:** dropped.

**Reported without a gate:** what SPYUSDT and QQQUSDT longs really paid (Binance to November 2026, Bybit to mid-July 2026), against the rule above, and how well the contract follows the ETF; financing at +3% and +5%; every decade; 1987-10-19 and the other worst days; the same without constant risk (1× the market); one payout only; QQQ instead of SPY in BOTH; gold added.

**Expectation stated beforehand.** Everybody knows that US shares rose, so gate 1 is no discovery: Sharpe 0.40 to 0.45 after costs, t about 4. Gate 2 is the question: about +$1,500 to +$2,000 against about +$900 without an average, 8 decades of 10 uncertain (1929–32, the 1970s). Gate 3: t higher in the four runs, but below 3.0 in 2023–26 or a loss in 2022, when shares and the funding book fell together.
This is the 36th test on the crypto days (gate 3 only).

**Notes on the implementation (written before the run).**
* The account lives on calendar days (30-day payout clock, 3 days between phases). A day without trading brings no return and still costs the 1% a year.
* 0.75% is the risk of a *trading* day, alone and in BOTH (÷ √2 there).
* **The stop gets no credit on the hundred years:** a day whose low is 3% under its start costs 3% or the day's whole loss, whichever is larger, plus 0.20%, and the low counts in full against the firm's 5% and 10%. Before 1962 the close stands for the low. The position is taken again at that close.
* An evaluation: 730 days drawn in blocks of 90, 20,000 times for the hundred years and each decade; both conditions of gate 2 are asked of each decade, with its own average removed.
* BOTH: AC's engine as it is, SPY's adjusted prices, the T-bill of `tbill_13w.csv`. "Loses in 2021-07–2022" = net result of the period below zero.

### Result of Addendum AS (2026-12-27; `q22 fetch-shares`, `q22 shares`, `results/shares_AS.{txt,json}`)

**Gates 1 and 2 PASS: the first source in this file to do so. Gate 3 FAILS.**

**A hundred years alone** (1926-08 to 2026-10, 36,609 days, one position about as large as the balance):

| | Net a year | Sharpe | t, phases allowed for | EV of a $579 evaluation | Without its average |
|---|---|---|---|---|---|
| **As registered** | **+5.3%** | **0.42** | **3.52** | **+$3,192** (35% paid) | +$1,487 |
| Since 1962 only, real lows | +2.9% | 0.23 | 1.67 | +$1,870 | +$1,044 |
| Financing at bill + 3% / + 5% | +3.3 / +1.3% | 0.26 / 0.10 | 2.20 / 0.86 | +$2,436 / +$1,784 | +$1,467 / +$1,450 |
| Always 1×, no constant risk | +4.5% | 0.25 | 2.12 | +$3,064 | +$1,694 |
| One payout only | | | | +$325 | +$13 |

* **By decade:** worth more than without its average in 9 of 10. The exception is 1967–76 (−3.4% a year). Real history, a start every 5 days: +$3,199, 38% funded, 33% paid.
* **About half of the $3,192 is the contract, not the shares.** What the premium adds is $1,705; since 1962, $826.
* 111 stops, 18 days beyond the firm's 5%. Worst: 1955-09-26 (market −6.5%, account −10.5%), 1987-10-19 (−17.4%, −7.9%).

**Checked on real minutes (post hoc).** S&P 500 future, 2010-07 to 2026-07, days counted from 00:00 UTC as the firm does, the stop filled where the minute closes: Sharpe 0.54 (0.63 with daily bars on the same days), 62 stops instead of 21, **no day at −5%**, EV +$3,024 against +$337 without its average (daily bars: +$3,554 and +$393).
**What the contract really cost** (assumed: bill + 1% a year). Binance, April to November 2026: SPY **6.6% below** the bill rate, QQQ 1.1% below. Bybit, two months only: SPY 5.0% below, QQQ 0.8% above. At New York's close the contract is within 0.1% of the ETF (standard deviation), and daily moves have a correlation of 0.995 to 0.999.

**Beside the funding book** (four runs). In the first version of the run the engine counted SPY's loss twice on a stopped day (see the correction in AC). Both versions fail:

| BOTH | First run | Corrected |
|---|---|---|
| t over 2021-07 to the end, phases (funding alone 1.81 / 1.96 / 1.83 / 2.00) | 2.11 / 2.28 / 2.09 / 2.31 | 2.32 / 2.38 / 2.33 / 2.42 |
| t in 2023–26, phases (funding alone 2.01 to 2.05) | 2.76 / 2.96 / 2.66 / 3.01 | 3.01 / 3.05 / **2.92** / 3.12 |
| Net a year, 2021-07 to 2022 | −3.6 / −1.6 / −3.0 / −1.6% | **−3.2 / −1.3 / −2.6 / −1.3%** |
| Deepest loss (funding alone 53.5 / 40.4 / 53.8 / 39.5%) | 27.8 / 21.8 / 28.0 / 21.8% | 27.4 / 21.8 / 27.5 / 21.8% |
| EV 2023–26 (funding alone +$14,643 to +$17,018) | +$9,731 to +$15,069 | +$14,484 to +$16,216 |
| EV over the whole period (funding alone +$8,149 to +$12,166) | +$6,187 to +$8,634 | +$8,737 to +$9,357 |

* The days of the two books are unrelated (correlation −0.11). **The account's deepest loss is halved**, and the evidence is stronger in the four runs.
* 2022: shares −11.9%, funding −4.0 to −16.8%, BOTH −14.4 to −20.3%.
* QQQ instead of SPY: the same picture (2023–26 t 3.07 to 3.21; 2022 worse). Gold added: t 3.30 to 4.01 in 2023–26, but gold is there because I know that it rose.

**Independent check** (own Python from the raw files): the hundred years agree to 2·10⁻¹⁶ a day with the same 111 stops, SPY in the four runs to 7·10⁻¹⁸; evaluations within the bootstrap error.

**5 whys.**
1. *Why does BOTH fail?* It lost in 2022, by 14 to 20%.
2. *Why, with unrelated days?* Both halves lost the same **year**. Unrelated days do not protect from a shared bad year.
3. *Why the same year?* Both are paid for holding what others drop. In 2022 money became dear and everything risky was dropped at once.
4. *Why hold both through it?* Because neither rule looks at whether its payment is still coming. For the funding book, looking did not help (AP), on five years of data.
5. *Root cause:* **a payment for risk stops exactly when risk is feared, and an account that dies at −10% cannot wait for it to come back.** For shares, a hundred years say whether stepping aside in time works.

**Next (Addendum AT):** the oldest documented way of stepping aside: hold shares only above their ten-month average.

## Addendum AT — shares only above their ten-month average (written 2026-12-27, before any result of it was computed)

**Why.** AS's root cause: a payment for risk stops when risk is feared, and an account that dies at −10% cannot wait. A hundred years can say whether stepping aside works.
**Documented for:** Faber 2007 (ten-month average, US shares since 1900: about the same return, much smaller falls, https://doi.org/10.3905/jwm.2007.674809 — *link corrected after the run: the one first given here, https://link.springer.com/article/10.1057/jam.2014.25, is Zakamulin 2014, a critic of these rules*); Hurst, Ooi & Pedersen 2017 (trend following gained in 8 of the 10 worst crises of a century, https://www.aqr.com/insights/research/journal-article/a-century-of-evidence-on-trend-following-investing).
**Documented against:** Zakamulin 2015 (https://papers.ssrn.com/abstract=2677212): no significant advantage over holding in the second half of the sample; better in falling markets, false signals in all of them.

**The rule.** SHARES exactly as in AS, but no position while the market, dividends included, closes under its average of the last 210 trading days (the filter of Addendum K, nothing chosen here). Bought again at the first close above it. When out for a month, the firm's "one closed trade every 30 days" costs 0.01%: ignored.
Compared with SHARES on the same days (from the 210th on). SPY's own average in the four runs.

**Gates.**
1. **The premium:** t ≥ 3.0 over the hundred years, phases allowed for.
2. **The account:** an evaluation worth more than with SHARES always held, over the hundred years **and in each half** (to 1976, from 1977).
3. **Beside the funding book, four runs:** no loss in 2021-07–2022, t ≥ 3.0 in 2023–26 and above the funding book's over the whole period, phases allowed for.

**All pass:** the pair becomes a second frozen candidate, judged on new days by AN's rule. **2 passes, 3 fails:** SHARES takes the filter. **2 fails:** the filter is dropped and SHARES stays as in AS.
**Reported:** each decade, days in the market, 2008, 2020 and 2022.
**Expectation stated beforehand.** Gate 1 passes. Gate 2 is a coin toss, more likely lost in the second half (Zakamulin). Gate 3 fails: the funding book lost in 2022 too, and the filter cannot help that.

### Measured next, without a gate (written before computing it): is it only America?

US shares are the winner of the last century, and I chose them knowing it. The same library has the daily returns of European, Japanese and Asian (without Japan) shares since July 1990, in dollars.
The same book, nothing changed, no lows known. Expected: Asia and Europe positive but weaker than America on the same days, Japan close to zero.
Also: how sure is the EV of $3,192 when only one century has been seen, and what did the SPY contract do at weekends, when New York is closed.

### Result of Addendum AT (run once, 2026-12-27; `q22 shares-above`, `results/shares_above_AT.{txt,json}`)

**Gate 1 PASS, gates 2 and 3 FAIL. The filter is dropped, SHARES stays as in AS.**

| | Above the average only | Always held (same days) |
|---|---|---|
| Hundred years: net a year, t (phases), deepest loss | +5.9%, **4.81**, 36% | +5.2%, 3.48, 102% |
| EV of an evaluation (without its average) | +$3,237 (+$1,079) | +$3,128 (+$1,440) |
| EV to 1976 | +$4,799 | +$3,995 |
| **EV from 1977** | **+$1,822** | **+$2,156** |
| 1974 / 2008 / 2022, % of the balance | 0.0 / −3.0 / −9.3 | −25.0 / −18.9 / −14.8 |

* In the market on 73% of days. Better in 6 decades of 10 (all five up to 1976, and 1977–86), worse in the last four.
* Beside the funding book: 2021-07–2022 −2.6 / −0.4 / −2.0 / −0.4% a year; t in 2023–26 2.59 to 2.87, lower than with shares always held.
* **Independent check:** own filter and path in Python, 2·10⁻¹⁶ a day, the same 82 stops.

**Is it only America?** (closes only, July 1990 to October 2026)

| | Net a year | t, phases | EV | Without its average |
|---|---|---|---|---|
| America | +5.9% | 3.21 | +$2,882 | +$647 |
| Europe | +4.0% | 1.90 | +$2,742 | +$1,235 |
| Asia without Japan | +4.3% | 1.62 | +$2,871 | +$1,685 |
| **Japan** | **−0.8%** | **−0.42** | **+$816** | **+$1,027** |

As expected. **Nothing guarantees that the next 36 years of America look like America and not like Japan.**
**How sure is $3,192?** The century redrawn 200 times: $1,921 to $4,476 (90%). The part owed to the shares: $703 to $3,014, above zero in 99.5%.
**At weekends** (33 of them): the SPY contract fell 0.2 to 0.3% under Friday's close in the middle case, 1.4% at worst (5 June 2026). Its worst day from 00:00 UTC was −5.1% (5 November 2026), a day New York was open.

**5 whys.**
1. *Why does the filter fail?* Since 1977 an evaluation is worth $334 less with it.
2. *Why, when it avoided 2002 and 2008?* It buys back late, and each of the last four decades paid less for it.
3. *Why don't the avoided losses make up for that?* An evaluation dies at −10% whether the year ends at −15% or at −50%. The filter protects from what the contract already limits to $579.
4. *Why did it pay before 1977?* Falls lasted for years (1929–32, 1973–74) and killed several evaluations in a row.
5. *Root cause:* **in this contract a bad year has a fixed price. What counts is being there in the good ones, often enough and from more than one source.**

**Where the search stands.** The sources this account can trade in size have all been tested: shares (pass), crypto trend, momentum, funding, new supply, flow, ten rankings, trend on metals, oil and indices, arbitrage in five forms. Gold has no documented premium; bonds and currencies trade too little there.
By the goal's own definition (expected payouts above expected fees, on real data, under the firm's rules) **shares meet it over a hundred years, and shares with the funding book over July 2021 to November 2026: +$8,737 to +$9,357 per $579 evaluation, against +$1,449 to +$1,600 without their average.** The pair is not proven: it lost in 2022 and its t is 2.3 to 2.4.

## Addendum AU — a book like a hedge fund's: seventeen markets, three sources that do not depend on each other, sized for a prop account (written 2026-12-28, before any return, signal value or evaluation of this book was computed; only the coverage of the data, its largest price moves and the arithmetic of the contract on imagined books had been seen)

**The owner's request.** "Think about the financial market like a probabilist environment and use macro data and stats … not only one basic trade with a pattern, this needs to be a puzzle of multiple things that will tend to an edge … think like a hedge fund but with prop firms."

**5 whys that lead here.**
1. *Why has no evaluation been proven worth buying with more than one source?* Shares pass over a hundred years, the funding book does not yet, and both lost in 2022.
2. *Why only those two?* The account they were built for (coins and share contracts on Bybit) trades almost nothing else in size.
3. *Why that account?* It was the one that allows positions to be held for months. Lucid and Topstep close everything every day.
4. *Why did nobody look for one that holds every market overnight?* Addendum K had shown that breadth of independent sources is what raises the Sharpe (five of them: 1.07), and stopped at the firm's closing time.
5. *Root cause:* **the sources that work are slow and live in many markets. They need an account that holds currencies, indices, gold and oil for weeks, without a floor that follows the profits.** Such contracts exist: two steps, fixed floor, swap-free.

**The account.** BrightFunded, 2-Step Bright, $100,000, swap-free option, rules and prices read on 28 December 2026 (https://help.brightfunded.com/en/articles/18450320-2-step-bright-evaluation-rules, https://help.brightfunded.com/en/articles/18457137-how-does-my-reward-split-work-on-my-funded-account, https://brightfunded.com/terms-and-conditions): +8% then +5%, three days of at least +0.5% in each phase, lost at −8% of the first balance (fixed) or −4% in a day, no time limit, no consistency rule, nights and weekends allowed, first payout 14 days after the first funded trade and then every 14 days, 80% to the trader. €477 + 10% = €524.70 = $561.80.
In a swap-free account **the result of a position is the change of the quoted price**: nothing is paid for holding shares or gold, nothing is earned on a currency with a high rate.
*Not known:* whether the firm accepts several dollar pairs in the same direction (its rules forbid "overexposure" without a number), and its payout claims are its own.

**Markets (17).** S&P 500, FTSE 100, DAX, CAC 40, Nikkei 225, S&P/ASX 200; EUR, GBP, JPY, CHF, CAD, AUD, NZD, SEK against the dollar; gold, silver, WTI oil. All quoted by the firm. No bonds: it has none, although they were the best class in the paper below.

**Three sources, equal risk.**
1. **PAID** — held because it is paid: the six indices, and gold, half the risk each. Shares: Addendum AS and a century of data. Gold: no premium is documented above the bill rate (Erb & Harvey 2013, https://doi.org/10.2469/faj.v69.n4.1), but it follows inflation in the long run and protects in bad times (Chicago Fed Letter 464, 2021, https://www.chicagofed.org/publications/chicago-fed-letter/2021/464), and here the bill rate is not charged.
2. **PRICE** — the sign of the price change over 1, 3 and 12 months, in each class (Moskowitz, Ooi & Pedersen 2012, https://doi.org/10.1016/j.jfineco.2011.11.003; Hurst, Ooi & Pedersen 2017, https://doi.org/10.3905/jpm.2017.44.1.015).
3. **ECONOMIC** — the one-year change of five things in each country (Brooks 2017, https://www.aqr.com/Insights/Research/White-Papers/A-Half-Century-of-Macro-Momentum; Brooks, Feilbogen, Ooi & Akant 2023, https://www.aqr.com/Insights/Research/White-Papers/Economic-Trend; for currencies Dahlquist & Hasseltoft 2020, https://econpapers.repec.org/RePEc:eee:jfinec:v:136:y:2020:i:1:p:152-167). A rise is good (+) or bad (−) for:

| One-year change of | Shares | Currency | Oil | Gold, silver |
|---|---|---|---|---|
| growth of GDP | + | + | + | no vote |
| inflation | − | + | + | + |
| the currency's trade-weighted value | − | + | dollar: − | dollar: − |
| the two-year yield | − | + | − | − |
| shares of the country | + | + | + | no vote |

Signs are the papers', not chosen here. Shares and currencies are asked each question twice: alone (sign) and against the others (ranks, Brooks 2017). Currencies use the country minus the United States. Oil and metals use the ten countries weighted by GDP of 2000. The one-year return of shares counts against its own average so far (Brooks 2017). Gold and silver have no vote on growth and shares because the sources disagree: "pessimism" lifts them.

**Documented against.** Economic trend had a Sharpe of 0.4 in 2010–19 in the paper itself, and AQR sells such funds. Huang, Li, Wang & Zhou 2020 (https://doi.org/10.1016/j.jfineco.2019.08.004) find little evidence for the 12-month sign, market by market. McLean & Pontiff 2016 (https://doi.org/10.1111/jofi.12365): effects weaken once published. Addendum I (trend on 23 ETFs, 2007–26): Sharpe 0.25 and 0.02, failed.

**What is known when.** GDP of a quarter from the end of the third month after it. Consumer prices from the end of the second month after theirs. Yields, currencies and shares at the end of the month. Two-year yield if it exists at both ends, else the 3-month rate, else the overnight rate. **Limit:** GDP is the series as revised today, not as first published.

**Sizing.** Each market in units of its own volatility (RiskMetrics 0.94). Correlations from three years of overlapping weekly returns. Every question, class and source is scaled to the same risk, in that order. Positions are decided at each month end, resized daily when 20% away, and **traded one full day after they are known**.

**Costs, one way:** 1 bp for S&P, FTSE, DAX, EUR, GBP, JPY, CHF, CAD, AUD and gold; 1.5 for CAC, Nikkei, ASX; 2 for NZD; 3 for SEK, silver, oil. The spreads published for the firm are several times smaller. A short index pays 3% a year of dividends (DAX: 0), a long one receives none.

**Data** (`q22 fetch-macro`): BIS daily currencies since 1971 and trade-weighted indices; OECD GDP, prices, rates and share indices since 1960; two-year yields of the Fed, Bundesbank, Bank of England, Japan's finance ministry, Bank of Canada, Reserve Bank of Australia, Riksbank, Swiss National Bank; closes of the indices, gold, silver and oil from Yahoo; gold and silver before September 2000 from Carver's futures (https://github.com/robcarver17/pysystemtrade). Oil on 20–22 April 2020, when the expiring contract went below zero, follows the fund USO. Currencies count from the month they floated.
**Test: 1 July 1976 (first month with gold) to 24 December 2026.** The indices enter with their data: S&P and Nikkei from the start, FTSE and ASX in 1985, DAX in 1989, CAC in 1991. SEK in 1994, oil in 2001.

**Risk in the account**, chosen by arithmetic on imagined books of Sharpe 0 to 0.9 (`q22 macro-policy`), before looking at any market: a usual day of 0.75% of the first balance while at least 4% is left above the floor, less in proportion below that (Grossman & Zhou 1993, https://doi.org/10.1111/j.1467-9965.1993.tb00044.x); out for the day at −3%, sold at the close if that is worse; everything above the first balance is withdrawn every two weeks. On imagined books of Sharpe 0.6 the brake costs 2% of the value of an evaluation and cuts lost accounts from 88% to 22%.

**Gates.**
1. **The book:** t ≥ 3.0 after costs over the fifty years, phases allowed for (Newey–West, 90 days).
2. **Not one lucky decade:** above zero in 1976–79, each decade since, 2020–26, and 2017–26 (after Brooks 2017).
3. **The news matters:** PRICE + ECONOMIC beat themselves with the news of another time (every shift of two years or more), p ≤ 0.01.
4. **The puzzle works:** the three together have a higher Sharpe than each alone, and a smaller deepest loss than PAID alone.
5. **The account:** on the days of 2010–26, an evaluation followed for two years is worth more than its fee, and more than the same book without its average — on the days as they came and on quarters drawn at random, also at three times the costs.

**All pass:** the book is frozen, gets a daily positions command, and is judged on new days. **Some fail:** 5 whys, next addendum.
**Reported without a gate:** each source and pair alone, years, worst days, financing as in a future and with a dealer's margin of 1 and 3% a year, bitcoin and ether added, how often a market rose by size of its position (fifths of 1976–2016, checked on 2017–26), the account without brake, without stop, at 0.6 and 0.9%.

**What I already know, and what I don't.** Gold and US shares rose a lot since 2010, so PAID will look good, and the account test on 2010–26 inherits that. The rest I do not know: gates 3 and 4 are there for it.
**Expectation stated beforehand.** Sharpe 0.6 to 0.9 over fifty years, 0.4 to 0.7 since 2010 (the paper has 1.5 before costs for PRICE and ECONOMIC with bonds and three times the markets). Gates 1, 4 and 5 pass. Gate 2 is close to a coin toss for 2017–26. Gate 3 passes on fifty years.

### Result of Addendum AU (run once, 2026-12-28; `q22 macro`, `results/macro_AU.{txt,json}`)

**Gates 1, 2, 3 and 5 PASS. Gate 4 FAILS: the three together fell deeper than PAID alone.**

| After costs, 10% of volatility a year, July 1976 – December 2026 | A year | Sharpe | t (phases) | Deepest loss | 1976–79 | 80s | 90s | 2000s | 2010s | 2020–26 | 2017–26 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| **All three** | **+9.5%** | **0.87** | **5.93** | **43.0%** | 1.82 | 1.48 | 0.86 | 0.93 | 0.15 | 0.44 | 0.39 |
| PAID (shares, gold) | +8.5% | 0.84 | 5.30 | 28.6% | 1.91 | 1.01 | 0.38 | 0.90 | 0.63 | 0.92 | 1.02 |
| PRICE | +5.3% | 0.47 | 2.97 | 82.5% | 1.80 | 1.14 | 0.23 | 0.58 | −0.41 | 0.19 | −0.06 |
| ECONOMIC | +4.4% | 0.40 | 2.74 | 62.8% | 0.19 | 0.56 | 0.96 | 0.37 | 0.17 | −0.13 | −0.05 |

* **Gate 3:** PRICE + ECONOMIC with the news of another time (623 shifts): Sharpe −0.05 in the middle case, +0.57 at best; the real one +0.61. p = 0.0016.
* 8 years of 51 below zero, six of them since 2014. Costs ×3: Sharpe 0.80. Financed like a future: 0.77. A dealer's margin of 3% a year: 0.04 — **the swap-free option is not a detail, it is a condition.**
* **The account, days of 2010–26:** EV +$586 per $562 evaluation as they came, +$1,430 on random quarters (−$12 and +$651 without the average); 25 to 28% paid at least once. With PAID alone: +$4,126 and +$4,188, 45 to 47% paid.
* **Probabilities:** a market in the fifth with the longest positions was higher a month later 57.4% of the time to 2016 and 57.0% from 2017; in the fifth with the shortest ones 50.1% and 55.4%. The long side kept its promise, the short side lost its own.
* **Independent check:** own reading of the files, signals, sizing and costs in Python: largest difference in a day 2·10⁻¹⁴.

**5 whys** (numbers of `q22 macro-why`, computed after the result).
1. *Why does gate 4 fail?* From April 2015 to October 2023 the three together lost 43%. PAID alone never lost more than 28.6%.
2. *Why so long?* PRICE was losing from August 2011 to January 2024, ECONOMIC from March 2015 to September 2024: two sources of three, at the same time.
3. *Why at the same time?* Both bet that the last months go on, in the same famous markets. Price trends on the six indices have a Sharpe of −0.55 in 2010–19, on the eight currencies −0.18.
4. *Why did that stop paying there?* Published in 2012 and 2017 and run by everyone where trading is cheapest. (Babu et al. 2020, https://www.aqr.com/Insights/Research/Journal-Article/You-Cant-Always-Trend-When-You-Want, blame smaller moves instead. I cannot tell which.) The one part with a payer to its name kept some value: economic news in currencies, Sharpe 0.63 over fifty years (t 4.41), 0.44 in 2010–19, 0.07 since.
5. *Root cause:* **a forecast on a famous market is free to copy and dies. What stays is what somebody pays for because they have to: the holder of risk is paid by those who fear it; the first in the queue is paid by those who must trade at a given hour.** The puzzle has to be built from payers, not from forecasts.

## Addendum AV — who pays, and why must they? Nine pieces, each with a payer or a century behind it, each asked to prove itself twice (written 2026-12-28, before any result of the six new pieces was computed; the results of SHARES, GOLD and NEWS are those of AU and are known)

**Why.** AU's root cause. The account and its contract stay the same (BrightFunded, two steps, fixed floor, swap-free), and so do sizing, costs and the risk policy.

| Piece | Who pays, or why it should last | Rule |
|---|---|---|
| SHARES | those who cannot bear a loss | the six indices of AU, always held |
| GOLD | nobody charges its financing in this account; protection in bad times | always held |
| NEWS | currencies are slow to take in the economy's news (Dahlquist & Hasseltoft 2020) | AU's ECONOMIC questions, currencies only |
| **REBALANCERS** | pension funds that must sell what rose and buy what fell, about $16 billion a year (Harvey, Mazzoleni & Melone 2025, https://www.nber.org/papers/w33554) | below |
| **HEDGERS** | option dealers and leveraged funds that must trade with the day's move before the close (Baltussen, Da, Lammers & Martens 2021, https://doi.org/10.1016/j.jfineco.2021.04.029) | below |
| **VALUE** | trade and prices pull a currency back to its purchasing power (Asness, Moskowitz & Pedersen 2013, https://doi.org/10.1111/jofi.12021) | below |
| **SHELTER** | francs and yen rise when shares fall (Ranaldo & Söderlind 2010, https://doi.org/10.1093/rof/rfq007). Elsewhere that insurance costs the difference in interest. Here it does not | below |
| **SEASON** | the same markets do well in the same months (Keloharju, Linnainmaa & Nyberg 2016, https://doi.org/10.1111/jofi.12398; Baltussen, Swinkels & van Vliet 2021, https://doi.org/10.1016/j.jfineco.2021.06.030) | below |
| **COINS** | a young market with few professionals (Liu & Tsyvinski 2021, https://doi.org/10.1093/rfs/hhaa113) | AU's price trends on bitcoin and ether |

**Rules, all taken from the papers, nothing tuned.**
* **REBALANCERS.** A 60/40 portfolio of the S&P 500 and the 10-year Treasury drifts. *Threshold*: its excess of shares when it is brought back to 60% after leaving a band of δ, averaged over δ = 0, 0.1 … 2.5%. *Calendar*: its excess when it is brought back on the last business day of each month. Position w = ½(−Threshold ÷ 1.5% + C), where C is the opposite sign of Calendar on the last five business days of the month, the sign Calendar had on the first of those five on the next business day, and 0 otherwise. Taken at the close on the S&P 500, held to the next close. The paper also trades the bond; this account has none. Bond return: a 10-year par bond at the Federal Reserve's daily yields. Size: w ÷ 0.32 units of risk (0.32: the usual size of w by the paper's Table C.1).
* **HEDGERS.** S&P 500 and Nasdaq 100, half each. z = move from yesterday's 16:00 to today's 15:30 (New York) in usual days, at most ±2. Position z from 15:30 to 16:00, in units of the usual last half-hour. Minutes of ES and NQ. Full sessions only.
* **VALUE.** At month end, fall of the real exchange rate against the dollar over five years: average spot rate of 4.5 to 5.5 years ago over today's, less the difference in inflation. Ranks of the eight currencies and the dollar.
* **SHELTER.** At month end, ranks of the nine by three-month interest rate: lowest long, highest short.
* **SEASON.** At month end, each market's average price change in the coming calendar month over the last 20 years (at least 10). Ranks inside shares, currencies (with the dollar) and commodities; the three classes at equal risk.

One unit of risk per piece. Monthly pieces are traded one full day late, as in AU. **REBALANCERS is traded at the close that completes its signal**; the paper reports the same results with the price of 15:30, and I check it by trading ES at 16:10 instead. Costs one way: those of AU; for HEDGERS 0.5 bp, twice a day (published spread of the firm's US index: 0.3 bp of its price, no commission).

**First test: does each piece deserve its place?**

| Piece | On the paper's own sample | After it |
|---|---|---|
| REBALANCERS | with the bond, as published: Sharpe 1.11 ± 0.15 from 10 September 1997 to 17 March 2023 (checks my code); as traded here, after costs: t ≥ 2 | above zero, 20 March 2023 – 24 December 2026 |
| HEDGERS | June 2010 – 1 May 2020: t ≥ 2 | above zero, May 2020 – 9 July 2026 |
| VALUE | January 1979 – July 2011: t ≥ 2 | above zero since |
| SEASON | to December 2011: t ≥ 2 | above zero since |
| COINS | all days: t ≥ 2 | above zero since 2019 |
| SHELTER | 1993–2008: gains on average on the 5% worst days of SHARES | the same since 2009, and not below zero over the fifty years |

SHARES, GOLD and NEWS are in by AU (t 4.2, 3.2 and 4.4 over fifty years). t allows for phases (Newey–West, 90 days). Six new pieces that must pass twice: if none had any value, one would slip in about 7 times in 100.

**The book:** the pieces that pass, one unit each, divided by the square root of their number. No other weights.

**Second test: the book, June 2010 – 9 July 2026** (the days that have minutes).
1. t ≥ 3.0 after costs, phases allowed for.
2. **AU's failed gate:** higher Sharpe than PAID and a smaller deepest loss, on the same days.
3. Its worst calendar year is better than PAID's.
4. REBALANCERS and HEDGERS with the signal of other days (every shift of a year or more, by whole weeks): p ≤ 0.01 each, if they are in the book.
5. **The account:** an evaluation worth more than its fee, more than the same book without its average, and more than PAID alone, on the days as they came and on random quarters; the first two also at three times the costs.

**Reported without a gate:** all nine pieces whether they pass or not; the book without each of its pieces; from 1997 without HEDGERS; REBALANCERS before 1997, when the paper expects little; sign instead of size for HEDGERS; correlations; years; worst days.

**What I already know.** SHARES, GOLD, NEWS and each currency by decade since 1976 (AU): the franc rose, the Australian and New Zealand dollars fell since 2010, which will flatter SHELTER after 2009. A cousin of HEDGERS on NQ in 2010–18 was profitable but short of the bar of Addendum F (t 2.8 at best among 54 variants), and P3, another cousin, had a Sharpe near 0.5 in 2019–26. Of REBALANCERS after March 2023, VALUE, SEASON and COINS I know nothing beyond "two coins added to AU raised its Sharpe".
**Expectation stated beforehand.** REBALANCERS and HEDGERS pass, the second with little left after costs. VALUE fails its first half (the paper has a t of 2.5 with ten currencies). SEASON fails. COINS passes. SHELTER passes. The book: Sharpe near 1.1, evaluation worth $5,000 to $8,000.

### Result of Addendum AV (run once, 2026-12-28; `q22 payers`, `results/payers_AV.{txt,json}` of commit fdbf81e)

**First test: SHARES, GOLD, NEWS, VALUE, SHELTER and COINS are in. REBALANCERS, HEDGERS and SEASON are out.**

| After costs, 10% of volatility a year | On the paper's sample: Sharpe (t) | After it: Sharpe (t) | |
|---|---|---|---|
| REBALANCERS | 0.38 (2.06) | −0.11 (−0.27) | out, and my copy of the published version gives 0.72 where the paper has 1.11 |
| HEDGERS | 0.32 (0.76) | **−0.94 (−2.11)** | out: since the paper was written, the last half-hour goes *against* the day |
| VALUE | 0.47 (2.35) | 0.16 (0.62) | in |
| SEASON | 0.05 (0.28) | −0.07 (−0.30) | out |
| COINS | 1.01 (2.68), all days | 0.65 (1.56), since 2019 | in |
| SHELTER | +0.57 usual days on the 5% worst days of SHARES | +0.99; fifty years: 0.18 (1.08) | in |

**Second test, June 2010 – 9 July 2026: all five gates PASS.**

| | A year | Sharpe | t (phases) | Deepest loss | Worst year |
|---|---|---|---|---|---|
| **The book (six pieces)** | **+10.1%** | **1.03** | **4.19** | **17.6%** | **−3.9% (2018)** |
| PAID alone | +8.0% | 0.81 | 3.32 | 20.1% | −11.1% (2018) |
| All nine pieces, nothing chosen | +7.8% | 0.75 | 3.48 | 15.8% | |
| The book from 1997 | +9.5% | 1.00 | 5.60 | 17.6% | |

* **The account:** an evaluation of $562 is worth **+$6,554** on the days as they came and **+$6,098** on random quarters. Without the book's average: +$1,094 and +$575. PAID alone: +$4,053 and +$4,641. Three times the costs: +$4,646 and +$4,148. 56 to 59% are paid at least once, 12 to 14% lose the account within two years; first payout after about nine months.
* **Placebos:** REBALANCERS p = 0.0085, HEDGERS p = 0.036. (Neither is in the book: the gate was empty.)

**Checks after the run.**
* Own Python from the raw files: SHARES, GOLD, NEWS, VALUE, COINS equal to 3·10⁻¹⁴ in every day. SHELTER differs on the 9 month ends since 2010 when two countries had the same rate to the last digit (Sharpe 0.331 against 0.323). Own version of the contract: +$6,568 and +$6,273.
* **An error of mine in REBALANCERS.** I had read the paper's formula as "a fund out of its band comes back the day after". The paper's Table C.1 says otherwise: persistence of the signal 0.61 there, 0.73 in my version, 0.60 when the fund comes back at the same close. Corrected in the code, the published version reaches 0.84 with index and yields, 0.56 with futures (paper: 1.11). Below the registered tolerance either way: it stays out.
* PAID alone is fragile in this account: 12 March 2020 cost it 3.98% at full risk, and the limit is 4%. One hundredth of a percent decides whether 39% or 51% of its accounts are lost.

**What spoils it** (`q22 payers-why`, computed after the result):

| Sharpe | Swap free, 2010–26 | Financed as a future | Free, 1976–2026 | As a future |
|---|---|---|---|---|
| SHARES | 0.57 | 0.67 | 0.73 | 0.49 |
| GOLD | 0.57 | 0.46 | 0.47 | 0.18 |
| NEWS | 0.28 | 0.26 | 0.63 | 0.64 |
| VALUE | 0.00 | −0.12 | 0.20 | 0.17 |
| **SHELTER** | **0.32** | **−0.07** | **0.18** | **−0.51** |
| COINS | 1.06 | 1.05 | 1.01 | 1.01 |

**5 whys.**
1. *Why is this not good enough yet?* Financed as a future, the book falls from 1.03 to 0.79. A quarter of its quality is a swap that the firm does not charge.
2. *Why so much?* SHELTER sells the currencies with the highest interest. Its whole profit is the interest it does not pay.
3. *Why did it pass?* I asked it to protect on bad days and to be above zero, in an account that charges nothing. I never asked who would pay it if the swap were fair.
4. *Why does that matter?* My own question was "who pays?". For SHELTER the answer is: the prop firm. A firm can call that abuse of a swap-free account and refuse the payout. My standing constraints forbid building on it.
5. *Root cause:* **a piece must be paid by the market, not by the firm.** So every piece has to stand on its own with its interest fairly charged. The free swap may then come on top; it may not be the reason.

## Addendum AW — paid by the market, not by the firm: the same pieces with fair interest (written 2026-12-28, before the book below was computed)

**This is a repair, not new evidence.** Every day used here has been seen. The evidence for an edge is that of AU and AV; new evidence can only come from days that do not exist yet. What the repair removes is a dependence, and the rule that removes it is applied to all pieces alike.

**One change to the first test.** Every piece is now financed as a future: currencies earn and pay the difference in three-month rates, gold and coins pay the dollar rate, shares pay their rate and receive 3% of dividends (nothing for the DAX, whose index contains them).
* The six pieces of AV that were new keep AV's bars. SHELTER must also be above zero on both samples.
* SHARES, GOLD, NEWS: above zero over the fifty years **and** since 2010.

**One change to the book.** It is traded as a person would trade it: the positions of the pieces are added market by market, and only their sum is traded (one full day later, and only when it is more than 20% away). In AV each piece traded for itself.

**Second test, June 2010 – 9 July 2026.** Each gate must hold **both** with a free swap and financed as a future, PAID being financed the same way.
1. t ≥ 3.0 after costs, phases allowed for.
2. Higher Sharpe and smaller deepest loss than PAID.
3. A better worst calendar year than PAID.
4. The account: worth more than its fee, more than the same book without its average, more than PAID alone; on the days as they came and on random quarters.
5. The account is still worth more than its fee at three times the costs, with a dealer who takes 1% a year on every position, and **with half of the edge gone**.

**Reported without a gate:** the book without each piece; from 1997; 2020–26; the edge cut by three quarters; a placebo in which NEWS and COINS get the signals of another time; orders a month; what is held, in dollars.

**What I already know:** the table above, and that the six pieces without SHELTER have a Sharpe of 0.99 with a free swap and 0.91 financed as a future (June 2010 – July 2026).
**Expectation stated beforehand.** SHELTER out, VALUE probably out too (−0.12 since 2010). The rest: Sharpe near 1.1, an evaluation worth about $6,000 free and $5,000 financed. All gates pass, the last one with the least room.

### Result of Addendum AW (run once, 2026-12-28; `q22 puzzle`, `results/puzzle_AW.{txt,json}`)

(The first run stopped while writing its report, on an empty table of the output file, after printing everything down to the odds. Only the writing was repaired; the second run repeats those lines byte for byte.)

**First test, every piece paying and earning fair interest.** In: **SHARES** (fifty years: Sharpe 0.49; since 2010: 0.61), **GOLD** (0.18; 0.43), **NEWS** (0.64; 0.29), **VALUE** (to 2011: 0.46, t 2.22; after: 0.04), **COINS** (1.01, t 2.67; since 2019: 0.64). Out: **SHELTER** (−0.77; −0.14), HEDGERS, SEASON, REBALANCERS (see below).

**Second test, June 2010 – 9 July 2026: all five gates PASS, both ways.**

| After costs, 10% of volatility a year | A year | Sharpe | t (phases) | Deepest loss | Worst year | An evaluation is worth (as they came / random quarters) |
|---|---|---|---|---|---|---|
| **The book, free swap** | **+9.9%** | **1.02** | **4.00** | **18.3%** | −6.0% | **+$6,936 / +$6,561** |
| PAID alone, free swap | +8.0% | 0.81 | 3.32 | 20.1% | −11.1% | +$4,053 / +$4,641 |
| **The book, financed as a future** | **+9.1%** | **0.94** | **3.69** | **18.1%** | −5.5% | **+$6,059 / +$5,798** |
| PAID alone, financed | +7.9% | 0.81 | 3.36 | 20.4% | −11.3% | +$3,278 / +$4,418 |

| The hard cases | Free swap | Financed |
|---|---|---|
| without its average (what the contract gives to anybody) | +$1,748 / +$791 | +$1,841 / +$792 |
| **half of the edge gone** | **+$3,707 / +$2,853** | **+$3,894 / +$2,630** |
| three quarters of it gone | +$2,425 / +$1,631 | +$2,889 / +$1,554 |
| costs × 3 | +$5,969 / +$5,201 | +$5,130 / +$4,517 |
| a dealer who takes 1% a year on everything | | +$4,270 / +$3,554 |
| a dealer who takes 3% | | +$2,041 / +$940, **Sharpe 0.04** |

* Funded 60 to 65%, paid at least once 57 to 60%, lost within two years 20 to 24%; first payout after 185 to 189 weekdays in the middle case.
* **Longer:** from September 1997 Sharpe 1.06 (t 5.81), from July 1976 1.11 (t 7.38), deepest loss 21.9%.
* **Odds of being above zero:** after one day 53%, a month 60%, three months 68%, a year 81%, two years 95% (2010–26).
* **When shares fall** (worst fifth of 194 months): SHARES −3.8%, GOLD +0.7%, NEWS +0.9%, COINS +0.6%, VALUE −0.9%, the book −1.1%.
* **Placebo:** NEWS and COINS with the signals of another time, 170 shifts: Sharpe 0.44 in the middle, 1.10 at best, the real one 0.94, p = 0.047. Their timing is worth something; the evidence is not overwhelming.
* **Without each piece** (free): without VALUE 1.12, SHARES 0.86, GOLD 0.87, NEWS 0.93, COINS 0.75. VALUE brought nothing since 2010. The rule keeps it, and I do not take it out after having seen this.
* **2020–26: the book 0.88, PAID alone 1.04.** In the last years the puzzle did not earn more than shares and gold. It lost fewer accounts (5% against 32% on the days as they came, 31% against 49% on random quarters; PAID's are those of AV).

**Checks after the run.**
* Own Python from the raw files: both versions of the book equal to 1·10⁻¹⁴ on 13,170 days. Own version of the contract: +$7,059 / +$6,760.
* **One clock:** the closes of Tokyo, Sydney and Europe come before New York's, an account sees all of them at once. With their next moves booked the evening before: Sharpe 1.04, +$7,470 / +$7,078.
* **How often to trade** (random quarters): every day 18.5 orders a month, Sharpe 1.02, 24% lost; **on Tuesdays and after a month's end 15.4 orders on 4 evenings, 1.01, 24%**; once a month 9.6 orders, 1.04, but 34% lost.
* **What two years did to an evaluation**, four groups that do not overlap (own contract, random quarters; full edge | half | none): paid and still alive 51 | 34 | 19%, paid then lost 10 | 7 | 4%, lost with nothing 14 | 17 | 20%, still open 25 | 42 | 57%. ("Lost" in the tables above counts the second and the third group.) Result of the evaluation in the middle after two years: +$2,755 | −$562 | −$562; below zero 40 | 60 | 78%.
* **What is held** on $100,000 at full risk (usual day; largest in 16 years), in thousands of dollars: shares 44 (99), gold 36 (75), currencies added up 249 (576), currencies against the dollar 35 (182), coins 7 (52), everything 345 (688).
* **Smallest orders.** Positions rounded to 0.01 lot, 0.01 coin and 0.01 to 0.1 times an index, at today's prices: from $25,000 up the Sharpe stays between 1.00 and 1.04 and 24% are lost; at $10,000 it is 0.88 to 0.97 and 32% are lost.
* **Another firm for the same book** (measured after the result, no gate): FundedNext Stellar 2-Step, $549.99 + 10% swap-free, 8% then 5%, lost at −10% or −5% in a day, five days with a trade in each phase, first payout after 21 days, at most 3% of open losses once funded. Risk unchanged in the evaluation and cut to a third once funded: +$2,396 / +$2,717; half of the edge +$1,038 / +$1,060; none +$242 / +$79. At full risk it would be +$7,880 / +$8,217, but 97% of the funded accounts would have been 3% under water at some time.
* **When to stop:** an account is lost before its first payout in 26% of cases with the full edge, 48% with half of it, 72% with none. Four in a row: 0.5%, 5%, 28%.

**REBALANCERS, a candidate.** With my error corrected it has a Sharpe of 0.58 (t 3.23) on the paper's sample and +0.51 (t 1.25) after it. The published table (Sharpe 1.11) comes out of my data when the month-end bet is *held during* the last five days (1.13), not when its signal is read on them as the text says (0.84). I saw these numbers before I could register them, so the piece does not enter the book: it is judged on new days (Addendum AX).

**5 whys.**
1. *All gates pass. Why is it not proven?* The days that judge the book are days I had seen.
2. *Why not take others?* There are none: all the public past of these markets is in the sample.
3. *Why does it matter so much?* HEDGERS and SEASON were published with care, and earned nothing or less after their paper. Price trends had a century behind them and have lost since 2010.
4. *Why trade it before it is proven, then?* The loss is capped at the fee and the gain is not. With half of the edge gone, an evaluation still returns about $3,400 for $562: the firm could refuse five payouts out of six before the average buyer loses.
5. *Root cause:* **what is missing is not another idea. It is days that do not exist yet, and the firm's word that it pays for them.** The next iteration is not a backtest.

## Addendum AX — the forward test of the puzzle (written 2026-12-28; no price, rate or result after 24 December 2026 has been read)

**What is judged.** The book of Addendum AW, frozen: SHARES, GOLD, NEWS, VALUE, COINS, one unit of risk each over √5, positions added market by market, decided at each month's end, traded one full day later when more than 20% away, costs of AU, free swap, short dividends charged. **Changing any of it restarts the clock.** Beside it, on paper only: the same book financed as a future, and **REBALANCERS** (code of commit 8933c92, S&P 500, financed).

**On which days.** From 25 December 2026. The past is not counted.

**The rule**, for the book and for REBALANCERS separately. Looks every half-year, from 31 December 2027 (n = 261 weekdays) to 31 December 2031 (1,305); t allows for phases of 90 days:
* **PROVEN** if t ≥ 2.42 × (1305/n)^¼ (3.62 after one year, 3.04 after two, 2.42 at the end);
* **DEAD** if t ≤ −1.5: the book is dropped;
* otherwise **OPEN**. The first of the two events decides.
* REBALANCERS joins the book only if PROVEN.

| The book's true Sharpe | proven | dead | open after five years |
|---|---|---|---|
| 0 (no edge) | **5%** | 26% | 69% |
| 0.5 (half of what was measured) | 21% | 9% | 70% |
| 1.0 (as measured) | 57% | 2% | 41% |

(6,000 paths of the book's own days since 1997, average removed, in stretches of 65 days on average.)

**The owner's own stop, in money.** Four accounts lost in a row without a payout: stop buying. That costs four fees (about €2,100) and happens in 0.5% of cases if the edge is what was measured, 5% if half of it is left, 28% if there is none.

**What the first weeks can already tell**, long before any proof: whether the firm charges nothing on positions held for weeks, whether its spreads are those assumed (1 basis point one way on indices, gold and the main currencies), and whether it accepts such a book. These three decide more than any backtest: with a dealer who takes 3% a year the edge is gone.

**Expectation stated beforehand:** a true Sharpe near 0.5, half of what was measured (McLean & Pontiff 2016, https://doi.org/10.1111/jofi.12365: returns fall by 26 to 58% once they are known). The most likely end is OPEN.

**Tool:** `q22 puzzle-today`: the positions of the day for a given account, and the count of the new days.

## Addendum AY — what each layer of the puzzle is worth (written 2026-12-28, before any number below was computed)

**Why.** The owner asked for "a puzzle": several things that save the account from a drawdown and several that add up. Addendum AW measured the whole. This measures the layers. **No gate, no choice:** whatever comes out, the book and its rules stay as Addendum AX froze them.

**Same average risk everywhere.** The days of each variant are multiplied by one number, so that its volatility from June 2010 to 9 July 2026 is the book's. That number is known only afterwards; it serves to compare shapes, not to trade.

**Layers that add up**, all protections on, in the order in which the pieces are listed in AW:
1. the S&P 500 alone; 2. SHARES (six indices); 3. + GOLD; 4. + NEWS; 5. + VALUE; 6. + COINS, which is the book.

**Layers that protect**, the whole book with one of them removed:
* *a. sizes that follow the swings.* Without it: every market is sized by its average volatility since its first day in the data, as known at the time, instead of the last weeks';
* *b. less risk near the floor.* Without it: 0.75% a day whatever is left (AW: in proportion when less than 4% is left);
* *c. out for the day at −3%.* Without it: nothing is done, and the firm closes the account at −4%;
* *d. none of the three*, for the book and for the S&P 500 alone.

**Measured for each**, free swap, costs of AU: a year, Sharpe, deepest loss; for a $100,000 evaluation of $562 followed for two years, on the days as they came and on random quarters, with the whole average and with half of it: paid at least once, lost with nothing, still open, average result, result in the middle.

**What I already know:** SHARES and GOLD together are worth +$4,053 / +$4,641 (AW). On the book of AU, a weaker one (Sharpe 0.30 in 2010–26 even before costs), removing the brake near the floor raised the accounts lost within two years from 45–46% to 98–99%, for nearly the same average result (+$586 / +$1,430 with it, +$550 / +$1,300 without); removing the stop for the day changed nothing visible (`results/macro_AU.txt`). The policy was chosen on imagined books, without market data.

**Expectation stated beforehand.** The brake near the floor protects most: without it about 60 to 80% of the accounts are lost within two years, and the average result falls, since a lost account earns no more. The five sources come second: the S&P 500 alone loses with nothing about 25% of the accounts against 14%, for half of the average result. Sizes that follow the swings are worth 2 to 5 points of lost accounts. The stop at −3% changes one point or less.

**Tool:** `q22 puzzle-layers` → `results/puzzle_layers_AY.{txt,json}`.

### Result of Addendum AY (2026-12-28; `q22 puzzle-layers`, `results/puzzle_layers_AY.{txt,json}`)

**One repair of the measurement, after a first run.** The data have no lowest price of a day for the whole book, so it is drawn by chance (AU). The first run drew it once, like AW. My independent version, with another draw, lost 34% of the accounts without the stop for the day where the Rust program lost 20 to 24%: without a stop, one unlucky day decides. Every line now rests on 50 draws (36,800 evaluations in order, 200,000 at random). With the stop one draw is enough: AW's figures stand (+$6,999 / +$6,657 over 50 draws, +$6,936 / +$6,561 with one).

| $100,000 evaluation after two years, days in order / random quarters | Average | In the middle | Paid once | Lost with nothing | Lost in all |
|---|---|---|---|---|---|
| the S&P 500 alone | +$3,420 / +$3,882 | −$562 / −$562 | 48 / 49% | 26 / 32% | 41 / 48% |
| six stock indices | +$1,930 / +$2,847 | −$562 / −$562 | 41 / 41% | 46 / 45% | 71 / 64% |
| + GOLD | +$3,768 / +$4,402 | −$562 / −$562 | 40 / 48% | 24 / 28% | 39 / 41% |
| + NEWS | +$3,239 / +$3,707 | −$562 / −$562 | 48 / 47% | 25 / 25% | 35 / 36% |
| + VALUE | +$3,000 / +$3,643 | −$562 / −$562 | 47 / 48% | 17 / 15% | 20 / 24% |
| **+ COINS: the book** | **+$6,999 / +$6,657** | **+$2,754 / +$2,755** | **58 / 61%** | **16 / 14%** | **20 / 24%** |
| the book, sizes that do not follow the swings | +$6,783 / +$6,066 | +$3,248 / +$2,379 | 60 / 60% | 14 / 20% | 23 / 33% |
| **the book, no brake near the floor** | +$7,131 / +$6,030 | −$48 / +$1,180 | 50 / 55% | **49 / 44%** | **79 / 84%** |
| the book, no stop for the day | +$7,077 / +$6,713 | +$2,768 / +$2,833 | 58 / 61% | 16 / 14% | 21 / 25% |
| the book, none of the three | +$7,374 / +$6,036 | +$4,119 / +$1,569 | 64 / 58% | 34 / 41% | 66 / 76% |
| the S&P 500 alone, none of the three | +$2,946 / +$3,835 | −$562 / +$297 | 47 / 52% | 45 / 45% | 65 / 70% |

With half of each line's average removed the order is the same: lost with nothing 18 / 18% for the book, 60 / 60% without the brake.

**Against what I expected.**
* The brake saves most, as expected (79 to 84% lost without it, I had said 60 to 80%). It does **not** cost or bring money on average, which I had not expected: about $130 more in order and $630 less at random without it.
* From the S&P 500 alone to the book: about twice the average result, half of the accounts lost with nothing. As expected.
* Sizes that follow the swings: 3 to 9 points of lost accounts (expected 2 to 5), most of it on random quarters.
* The stop for the day: one point or less, as expected. The test gives it no credit when the day closes lower than the stop. At full risk the book closed beyond the firm's 4% on three days in 16 years: 12 March 2020 (−6.0%), 28 February 2020 (−4.8%), 15 March 2011 (−4.4%). In life a stop that is carried out may save the account on such a day; a price that jumps over it does not.
* **Not expected: added in this order, NEWS and VALUE do not raise the average.** VALUE takes 8 to 9 points off the accounts lost with nothing. (Taken out of the whole book, NEWS costs 0.09 of Sharpe and VALUE brings 0.10, AW.)
* Six indices did worse than the S&P 500 alone: America was the best market of these years. Nobody could know that in 2010, so SHARES keeps six.

**Checked** with separate code, from the raw files, on 30 other draws: daily results equal to 5·10⁻¹⁴, every share of lost accounts within 1.5 points, every average within $90.

**5 whys**, on the shortfall that two sources of five add no money and one protection shows no gain.
1. *Why do NEWS and VALUE add nothing to the average?* Since 2010 they earned 2.9% and 0.0% a year at the risk at which gold earned 6.0% and coins, since 2016, 11.4%.
2. *Why keep them?* They came in by a rule fixed on fifty years, before the book was computed. Taking out what did badly in the sample that judges the book is the mistake this record has already paid for.
3. *Why does the average hardly feel the brake?* A lost account costs its fee and no more. Near the floor an account is worth little, so a bet there is nearly free for whoever holds it.
4. *Why keep the brake, then?* The owner buys a few accounts, not two hundred thousand. For them the middle case counts, and with the brake three times fewer accounts are lost before a payout.
5. *Root cause:* **the money of this book rests on two sources, gold and coins, and its survival on one rule, the brake near the floor.** The brake works only if the program knows what the account is worth, and `q22 puzzle-today` took it as still at its start when nobody said otherwise. It now says so. A third source as good as those two is what the book lacks; the only candidate, REBALANCERS, is on trial on new days (AX).

Nothing in the frozen book changes.

## Addendum AZ — forex by the clock, and FTMO's Instant account (written 2026-12-29, before any price below was read; of the forex archive only file names, sizes and the first lines of two files had been seen)

**The owner's question.** "I will use instant funded from FTMO, and I will need to know which instruments are the best, maybe forex, I do like forex."

**The contract** (FTMO's own pages, read on 29 December 2026: https://ftmo.com/en/instant-account/ , https://ftmo.com/en/trading-objectives/ , https://ftmo.com/en/faq/how-do-i-withdraw-my-profits/ , https://ftmo.com/en/faq/can-i-hold-positions-overnight-or-over-the-weekend/ , https://ftmo.com/en/faq/can-i-trade-news/ , https://ftmo.com/en/forbidden-trading-practices/ ):
* $100,000 for €2,999 (about $3,202), never refunded; no target; 90% of the profit; the whole profit leaves at each payout.
* Lost when the account's value falls 3% of the first balance under the *closed* balance of the last midnight (Prague), or 10% under the highest closed balance ever reached. **That second limit follows every new high and does not come back after a payout**: above 110% a payout would lose the account.
* A payout can be asked from the 14th day after the first trade, when no day made more than 30% of the profit since the last one.
* Flat before every market break longer than two hours: no weekend; the French index and the Euro Stoxx (10 hours closed) not even overnight. No order within two minutes of the main announcements of a currency. Programs are allowed.
* Overnight interest set by the firm.

**What this account asks for:** something that earns by day, on the cheapest markets, with results spread over many days. Everything this project holds so far (SHARES, GOLD, NEWS, VALUE, COINS) earns by *holding*.

### Part 1 — what each instrument costs there (arithmetic, no hypothesis)

From FTMO's public table (https://ftmo.com/en/symbols/ , 29 December 2026: overnight points for both directions, commission, hours) and the spreads the same page shows:
* *a trade* = (spread + commission, in and out) ÷ a usual day's move (last 250 days);
* *a night* = the firm's own margin: the average of what the two directions pay. The fair interest is what one side pays and the other receives, so it drops out. In % a year ÷ the usual move of a year = what it takes off a Sharpe ratio.

### Part 2 — the hypothesis: the dollar rises before the big fixings and falls after them

**Two papers, two sets of data.**
* Krohn, Mueller & Whelan, *Foreign Exchange Fixings and Returns around the Clock* (Journal of Finance 79, 2024, https://doi.org/10.1111/jofi.13306 ; tables of the version of December 2019, https://www.aeaweb.org/conference/2020/preliminary/paper/2dedYfDH ): 1999–2018, nine currencies. The dollar gains into the fixings of Tokyo, of the ECB and of London and gives it back after each. Their three timetables made **13.8% (EUR), 11.2% (GBP) and 12.9% a year (JPY)** before costs, Sharpe 1.5, 1.3 and 2.3; with half of the quoted spreads 6.6, 4.2 and 3.4%; with whole spreads nothing.
* Breedon & Ranaldo, *Intraday Patterns in FX Returns and Order Flow* (Journal of Money, Credit and Banking 45, 2013; https://www.snb.ch/en/mmr/papers/id/working_paper_2011_04 ): 1997–2007, dealers' own platform. A currency falls in its own working hours: EUR/USD −8.4% a year in European hours, +10.0% in American hours; after the platform's spreads the two trades had Sharpe ratios of 1.3 and 0.9.

*Who pays, and why must they?* Funds and firms that buy dollars in their own working hours and want the published rate; dealers who must warehouse it.

**Why here.** The whole effect is 2 to 3 basis points a trade. A retail spread eats it. FTMO charges about 0.5 to 0.9 on these three pairs.

**The timetable**, that of the authors' Table 6. Hours of Frankfurt, Paris and Prague unless stated, summer time followed:

| Leg | Trade | In | Out |
|---|---|---|---|
| J1 | buy USD/JPY | 00:05 | 10:00 Tokyo |
| J2 | sell USD/JPY | 10:00 Tokyo | 08:00 |
| E1 | sell EUR/USD | 08:05 | 14:10 |
| E2 | buy EUR/USD | 14:10 | 16:45 New York |
| G1 | sell GBP/USD | 08:05 | 16:00 London |
| G2 | buy GBP/USD | 16:00 London | 16:45 New York |

Four hours differ from the paper, because of FTMO's rules and not of any result: 08:05 for 08:00 (British inflation comes out at that minute), 14:10 for 14:15 (since 2022 the ECB announces its rate at 14:15), 00:05 for the reopening and 16:45 for the close in New York (wide spreads, overnight interest). The paper's own hours are a control. Monday to Friday; nothing is held at midnight or over a weekend.

**Sizes.** Each leg carries the same risk: 1 ÷ its volatility (RiskMetrics, λ = 0.94, its own past days); the sum is divided by the usual size of the whole day (λ = 0.97, past days). A day is then one unit of risk.

**Data.** FXCM's public archive of one-minute candles, bid and ask (`candledata.fxcorporate.com`), first week of 2012 to April 2026; the price is the middle of bid and ask at the minute. May to November 2026: Exness's public ticks (`ticks.ex2archive.com`), after a check of one common month. None is kept in the repository.

**Costs.** Commission $2.50 per lot and side; half of the spread per side: FTMO's spread of the morning of 29 December 2026 (0.12, 0.41 and 0.6 pip for EUR, GBP, JPY; the higher of my reading and https://www.propspread.com/live ) times the ratio, on FXCM since 2023, of the usual spread at the hour of the trade to that of 10:30; plus 0.1 pip of slippage per side. Today's costs for all years. Controls: spread and slippage doubled; FXCM's own spreads.

**Which years judge.** 2012–2018 lie inside the authors' sample: they only tell whether my clock and my data find what they found. **2019 to November 2026 judge**, once; the first version of the paper is of December 2019.

**Gates.**
1. *Same thing as in the paper:* 2012–2018, before costs, all six legs of the expected sign and t ≥ 3 for the book. If not, the data and the clock are searched for a fault before anything else is read.
2. *Alive:* 2019–2026, before costs, t ≥ 2.
3. *Tradable:* 2019–2026, after costs, t ≥ 2 and above zero in 2019–2022 and in 2023–2026.
4. *The clock matters:* before costs the book beats 95% of the same timetable moved by 1, 1½ … 23 hours.
5. *The account:* Part 4.

**If gate 2 passes and gate 3 fails**, one second try, fixed now: only the legs that earned something after costs in 2012–2018, judged on 2019–2026 with t ≥ 2.3. *Described, without a gate:* each leg; each year; the authors' portfolio of seven currencies against the dollar over their four windows (00:05 → Tokyo sell, → 08:00 buy, 08:05 → 14:10 sell, 16:00 London → 16:45 New York buy).

### Part 3 — the five pieces of the puzzle at FTMO's prices

SHARES, GOLD, NEWS, VALUE, COINS and the book, June 2010 to 24 December 2026, with fair interest, with the margin of Part 1 per market, and with one round trip a week on top. Weekends are counted as if they could be held, which flatters them. A piece that keeps no Sharpe ratio of 0.3 is not followed further in this account.

### Part 4 — the account

The rules above, day by day, with the lowest point of the day taken from the five-minute prices, every closed trade raising the limit at once, three weekdays without trading at each payout, and two years at most. **Risk, stop and payout are chosen on imagined books, before any price is read, and written here first.** Accounts started every week on the days as they came, and on quarters drawn at random. With the whole average, with half of it, with none. Gate 5: above zero after the fee with half of the average, and better than with none.

For comparison, the same days in FTMO's two other accounts of $100,000: *2-Step* (€540, given back with the first payout; +10% then +5%, four days each; 5% a day; 10% under the first balance, never moving; 80%) and *1-Step* (€499, not given back; +10%; 3% a day; 10% under the highest balance of any midnight, starting again after each payout; 90%; no day above 50% of the profit).

**Expectation stated beforehand.** The effect has been public for years (the hours of Europe and America since 1995) and McLean & Pontiff (2016, https://doi.org/10.1111/jofi.12365 ) find that returns fall by 26 to 58% once known. I expect gate 1 to pass, half of the effect to be left after 2018, and about 40% of chance for gate 3. Part 3: nothing but NEWS survives FTMO's margins, and NEWS barely. The account: a fee five times that of the 2-Step for a limit that only rises should make Instant the poorer buy with the same book.

**Tools:** `q22 ftmo-policy`, `q22 fetch-fixings`, `q22 ftmo-costs`, `q22 clock` → `results/clock_AZ.{txt,json}`.

### Addendum AZ — the policy of each account (2026-12-29, `q22 ftmo-policy`, on imagined books; no price read)

Student days, six trades one after the other, no costs: the Sharpe ratio is what is left after them. Average result over two years, fee included.

| $100,000 account | Fee | Risk a day | Full risk while | Average at Sharpe 0 / 0.5 / 1 | In the middle at 0.5 / 1 | Lost with nothing at 0.5 |
|---|---|---|---|---|---|---|
| **Instant** | $3,202 | **0.40%** | 3% left | **+$442 / +$3,209 / +$6,987** | +$2,408 / +$6,448 | 0% |
| Instant | $3,202 | 0.80% | 3% left | −$743 / +$632 / +$2,372 | −$3,202 / +$1,630 | 42% |
| **1-Step** | $533 | **0.65%** | 3% left | **+$1,257 / +$3,800 / +$8,373** | −$533 / +$5,531 | 24% |
| **2-Step** | $577 | **1.00%** | 5% left | **+$1,006 / +$3,371 / +$7,983** | −$577 / +$2,600 | 22% |

*Kept for Part 4, in bold:* everything closed for the day at −2%; paid out as soon as allowed, from 0.5% of profit. Leaving profit inside brings nothing. Without the brake near the limit Instant's average is the same within the error (+$3,354 ± 91) but 15% of the accounts are lost with nothing.

*What this already says, whatever the strategy:* Instant forgives little. At 0.4% a day it pays, at 0.8% it hardly does, because every new high eats room for good and one big day blocks the payout. Its fee buys time, not money: with the same book the 1-Step is worth more on average for one sixth of the price.

*Data, seen from the list of files only:* FXCM's archive has no file for May to July 2026 but holds August to mid-December. The judged months stay as registered (Exness from May to November); January and August to November 2026, held by both, compare the two brokers. A few weeks are missing (the first of 2020, 2024 and 2025, 35 and 51–53 of 2024, 2, 29 and 30 of 2025): those days are left out.

### Addendum AZ — gate 1, first reading, and a fault in my clock (2026-12-29, `q22 clock --check`; no price after 2018 has been turned into a result, except the differences between the two brokers)

*Data.* 256 to 260 of the 261 weekdays of a year have a price at both ends of each trade (235 to 244 in 2024 and 2025, where weeks are missing). Two brokers, 101 common days of 2026: the same trade differs by 0.2 to 0.3 bp on a usual day and by −0.06 to +0.03 bp on average. Exness can stand in for FXCM.

*2012–2018, before costs, in basis points a trade (t):* J1 **−0.31 (−0.8)**, J2 +2.04 (3.3), E1 +2.59 (3.7), E2 +2.32 (2.6), G1 +1.88 (1.9), G2 +1.50 (3.0); the book +17.8% a year at 10% of volatility, Sharpe 1.74, t 4.4. At the paper's own hours all six signs are right (J1 +0.50, t 1.2) and the book's t is 4.9. **Gate 1 is not passed: J1 has the wrong sign.** As registered, the data and the clock were searched.

*The fault.* An independent reading in Python (hour by hour, 2012–2018 only) gives the same averages, and shows USD/JPY falling by 0.67 bp in the five minutes between 9:55 and 10:00 Tokyo (t 7.3). **The Tokyo rate is taken at 9:55; 10:00 is the time of its publication** — in the paper itself ("transacted prices, which bank sample from its own customer transactions at 9:55:00 a.m.") and in Ito & Yamada, *Puzzles in the Forex Tokyo "Fixing"* (https://www.nber.org/papers/w22820 ). My timetable kept the dollar five minutes too long and sold it five minutes too late.

*The correction, the only one:* J1 ends and J2 starts at **9:55 Tokyo**; so do the two Tokyo windows of the seven-currency portfolio. The control at the paper's own hours keeps 10:00. What I already know of its effect on 2012–2018: J1 becomes +0.36 bp (t 1.0), J2 gains 0.67 bp.

*Already visible, and not a surprise to hide:* after FTMO's costs the six legs together made nothing in 2012–2018 (−0.2% a year): J1 costs 1.8 bp a day for a third of a basis point. Gate 3 on all six is therefore unlikely, and the second try fixed beforehand (only what earned something after costs in 2012–2018) is where a tradable result can come from.

### Addendum AZ, Part 2 — result (2026-12-29, run once on the judged years; `q22 clock`, `results/clock_AZ.{txt,json}`)

**Gate 1, with the right minute: passed.** 2012–2018 before costs: J1 +0.36 bp (t 1.0), J2 +2.71 (4.3), E1 +2.59 (3.7), E2 +2.32 (2.6), G1 +1.88 (1.9), G2 +1.50 (3.0). The book: Sharpe 2.19, t 5.6. After FTMO's costs: 0.42.

| 2019 – November 2026 | Before costs, bp a trade (t) | FTMO's cost | Left (t) |
|---|---|---|---|
| J1 buy USD/JPY until the Tokyo fixing | +0.84 (2.4) | 1.53 | −0.69 (−2.0) |
| J2 sell USD/JPY until Europe opens | +0.73 (1.4) | 1.24 | −0.51 (−1.0) |
| E1 sell EUR/USD until the ECB fixing | +1.02 (1.8) | 0.74 | +0.28 (0.5) |
| E2 buy EUR/USD until New York closes | +0.11 (0.2) | 0.74 | −0.62 (−0.9) |
| G1 sell GBP/USD until the London fixing | +0.03 (0.0) | 0.82 | −0.79 (−0.8) |
| G2 buy GBP/USD until New York closes | +0.43 (0.8) | 0.86 | −0.43 (−0.8) |
| **The book, a year at 10% of volatility** | **+9.9%, Sharpe 0.96, t 2.7** | | **−8.4%, Sharpe −0.81, t −2.3** |

* **Gate 2 (alive): passed**, t 2.7. **Gate 4 (the clock): passed**, better than all 45 shifted timetables (the best of them 0.83, the middle −0.01).
* **Gate 3 (tradable): not passed.** 2019–22 −7.2% a year, 2023–26 −9.6%. With FXCM's spreads and no commission or slippage: Sharpe +0.44.
* **The second try (without J1): not passed**, Sharpe −0.61.
* Seven currencies: before costs Sharpe 1.10 (t 3.0) after 2018; after costs −2.20. The yen does not follow the dollar's timetable after London (−1.9 bp, t −3.8).
* **The accounts lose their fee:** Instant −$2,819 / −$2,678 on average with the whole average, −$470 / −$703 with none.
* *Check:* own Python from the raw prices: the same number of trades, averages and costs to 0.001 bp for all six legs; Sharpe +0.96, −0.81, −0.61.

**The expectation** was half of the effect left and 40% of chance for gate 3. A quarter is left.

**5 whys.**
1. *Why does the timetable lose money in this account?* The average trade earns 0.53 bp and costs 0.99.
2. *Why so little?* The same trades earned 1.89 bp in 2012–2018. The pattern has kept its shape (all 45 other clocks are worse) and lost three quarters of its size.
3. *Why has it shrunk?* It has been public since December 2019 and dealers face the same orders every day; I cannot prove which of the two it is.
4. *Why does the size matter so much here?* The timetable trades twelve sides a day, whether there is much to absorb or nothing. The cost is the same on both days; the reward is not.
5. *Root cause:* **a retail account pays about 1 bp per trade, so it can only live on trades that expect several times that. On an ordinary day nobody has to pay that much. On some days somebody must.** The next iteration trades the same fixings only on the days when a payer is known to be large.

## Addendum BA — forex only on the days when somebody must trade (written 2026-12-29, before any price was read by payment day, month end or central-bank day)

**The idea.** Who is forced to buy or sell a currency, on a day known in advance, at an hour known in advance? Four published cases. Each names its payer; each expects 4 to 18 bp a trade, against 1 to 2 bp of costs in FTMO's account.

| Leg | Who must trade | Rule | Published on | Judged on |
|---|---|---|---|---|
| **P1** | Japanese importers pay their bills in dollars on dates divisible by five (*gotobi*) | on the 5th, 10th, 15th, 20th, 25th, 30th (the business day before, if it is a holiday), Tuesday to Friday: buy USD/JPY at 3:00 Tokyo, sell at 9:55 | hourly data, May 2003 – June 2019: +5.6 bp more than on other days for entry seven hours before, 1% level (Akiyama, Sugimoto, Sakemoto & Suzuki 2021, https://www.jstage.jst.go.jp/article/jafee/19/0/19_57/_article/-char/ja ); 2018–2020: 185 trades, 60% won, profits 1.46 × losses after the spread (Bessho, Sugimoto & Suzuki 2023, https://arxiv.org/abs/2301.13204 ) | 2021 – Nov 2026 |
| **P2** | the same buyers are gone at 9:55 | on the same days, if USD/JPY stands higher at 9:00 than at 3:00: sell it from 9:55 to 12:00 | Bessho et al.: 113 trades, 57% won, 2.09 × | 2021 – Nov 2026 |
| **P3** | payments before the weekend | on Fridays that are not payment days: as P1 | Akiyama et al.: +1.8 to +3.0 bp, 1% level for entry one to six hours before | July 2019 – Nov 2026 |
| **F** | whoever holds currencies against the dollar over the Fed's decision wants to be paid for it | on the eight scheduled days: sell the dollar against seven currencies, equal amounts, from 00:05 Frankfurt to 16:00 New York | 1994–2010, 16:00 to 16:00: +12.4 bp (t 2.4), three quarters of it before the announcement (Mueller, Tahbaz-Salehi & Vedolin 2017, Journal of Finance 72, https://eprints.lse.ac.uk/77256/ ) | 2012 – Nov 2026 |
| **B** | the same for the yen over the Bank of Japan's decision | on its scheduled days: sell the yen against the dollar and six currencies, equal amounts, same hours | same paper, 1998–2010: +18.2 bp (t about 2.6) | 2012 – Nov 2026 |
| **M1** | funds that hedge foreign shares adjust their hedges at the last London fixing of the month | on the last day of the month when London and New York are both open: sell the currencies whose share market did better than the average of eight countries since the end of last month (closes of the day before), buy the others, in proportion; 15:00 to 16:00 London | 2004–2012: 14 bp of fall for 10% of outperformance, p < 0.001 (Melvin & Prins 2015, Journal of Financial Markets 22, https://ideas.repec.org/a/eee/finmar/v22y2015icp50-72.html ; ECB workshop version read) | 2013 – Nov 2026 |
| **M2** | the hedgers are gone after the fixing | at 16:00 London: against each currency's move of the last hour (less the average), until 12:00 London of the next day; until 16:45 New York if the next day is a Saturday | same paper: 72% of the last hour's move comes back | 2013 – Nov 2026 |

*What differs from the papers, and why:* F and B start at 00:05 Frankfurt instead of 16:00 New York the evening before, so that nothing is held at the hour of the overnight interest; seven currencies instead of nine (no NOK, SEK in the archive); eight countries instead of ten for M1.

**Sizes.** Each leg on each of its days carries one unit of risk: 1 ÷ the usual size of *this very basket over the same hours* on the previous 120 weekdays (RiskMetrics weights, λ = 0.94; at least 60 days). Legs of the same day add up.

**Costs.** As in AZ: commission $2.50 a lot and side, half of FTMO's spread of 29 December 2026 times the ratio of the usual spread at the trade's hour to that of 10:30 (FXCM since 2023), 0.1 pip of slippage a side. New: positions open at 17:00 New York (P1, P3, M2) pay FTMO's overnight charge of the same day (three nights on Wednesdays) when it is a charge; when it is a credit it is not counted. Controls: spread and slippage doubled; no costs.

**Data.** FXCM and Exness as in AZ, Exness extended to the four other pairs. Share indices: Yahoo daily closes (S&P 500, Euro Stoxx 50, Nikkei, FTSE 100, TSX, ASX 200, SMI, NZX 50). Holidays: Cabinet Office of Japan (https://www8.cao.go.jp/chosei/shukujitsu/syukujitsu.csv ) plus 31 December to 3 January for banks. Meetings: Federal Reserve (already in `data/calendar`), Bank of Japan (https://www.boj.or.jp/en/mopo/mpmsche_minu/past.htm ), scheduled ones only.

**Gates.**
1. *Same thing as in the papers:* 185 ± 5 payment days in 2018–2020; P1 before costs in 2012–2020 above zero with t ≥ 2. If not, the calendar and the clock are searched first.
2. **The book:** all seven legs, none left out, each from the first day its authors had not seen, after costs: **t ≥ 2 and above zero in 2012–2019 and in 2020–2026.**
3. *The days matter:* before costs, better than 95% of 1,000 draws of other days (same legs, same hours, same number of days in each year and on each weekday, days of real events excluded).
4. *The account:* above zero after the fee with half of the average, and better than with none.

**If gate 2 fails**, one second try, fixed now: only the legs with t ≥ 2.4 after costs on their judged years (5% shared between seven, one side), as a book. *Described without a gate:* each leg; each year; P1 at entry 00:05 Frankfurt; F until five minutes before the statement (13:55 New York).

**What I already know.** The averages of J1 and J2 over all days (AZ): USD/JPY gained 0.8 bp a day between 00:05 Frankfurt and 9:55 Tokyo in 2019–2026 and gave 0.7 back until 8:00 Frankfurt. Nothing by kind of day.

**Expectation stated beforehand.** P1 has the best evidence and the simplest payer; it was explained to every retail trader in Japan, so half may be left. F: the same drift on shares has faded since 2015; I expect a third. B: large surprises since 2013 on both sides. M1: the rate has been averaged over five minutes instead of one since February 2015, so less. About 45% of chance for gate 2.

**Tools:** `q22 fetch-fixings --ticks`, `q22 fetch-payers`, `q22 payer-days` → `results/payer_days_BA.{txt,json}`.

### Addendum BA — policy and implementation notes (2026-12-29, before any price was read by kind of day)

*Policy, on imagined books that trade on 48% of the weekdays (`q22 ftmo-policy --busy 0.48`):* **Instant 0.50% a trading day**, full while 3% is left (average over two years, fee included, at Sharpe 0 / 0.5 / 1: −$372 / +$2,110 / +$5,319); **1-Step 1.00%**, 3% (+$852 / +$3,121 / +$7,236); **2-Step 1.25%**, 5% (+$630 / +$2,760 / +$7,109). Closed for the day at −2%, paid out from 0.5% of profit, as in AZ.

*Notes.*
* **Placebo (gate 3).** The registered draw is impossible for P1 and P3: a Friday that is not a payment day is an event of P3. For P1, P2 and P3 the other days are the Tuesdays to Thursdays of the same year that are not payment days (the "ordinary days" of Akiyama et al.). F and B: days of the same year and weekday with no meeting of either bank. M1 and M2: days of the same year and weekday that are not a month's last; the signal is that of the drawn day.
* **M2 before a closed market** (31 December): out at 16:45 New York, as before a weekend.
* **Unscheduled meetings left out:** Federal Reserve as in `data/calendar/fomc.csv`; Bank of Japan 16 March 2020 (moved forward the same day) and 22 May 2020.
* **A leg without a price at one end, or with fewer than 60 past days, is skipped.** B is traded as dollars against yen plus six currencies against the dollar, at the cost of all seven pairs.
* **One day of the book** is the day on which the leg ends: Tokyo's date for P1 to P3, the next weekday for M2.
* **Payment days as the 2023 paper lists them** (5, 10, 15, 20, 25, 30; February has no 30th): 183 fall on Tuesday to Friday in 2018–2020, the paper has 185.
* **P3 and the "ordinary days" are business days in Japan:** on a holiday there is no fixing.
* **M2's average counts the dollar** (which did not move against itself), as M1's average counts the American shares.
* **Results are in dollars:** for "dollar/currency" pairs 1 − price in ÷ price out.
* P2's drawn days are those drawn for P1; M2's those of M1.

### Addendum BA — result (2026-12-29, run once; `q22 payer-days`, `results/payer_days_BA.{txt,json}` of commit 4a0be1e)

**Gate 1 (same thing as in the papers): passed.** 183 payment days in 2018–2020 (paper: 185). After costs P1 won 64% of 180 trades, profits 1.71 × losses (paper: 60%, 1.46); P2 59% of 118, 1.63 × (paper: 57% of 113, 2.09 ×). In 2012–2020 P1 earned **+7.3 bp before costs (t 7.2)** and +5.9 after.

**The years nobody had seen:**

| Leg | Trades | Before costs, bp (t) | Cost | Left (t in units of risk) |
|---|---|---|---|---|
| P1 Tokyo payment days, before the fixing (2021–) | 353 | +1.95 (2.3) | 1.14 | +0.81 (1.2) |
| P2 the way back (2021–) | 199 | +2.44 (2.6) | 1.20 | +1.23 (1.3) |
| P3 other Fridays (mid-2019–) | 142 | −1.26 (−0.3) | 1.17 | −2.43 (−0.9) |
| F Fed days (2012–) | 115 | +6.90 (1.2) | 1.38 | +5.52 (0.9) |
| B Bank of Japan days (2012–) | 138 | −4.29 (−0.1) | 2.75 | −7.03 (−0.6) |
| M1 last London fixing (2013–) | 164 | +3.11 (2.9) | 1.18 | +1.92 (1.2) |
| M2 the way back (2013–) | 156 | +1.33 (1.4) | 1.56 | −0.23 (0.2) |
| **The book, a year at 10% of volatility** | | **+7.4%, Sharpe 0.99, t 3.8** | | **+2.4%, Sharpe 0.33, t 1.3** |

* **Gate 2 (the book after costs): NOT passed.** t 1.3 instead of 2; both halves above zero (+2.3%, +2.6%). Spread and slippage doubled: −0.3%.
* **Gate 3 (the days matter): passed.** The same legs on other days of the same years: t 1.1 in the middle; the right days beat 99.9% of 1,000 draws.
* **Second try: no leg reaches 2.4.** The accounts lose most of their fee (Instant −$1,954 / −$1,720).
* *By half:* M1 +5.0 bp in 2013–19 (t 5.0), +1.1 in 2020–26 (t −0.1). *Described:* F stopped five minutes before the statement keeps the same +7.0 bp with less noise (t 2.5 before costs, 1.95 after): most of the gain comes before the news, as in the paper. It is one of three variants looked at after the test and proves nothing yet.
* *Check:* own Python from the raw prices, own calendars, sizes and costs: all seven legs equal to 5·10⁻¹⁵, book 0.992 / 3.84 and 0.333 / 1.29.

**5 whys.**
1. *Why not good enough?* +2.4% a year for 10% of volatility. Costs take two thirds of what the trades earn.
2. *Why do the trades earn so little?* The best documented one paid 7.3 bp until its authors wrote it down and 1.95 since. M1 went from 5.0 to 1.1.
3. *Why do they shrink towards one basis point and not towards zero?* Somebody trades them until it no longer pays *him*. Banks and funds pay 0.1 to 0.3 bp.
4. *Why can the big reasons not save the book?* The Fed and the Bank of Japan speak on 8 days a year. 115 trades in 15 years cannot show an average of 6 bp among moves of 50.
5. *Root cause:* **in the major currencies every known edge has been worn down to the costs of the cheapest trader, and a retail account is not he. Nor is anybody obliged to pay a holder of currencies: value, trends and news of the economy keep nothing at FTMO's margins either.** What has been paid for a century is to *hold* what can hurt: shares, gold. So the next question is not "which signal" but "which of FTMO's instruments still pay for holding after its fees, inside the hours that Instant allows".
* *Found after the run* (FTMO's page on worked examples, changed on 21 December 2026): when the instrument is not priced in the account's currency, **0.7% of the result of every trade is kept: "it reduces a profit and increases a loss"**. AZ and BA did not charge it on USD/JPY, USD/CHF and USD/CAD. It can only make both of them worse, so neither verdict changes. Everything from here on charges it.

### Addendum AZ, parts 1 and 3 — results (2026-12-29; `q22 ftmo-costs`, `q22 puzzle-at-ftmo`; `results/ftmo_costs_AZ.*`, `results/puzzle_at_ftmo_AZ.*`)

**Part 1.** 57 instruments: fees of FTMO's table, median of the spreads its page showed between 09:38 and 10:40 UTC on 29 December 2026 (a quiet week, the good hours of Europe). Percentages of commission are for in and out together: FTMO's own worked example charges a coin "0.0325%" at each end (https://ftmo.com/en/blog/trading-crypto-and-indices-examples-explained/ ). Account in dollars; 0.7% of every result kept when the instrument is not priced in dollars. *Points of Sharpe ratio* = what the cost takes off a position held at all times.

| | A trade, bp | Share of a usual day | One trade a day costs, points of Sharpe | The firm's margin on nights, % a year | Mon–Fri with the night fee, points of Sharpe |
|---|---|---|---|---|---|
| US100 | 0.74 | 0.5% | **0.08** | 4.5 | 0.17 |
| US30 | 0.48 | 0.5% | **0.08** | 4.5 | 0.27 |
| Gold | 1.51 | 0.8% | **0.13** | 5.9 | 0.20 |
| US500 | 0.89 | 0.9% | **0.14** | 4.5 | 0.27 |
| GER40 | 0.54 | 0.5% | 0.17 | 3.9 | 0.25 |
| JP225 | 1.65 | 0.9% | 0.22 | 4.0 | 0.18 |
| EUR/USD | 0.56 | 1.5% | 0.24 | 1.3 | 0.24 |
| GBP/USD | 0.63 | 1.6% | 0.25 | 1.5 | 0.24 |
| UK100 | 0.78 | 1.0% | 0.25 | 4.5 | 0.37 |
| USD/JPY | 0.68 | 1.5% | 0.32 | 1.8 | 0.29 |
| AUD/USD | 1.23 | 2.2% | 0.35 | 2.7 | 0.33 |
| Silver, oil | 10 | 2.3–2.7% | 0.37–0.42 | 4.6–6.1 | 0.15 |
| Bitcoin | 6.7 | 2.7% | 0.43 | 30 | 0.73 |
| USD/CHF, USD/CAD, NZD/USD | 0.8–1.7 | 2.6–3.0% | 0.47–0.55 | 1.7–2.9 | 0.26–0.46 |

* **In basis points the euro is as cheap as an index. It moves four times less than the Nasdaq (37 against 153 a day), so the same bet costs three times as much.** Traders look at the spread; what counts is the spread against the movement.
* **An index or gold costs half as much without its nights:** out before the evening pause (22:50 to 00:05 in Paris) and in again after it, no overnight fee is ever charged. Five round trips a week cost US100 0.08 instead of 0.17. To be measured: how wide the spread is around that pause.
* Not to be held overnight on Instant (pause above two hours): France, Euro Stoxx, Spain, Netherlands, Hong Kong, Brent, the dollar index, all farm products, copper, heating oil.

**Part 3.** June 2010 to 24 December 2026, today's margins for all years, weekends counted as if held:

| Sharpe ratio | Shares | Gold | News | Value | Coins | The book |
|---|---|---|---|---|---|---|
| Financed like a future | 0.66 | 0.41 | 0.26 | −0.05 | 1.01 | **0.93** |
| With FTMO's nights | 0.26 | 0.03 | −0.39 | −0.73 | 0.36 | **−0.06** |
| And one round trip a week | 0.16 | −0.02 | −0.73 | −1.06 | 0.28 | **−0.37** |

**No piece keeps 0.3: the frozen puzzle is not for this account.** It is for a firm that takes 1% a year or nothing on nights. My guess that NEWS would survive was wrong: it holds four to five times the account in currencies, and 1.5 to 2.9% a year is charged on all of it.

**5 whys.**
1. *Why does a book with a Sharpe ratio of 0.9 end below zero?* The firm keeps 4 to 6% a year on shares and gold, 30% on coins, 1.3 to 2.9% on currencies held several times over.
2. *Why so much?* That fee is the price of *holding through 23:59*, not of the bet. It is charged once a day, at one instant.
3. *Why pay it at all?* No reason: the market of the indices and of gold stops at 22:50 and starts again at 00:05. Whoever is out in that hour pays nothing but a second spread.
4. *Why was that not seen before?* The puzzle trades once a month and was made for accounts without that fee.
5. *Root cause:* **the unit of this account is the day, not the month.** What has to be found is what pays between 00:05 and 22:45, Monday to Friday, on the four or five instruments where one trade a day costs 0.08 to 0.25: US100, gold, US500, GER40, JP225.

## Addendum BB — holding shares and gold while their home market sleeps, inside Instant's hours (written 2026-12-29, before any return below was computed; of the new files only sizes, dates and spreads had been seen)

**The question** left by AZ: the unit of this account is the day; what pays between 00:05 and 22:45 in Paris, Monday to Friday, on the instruments where a trade costs least?

**The hypothesis, in one sentence.** A stock index pays its holder while its home market is closed, little or nothing while it is open; the same holds for gold and the floor of COMEX; and this is left after FTMO's costs, with no night fee since nothing is held through the evening pause.

**What is documented.**
* Liu & Tse, *Overnight returns of stock indexes: Evidence from ETFs and futures* (International Review of Economics & Finance 48, 2017, https://doi.org/10.1016/j.iref.2017.01.005 ): 1999–2014, "overnight returns of US exchange-traded index funds and most international index futures are significantly positive, while returns during trading hours are negative", with less volatility at night.
* Knuteson, *They Still Haven't Told You* (https://arxiv.org/abs/2201.00223 , figure 2), official opening and closing prices: DAX, December 1993 to 2021, nights +1,714%, days −59%; Nikkei, 1990 to 2021, nights +1,541%, days −95%; 20 of 21 indices alike, China the exception. No costs. (His explanation, manipulation, is his own.)
* Lou, Polk & Skouras (LSE, FMG discussion paper 961, version of May 2026, https://www.fmg.ac.uk/sites/default/files/2026-07/DP961.pdf ): S&P 500, 1993–2023, +1.84% a quarter by night, +0.21% by day.
* Boyarchenko, Larsen & Whelan (Review of Financial Studies 36, 2023, https://doi.org/10.1093/rfs/hhad020 ): who pays, and why: dealers who end the American day with other people's sales carry them until Europe opens, and want to be paid. **Against it:** the same authors on 1 July 2026 (https://libertystreeteconomics.newyorkfed.org/2026/07/the-disappearing-overnight-drift/ ): the hour from 2 to 3 in New York, 3.7% a year of it, "has averaged close to zero since 2021". They say nothing of the rest of the night.
* Haghani, Ragulin & Dewey (Journal of Investment Management 22, 2024, https://joim.com/article/night-moves-is-the-overnight-drift-the-grandmother-of-all-market-anomalies/ ): found in most large markets since the 1990s; gone once trading and financing are paid. Here financing is zero and a trade costs 1 to 2 bp: that is the bet.
* Gold: Blose & Gondhalekar (Applied Economics Letters 21, 2014, https://doi.org/10.1080/13504851.2014.922661 ): 1985–2012, COMEX, nights significantly positive, days significantly negative, "weakened substantially over the years, but … still present"; Blose, Gondhalekar & Kort (2018, https://doi.org/10.1007/s12197-017-9403-0 ): also in the London price, in mines and funds.

**What I have already seen.** Nights of the S&P 500 and the Nasdaq from 18:01 to 09:29 in New York (Addenda K, L, N): Sharpe 0.62 and 0.79 in 2019–July 2026, 0.25 in 2010–18. I also know that all these markets rose from 2010 to 2026, gold most of all since 2024. **Never looked at: the hours of the DAX, the FTSE, the Nikkei and gold; the American nights after 9 July 2026.**

**The timetable.** One rule: *every stretch of at least two hours in which the home market is closed, FTMO's is open, and the spread is at its usual size.* Exness's spread since July 2026 is flat day and night for the S&P, the Nasdaq, the Nikkei and gold; for the DAX it is eight times wider from 22:00 to 02:30 in Paris, for the FTSE eight times from 22:00 to 02:00 and three times until 08:00.

| Leg | Instrument | In | Out | In Paris |
|---|---|---|---|---|
| U1, U2 | US500, US100 | 18:05 New York, the evening before | 09:25 New York | 00:05 – 15:25 |
| D1 | GER40 | 17:35 Frankfurt | 21:55 Frankfurt | 17:35 – 21:55 |
| D2 | GER40 | 02:35 Frankfurt | 08:55 Frankfurt | 02:35 – 08:55 |
| K1 | UK100 | 16:35 London | 20:55 London | 17:35 – 21:55 |
| J1 | JP225 | 15:35 Tokyo | 15:55 New York | 07:35 (summer 08:35) – 21:55 |
| X1 | gold | 18:05 New York, the evening before | 08:10 New York | 00:05 – 14:10 |
| X2 | gold | 13:35 New York | 16:45 New York | 19:35 – 22:45 |

Home hours: New York 09:30–16:00, Frankfurt 09:00–17:30, London 08:00–16:30, Tokyo 09:00–15:30, COMEX floor 08:20–13:30. Always bought, never sold. Monday to Friday; flat from 22:45 to 00:05 and all weekend. No order falls within two minutes of an announcement on FTMO's list (gold leaves at 08:10, not 08:15, because of the ECB).

*Correction of the same morning, before any return was computed (a test of the timetable found it):* in the three or four weeks a year when only America has changed its clocks, FTMO's pause begins at 21:50 in Frankfurt. D1 and K1 therefore leave at 15:55 in New York: 21:55 in Frankfurt all year, 20:55 in those weeks. The same for GER40 and UK100 held all day.

*Second correction, same morning, before any return (`q22 nights --check` found it):* from April 2020 to June 2023 Exness closed its Nikkei at 16:00 in New York and opened it at 19:00; J1 had a price at its exit on 41 days of 2020 and none of 2021 and 2022. J1 therefore leaves at 15:55 in New York like D1 and K1, and JP225 "all day" runs from 08:55 in Tokyo to 15:55 in New York. The check also showed the two sources of the American nights agreeing: at the very same minutes, 880 nights of 2020–2026, the difference is +0.05 to +0.24 bp on average, 0.4 to 0.8 bp in the middle.

**Sizes.** In each class (shares, gold) the same risk in every leg: 1 ÷ its volatility (RiskMetrics, λ = 0.94, own past days, at least 60). Each class is divided by the usual size of *this very basket* on the last 250 weekdays (weights 0.97 a day), so shares and gold carry the same risk; then the sum of the two likewise. A day is one unit of risk. A market joins when it has 60 days of its own.

**Data.** S&P 500 and Nasdaq futures, one minute, June 2010 to 9 July 2026 (already here), then Exness's public ticks of US500 and USTEC to 30 November 2026; DAX, FTSE, Nikkei: Exness, January 2020 to November 2026; gold: Exness, January 2016 to November 2026. Middle of bid and ask at the first tick of the five minutes.

**Costs,** the same in basis points for all years: FTMO's spread of the morning of 29 December 2026, times Exness's usual spread at the hour of the trade over that of 10:30 (since July 2026); **half a spread more for slippage**, in and out together; commission; 0.7% of each result where the instrument is not priced in dollars. Control: spread and slippage doubled.

**Gates.**
1. *It is there where I never looked:* D1, D2, K1 and J1 as one basket, 2020 to November 2026, before costs: t ≥ 1.65, and a higher Sharpe ratio than the same three indices in their home hours.
2. *It pays:* the whole book after costs, 2010 to November 2026: t ≥ 2; above zero until December 2018 and since January 2019.
3. *It is the hours, not only the rise:* after costs a higher Sharpe ratio than the same instruments held all day (US500, US100, JP225, gold 00:05–22:45; GER40 02:35–21:55; UK100 08:05–21:55 in Paris; one trade a day each).
4. *The account:* the policy fixed in AZ for a book that trades every day (Instant 0.40% a usual day, 1-Step 0.65%, 2-Step 1.00%). In Instant, with half of the average: above zero after the fee, and better than with none.

**If gate 2 fails,** one second try, fixed now: the book held all day of gate 3, with t ≥ 2.3.

*Described, without a gate:* each leg; each year; the American nights since 10 July 2026; the timetable moved by half-hours; with the forex of BA added, since the owner likes forex; with the day-trading program on the NQ and ES added.

**Expectation stated beforehand.** The Nikkei's Tokyo hours and gold's American morning are the best documented parts. Boyarchenko and others warn that one hour of the night is dead since 2021. I expect gate 1 with 60% of chance, gate 2 with 60%, gate 3 with 60%. Even if all pass, a book that only buys has ridden good years: a century gives shares a Sharpe ratio of 0.3 to 0.4 and gold less, so the figure to plan with is the half, not the whole.

**Tools:** `q22 fetch-cfd`, `q22 nights [--check]` → `results/nights_BB.{txt,json}`.

### Addendum BB — result (2026-12-29, run once; `q22 nights`, `results/nights_BB.{txt,json}` of commit f7c2b15; recomputed from the raw files with separate Python code, same Sharpe ratios to four decimals)

**Gate 1, PASSED: the effect is there where I had never looked.** DAX, FTSE and Nikkei, March 2020 to November 2026, before costs: home market closed, Sharpe +1.05 (t 2.71); home market open, +0.16 (t 0.41).

| Leg | Trades | Before costs | t | Cost | Left | t |
|---|---|---|---|---|---|---|
| U1 US500 while New York sleeps (since 2010) | 4,227 | +3.74 bp | 4.0 | 1.67 | +2.07 | 2.2 |
| U2 US100 while New York sleeps (since 2010) | 4,226 | +4.93 | 4.6 | 1.10 | +3.83 | 3.5 |
| D1 GER40 in the evening | 1,759 | +2.52 | 2.1 | 1.01 | +1.51 | 1.3 |
| D2 GER40 before Frankfurt opens | 1,720 | +0.44 | 0.4 | 1.01 | −0.57 | −0.5 |
| K1 UK100 in the evening | 1,730 | +2.02 | 2.0 | 1.34 | +0.68 | 0.7 |
| J1 JP225 while Tokyo sleeps | 1,695 | +5.91 | 2.4 | 2.98 | +2.94 | 1.2 |
| X1 gold until America's morning (since 2016) | 2,731 | +3.37 | 2.7 | 2.29 | +1.08 | 0.9 |
| X2 gold after the floor closes (since 2016) | 2,695 | +0.32 | 0.5 | 2.20 | −1.88 | −3.1 |

**Gate 2, NOT PASSED.** The whole book: Sharpe 1.34 before costs (t 5.4), **0.23 after (t 0.95)**; 2010–18 0.42, 2019–26 0.05. Costs take 11.8 of the 14.3 points a year.

**Gate 3, NOT PASSED.** Held all day, one trade a day each: 1.00 before costs, **0.58 after**.

**Second try, PASSED at the edge:** held all day, after costs, t 2.33 where 2.3 was asked. 2010–18 Sharpe 0.71 (t 2.0), 2019–26 0.46 (t 1.3). By instrument, after costs: US100 0.82, US500 0.68, JP225 0.35, GER40 0.29, UK100 0.22, gold 0.03.

**Gate 4, PASSED** with the book of the second try. Instant, two years, after the fee, days in order / drawn at random: +$4,881 / +$4,175 with the whole average, **+$2,279 / +$2,105 with half of it**, +$687 / +$546 with none; lost in all 0 to 4%.

*Described.* The timetable moved by half-hours is worse 91% of the time before costs (best: moved by three hours). The forex of BA added to the nights: 0.14 → 0.56 on the same days. With the day-trading program on the NQ and ES the correlation is −0.00. American nights since 10 July 2026: 102 nights, +4.1 and −1.2 bp before costs, too few to say anything.

**What this is worth.** The night effect: real before costs, not tradable by itself on this account: NON PROUVÉ after costs. The six instruments held all day: PLAUSIBLE, no more: a second try, a t that barely passes, 1.3 since 2019, and a book that only buys in years in which everything rose. The figure to plan with is the half.

**5 whys.**
1. *Why did the nights fail?* Costs took 82% of what they earned.
2. *Why so much?* Eight round trips a day. With the same risk in each leg the largest amounts go to the calmest hours: gold after the floor closes moves 30 bp and costs 2.2, that is 1.2 points of Sharpe for a leg that earns 0.2.
3. *Why did I cut the day so finely?* Because the papers say that home hours lose. In my years they earned about nothing (+0.5 to +2.3 bp): leaving for them avoids no loss and pays a round trip.
4. *Why does it matter so much here?* Because holding is one single premium. Slicing it adds trades, not returns.
5. *Root cause:* **a premium that is paid for holding must be bought once a day. Whatever is added has to be paid by somebody else, and must not depend on it.**

So next: hold the six all day, and look for a second payer who comes during the day. The day-trading program has one, and no correlation with this book: whoever must trade in the direction of the day's move (dealers who hedge options, leveraged funds). It has only ever been tried on the NQ and the ES. The DAX, the FTSE, the Nikkei, gold and the currencies are ground where I have never tested it (Addendum BC).

## Addendum BC — the trend of the day on ten markets where I never tested it, inside Instant's hours (written 2026-12-29, before any return below was computed; of the three new files only sizes and dates had been seen)

**The question** left by BB: holding is one premium, bought once a day. Who else pays during the day, for something that does not hang on it?

**The hypothesis, in one sentence.** When a market is further from its open than it usually is at that hour, it goes on the same way until its close, because dealers who sold options and leveraged funds must trade with the move; this is true of markets where I never looked, is left after FTMO's costs, and has nothing to do with the six instruments held all day.

**What is documented.**
* Zarattini, Aziz & Barbon, *Beat the Market* (Swiss Finance Institute 24-97, May 2024, https://ideas.repec.org/p/chf/rpseri/rp2497.html ): the fund on the S&P 500, 2007 to early 2024, Sharpe ratio 1.33 after costs, 1.8 trades a day. The same rule on 33 futures (commodities and share indices; no currencies), January 2007 to September 2024: two lose, 0.60 on average, 1.65 all together.
* Baltussen, Da, Lammers & Martens (Journal of Financial Economics 142, 2021, https://doi.org/10.1016/j.jfineco.2021.04.029 ): who pays, and why. The last half-hour follows the rest of the day on more than 60 futures, 1974–2020, before costs: Sharpe 1.73 for share indices, 1.42 for commodities, 0.87 for currencies. For currencies that is 0.85% a year, 0.34 bp a trade (my division), less than FTMO takes. They warn themselves that it "might not be exploitable to many investors after accounting for transaction costs".
* **Against it:** Mesfin (May 2026, https://arxiv.org/abs/2605.04004 ): fourteen families of day-trading signals on the micro Nasdaq future, 2021–2025: none passes after costs, eleven earn less than the cost of a trade. (The rule below is not among them.)

**What I have already seen.** The NQ and the ES with this very rule and with a variant of it that waits for both (the program P3): good until 2023 (NQ, 2019–2023, +1.7 to +12.0 bp a trade in every year), nothing since: −0.7 bp in 2024, −1.2 in 2025. And its cousin, the last half-hour of the American indices, lost after its paper (HEDGERS, −0.94). **Never looked at with any rule of this kind: the DAX, the FTSE, the Nikkei, the Australian index, gold, silver, oil, EUR/USD, GBP/USD, USD/JPY.**

**The rule,** the paper's, nothing adjusted. The day runs from the open to the close of the home market. At every half-hour after the open, the *usual noise* is the average over the last 14 sessions of the distance |price ÷ open − 1| at that hour. Upper edge: the higher of the open and yesterday's close, plus the noise; lower edge: the lower of the two, minus the noise. Above the upper edge *and* above the day's average price: bought. Below the lower edge *and* below the average price: sold. Otherwise out. Decided only at the half-hours; always out at the close. One thing differs: these prices come without volumes, so the average price counts every five minutes the same. A day without a price at every one of these moments (holidays, half days) is left out.

| Markets | Class | Hours of the day | In Paris (winter) | Prices |
|---|---|---|---|---|
| US500, US100 (already seen) | shares | 09:30–16:00 New York | 15:30–22:00 | futures since June 2010, Exness since 10 July 2026 |
| GER40 | shares | 09:00–17:30 Frankfurt | 09:00–17:30 | Exness since 2020 |
| UK100 | shares | 08:00–16:30 London | 09:00–17:30 | Exness since 2020 |
| JP225 | shares | 09:00–15:00 Tokyo, 15:30 since 5 November 2024 (https://www.jpx.co.jp/english/corporate/news/news-releases/1030/20241105-01.html ) | 01:00–07:30 | Exness since 2020 |
| AUS200 | shares | 10:00–16:00 Sydney | 00:00–06:00 | Exness since 2020 |
| gold | metals and oil | 08:20–13:30 New York | 14:20–19:30 | Exness since 2016 |
| silver | metals and oil | 08:25–13:25 New York | 14:25–19:25 | Exness since 2016 |
| USOIL | metals and oil | 09:00–14:30 New York | 15:00–20:30 | Exness since 2020 |
| EUR/USD, GBP/USD, USD/JPY | currencies | 08:20–15:00 New York (Chicago's old floor) | 14:20–21:00 | FXCM since 2012, Exness since May 2026 |

**Sizes** as in BB: in each class the same risk in every market (1 ÷ RiskMetrics volatility of the rule's own past results there, at least 60), the same risk in each class, one unit for a usual day of the whole.

**Costs** as in BB and BA: FTMO's spread of 29 December 2026 times the usual spread at that hour over that of 10:30, half as much again for slippage, commission, 0.7% of each result where the instrument is not priced in dollars (here USD/JPY too).

**Gates,** all on January 2020 to November 2026, the years in which every market is there.
1. *It is there where I never looked:* the ten markets as one book, before costs: t ≥ 1.65.
2. *It pays:* the same after FTMO's costs: t ≥ 2, and above zero both until May 2024 and since June 2024, when everybody could read the paper.
3. *It adds something:* one unit of HOLD (the six held all day, as BB left it) and one unit of this trend, brought back to one unit: after costs a higher Sharpe ratio than HOLD alone on the same days.
4. *The account:* the policy of AZ, unchanged. Instant, with half of the average: above zero after the fee and better than HOLD alone with half of its average, both in the order of the days and at random.

For gates 3 and 4 the trend is that of all twelve markets.

**If gate 2 fails,** one second try, fixed now and by cost alone, not by result: only the markets where a trade costs FTMO's client at most 1% of a usual day (table of AZ: GER40 0.5, gold 0.8, JP225 0.9, UK100 1.0; the others 1.3 to 2.7), t ≥ 2.3, both periods above zero. Gates 3 and 4 then take these four and US100 (0.5) and US500 (0.9).

**Forex gets its own answer,** because the owner likes it: the three pairs as one book, all years since 2012, before and after costs. It is called good on this account only with t ≥ 2 after costs.

*Described, without a gate:* each market; each year; bought and sold apart; 5 to 90 days of noise instead of 14; the timetable moved by half-hours; 2012–2019 and 2016–2019 where there are prices; with the forex of BA added.

*Not simulated:* FTMO allows no order within two minutes of a listed announcement on that instrument. The American indices are looked at at 10:00 and 14:00, when some come out; such an order would wait three minutes.

*Corrections of the same day, before any result (`q22 trend-day --check` and a comparison of the two sources of the S&P 500, sides only, found them):*
1. The two American futures change contract four times a year, always at 18:00 in New York, and the new one is 75 to 105 bp dearer in 2025–26. Yesterday's close is moved to the new contract. (Addendum BB is not touched: it buys at 18:05, no trade was held through a change.)
2. Exness opened the Australian index at 11:00 in Sydney during the northern winters of 2020 to 2023: those days are missing, and after them the usual noise was months old. The rule now decides only when the last close is at most a week old and the 14 sessions at most six weeks.

The futures and Exness's S&P 500 decide alike on 98.5% of the half-hours, all day long on 87% of the days; the rest are prices at the very edge (their moves since the open differ by 0.7 bp in the middle). A day's trades cost, in share of a usual day of the rule: US100 1.3%, GER40 1.7, US500 2.1, UK100 2.7, EUR/USD 3.0, GBP/USD 3.1, gold 3.1, JP225 3.7, AUS200 4.1, USD/JPY 4.4, USOIL 8.4, silver 9.8.

**Expectation stated beforehand.** The rule died on the Nasdaq when the paper came out, and Baltussen's version costs more than it earns on currencies. I expect gate 1 with 65% of chance, gate 2 with 25%, the second try with 30%, gate 3 with 45%, gate 4 with 35%, and forex good with 5%.

**Tools:** `q22 fetch-cfd --symbol AUS200|XAGUSD|USOIL`, `q22 trend-day [--check]` → `results/trend_day_BC.{txt,json}`.

### Addendum BC — result (2026-12-29, run once; `q22 trend-day`, `results/trend_day_BC.{txt,json}` of commit aa4361d; recomputed from the raw files with separate Python code: same trades and costs on all twelve markets, Sharpe ratios of the books equal to two decimals or better)

**Gate 1, PASSED: the trend of the day is there where I had never looked.** Ten markets as one book, 2020 to November 2026, before costs: Sharpe **+1.05 (t 2.76)**; shares +0.88 (t 2.25), metals and oil +0.39, currencies +0.60 (t 1.57). It did not die with the paper: +1.10 until May 2024, +0.98 since.

**Gate 2, NOT PASSED, by far.** After FTMO's costs **−1.47 (t −3.9)**.

**Second try, NOT PASSED.** GER40, UK100, JP225 and gold: 0.99 before costs, **−0.12 after**.

**Forex, NOT PASSED.** 2012–2026: +0.48 before costs (t 1.85), **−0.61 after (t −2.3)**. Only USD/JPY has something before costs (+0.79 bp a trade, t 2.3), and a trade costs 1.35.

| Since 2020, in share of the rule's usual day | Pays | Costs | Left |
|---|---|---|---|
| US100 (seen before) | 8.9% | 1.7% | **+7.2%** |
| US500 (seen before) | 6.8% | 2.7% | **+4.1%** |
| GER40 | 2.3% | 2.2% | +0.1% |
| USD/JPY | 4.7% | 6.0% | −1.3% |
| JP225 | 3.8% | 5.2% | −1.4% |
| gold | 1.6% | 4.1% | −2.5% |
| GBP/USD | 1.4% | 4.0% | −2.6% |
| UK100 | −0.1% | 3.4% | −3.5% |
| EUR/USD | −0.2% | 3.8% | −4.0% |
| AUS200 | 0.6% | 5.4% | −4.8% |
| silver | 2.5% | 13.2% | −10.7% |
| USOIL | −0.9% | 10.9% | −11.9% |

**Gate 3, PASSED.** The trend of the six cheapest added to the six held all day, 2020 to November 2026, after costs: 0.29 alone, **0.68 together (t 1.8)**, correlation −0.15.

**Gate 4, NOT PASSED.** Instant with half of the average: +$889 in the order of the days against +$2,112 for the six held all day alone; +$2,160 at random against +$1,470. Both ways were asked.

*Described.* The home hours are the right ones: the timetable moved by half an hour to four hours is worse in all 16 cases (+1.05 against −0.88 to +0.67). The memory of the noise hardly matters (5 to 90 sessions: 0.93 to 1.02 before costs). **US100 is an exception: +3.64 bp a trade after costs over all years (Sharpe 1.03, t 4.1), +4.26 since June 2024 (0.97, t 1.5), above zero in every year since 2017.** This is the paper's rule as printed. The program P3, which adds resting stops and waits for the S&P, made nothing in 2024 and 2025: the additions hurt.

**What this is worth.** The trend of the day: real before costs on markets not used to find it. After FTMO's costs nine of the ten new markets lose, all of forex among them, and the tenth (GER40) makes nothing: NON PROUVÉ after costs. On US100: PLAUSIBLE, no more, since that market was known before the test.

**5 whys.**
1. *Why did it fail?* The ten markets pay 1.6% of a usual day on average (7 of 10 above zero) and cost 5.8%.
2. *Why did ten markets not help?* Diversification multiplies what is left. When something is lost on each, it multiplies the loss.
3. *Why is something lost on each?* A spread and a commission are fixed; the toll is a small share of the day's move. A currency or an ounce of silver moves too little for what a trade costs.
4. *Why does US100 keep most of it?* It is the cheapest against its own moves of the 35 instruments whose spread FTMO showed (AZ, part 1), and there the toll is more than five times as large. (Leveraged funds and options on the Nasdaq are the obvious suspects; not tested.)
5. *Root cause:* **on this account the price of a trade decides, not the number of markets. What does not pay for its own trade must go, however well it diversifies.**

So next: only the instruments where a trade costs at most half a percent of a usual day in AZ's table, written before BB and BC: US100, US30, GER40; on each both premiums, holding and the trend of the day (Addendum BD).

## Addendum BD — only the cheapest instruments, both premiums on each (written 2026-12-29, before any return of US30 was computed and before any book below was)

**The question** left by BC: what is a book worth that keeps only the instruments whose moves are large against the price of a trade?

**The hypothesis, in one sentence.** Holding a share index inside the day and following its trend of the day are two premiums with different payers (fear of owning shares; hedgers who must trade with the move); on the instruments where a trade costs FTMO's client next to nothing both survive, and together they are worth more to the Instant account than six instruments held all day.

**The choice is made by cost alone,** from the table of AZ, part 1, written before BB and BC: a trade costs at most 0.5% of a usual day. That gives **US100 (0.5%), US30 (0.5%) and GER40 (0.5%)**; the next is gold at 0.8%. The choice is not the one that the results would make: US500, which did well in BB and BC, is out (0.9%), and GER40, whose trend left nothing, is in.

**What I have already seen.** US100: held (BB, 0.82 after costs) and its trend (BC, 1.03). GER40 since 2020: held 0.29, its trend 0.02. **US30: nothing, by the hour, in any addendum.** I also know that its sisters did well: US500 held 0.68, its trend 0.54 over all years and −0.15 since June 2024.

**The rules** are those of BB and BC, nothing changed. *HOLD:* bought US100 and US30 from 00:05 to 22:45 in Paris, GER40 from 02:35 to 21:55 (BB's table). *TREND:* the noise area, decided at the half-hours of the home market (US100 and US30 16:00 to 21:30 in Paris, out at 22:00; GER40 09:30 to 17:00, out at 17:30). Same risk in each instrument within a premium, one unit of risk for each premium, one unit for the whole. Costs as before (US30: FTMO's spread of 29 December 2026, 2.43 points, no commission). US30: Exness's public ticks, January 2020 to November 2026.

**Gates.**
1. *The one never seen:* US30 alone, HOLD and TREND together, after costs, 2020 to November 2026: t ≥ 1.65.
2. *The book of the three,* after costs, June 2010 to November 2026: t ≥ 3 (a higher bar, since two of the three are known), and above zero in 2010–2018, in 2019–May 2024 and since June 2024.
3. *A person is not a machine, and FTMO forbids orders within two minutes of the news:* every order of both premiums executed five minutes late: still t ≥ 2.5.
4. *The account:* the policy of AZ, unchanged. Instant with half of the average, June 2010 to November 2026: above zero after the fee and better than BB's six held all day on the same days, in the order of the days and at random.

**No second try.** If it fails, BB's six held all day stay the answer for this account, with their weak proof.

*Described, without a gate:* each premium alone; US100 alone; US500 in the place of US30; each year; spread and slippage doubled; the 1-Step and the 2-Step; how the account usually goes: days to the first payout, payouts, deepest day.

*Correction of the same day, before any result (`q22 cheapest --check` found it):* from mid-April 2020 to mid-June 2023 Exness closed US30 at 16:00 in New York and opened it at 18:30; held from 00:05 to 22:45 it would have had no price in 2021 and 2022. US30 is therefore held from 18:35 to 15:55 in New York, 00:35 to 21:55 in Paris (like the Nikkei in BB). *Second source:* Exness's US30 at 16:00 in New York against the closing level of the Dow Jones (Yahoo), 860 common days: daily moves correlate at 0.9995 and differ by 2.8 bp in the middle, 0.00 on average. Costs of a trade in and out: US100 1.10 bp, US30 0.59 to 0.72, GER40 0.81 and 0.7% of the result.

**Expectation stated beforehand.** Gate 1 45%, gate 2 75% (mostly known), gate 3 65%, gate 4 60%. US30 is the least volatile of the three American indices and its trend should look like that of the S&P 500: good until 2023, little since.

**Tools:** `q22 fetch-cfd --symbol US30`, `q22 cheapest [--check]` → `results/cheapest_BD.{txt,json}`.

### Addendum BD — result (2026-12-29, run once; `q22 cheapest`, `results/cheapest_BD.{txt,json}` of commit 88588dd; recomputed from the raw files with separate Python code: same Sharpe ratios to two decimals and more)

**Gate 1, NOT PASSED: the one instrument never seen does not confirm it.** US30, 2020 to November 2026, after costs: held 0.46 (t 1.2), as shares usually are; **its trend of the day −0.04**, and only 0.21 before costs; both together 0.10 (t 0.3).

**Gate 2, PASSED.** US100, US30 and GER40, held and followed, after costs: Sharpe **1.37 (t 5.5)**, June 2010 to November 2026; 1.59 in 2010–18, 1.19 in 2019–May 2024, 1.11 since June 2024 (t 1.75). With spread and slippage doubled 0.94 (t 3.7). Fourteen years above zero; 2010 and 2016 and 2022 at zero or a little under (−0.0, −0.9, −1.7% at 10% volatility).

**Gate 3, PASSED.** Every order five minutes late: 1.06 (t 4.2).

**Gate 4, PASSED.** Instant, two years, after the $3,202 fee, days in order / at random:

| | Whole average | Half of it | None of it |
|---|---|---|---|
| Six held all day (BB), same days | +$4,851 / +$3,897 | +$2,513 / +$2,069 | +$973 / +$629 |
| **The three cheapest, held and followed** | **+$9,806 / +$8,928** | **+$4,252 / +$3,412** | −$165 / −$624 |
| The same in the 1-Step ($533) | +$13,855 / +$13,174 | +$5,119 / +$4,334 | +$700 / +$449 |
| The same in the 2-Step ($577) | +$9,315 / +$8,635 | +$1,078 / +$1,621 | −$527 / −$316 |

With half of the average, a first payout comes within three months for 20 / 18% of the accounts, within a year for 67 / 57%, within two years for 87 / 74%; the fee is earned back by 86 / 72%. No account in the test was lost to the limits before it had been paid.

*Described.* **US100 alone does as well as the three: 1.42 (t 5.7); held 0.78, its trend 1.22 (t 4.9).** Since June 2024: held 0.05, its trend 1.15 (t 1.8). US500 in the place of US30: 1.35.

*A second source for US100, checked afterwards.* The numbers above come from the futures (Databento). FTMO sells a CFD; Exness's own CFD on the same index, January 2020 to 9 July 2026, same rules and costs: held (00:35 to 21:55) the two sources agree (daily results correlate at 0.9999, Sharpe 0.66 on both). **The trend of the day is weaker on the CFD: Sharpe 0.75 (t 1.9) against 1.00 (t 2.5) on the future, same 1,601 days.** The decisions are the same all day on 89% of the days; the rest are days on which the price stood within a hair of the line at a look. The gap (0.8 bp a day) is 1.6 times its own chance error: it may be luck, it may not. One more reason to plan with the half.

**What this is worth.** The numbers are the best of all the tests made for this account, and they come from US100, which was known before. US30 was the only fair examiner and it said no. Holding: PLAUSIBLE. The trend of the day on US100: PLAUSIBLE, with the strongest evidence I have found for any rule here (the paper's own Nasdaq future, 2007–2024, Sharpe 1.23; mine after a retail account's costs, 2010–2026, 1.22; since the paper 1.15), and with a real doubt: it does not extend to the Dow, and only weakly to the S&P 500 since 2024. The figure to plan with stays the half.

**5 whys.**
1. *Why did US30 fail?* Its trend of the day pays 2% of a usual day where US100 pays 9%.
2. *Why, with the same hours, the same news and lower costs?* What must trade with the day's move is not there. The documented payers are dealers in options and funds with leverage (Baltussen and others); the large ones follow the Nasdaq 100 and the S&P 500.
3. *Why did I choose the Dow?* Because BC taught me that the price of a trade decides, and I took it for the whole answer.
4. *Why did the book pass all the same?* US100 carries it. The others add neither gain nor harm.
5. *Root cause:* **a low price is needed, not enough. The payer must be there as well.** For the trend of the day, on FTMO's list, that is US100, and US500 less and less.

What follows for the account: US100 is the instrument; the others are company. No further rule is added: every one tried since AZ either costs more than it earns at FTMO or was already in US100. What is missing now is not another test on these years but days that do not exist yet.

## Addendum BE — the Instant book, frozen, and its forward test (written 2026-12-29; no five-minute price after 30 November 2026 had been read, only the prices and spreads that FTMO's page and Yahoo showed on 28 and 29 December)

**Why.** BD's last line: what is missing is days that do not exist yet. Before the owner puts money on this account, the rules are frozen and the judge is named.

**What is judged: US100 alone, the two premiums of BD.**
* *HELD:* bought at 00:05, sold at 22:45 in Paris (18:05 and 16:45 in New York), Monday to Friday.
* *FOLLOWED:* at 16:00, 16:30 … 21:30 in Paris (10:00 to 15:30 in New York): bought above the usual noise and above the average price of the day, sold below both, otherwise out; out at 22:00.
* One unit of risk each, their sum brought back to one unit by its own past; a usual day at full risk is 0.40% of the account; full risk while at least 3% are left above the limit, less in proportion under that; closed for the day at −2%; paid out from 0.5% of profit. **Changing any of it restarts the clock.**

**Why alone,** when BD's gates were passed by three? BD's root cause: a trade must be cheap and the payer must be there, and that is US100. US30, the only instrument never seen, failed; GER40's trend leaves nothing. One person can trade one instrument. And the choice gains nothing on paper that could be luck: 1.42 alone, 1.37 the three. The three are kept beside it on paper, and so is each premium alone.

**On which days.** From 30 December 2026. Prices: Exness's public ticks of USTEC, a CFD like FTMO's. Costs: 1.10 basis points a trade in and out, or what the account really pays if that is more.

**The rule,** the bounds of Addendum AX: looks every half-year from 31 December 2027 (261 weekdays) to 31 December 2031 (1,305). **PROVEN** if t ≥ 2.42 × (1305/n)^¼; **DEAD** if t ≤ −1.5; otherwise **OPEN**. How often a book without an edge, with half of what was measured and with all of it gets each verdict is computed with the study below, before the first new day.

**The owner's own stop, in money.** One Instant account at a time is all FTMO allows. If the first one has paid nothing after twelve months, no second one before the verdict PROVEN.

**What the first weeks can tell,** in FTMO's free trial, before any money: the real spread of US100 between 16:00 and 22:00 and at 00:05 in Paris (assumed: about 2 points in and out, slippage included about 3), and whether the orders can be placed on time.

**Described with the same program, no gate, nothing chosen from it** (`q22 instant-study` → `results/instant_BE.{txt,json}`): US100 alone in the three accounts; each premium alone (the trend alone is what a person can do in the evening without a night order); the same book on Exness's CFD prices since 2020; the verdict's error rates.

**Expectation stated beforehand:** a true Sharpe near 0.7, half of what was measured; the most likely end after five years is OPEN.

**Tools:** `q22 instant-today`: the plan of the day (lots, hours, lines), the account's limits, and the count of the new days.

*Amendment of the same day, before any new day exists:* the bounds of AX were made for a book of monthly positions. On this book's days they let one without an edge through in 0.1 to 1.0% of cases, not in the 5% that AX promised, and would miss half an edge in four cases out of five. **The bound becomes 1.85 × (1305/n)^¼** (2.77 after one year, 1.85 at the end), DEAD stays at t ≤ −1.5:

| The book's true Sharpe | proven | dead | open after five years |
|---|---|---|---|
| 0 (no edge) | 4.9 / 1.4% | 21 / 10% | 74 / 88% |
| 0.71 (half of what was measured) | 46 / 42% | 3 / 0% | 51 / 57% |
| 1.42 (as measured) | 94 / 96% | 0 / 0% | 6 / 3% |

(20,000 paths of the book's own days: drawn one by one / in stretches of a quarter.)

### Addendum BE — the study (2026-12-29; `q22 instant-study`, `results/instant_BE.{txt,json}`; described only, nothing chosen from it)

**US100 alone, after costs, two years, days in order / at random, average after the fee:**

| | Whole average | Half of it | None of it |
|---|---|---|---|
| Instant ($3,202): held and followed | +$10,573 / +$9,575 | **+$4,649 / +$3,479** | −$737 / −$804 |
| Instant: held only | +$5,776 / +$5,356 | +$2,200 / +$2,330 | −$294 / +$90 |
| Instant: followed only (evenings) | +$5,437 / +$5,076 | +$846 / +$1,010 | −$1,943 / −$1,740 |
| **1-Step ($533): held and followed** | +$15,870 / +$13,166 | **+$5,432 / +$4,282** | +$652 / +$407 |
| 2-Step ($577): held and followed | +$9,931 / +$8,360 | +$1,856 / +$1,610 | −$431 / −$263 |

With half of the average, 88 / 75% of the Instant accounts pay at least once in two years (first payout within three months 18 / 17%, within a year 67 / 57%); 54 / 42% of the 1-Step accounts do.

*Sizes one day old* (what the daily command knows at five past midnight): Sharpe 1.38 instead of 1.42.

*Second source, July 2020 to November 2026, same hours:* future 0.93, Exness's CFD 0.86. **These six and a half years are weaker than the whole history (1.42),** and it is the held part that is weak there: 0.12 and 0.16, against 1.29 and 1.16 for the trend. Instant with half of the average on these years alone: +$2,800 / +$1,243 on the future, +$2,525 / +$1,242 on the CFD.

*Checked with separate code* (Python, from the raw prices and the text of the rules): Instant +$10,804, +$4,729, −$707 in order. 1-Step +$18,428, +$5,863, +$697: better than the program, because on two days (24 June 2016, 4 April 2025) the program books the worst five minutes of the day on top of the stop and loses accounts that a stop order would have saved. The program's cautious numbers stay.

**5 whys.**
1. *Why is the trend alone, the better half by its Sharpe ratio (1.22 against 0.78), worth less to Instant than holding (+$846 against +$2,200 with half of the average)?* Its first payout comes late: a third of the accounts have one after a year, two thirds of those that hold.
2. *Why late?* It earns on a few large days, and Instant pays only when the best day is at most 30% of the profit.
3. *Why does that cost so much there?* While the account waits, its limit has already followed the best balance up, and it never comes back down.
4. *Why not in the 1-Step?* It asks for 50%, and gives the whole limit back after each payout.
5. *Root cause:* **Instant sells time, not better terms: no evaluation, for six times the price, a stricter rule and a limit that never returns.** With the same book the next euro is made by the choice of the account, not by another instrument.

What follows: the instrument is US100; the account that suits it is the 1-Step: six of them cost what one Instant costs. The daily command serves both (`--account 1-step`).

### Addendum BE — the spread at the hours when the rules trade (written 2026-12-29, 17:35 in Paris, before FTMO's spread at 22:45 and 00:05 was seen)

**Why.** FTMO's US100 opens at 00:05 in Paris and closes at 22:50 (its public table of hours, https://ftmo.com/en/symbols/). HELD buys in the very first minute, when a spread is usually at its widest. The tests pay 1.10 basis points a trade in and out, about 3.1 points: the spread seen in the middle of a morning and half of it as slippage.

**Already seen: New York's first two hours** (the same page, 29 December, 15:30 to 17:22 in Paris, 24 page loads, three readings each). US100 showed 1.45 points at every one of the 72 readings: 0.52 basis points, 0.78 with the slippage. AZ's order holds and US100's lead grows. One trade in and out, spread and commission, as a share of the instrument's usual day:

| | the morning (AZ) | New York's first two hours |
|---|---|---|
| **US100** | 0.48% | **0.34%** |
| US30 | 0.52% | 0.45% |
| GER40 | 0.50% | 0.50% |
| US500 | 0.89% | 0.81% |
| JP225 | 0.86% | 0.86% |
| gold | 0.82% | 0.96% |
| EURUSD | 1.53% | 1.53% |
| GBPUSD | 1.55% | 1.55% |
| USDJPY | 1.46% | 1.60% |

**What is read tonight:** US100 on the same page, every four seconds from 22:40 to 22:52 and from 00:03 to 00:24 in Paris.

**What waiting costs** (described with one-minute prices of the future; January 2020 to July 2026, the 1,620 days on which every minute below has a price; a purchase some minutes after 00:05 against one at 00:05): one minute +0.03 basis points a day (error 0.10), five −0.14 (0.20), ten −0.39 (0.26), fifteen −0.32 (0.31), twenty-five −0.59 (0.35). Since 2010, 2,947 days: ten minutes −0.17 (0.17). Up to ten minutes cost at most about a point, and that cannot be told from luck.

**What will be done with what is read, fixed now.** The hours of the frozen book do not change.
* The price of a HELD trade is the mean of the two spreads, at 00:05 and at 22:45, and half of it again as slippage. If that is at most 3.1 points, nothing changes.
* If it is more at 00:05 but at most 3.1 points again by 00:15, the numbers stay and the way to buy is: wait for the spread, at the latest until 00:15.
* If it is still more at 00:20, HELD's cost is raised to what was seen, `q22 instant-study` is run again, and the numbers of README §7.17 and of the results page are replaced.

The daily command prints the waiting rule whatever is seen tonight, because one evening says nothing of the others (Sunday's reopening, the nights of large news): above 3.1 points at 00:05, wait until the spread is back under it, at the latest until 00:15. The forward test goes on counting 00:05 and 1.10 basis points, or what the account really pays if that is more.

One evening of a quiet holiday week is one evening. FTMO's free trial stays the real check.

### Addendum BE — FTMO's spread at 22:45 and 00:05, read; the third case applies (written 2026-12-30, 00:28 in Paris, before the study was run again)

**What was read:** US100 on FTMO's public page, 537 readings from 22:26 to 00:22 in Paris, no error; every four seconds around the two hours. Between 22:50 and 00:05 the market was closed and the page showed its last price.

| hour of Paris | spread, points | readings |
|---|---|---|
| 22:26 to 22:49 | 2.03, always | 160 |
| 00:05:00 to 00:05:12, the opening | **2.93** | 4 |
| 00:05:16 to 00:06:44 | 2.83 | 23 |
| 00:06:48 to 00:14:58 | 2.53 to 2.83 | 121 |
| 00:15:02 to 00:19:18 | 2.23 to 2.43 | 65 |
| 00:19:32 to 00:22 | 2.93 again | 37 |

**What the rule says.** A HELD trade costs 1.5 × (2.93 + 2.03) / 2 = **3.72 points, 1.34 basis points.** The tests paid 3.1 points. It is still 3.35 with a purchase at 00:15, 3.72 with one at 00:20, and 3.20 at the best moment, 00:18. The third case applies: HELD's cost is raised, the study is run again, the numbers are replaced.

**What changes, fixed before the new numbers are seen.**
* HELD pays 1.34 basis points a trade, in every year and on both sources: 0.79 for the purchase, 0.55 for the sale.
* FOLLOWED stays at 1.10, though New York's first two hours showed 0.78. The rule said nothing of lowering a cost, and nothing is lowered.
* The forward test counts HELD at 1.34 from its first day, 30 December 2026: the freeze said 1.10, or what the account really pays if that is more. Hours, sizes and limits do not change.
* The waiting rule does not change either: tonight's 2.93 points were under its 3.1, so the purchase would have been made at once. Waiting until 00:15 would have saved 0.4 points, slippage included, 0.14 basis points; what ten minutes cost on average is known only to 0.26 (above).
* Expected: the Sharpe ratio of both rules together falls by about 0.02, of HELD alone by about 0.03, and the accounts lose a few percent of their value.

**Why the tests were wrong about it.** They took FTMO's spread of a morning and Exness's profile over the day, which is flat for US100. FTMO's is not: 1.45 points while New York trades, 1.95 in the morning, 2.03 in the evening, 2.93 at the opening. Two brokers, two clocks.

### Addendum BE — the study with HELD's own cost (2026-12-30; `q22 instant-study`, `results/instant_BE.{txt,json}`)

| after costs | HELD at 1.10 bp | **HELD at 1.34 bp** |
|---|---|---|
| Sharpe ratio, both rules, February 2011 to November 2026 | 1.42 (t 5.7) | **1.40 (t 5.6)** |
| 2010–18 / 2019 to May 2024 / since June 2024 | 1.59 / 1.54 / 0.78 | **1.55 / 1.51 / 0.76** |
| both, all costs twice as large | 1.06 | **1.00** |
| both since July 2020, future / Exness's CFD | 0.93 / 0.86 | **0.91 / 0.83** |
| HELD alone, all years / since June 2024 | 0.78 / 0.05 | **0.75 / 0.02** |
| FOLLOWED alone, all years / since June 2024 | 1.22 / 1.15 | 1.22 / 1.15 |
| Instant $100K, two years, half of the average | +$4,649 / +$3,479 | **+$4,522 / +$3,378** |
| 1-Step, half | +$5,432 / +$4,282 | **+$5,265 / +$4,175** |
| 2-Step, half | +$1,856 / +$1,610 | **+$1,741 / +$1,551** |
| Instant, the whole average / none of it | +$10,573 / +$9,575; −$737 / −$804 | **+$10,640 / +$9,340; −$751 / −$807** |
| 1-Step, the whole average / none of it | +$15,870 / +$13,166; +$652 / +$407 | **+$15,430 / +$12,716; +$601 / +$403** |

(Accounts: days in order / quarters at random, after the fee. Instant's whole average rises in one of the two counts because a payout falls on another day: that is noise, not gain.) Two years of sixteen stay below zero: 2016 −1.2%, 2022 −2.0% at 10% volatility. The fall is what was expected, 0.02 and 0.03 of Sharpe ratio.

*Checked with separate code* (Python, raw prices and the text of the rules): Sharpe ratio 1.398; Instant +$10,821, +$4,677, −$750 and 1-Step +$17,808, +$5,705, +$675 with the whole, half and none of the average, days in order. The program's cautious numbers stay.

*The forward test's error rates* hardly move: a book without an edge is called PROVEN in 4.9 / 1.4% of cases, one with half of what was measured in 45 / 41%, one with all of it in 93 / 96%.

**5 whys.**
1. *Why did the numbers fall?* A HELD trade costs 3.7 points at FTMO, not 3.1.
2. *Why?* At 00:05, the minute in which FTMO's US100 opens, its spread is 2.9 points: twice that of New York's first hours.
3. *Why did the tests not pay it?* They took the spread of a morning and laid another broker's profile of the day over it, and that profile is flat.
4. *Why another broker's?* FTMO shows its spread of the moment and publishes no history, and I had looked by day only.
5. *Root cause:* **the price of a trade belongs to the broker and to the hour, not to the instrument. It has to be read there and then, before the test, not after it.**

What follows. Both rules now pay for the dearest spread seen at or near their own hours: HELD its two; FOLLOWED 2.05 points, as much as the page showed at 22:26, soon after its last trade (2.03), and more than from 15:30 to 17:22 (1.45). The cost is settled as far as a public page can settle it; the free trial shows the rest. The open question is again the edge, and it is HELD that needs it most: after costs it has earned nothing since June 2024 (0.02, chance error 0.6). That cannot be told from bad luck, and a frozen book is not changed for it: the forward test keeps each premium alone beside the book, on paper, and will say which half carries it.

## Addendum BF — divergences: how often a day offers one, on the Nasdaq and on forex, and what they are worth (written 2026-12-30, before any trade on a divergence of these markets was computed; of the prices only the correlations below had been looked at)

**The owner's question.** "I want you to think about the chance that I find a setup daily on Nasdaq, versus on Forex pairs. And think about how can I found divergences with: NQ and US index; Forex pairs with uncorrelated pairs."

*How it is read.* "US index" is the US dollar index: the owner named it first as something "inversely correlated" with the Nasdaq (Addendum X4). The S&P 500 and the Dow are covered as well. "Uncorrelated pairs" are pairs that move in opposite directions; pairs without any link are measured too, because the answer differs.

**What is known.** Between NQ and ES, divergences were tested five times (Addenda D, S, T, U, V: 3,926 cells in V alone) and carry no direction that survives costs. Never tested: the Nasdaq against the dollar or the Dow, and any currency pair against another. Two papers set the expectation for forex: technical rules chosen by a program on intraday prices earn nothing once costs and trading hours are counted (Neely & Weller 2003, Journal of International Money and Finance 22, https://econpapers.repec.org/RePEc:fip:fedlwp:1999-016 ); "for most pairs of exchange rates lagged effects are absent" from one minute to the next (Basnarkov, Stojkoski, Utkovski & Kocarev 2019, https://arxiv.org/abs/1906.10388 ). I know of no paper on divergences at swings.

**Seen before this was written:** correlations of 15-minute moves, 7:00 to 21:00 UTC, by year, 2012–2026. US100 with US500 0.80 to 0.97; with US30 0.60 to 0.86 (since 2020); **with the dollar index −0.44 to +0.14: weak, and its sign changes**; with AUD/USD 0.08 to 0.61. EUR/USD with GBP/USD 0.45 to 0.83, with USD/CHF −0.65 to −0.95, with the dollar index −0.95 to −0.98 (the euro is 57.6% of it). AUD/USD with NZD/USD 0.77 to 0.92, with USD/CAD −0.51 to −0.78.

**Data.** US100 and US500 as in BE (futures from June 2010, Exness from 10 July 2026), US30 (Exness, 2020), seven currency pairs (FXCM from 2012, Exness from May 2026), five-minute steps, to 30 November 2026. The dollar index is built minute by minute with ICE's formula (https://www.ice.com/publicdocs/ICE_USDX_Brochure.pdf ) from FXCM's five pairs; the krona, 4.2% of it, is not in the archive and its weight goes to the euro. From May 2026 on, and as a check from June 2021 on, Exness's own dollar index.

### Definitions

* **Candles** of 15 and 60 minutes (judged), and of 5 minutes (described). A market that usually moves the other way is turned upside down first.
* **A divergence** (as in Addendum T): during a candle, one market goes under its last swing low — lower than the two candles before it, not higher than the two after it, untouched since, at most 64 candles old — while the other has not gone under its own lowest price of that moment (the swing's candle, the one before, the one after). Highs in mirror image. Either market may be the one that breaks. It is known when the candle closes.
* **Which market is traded:** the cheaper of the two at FTMO, against its usual move (Addendum AZ): US100 always; among currencies in the order EUR, GBP, JPY, AUD, NZD, CHF, CAD.
* **Reversal** (how it is taught, https://www.tradingview.com/script/8FyXyvXM-SMT-Divergence-ICT/ ): bought after a divergence at the lows, sold after one at the highs, at the first price after the close of the candle, between 8:00 and 21:00 in Paris. Stop just beyond the furthest price of the traded market since the swing, at least half of the usual height of a candle (last 14) away. Target twice that distance; out at 16:45 in New York (22:45 in Paris) at the latest. When a five-minute step touches both, the stop counts. One trade at a time per duo and candle length. **Following** is the same trade in the other direction, same distances. Described: targets of one and three times the distance, and none.
* **The strict setup** (levels, hours and the engulfing candle that the owner asked for in his first message): the broken level is also the furthest price of the last 24 hours; the break comes in the usual "killzones" — for currencies 2:00–5:00 and 7:00–10:00 in New York, for US100 8:30–11:00 —; and one of the next three candles of the traded market engulfs the one before it in the direction of the reversal while the other market still holds. In at the close of that candle, same stop and target. In between, three steps are described: the level alone; the level and the hours; the engulfing candle alone.
* **Costs** of FTMO by the half-hour: spread, commission, slippage as in AZ (currencies: half the spread at that hour and 0.1 pip a side, $2.50 a lot and side) and BD (US100: 0.75 of the spread a side); 0.7% of each result when the pair is not priced in dollars. Results in **R**, the distance of the stop. t counts all results of one day as one draw.

### Groups

| | Traded | Compared with | From |
|---|---|---|---|
| N1 | US100 | US500 | June 2010 (known to fail; repeated with these definitions to compare) |
| N2 | US100 | US30 | 2020 |
| **N3** | US100 | the dollar index, upside down | 2012 |
| **F1** | the cheaper pair | each of the 21 duos of seven pairs, on days when their correlation over the last 60 weekdays was at least 0.6, or at most −0.6 (then upside down) | 2012 |
| F2, F3 | the cheaper pair | the same duos, correlation between 0.3 and 0.6; under 0.3 | 2012 |

*Described by name:* US100 with AUD/USD; EUR/USD and GBP/USD with the dollar index; EUR–GBP, EUR–CHF, AUD–NZD, AUD–CAD.

### Questions

1. **How often** (facts): share of weekdays with at least one divergence, and with at least one strict setup, between 8:00 and 21:00 in Paris; for one duo, and for all duos of F1 together.
2. **What is it worth?** Judged: N3 and F1, 15 and 60 minutes, any divergence and the strict setup, both directions: 16 numbers. **Pass: after costs, t ≥ 3 over all years and above zero in 2012–2018 and in 2019–2026.** Compared with entries at the same hour on five other days within six weeks, same direction, same distance against the usual candle: what a coin toss wins.
3. **Does the second chart add anything?** (described) Breaks of the traded market alone against breaks in which the other one breaks too, same trade: difference before costs and its t.
4. **Does the gap close?** After a divergence, the one that broke against the one that held, both in units of their usual move of a candle: result after four candles and at the day's end. Judged: N3 and F1 at 15 and 60 minutes after four candles, |t| ≥ 3, larger than the costs of both legs, same sign in both halves: 4 numbers. (The dollar index has no spread on FTMO's page: it is given that of EUR/USD, the cheapest of its parts.)
5. **Is the second chart useful as a veto?** Rule 2 of the frozen book (FOLLOWED) trades US100 when it leaves its usual noise. If the whole market moves, somebody must follow; if only the Nasdaq does, perhaps nobody must. A trade is *confirmed by US500* when the same rule holds US500 on the same side at that look, and *confirmed by the dollar* when the dollar index stands on the other side of its price of 15:30. Judged, direction fixed: confirmed trades earn more than the others, after costs, in units of the day's risk, t of the difference ≥ 2.3, same sign in 2010–2018 and 2019–2026: 2 numbers.

*How much luck these 22 numbers allow:* 2.2% for the sixteen, 1.1% for the four, 2.1% for the two: about 5% for one false pass, before the halves.

**If something passes** it is a candidate, not a rule: the frozen book BE does not change, the candidate goes through FTMO's Instant and 1-Step as in BE and gets its own count of days that do not exist yet. **If nothing passes**, divergences are not traded; the answer to the owner is then the first table, and where the second chart may still help him to read the market.

**Expectation stated beforehand.** Divergences on more than 95 days of 100, on both; strict setups on 5 to 20 of 100 for one duo, on more than half for the 21 duos together. No direction: before costs within 0.03 R of a coin toss, after costs about −0.05 R on US100 and −0.1 to −0.2 R on currencies at 15 minutes, a third of that at 60. The second chart adds less than 0.03 R. The gap of linked currencies closes a little, less than two legs cost. The veto of US500: one chance in three to pass; the dollar's: one in ten.

**Tools:** `q22 fetch-dollar`, `q22 fetch-cfd --symbol DXY`, `q22 divergences` → `results/divergences_BF.{txt,json}`.

**Checked before the run, no result seen** (`q22 divergences --check`): with these candles US500 breaks and US100 holds 17.9 times a week, the reverse 21.4 (Addendum T, one-minute prices: 18.2 and 21.7). The dollar index built from its pairs follows Exness's own at 0.997 (15 minutes) and 0.998 (60 minutes) from July 2021 to April 2026; 84 and 88% of its divergences with US100 are found with both. The answer to question 1 was printed by the same command: counts only, nothing about what follows a divergence.

### Addendum BF — result (2026-12-30; `q22 divergences`, run once, `results/divergences_BF.{txt,json}`)

**None of the 22 numbers passes. A divergence is easy to find on both markets, every day; after it the price goes neither way more often than after any other moment, and the trade then pays its costs.**

**1. How often** (weekdays since 2019, 8:00 to 21:00 in Paris, candles of 15 minutes; 60 minutes in brackets)

| | any divergence | a day | strict setup |
|---|---|---|---|
| US100 with US500 | 99% of the days (77) | 5.0 (1.4) | 4% (5) |
| US100 with US30 | 100% (89) | 6.5 (2.0) | 4% (6) |
| US100 with the dollar index | 100% (92) | 7.1 (2.1) | 7% (6) |
| one linked currency duo | 100% (88) | 6.6 (1.9) | 13% (12) |
| any of the linked currency duos, 10 on an average day | 100% (99) | | **54% (49)** |

Currencies have more strict setups because there are more of them, and because their two "killzones" last six hours, that of the indices two and a half.

**2. What it is worth** (target twice the stop, FTMO's costs, in units of the stop's distance)

| judged | candles | trades | won | needed | same hour, other days | before costs | costs | **after** | t | the same trade the other way |
|---|---|---|---|---|---|---|---|---|---|---|
| US100 with the dollar, any | 15 | 16,112 | 35% | 40% | 35% | −0.005 | 0.129 | **−0.134** | −12.5 | −0.136 |
| US100 with the dollar, strict | 15 | 269 | 41% | 44% | 42% | −0.033 | 0.034 | **−0.066** | −1.0 | −0.019 |
| linked currencies, any | 15 | 117,688 | 35% | 42% | 35% | +0.010 | 0.198 | **−0.188** | −31.8 | −0.203 |
| linked currencies, strict | 15 | 3,874 | 38% | 40% | 37% | +0.035 | 0.089 | **−0.054** | −1.9 | −0.080 |
| US100 with the dollar, any | 60 | 6,147 | 36% | 41% | 37% | −0.046 | 0.066 | **−0.112** | −7.0 | −0.046 |
| US100 with the dollar, strict | 60 | 205 | 44% | 52% | 48% | −0.069 | 0.018 | **−0.088** | −1.7 | −0.022 |
| linked currencies, any | 60 | 41,860 | 37% | 42% | 38% | −0.015 | 0.106 | **−0.121** | −13.4 | −0.088 |
| linked currencies, strict | 60 | 3,225 | 42% | 47% | 44% | −0.035 | 0.044 | **−0.079** | −3.4 | −0.032 |

Of the 390 averages in the whole table (13 groups, five setups, three candle lengths, both directions) 7 end above zero after costs, none with a t above 1.3.

One small thing is real. On five-minute currency candles (described, not judged) the trade does better than the same one at that hour of other days: +0.018 R with linked duos (t +4.9, 302,912 trades), +0.019 with loosely linked ones (t +5.8), +0.023 without a link (t +4.8). It costs 0.33 to 0.38 there, sixteen to nineteen times as much, and it does not need the second chart: it is there without a link as well. At 15 minutes it is +0.012 (t +2.0), at 60 minutes −0.013 (t −1.3).

**3. The second chart** adds nothing on currencies: breaks of one alone against breaks of both, −0.022 to +0.004 R in the three groups at 15 and 60 minutes, |t| at most 1.5. On US100 what it adds goes against the trade that is taught: −0.04 R with US500 (t −2.4), −0.06 with US30 (t −2.1). When the Nasdaq goes through its level alone it tends to go on a little, too little to be traded (after costs −0.16).

**4. The gap** of linked currencies does close, and it can be measured: at five minutes AUD/USD against NZD/USD gives back 0.050 of a usual move in twenty minutes (t +10.3), EUR/USD against USD/CHF 0.044 (t +7.0). Two legs cost 0.79 and 0.56 of such a move: **thirteen to sixteen times as much.** At 15 and 60 minutes nothing judged passes.

**5. The veto.** Rule 2's trades on US100 earn as much without the other market as with it: confirmed by US500 +0.083 against +0.068 units of risk (difference t +0.5), by the dollar +0.088 against +0.064 (t +0.7). Leaving out the trades that are not confirmed lowers the Sharpe ratio from 1.25 to 0.99 and 1.08. The frozen book keeps every trade.

**6. Real partner, false partner** (described, thought of after the run). How many breaks are divergences, 15-minute candles since 2019, against the same partner's prices of one and two weeks earlier or later, which cannot know anything:

| | correlation, last 60 weekdays | real partner | false partner |
|---|---|---|---|
| EUR/USD with the dollar index | −0.97 | 23% | 41% |
| **US100 with US500** | +0.93 | **27%** | 41% |
| AUD/USD with NZD/USD | +0.81 | 32% | 42% |
| US100 with US30 | +0.63 | 35% | 40% |
| EUR/USD with USD/CHF | −0.68 | 36% | 41% |
| GBP/USD with the dollar index | −0.87 | 36% | 41% |
| EUR/USD with GBP/USD | +0.82 | 38% | 41% |
| AUD/USD with USD/CAD | −0.60 | 39% | 41% |
| US100 with AUD/USD | +0.50 | 40% | 42% |
| **US100 with the dollar index** | −0.08 | **41%** | 41% |

Counted first in Python; `q22 divergences` now prints the same table, for 60-minute candles as well (the same picture: 21% against 39% for EUR/USD with the dollar index, 39% against 40% for US100 with it).

**The Nasdaq diverges from the dollar index as often as from the dollar index of another week.** There is no link that a divergence could break. The fewer divergences a partner shows, the more each of them says.

*Checked with separate code* (Python, from the text of the plan and the raw prices): the same number of trades in ten groups, 41,860 for the linked currencies at 60 minutes with the same average (−0.1211 R) and t (−13.42), the same days with a setup, the same gap (+0.0501, t +10.28, 67,711 cases). 190 tests pass.

*Correction to the plan (after the result):* it quotes half a sentence of Basnarkov and others. The whole of it reads "even though for most pairs of exchange rates lagged effects are absent, there are many pairs which pass statistical significance tests", and they conclude that information "does not spread instantaneously". Point 4 agrees with the whole sentence: a delay can be measured on linked currencies, and it is worth a thirteenth to a sixteenth of what two trades cost.

**The expectation** was right on direction, costs and frequency; the strict setup is rarer on US100 with US500 and US30 (4% of days, 5 to 6% on 60-minute candles) than the 5 to 20% I expected. The veto of US500, one chance in three, fails.

**5 whys.**
1. *Why does a divergence not pay?* The trade after it wins as often as one opened at the same hour of another day (35%), and 40 to 42% are needed.
2. *Why no more often?* Because whether the other market holds or breaks too makes no difference to what follows.
3. *Why no difference?* A divergence describes the past: over the last hours one has moved less than the other. Both prices are public in the same second; where a gap has to close it has closed, but for a remainder.
4. *Why is the remainder not ours?* It is a sixteenth of what two trades cost at the firm. Those who close gaps pay a fraction of that, and stop when what is left is worth their costs, not mine.
5. *Root cause:* **a setup is a picture, not a payment. Its number says how often two charts differ — without a link, as often as with a chart of another week —, not how often somebody pays.**

**What follows.** The number of setups does not decide between the Nasdaq and forex; what one of them earns after costs does. Measured so far: on US100 two rules with a positive average, one every day, one on 56% of the days; on currencies four families (by the clock, days when somebody must trade, trend of the day, divergences) and none that pays its costs. A second chart remains useful for one thing, which it does well: it shows which two trades are one and the same bet. Divergences are closed as a source; the book does not change.

*For the owner's charts:* `tradingview/divergence.pine` marks the same divergences, shows the link and hides them when it is under 0.6. Its text, converted line by line and run on 5,000 candles of four pairs of markets, finds the engine's divergences and no other: 463, 605, 570 and 58. TradingView itself has not compiled it. Since the wording on it was changed (33 to 36 won, 39 to 44 needed: all five kinds of duos), checked again on every divergence, not only those at the furthest price of the day: 463, 605, 570 and 560, the same.

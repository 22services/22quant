//! q22 — multi-strategy, regime-aware, prop-firm-compliant trading system.
//!
//!   q22 rules                         list prop-firm presets and their compliance notes
//!   q22 backtest -c cfg --data S=path backtest one config (prop replay on by default)
//!   q22 compare  -c cfg --data S=path ablation: regime gating on/off, each strategy alone
//!   q22 run      -c cfg               paper / replay / live trading + dashboard
//!   q22 serve    --reports dir        dashboard for backtest reports only

mod betas_cli;
mod coin_pairs_cli;
mod appcfg;
mod backtest;
mod dashboard;
mod datafiles;
mod divergence_cli;
mod flow_cli;
mod forward_cli;
mod ftmo_costs;
mod funding_arb_cli;
mod contract_cli;
mod crypto_cli;
mod crypto_fetch;
mod bybit_fetch;
mod clock_cli;
mod clock_fetch;
mod carry_book_cli;
mod carry_bybit_cli;
mod issuance_cli;
mod patience_cli;
mod perp_fetch;
mod premia_cli;
mod rankings_cli;
mod trend_cli_aa;
mod zone_cli;
mod lab;
mod macro_cli;
mod macro_fetch;
mod cheapest_cli;
mod instant_cli;
mod nights_cli;
mod trend_day_cli;
mod payer_days_cli;
mod payer_fetch;
mod payers_cli;
mod runner;
mod shares_cli;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use chrono::NaiveDate;
use clap::{Parser, Subcommand};
use rand::Rng;
use serde_json::json;
use tokio::sync::{mpsc, RwLock};

use q22_engine::prop::PropRules;

#[derive(Parser)]
#[command(name = "q22", version, about = "Regime-aware multi-strategy trading engine with prop-firm compliance and a local dashboard")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List prop-firm presets (or show one in full).
    Rules { name: Option<String> },
    /// Backtest a config on CSV data.
    Backtest {
        #[arg(short, long)]
        config: PathBuf,
        /// SYMBOL=path[@Timezone] (repeatable). Naive timestamps are UTC unless a timezone is given.
        #[arg(long, required = true)]
        data: Vec<String>,
        #[arg(long)]
        from: Option<NaiveDate>,
        #[arg(long)]
        to: Option<NaiveDate>,
        /// Disable prop-evaluation replay (one continuous account).
        #[arg(long)]
        no_replay: bool,
        /// Number of configurations tried so far (deflates the Sharpe ratio).
        #[arg(long, default_value_t = 1)]
        trials: usize,
        #[arg(long, default_value = "backtest")]
        label: String,
        /// Write the JSON report here (default: reports/<label>.json).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Ablation study: regime gating on/off and each strategy alone, with deflated Sharpe.
    Compare {
        #[arg(short, long)]
        config: PathBuf,
        #[arg(long, required = true)]
        data: Vec<String>,
        #[arg(long)]
        from: Option<NaiveDate>,
        #[arg(long)]
        to: Option<NaiveDate>,
        #[arg(long)]
        no_replay: bool,
        #[arg(long, default_value = "compare")]
        label: String,
        #[arg(long, default_value = "reports")]
        out_dir: PathBuf,
    },
    /// Rolling-start study: start a fresh prop evaluation every N sessions; pass probability and time to pass.
    Passrate {
        #[arg(short, long)]
        config: PathBuf,
        #[arg(long, required = true)]
        data: Vec<String>,
        #[arg(long)]
        from: Option<NaiveDate>,
        #[arg(long)]
        to: Option<NaiveDate>,
        /// Start a new evaluation every N sessions.
        #[arg(long, default_value_t = 5)]
        every: usize,
        /// Sessions of indicator-only warm-up before each start.
        #[arg(long, default_value_t = 45)]
        warmup: usize,
        /// Book an evaluation as "open" after N sessions (0 = run until the data ends).
        #[arg(long, default_value_t = 0)]
        max_days: usize,
        #[arg(long, default_value = "passrate")]
        label: String,
        /// Write the JSON report here (default: reports/<label>.json).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run the engine (paper, replay or live, per [runtime]) with the dashboard.
    Run {
        #[arg(short, long)]
        config: PathBuf,
    },
    /// Dashboard for backtest reports only (no trading).
    Serve {
        #[arg(long, default_value = "reports")]
        reports: PathBuf,
        #[arg(long, default_value = "127.0.0.1:8722")]
        bind: String,
    },
    /// Connect to the configured broker and print account, positions and recent bars. Read-only.
    BrokerCheck {
        #[arg(short, long)]
        config: PathBuf,
    },
    /// Validate a config and print the compliance checklist.
    Check {
        #[arg(short, long)]
        config: PathBuf,
    },
    /// Pre-registered NQ/ES event studies (research/PREREGISTRATION.md). In-sample only unless forced.
    Study {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "2010-06-07")]
        from: NaiveDate,
        #[arg(long, default_value = "2018-12-31")]
        to: NaiveDate,
        /// Allow dates after 2018-12-31 (the out-of-sample period). Log the run in the deviation log.
        #[arg(long)]
        force_oos: bool,
        /// Comma-separated study ids to run (default: all registered).
        #[arg(long)]
        only: Option<String>,
        /// Cost model: `contract` (registered: per-micro commission + 1 tick) or `bps` (today-calibrated, on ratio data).
        #[arg(long, default_value = "contract")]
        cost: String,
        #[arg(long, default_value = "results/study_is.json")]
        out: PathBuf,
    },
    /// Download daily adjusted closes of the Addendum I ETF universe from Yahoo Finance.
    FetchMarkets {
        #[arg(long, default_value = "data/markets")]
        out: PathBuf,
    },
    /// Independent return sources and their equal-risk combination (Addendum K and later).
    Edges {
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "reports/oos_P3_contract.json")]
        p3: PathBuf,
        #[arg(long, default_value = "results/edges_K.json")]
        out: PathBuf,
    },
    /// Daily OHLC of the continuous front futures on Lucid's product list (Addendum M).
    FetchFutures {
        #[arg(long, default_value = "data/futures")]
        out: PathBuf,
    },
    /// Iteration 3: dollar-risk sizing + session-hold trend legs on Lucid futures (Addendum M).
    PropM {
        #[arg(long, default_value = "data/futures")]
        futures: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/prop_M.json")]
        out: PathBuf,
    },
    /// Iteration 4: event-concentrated equity sessions (Addendum N).
    PropN {
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/prop_N.json")]
        out: PathBuf,
    },
    /// Iteration 5: barrier-aware sizing (Addendum O).
    PropO {
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/prop_O.json")]
        out: PathBuf,
        #[arg(long, default_value_t = 250)]
        horizon: usize,
    },
    /// Addendum P: many accounts, copy trading, payouts reinvested into new evaluations.
    PropScale {
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/prop_P.json")]
        out: PathBuf,
    },
    /// Addendum Q: the video's rules (aggressive evaluation, conservative funded, waves).
    PropQ {
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/prop_Q.json")]
        out: PathBuf,
    },
    /// Addendum R: NQ + ES together, granularity-aware sizing.
    PropR {
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/prop_R.json")]
        out: PathBuf,
    },
    /// Addendum S: NQ/ES lead-lag catch-up (SMT-style divergence) on 1-minute bars.
    Leadlag {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/leadlag_S.json")]
        out: PathBuf,
    },
    /// Addendum T: SMT divergence at swing points on 5m → daily bars; does the late index follow?
    Smt {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/smt_T.json")]
        out: PathBuf,
    },
    /// Addendum U: ICT-style SMT at session liquidity in the NY AM killzone.
    SmtU {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/smt_U.json")]
        out: PathBuf,
    },
    /// Addendum V: confirmation layers on top of SMT divergences (fixed mechanical search).
    SmtLayers {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "results/smt_V.json")]
        out: PathBuf,
    },
    /// Addendum X: NQ/ES spread in one account (X1–X3) and inversely correlated hedges / FX pairs (X4).
    Spread {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "data/futures")]
        futures: PathBuf,
        #[arg(long, default_value = "results/spread_X.json")]
        out: PathBuf,
    },
    /// 1-minute candles from public exchange APIs (Addendum Y).
    FetchCrypto {
        #[arg(long, default_value = "data/crypto")]
        out: PathBuf,
        /// only series whose file name contains this
        #[arg(long)]
        only: Option<String>,
        /// end (exclusive), unix seconds; default 2026-12-27 00:00 UTC
        #[arg(long, default_value_t = 1_798_329_600)]
        to: i64,
    },
    /// Addendum Y: arbitrage between two crypto exchanges, break-even entry and break-even stop.
    CryptoArb {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "results/crypto_Y.json")]
        out: PathBuf,
    },
    /// Addendum Y part 2: the same NQ trades with and without a break-even stop.
    BreakEven {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/break_even_Y.json")]
        out: PathBuf,
    },
    /// Deribit funding + perpetual prices and T-bill yields (Addendum Z).
    FetchCarry {
        #[arg(long, default_value = "data/crypto")]
        out: PathBuf,
        #[arg(long, default_value_t = 1_798_329_600)]
        to: i64,
    },
    /// Addendum AA data: daily candles of every Binance USDT pair ever listed, then perpetual funding.
    FetchCryptoDaily {
        #[arg(long, default_value = "data/crypto")]
        out: PathBuf,
        #[arg(long, default_value = "2026-12-26")]
        last: chrono::NaiveDate,
        /// only list the coins whose funding would be fetched
        #[arg(long)]
        list: bool,
    },
    /// Addendum AA: crypto trend portfolio through HyroTrader's Two-Step rules.
    CryptoTrend {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "results/crypto_trend_AA.json")]
        out: PathBuf,
    },
    /// Addendum AC: every USDT perpetual (daily), hours and funding of the universe, seven ETFs.
    FetchPerps {
        #[arg(long, default_value = "data/crypto")]
        out: PathBuf,
        /// Addendum AD: hours and funding of the other contracts the firm allows (after `fetch-market-caps`)
        #[arg(long)]
        wide: bool,
    },
    /// Addendum AD: daily market cap of every coin with a perpetual (Coin Metrics), checked against Binance's prices.
    FetchMarketCaps {
        #[arg(long, default_value = "data/crypto")]
        out: PathBuf,
        /// fill what Coin Metrics does not have from CoinCodex, dead coins included
        #[arg(long)]
        fill: bool,
    },
    /// Bybit's calendar of contracts and their prices, volume and funding (Addendum AE)
    FetchBybit {
        #[arg(long, default_value = "data/crypto")]
        out: PathBuf,
    },
    /// Addendum AK data: net taker flow of every perpetual on Binance, day by day (dollars bought minus sold by the impatient side).
    FetchFlow {
        #[arg(long, default_value = "data/crypto")]
        out: PathBuf,
    },
    /// Addendum AK: net taker flow over seven days, alone and with the funding book of Addendum AJ in one account.
    Flow {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/flow_AK.json")]
        out: PathBuf,
    },
    /// Addendum AO: the funding book of Addendum AJ and the same book with equal betas on both sides, by phases of the market.
    EvenBetas {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/betas_AO.json")]
        out: PathBuf,
    },
    /// Addendum AZ: the dollar before and after the fixings of Tokyo, the ECB and London, and what trading it is worth in FTMO's accounts.
    Clock {
        #[arg(long, default_value = "data/fixings")]
        data: PathBuf,
        /// only the data, the costs and the authors' own years
        #[arg(long)]
        check: bool,
        #[arg(long, default_value = "results/clock_AZ.json")]
        out: PathBuf,
    },
    /// Addendum BA: forex only on the days when somebody must trade: Tokyo's payment days, two central banks, the last fixing of a month.
    PayerDays {
        #[arg(long, default_value = "data/fixings")]
        data: PathBuf,
        #[arg(long, default_value = "data/calendar")]
        calendars: PathBuf,
        /// the calendars, the costs and the published years only
        #[arg(long)]
        check: bool,
        #[arg(long, default_value = "results/payer_days_BA.json")]
        out: PathBuf,
    },
    /// Addendum BB: share indices and gold bought while their home market sleeps, inside the hours of FTMO's Instant account.
    Nights {
        #[arg(long, default_value = "data/fixings")]
        data: PathBuf,
        /// minutes of the futures
        #[arg(long, default_value = "data/databento")]
        minutes: PathBuf,
        #[arg(long, default_value = "data/ftmo/instruments.csv")]
        table: PathBuf,
        #[arg(long, default_value = "data/calendar")]
        calendars: PathBuf,
        /// daily results of the day-trading program on the NQ and the ES
        #[arg(long, default_value = "reports/oos_P3_bps.json")]
        bot: PathBuf,
        /// the data and the costs only: shows no result
        #[arg(long)]
        check: bool,
        #[arg(long, default_value = "results/nights_BB.json")]
        out: PathBuf,
    },
    /// FTMO today (Instant, 1-Step or 2-Step): lots, hours and lines for US100, the account's limits, and the count of the new days (Addendum BE).
    InstantToday {
        #[command(flatten)]
        account: instant_cli::Account,
        /// results of the past days, written by `q22 instant-study`
        #[arg(long, default_value = "data/instant/us100_days.csv")]
        days: PathBuf,
        /// recent prices, fetched when they are missing (the first time about 100 MB)
        #[arg(long, default_value = "data/fixings/USTEC_live.csv")]
        prices: PathBuf,
        /// another moment than now, for example 2027-01-05T10:00:00Z
        #[arg(long)]
        at: Option<chrono::DateTime<chrono::Utc>>,
    },
    /// Addendum BE: what US100 alone was worth in FTMO's accounts, each premium alone, and on a second source.
    InstantStudy {
        #[arg(long, default_value = "data/fixings")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento")]
        minutes: PathBuf,
        #[arg(long, default_value = "data/ftmo/instruments.csv")]
        table: PathBuf,
        #[arg(long, default_value = "data/instant/us100_days.csv")]
        days: PathBuf,
        #[arg(long, default_value = "results/instant_BE.json")]
        out: PathBuf,
    },
    /// Addendum BD: only the instruments where a trade costs next to nothing, held all day and followed, in FTMO's accounts.
    Cheapest {
        #[arg(long, default_value = "data/fixings")]
        data: PathBuf,
        /// minutes of the futures
        #[arg(long, default_value = "data/databento")]
        minutes: PathBuf,
        #[arg(long, default_value = "data/ftmo/instruments.csv")]
        table: PathBuf,
        /// the data and the costs only: shows no result
        #[arg(long)]
        check: bool,
        #[arg(long, default_value = "results/cheapest_BD.json")]
        out: PathBuf,
    },
    /// Addendum BC: the trend of the day on twelve markets, with the six instruments held all day, in FTMO's accounts.
    TrendDay {
        #[arg(long, default_value = "data/fixings")]
        data: PathBuf,
        /// minutes of the futures
        #[arg(long, default_value = "data/databento")]
        minutes: PathBuf,
        #[arg(long, default_value = "data/ftmo/instruments.csv")]
        table: PathBuf,
        #[arg(long, default_value = "data/calendar")]
        calendars: PathBuf,
        /// the data and the costs only: shows no result
        #[arg(long)]
        check: bool,
        #[arg(long, default_value = "results/trend_day_BC.json")]
        out: PathBuf,
    },
    /// Addendum AZ, part 1: what each of FTMO's instruments costs to trade and to hold, against how much it moves.
    FtmoCosts {
        #[arg(long, default_value = "data/ftmo/instruments.csv")]
        table: PathBuf,
        #[arg(long, default_value = "results/ftmo_costs_AZ.json")]
        out: PathBuf,
    },
    /// Addendum AZ, part 3: the frozen puzzle with the margins of FTMO, market by market.
    PuzzleAtFtmo {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
        #[arg(long, default_value = "results/ftmo_costs_AZ.json")]
        costs: PathBuf,
        #[arg(long, default_value = "results/puzzle_at_ftmo_AZ.json")]
        out: PathBuf,
    },
    /// Addendum BB data: Exness's public ticks of an index or of gold as five-minute steps, `--symbol DE30 --from 2020-01 --to 2026-11`.
    FetchCfd {
        #[arg(long)]
        symbol: String,
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        #[arg(long, default_value = "data/fixings")]
        out: PathBuf,
    },
    /// Addendum BA data: days on which somebody must trade currencies (holidays of Japan, meetings of its central bank) and eight share indices.
    FetchPayers {
        #[arg(long, default_value = "data/calendar")]
        calendars: PathBuf,
        #[arg(long, default_value = "data/fixings")]
        prices: PathBuf,
    },
    /// Addendum AZ: which risk suits FTMO's three accounts, on imagined books; no market data.
    FtmoPolicy {
        /// share of the weekdays on which the book trades
        #[arg(long, default_value_t = 1.0)]
        busy: f64,
    },
    /// Addendum AZ data: seven currencies against the dollar every five minutes since 2012, bid and ask (FXCM's public candles), and with
    /// `--ticks 2026-01,2026-05,…` these months of Exness's public ticks for the euro, the pound and the yen.
    FetchFixings {
        #[arg(long, default_value = "data/fixings")]
        out: PathBuf,
        #[arg(long, value_delimiter = ',')]
        ticks: Vec<String>,
    },
    /// Addendum BF: divergences of the Nasdaq with the S&P 500, the Dow and the dollar, and of currency pairs with each other: how often a day
    /// offers one, and what it is worth at FTMO.
    Divergences {
        #[arg(long, default_value = "data/fixings")]
        data: PathBuf,
        /// minutes of the futures
        #[arg(long, default_value = "data/databento")]
        minutes: PathBuf,
        #[arg(long, default_value = "data/ftmo/instruments.csv")]
        table: PathBuf,
        /// the data, the costs and how often only: shows no result
        #[arg(long)]
        check: bool,
        #[arg(long, default_value = "results/divergences_BF.json")]
        out: PathBuf,
    },
    /// Addendum BF data: the dollar index every five minutes since 2012, built from five pairs (FXCM's public candles).
    FetchDollar {
        #[arg(long, default_value = "data/fixings")]
        out: PathBuf,
    },
    /// Addendum AU data: currencies, share indexes, metals and oil by day; growth, inflation, yields and trade weights by month (BIS,
    /// OECD, central banks, Yahoo).
    FetchMacro {
        #[arg(long, default_value = "data/macro")]
        out: PathBuf,
    },
    /// Addendum AU: what the multi-market book has to work with (markets, first days, answers by question); no result of any rule.
    MacroData {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
    },
    /// After Addendum AU's result: every class and question alone, by decade.
    MacroWhy {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
    },
    /// Addendum AU: shares, currencies, gold, silver and oil moved by three sources (paid, price trends, economic trends), 50 years, and
    /// what an evaluation of it is worth.
    Macro {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
        #[arg(long, default_value = "results/macro_AU.json")]
        out: PathBuf,
    },
    /// Addendum AU: which risk suits a two-step contract with a fixed floor, by arithmetic on imagined books (no market data).
    MacroPolicy,
    /// Addendum AW: the pieces that the market pays with the interest fairly charged, traded as one book.
    Puzzle {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento")]
        minutes: PathBuf,
        #[arg(long, default_value = "results/puzzle_AW.json")]
        out: PathBuf,
    },
    /// Addendum AY: what each source of the puzzle adds and what each protection saves, all at the same average risk.
    PuzzleLayers {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
        #[arg(long, default_value = "results/puzzle_layers_AY.json")]
        out: PathBuf,
    },
    /// The positions of the puzzle (Addendum AW) for an account of today, and the count of its forward test (Addendum AX).
    PuzzleToday {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
        /// What the phase started with, $
        #[arg(long, default_value_t = 100_000.0)]
        balance: f64,
        /// What the account is worth now, open positions included, $. Sizes shrink when it nears the firm's limit: without it, they do not
        #[arg(long)]
        equity: Option<f64>,
        /// What is held, in the sizes this command prints: "EURUSD=-0.35,US500=1.2"
        #[arg(long)]
        held: Option<String>,
    },
    /// After Addendum AV: where each piece's profit comes from, what it needs from the dealer, and how much dollar it holds.
    PayersWhy {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento")]
        minutes: PathBuf,
    },
    /// Addendum AV: nine pieces with a payer, each asked to prove itself twice, and the book of those that do.
    Payers {
        #[arg(long, default_value = "data/macro")]
        data: PathBuf,
        /// Folder of ES_c1_1m.csv and NQ_c1_1m.csv
        #[arg(long, default_value = "data/databento")]
        minutes: PathBuf,
        #[arg(long, default_value = "results/payers_AV.json")]
        out: PathBuf,
    },
    /// Addendum AS data: the daily return of all US shares and the T-bill since 1926, and the lows of the S&P 500 since 1962.
    FetchShares {
        #[arg(long, default_value = "data/shares")]
        out: PathBuf,
    },
    /// Addendum AS: US shares held at constant risk in the prop account, a hundred years alone, then beside the funding book.
    Shares {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "data/shares")]
        shares: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/shares_AS.json")]
        out: PathBuf,
    },
    /// How much of SPY the shares book of Addendum AS holds after New York's last close (prices from Yahoo; sends no order).
    SharesToday {
        /// SPY, the market of the test, or QQQ
        #[arg(long, default_value = "SPY")]
        market: String,
        /// balance of the prop account, $
        #[arg(long, default_value_t = 100_000.0)]
        balance: f64,
        /// what you hold now, $, to know whether to trade
        #[arg(long)]
        held: Option<f64>,
    },
    /// Addendum AT: the same shares held only above their ten-month average.
    SharesAbove {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "data/shares")]
        shares: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/shares_above_AT.json")]
        out: PathBuf,
    },
    /// Addendum AQ: arbitrage inside one account, pairs of coins with and without break-even.
    CoinPairs {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/coin_pairs_AQ.json")]
        out: PathBuf,
    },
    /// Addendum AP: the funding book held only after its last month, or its last year, was good on paper.
    Follow {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/follow_AP.json")]
        out: PathBuf,
    },
    /// Addendum AN data: every file the frozen funding book needs, to the end of the last month (about ten minutes).
    FetchForward {
        #[arg(long, default_value = "data/crypto_new")]
        out: PathBuf,
        /// up to yesterday: the current month's funding is rebuilt from the premium index (for `positions`, not for the verdict)
        #[arg(long)]
        now: bool,
    },
    /// Addendum AN: the frozen funding book judged on days that no test has seen, by the rule registered on 2026-12-27.
    Forward {
        #[arg(long, default_value = "data/crypto_new")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "2026-12-01")]
        from: chrono::NaiveDate,
        #[arg(long)]
        to: Option<chrono::NaiveDate>,
        /// the results of the frozen book, to check that it is still the same
        #[arg(long, default_value = "results/zone_AJ.json")]
        frozen: PathBuf,
        #[arg(long, default_value = "results/forward_AN.json")]
        out: PathBuf,
    },
    /// Addendum AN: what the funding book holds after the last close, for an account of a given size (not proven: see `forward`).
    Positions {
        #[arg(long, default_value = "data/crypto_new")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        /// initial balance of the account, in dollars
        #[arg(long, default_value_t = 100_000.0)]
        balance: f64,
        #[arg(long)]
        day: Option<chrono::NaiveDate>,
        #[arg(long, default_value = "positions.csv")]
        out: PathBuf,
    },
    /// Addendum AM: funding arbitrage between two exchanges (the same perpetual on Binance and Bybit), with and without break-even.
    FundingArb {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "results/funding_arb_AM.json")]
        out: PathBuf,
    },
    /// Addendum AL: ten documented rankings from daily public figures (momentum, size, volume, volatility, best day, skewness,
    /// illiquidity, one-day reversal and its opposite), alone and with the funding book, with a bar for ten tests.
    Rankings {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/rankings_AL.json")]
        out: PathBuf,
    },
    /// Addendum AJ data: which perpetual contracts were in Bybit's Innovation Zone, day by day, from Bybit's public notices.
    FetchZone {
        #[arg(long, default_value = "data/crypto")]
        out: PathBuf,
    },
    /// Addendum AJ: the funding book without the contracts of the Innovation Zone, which the firm's low-cap clause forbids.
    Zone {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/zone_AJ.json")]
        out: PathBuf,
    },
    /// Addendum AI: what the trades of the funding book really cost on Bybit, at once or by waiting (from the public record
    /// of every trade), and the book at that cost.
    Patience {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/patience_AI.json")]
        out: PathBuf,
    },
    /// Addendum AH: coins whose supply grew most over a year against those whose supply did not, alone and with the
    /// funding book in one account.
    Issuance {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        #[arg(long, default_value = "results/issuance_AH.json")]
        out: PathBuf,
    },
    /// Addendum AD: cross-sectional carry on the coins HyroTrader's contract allows, tested on unused coins first.
    CarryBook {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        /// market-cap file in `data`: the filled one, or `marketcap.csv` for the void first run
        #[arg(long, default_value = "marketcap_filled.csv")]
        caps: String,
        /// on Bybit's own prices and funding, where the account trades (Addendum AE); needs `fetch-bybit`
        #[arg(long)]
        bybit: bool,
        /// weights in inverse proportion to each coin's volatility instead of equal ones (Addendum AF)
        #[arg(long)]
        by_risk: bool,
        /// keep a coin until its funding crosses the median instead of selling it when it leaves the outer 30%
        /// (Addendum AG, with --by-risk)
        #[arg(long)]
        until_median: bool,
        /// default: results/carry_book_AD.json, carry_bybit_AE.json with --bybit, carry_risk_AF*.json with --by-risk,
        /// carry_patient_AG*.json with --until-median
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Addendum AC: four independent documented premia in one account, against random portfolios.
    CryptoPremia {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "results/crypto_premia_AC.json")]
        out: PathBuf,
    },
    /// Addendum AB: constant-risk BTC/ETH books built for HyroTrader's contract, with random controls.
    CryptoContract {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "results/crypto_contract_AB.json")]
        out: PathBuf,
    },
    /// Addendum Z: BTC funding carry between Bitfinex (spot) and Deribit (perpetual).
    Carry {
        #[arg(long, default_value = "data/crypto")]
        data: PathBuf,
        #[arg(long, default_value = "results/carry_Z.json")]
        out: PathBuf,
    },
    /// Prop-firm objective: LucidFlex EV per evaluation of prop-compatible books (Addendum L).
    Prop {
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results/prop_L.json")]
        out: PathBuf,
        /// sessions an account may live (evaluation + funded); 250 is the registered value
        #[arg(long, default_value_t = 250)]
        horizon: usize,
        /// print the EV map for synthetic Gaussian books and exit
        #[arg(long)]
        synthetic: bool,
    },
    /// Multi-market trend following + drawdown-control overlays (Addendum I).
    Trend {
        #[arg(long, default_value = "data/markets")]
        data: PathBuf,
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "results/trend.json")]
        out: PathBuf,
    },
    /// Strategy Lab web app: run the 2,160-strategy factory from Chrome, EN/FR (Addendum E).
    Lab {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "results")]
        results: PathBuf,
        #[arg(long, default_value = "127.0.0.1:8822")]
        bind: String,
    },
    /// Addendum G: one-shot OOS confirmation of pre-registered factory spec ids (both cost models).
    Confirm {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        /// comma-separated spec ids, e.g. 3143,3173
        #[arg(long)]
        ids: String,
        #[arg(long, default_value_t = 2.58)]
        t_pass: f64,
        #[arg(long, default_value = "results/confirm_G.json")]
        out: PathBuf,
    },
    /// Strategy factory (Addendum E): 2,160 strategies through 8 agents, headless. Writes results/factory_<run>.json.
    Factory {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "bps")]
        cost: String,
        #[arg(long, default_value_t = 22)]
        seed: u64,
        #[arg(long, default_value = "results")]
        out: PathBuf,
    },
    /// NQ/ES divergence at time-cycle levels with stacked confirmations (Addendum D).
    /// `--phase is` runs the 2,160-variant grid on IS and selects; `--phase oos` runs only the selected variants.
    CycleSmt {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        #[arg(long, default_value = "is")]
        phase: String,
        #[arg(long, default_value = "results")]
        out: PathBuf,
    },
    /// "Time cycles" study (research/PREREGISTRATION.md, Addendum C): does the next cycle reach
    /// for the previous cycle's high/low, and does "hold" vs "raid" predict the next move?
    /// Reports IS and OOS side by side, as registered.
    Cycles {
        #[arg(long, default_value = "data/databento/NQ_c1_1m.csv")]
        nq: PathBuf,
        #[arg(long, default_value = "data/databento/ES_c1_1m.csv")]
        es: PathBuf,
        /// `bps` (primary: ratio-adjusted data, today-calibrated bps costs) or `contract` (Panama data, per-micro costs).
        #[arg(long, default_value = "bps")]
        cost: String,
        #[arg(long, default_value = "results/cycles.json")]
        out: PathBuf,
    },
    /// Convert a Databento all-contract OHLCV-1m CSV into a continuous, back-adjusted front-month series.
    Databento {
        /// Databento CSV (GLBX.MDP3 ohlcv-1m, symbols like ESM0 and spreads like ESM0-ESU0).
        #[arg(long)]
        input: PathBuf,
        /// Product root to extract (ES, NQ, …).
        #[arg(long)]
        root: String,
        /// Output CSV (unix_timestamp,open,high,low,close,volume,contract).
        #[arg(long)]
        out: PathBuf,
        /// Roll stitching: `panama` (exact point P&L) or `ratio` (exact percentages; pair with costs in bps).
        #[arg(long, default_value = "panama")]
        adjust: String,
    },
    /// Download the free research datasets (index CFD 5-min 2020-23, BTC hourly) into a folder.
    FetchData {
        #[arg(long, default_value = "data")]
        out: PathBuf,
    },
}

const DATASETS: &[(&str, &str)] = &[
    ("USATECHIDXUSD_M5.csv", "https://raw.githubusercontent.com/TheSnowGuru/Stocks-Futures-Financial-Time-series-Tick-Bar-Data/main/indices/nasdaq100/USATECHIDXUSD_M5.csv"),
    ("USA500IDXUSD_M5.csv", "https://raw.githubusercontent.com/TheSnowGuru/Stocks-Futures-Financial-Time-series-Tick-Bar-Data/main/indices/s%26p500/USA500IDXUSD_M5.csv"),
    ("NQ_1m_sample_2026.csv", "https://raw.githubusercontent.com/getdata-finance/nq-1m-ohlcv-stocks-historical-data/main/NQ_1m.csv"),
    ("btc_hourly.csv", "https://media.githubusercontent.com/media/mouadja02/bitcoin-technical-indicators-dataset/main/bitcoin-hourly-ohlcv.csv"),
];

async fn fetch_data(out: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let http = reqwest::Client::builder().user_agent("q22/0.1").build()?;
    for (name, url) in DATASETS {
        let dest = out.join(name);
        if dest.exists() {
            println!("✓ {} (exists)", dest.display());
            continue;
        }
        print!("↓ {name} … ");
        let bytes = http.get(*url).send().await?.error_for_status()?.bytes().await?;
        if bytes.starts_with(b"version https://git-lfs") {
            anyhow::bail!("{name}: got a Git-LFS pointer instead of data");
        }
        std::fs::write(&dest, &bytes)?;
        println!("{:.1} MB", bytes.len() as f64 / 1e6);
    }
    Ok(())
}

fn load_pair(nq: &std::path::Path, es: &std::path::Path, cost: &str) -> Result<q22_research::pair::Pair> {
    let ratio = |x: &std::path::Path| -> PathBuf {
        // `--cost bps` on the default Panama files → use the ratio-adjusted siblings
        let s = x.to_string_lossy();
        if s.ends_with("_c1_1m.csv") { PathBuf::from(s.replace("_c1_1m.csv", "_c1_1m_ratio.csv")) } else { x.to_path_buf() }
    };
    Ok(match cost {
        "contract" => q22_research::pair::Pair::load(nq, es)?,
        "bps" => {
            let mut p = q22_research::pair::Pair::load(&ratio(nq), &ratio(es))?;
            p.cost = q22_research::sim::CostModel::Bps(q22_research::sim::BPS_TODAY);
            p
        }
        x => anyhow::bail!("--cost must be contract or bps, got {x}"),
    })
}

async fn fetch_markets(out: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let http = reqwest::Client::builder().user_agent("Mozilla/5.0").build()?;
    let now = chrono::Utc::now().timestamp();
    // ETF universe (Addendum I) + volatility indices (Addendum L; saved without the leading ^)
    let vol = ["^VIX", "^VIX3M", "^VIX9D", "^VVIX"];
    for t in q22_research::trend::UNIVERSE.iter().map(|u| u.0).chain(vol) {
        let url = format!("https://query2.finance.yahoo.com/v8/finance/chart/{}?period1=1167609600&period2={now}&interval=1d&events=div,splits", t.replace('^', "%5E"));
        let t = t.trim_start_matches('^');
        let v: serde_json::Value = http.get(&url).send().await?.error_for_status()?.json().await?;
        let r = &v["chart"]["result"][0];
        let ts = r["timestamp"].as_array().cloned().unwrap_or_default();
        let adj = r["indicators"]["adjclose"][0]["adjclose"].as_array().cloned().unwrap_or_default();
        let mut csv = String::from("date,adjclose\n");
        let mut n = 0;
        for (a, b) in ts.iter().zip(adj.iter()) {
            if let (Some(t), Some(px)) = (a.as_i64(), b.as_f64()) {
                // Yahoo stamps daily bars at the exchange open; the New York date is what matters
                let d = chrono::DateTime::from_timestamp(t, 0).unwrap().with_timezone(&chrono_tz::America::New_York).date_naive();
                csv.push_str(&format!("{d},{px}\n"));
                n += 1;
            }
        }
        std::fs::write(out.join(format!("{t}.csv")), csv)?;
        println!("✓ {t:<5} {n} days");
    }
    Ok(())
}

async fn fetch_futures(out: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let http = reqwest::Client::builder().user_agent("Mozilla/5.0").build()?;
    let now = chrono::Utc::now().timestamp();
    for c in q22_research::prop::CONTRACTS {
        let url = format!("https://query2.finance.yahoo.com/v8/finance/chart/{}%3DF?period1=946684800&period2={now}&interval=1d", c.yahoo);
        let v: serde_json::Value = http.get(&url).send().await?.error_for_status()?.json().await?;
        let r = &v["chart"]["result"][0];
        let q = &r["indicators"]["quote"][0];
        let col = |k: &str| q[k].as_array().cloned().unwrap_or_default();
        let (o, h, l, cl) = (col("open"), col("high"), col("low"), col("close"));
        let mut csv = String::from("date,open,high,low,close\n");
        let mut n = 0;
        for (i, t) in r["timestamp"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            let g = |a: &Vec<serde_json::Value>| a.get(i).and_then(|x| x.as_f64());
            if let (Some(t), Some(a), Some(b), Some(c2), Some(d2)) = (t.as_i64(), g(&o), g(&h), g(&l), g(&cl)) {
                let d = chrono::DateTime::from_timestamp(t, 0).unwrap().with_timezone(&chrono_tz::America::New_York).date_naive();
                csv.push_str(&format!("{d},{a},{b},{c2},{d2}\n"));
                n += 1;
            }
        }
        std::fs::write(out.join(format!("{}.csv", c.yahoo)), csv)?;
        println!("✓ {:<3} → {:<4} {n} days", c.yahoo, c.name);
    }
    Ok(())
}

fn edges_cli(data: &std::path::Path, nq: &std::path::Path, es: &std::path::Path, p3: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::edges as e;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let pb = load_pair(nq, es, "bps")?;
    let k1 = e::overnight(&pb, q22_research::pair::NQ, q22_research::sim::BPS_TODAY[0]);
    let k1es = e::overnight(&pb, q22_research::pair::ES, q22_research::sim::BPS_TODAY[1]);
    let (k2, k3, k4, t12) = (e::risk_parity(data)?, e::gtaa(data)?, e::turn_of_month(data)?, e::trend12(data)?);
    let fut = ((d(2010, 6, 7), d(2018, 12, 31)), (d(2019, 1, 2), d(2026, 7, 9)));
    let etf = ((d(2008, 1, 2), d(2016, 12, 30)), (d(2017, 1, 3), d(2026, 12, 7)));
    let reps = vec![
        e::report("K1 overnight NQ", &k1, fut.0, fut.1),
        e::report("K1 overnight ES", &k1es, fut.0, fut.1),
        e::report("K2 risk parity", &k2, etf.0, etf.1),
        e::report("K3 GTAA", &k3, etf.0, etf.1),
        e::report("K4 turn of month QQQ", &k4, etf.0, etf.1),
        e::report("T12 trend (Addendum I)", &t12, etf.0, etf.1),
    ];
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    println!("{:<24} | {:>6} {:>6} {:>6} | {:>6} {:>6} {:>6} {:>6} {:>7}", "source", "IS SR", "IS t", "IS DD", "OOS SR", "OOS t", "OOS DD", "CAGR", "losing");
    for r in &reps {
        let (i, o) = (&r["is"], &r["oos"]);
        println!("{:<24} | {:>6.2} {:>6.2} {:>5.1}% | {:>6.2} {:>6.2} {:>5.1}% {:>5.1}% {:>3}/{:<3}", r["name"].as_str().unwrap_or(""), f(i, "sharpe"), f(i, "t"), 100.0 * f(i, "maxdd"), f(o, "sharpe"), f(o, "t"), 100.0 * f(o, "maxdd"), 100.0 * f(o, "cagr"), o["losing_years"], o["n_years"]);
    }
    let pass = |k: usize| f(&reps[k]["oos"], "sharpe") >= 0.5 && f(&reps[k]["oos"], "t") >= 2.0 && (k != 0 || f(&reps[1]["oos"], "sharpe") > 0.0);
    // P3 daily P&L ($) as a return series on a $50K account
    let p3v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p3)?)?;
    let rd = |v: &serde_json::Value| -> e::Series { v["daily_pnl"].as_array().map(|a| a.iter().filter_map(|x| Some((NaiveDate::parse_from_str(x[0].as_str()?, "%Y-%m-%d").ok()?, x[1].as_f64()? / 50_000.0))).collect()).unwrap_or_default() };
    let mut p3s: e::Series = rd(&p3v);
    // P3 on 2010–2018 (its own selection period — in-sample for P3), used only for the pre-2019 check
    let p3_is: e::Series = std::fs::read_to_string("reports/is_p3_contract.json").ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).map(|v| rd(&v)).unwrap_or_default();
    let has_p3_is = !p3_is.is_empty();
    for (k, v) in &p3_is {
        p3s.entry(*k).or_insert(*v);
    }
    let mut comps: Vec<(&str, &e::Series)> = vec![("P3 intraday", &p3s), ("T12 trend", &t12)];
    for (k, (name, s)) in [(0usize, ("K1 overnight NQ", &k1)), (2, ("K2 risk parity", &k2)), (3, ("K3 GTAA", &k3)), (4, ("K4 turn of month", &k4))] {
        println!("{name}: {}", if pass(k) { "PASS → joins K*" } else { "FAIL" });
        if pass(k) {
            comps.push((name, s));
        }
    }
    let (from, to) = (d(2019, 1, 2), d(2026, 7, 9));
    let (dates, r, corr) = e::combine(&comps, from, to);
    let m = q22_research::trend::metrics_pub(&dates, &r, from, Some(to.succ_opt().unwrap()));
    println!("\nK* = {} (equal risk, 10% vol), {} → {}:", comps.iter().map(|c| c.0).collect::<Vec<_>>().join(" + "), from, to);
    println!("   Sharpe {:.2}  t {:.2}  CAGR {:.1}%  vol {:.1}%  max DD {:.1}%  losing years {}/{}", f(&m, "sharpe"), f(&m, "t"), 100.0 * f(&m, "cagr"), 100.0 * f(&m, "vol"), 100.0 * f(&m, "maxdd"), m["losing_years"], m["n_years"]);
    println!("   years: {}", m["years"].as_array().unwrap().iter().map(|y| format!("{} {:+.1}%", y["year"], 100.0 * y["ret"].as_f64().unwrap_or(0.0))).collect::<Vec<_>>().join(" · "));
    println!("   correlations: {}", corr);
    // robustness (Addendum K log): the K* selection used OOS pass/fail, so test variants that do not
    let all: Vec<(&str, &e::Series)> = vec![("P3 intraday", &p3s), ("T12 trend", &t12), ("K1 overnight NQ", &k1), ("K2 risk parity", &k2), ("K3 GTAA", &k3), ("K4 turn of month", &k4)];
    let mut robust = vec![];
    let mut variants: Vec<(String, Vec<(&str, &e::Series)>)> = vec![("all six, no selection".into(), all.clone()), ("without T12 (post hoc)".into(), all.iter().filter(|c| c.0 != "T12 trend").cloned().collect()), ("without P3".into(), all.iter().filter(|c| c.0 != "P3 intraday").cloned().collect())];
    for c in &comps {
        variants.push((format!("K* without {}", c.0), comps.iter().filter(|x| x.0 != c.0).cloned().collect()));
    }
    println!("\nrobustness, {} → {}:", from, to);
    for (name, v) in &variants {
        let (dd, rr, _) = e::combine(v, from, to);
        let mm = q22_research::trend::metrics_pub(&dd, &rr, from, Some(to.succ_opt().unwrap()));
        println!("   {:<32} Sharpe {:>5.2}  CAGR {:>5.1}%  max DD {:>5.1}%  losing years {}/{}", name, f(&mm, "sharpe"), 100.0 * f(&mm, "cagr"), 100.0 * f(&mm, "maxdd"), mm["losing_years"], mm["n_years"]);
        robust.push(json!({"variant": name, "sharpe": mm["sharpe"], "cagr": mm["cagr"], "maxdd": mm["maxdd"], "losing_years": mm["losing_years"]}));
    }
    // the same combination on the pre-2019 window (no P3 there): does it hold before the selection window?
    let pre: Vec<(&str, &e::Series)> = all.iter().filter(|c| has_p3_is || c.0 != "P3 intraday").cloned().collect();
    let (pf, pt) = (d(2011, 1, 3), d(2018, 12, 31));
    let (dd, rr, _) = e::combine(&pre, pf, pt);
    let mm = q22_research::trend::metrics_pub(&dd, &rr, pf, Some(pt.succ_opt().unwrap()));
    println!("   {:<32} Sharpe {:>5.2}  CAGR {:>5.1}%  max DD {:>5.1}%  losing years {}/{}  (2011–2018{})", "same recipe before 2019", f(&mm, "sharpe"), 100.0 * f(&mm, "cagr"), 100.0 * f(&mm, "maxdd"), mm["losing_years"], mm["n_years"], if has_p3_is { ", P3 in-sample" } else { ", no P3" });
    println!("      years: {}", mm["years"].as_array().unwrap().iter().map(|y| format!("{} {:+.1}%", y["year"], 100.0 * y["ret"].as_f64().unwrap_or(0.0))).collect::<Vec<_>>().join(" · "));
    robust.push(json!({"variant": "same recipe 2011-2018 (no P3)", "sharpe": mm["sharpe"], "cagr": mm["cagr"], "maxdd": mm["maxdd"], "losing_years": mm["losing_years"], "years": mm["years"]}));
    let (ff, ft) = (d(2011, 1, 3), d(2026, 7, 9));
    let (dd, rr, _) = e::combine(&comps, ff, ft);
    let full = q22_research::trend::metrics_pub(&dd, &rr, ff, Some(ft.succ_opt().unwrap()));
    println!("   {:<32} Sharpe {:>5.2}  t {:>5.2}  CAGR {:>5.1}%  max DD {:>5.1}%  losing years {}/{}  (2011–2026, K* recipe)", "whole period", f(&full, "sharpe"), f(&full, "t"), 100.0 * f(&full, "cagr"), 100.0 * f(&full, "maxdd"), full["losing_years"], full["n_years"]);
    robust.push(json!({"variant": "K* recipe 2011-2026", "sharpe": full["sharpe"], "t": full["t"], "cagr": full["cagr"], "maxdd": full["maxdd"], "losing_years": full["losing_years"], "n_years": full["n_years"], "years": full["years"], "equity": full["equity"]}));
    std::fs::write(out, serde_json::to_string(&json!({"sources": reps, "combo": {"components": comps.iter().map(|c| c.0).collect::<Vec<_>>(), "metrics": m, "corr": corr}, "robustness": robust}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn prop_m(fut: &std::path::Path, nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::prop as pr;
    use std::collections::BTreeMap;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let (is0, is1, oos0, oos1, end) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9), d(2026, 7, 10));
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let p = load_pair(nq, es, "contract")?;
    let night = |x, m| -> BTreeMap<NaiveDate, (pr::Leg, f64)> { pr::overnight_usd_c(&p, x, m, 0.50).into_iter().map(|(d, n)| (d, (pr::Leg { pnl: n.pnl, mae: n.mae }, n.pnl))).collect() };
    let raw_on = vec![("overnight MNQ".to_string(), night(q22_research::pair::NQ, pr::MNQ)), ("overnight MES".to_string(), night(q22_research::pair::ES, pr::MES))];
    let mut raw_tr = vec![];
    for c in pr::CONTRACTS.iter() {
        let bars = pr::load_bars(&fut.join(format!("{}.csv", c.yahoo)))?;
        raw_tr.push((format!("trend {}", c.name), pr::trend_leg(&bars, c, 252)));
    }
    // per-leg report at a $100 budget
    println!("{:<16} | {:>9} {:>6} {:>8} | {:>7} {:>6} {:>8} | first", "leg ($100 budget)", "IS SR", "IS t", "IS $/yr", "OOS SR", "OOS t", "OOS $/yr");
    let mut legrep = vec![];
    for (name, l) in raw_on.iter().chain(raw_tr.iter()) {
        let s = pr::size_leg(name, "x", l, 100.0).usd();
        let first = s.keys().next().copied().unwrap_or(is0);
        let (i, o) = (pr::sharpe(&s, d(2001, 1, 1), is1), pr::sharpe(&s, oos0, oos1));
        println!("{:<16} | {:>9.2} {:>6.2} {:>8.0} | {:>7.2} {:>6.2} {:>8.0} | {}", name, f(&i, "sharpe"), f(&i, "t"), f(&i, "usd_per_year"), f(&o, "sharpe"), f(&o, "t"), f(&o, "usd_per_year"), first);
        legrep.push(json!({"leg": name, "is": i, "oos": o, "first": first.to_string()}));
    }
    let p3 = pr::load_p3(&[std::path::Path::new("reports/is_p3_contract.json"), std::path::Path::new("reports/oos_P3_contract.json")]);
    let cal_m: Vec<NaiveDate> = raw_on[0].1.keys().copied().collect();
    let r = pr::LUCID_FLEX_50K;
    let (every, horizon) = (5usize, 250usize);
    let build = |bo: f64, bt: f64, k3: f64| -> Vec<pr::Session> {
        let mut legs = vec![];
        for (n, l) in &raw_on {
            if bo > 0.0 { legs.push(pr::size_leg(n, "overnight", l, bo)); }
        }
        for (n, l) in &raw_tr {
            if bt > 0.0 { legs.push(pr::size_leg(n, "trend", l, bt)); }
        }
        let refs: Vec<&pr::SizedLeg> = legs.iter().collect();
        pr::sessions(&refs, &p3, k3, is0, &cal_m)
    };
    let mut grid = vec![];
    for k3 in [0.0, 1.0] {
        for bo in [0.0, 100.0, 200.0, 300.0] {
            for bt in [0.0, 25.0, 50.0, 75.0, 100.0] {
                if bo == 0.0 && bt == 0.0 && k3 == 0.0 { continue; }
                let s = build(bo, bt, k3);
                let e = pr::ev(&s, is0, is1, d(2019, 1, 1), every, horizon, &r);
                let usd = pr::session_usd(&s);
                grid.push((k3, bo, bt, e, pr::sharpe(&usd, is0, is1), s));
            }
        }
    }
    grid.sort_by(|a, b| f(&b.3, "ev_per_eval").partial_cmp(&f(&a.3, "ev_per_eval")).unwrap());
    println!("\nIS grid (LucidFlex 50K), top 10:");
    println!("{:>3} {:>5} {:>5} | {:>7} {:>6} {:>7} {:>8} | {:>6} {:>8}", "P3", "B_on", "B_tr", "EV $", "pass", "payout", "paid $", "IS SR", "σ$/day");
    for g in grid.iter().take(10) {
        let sd = f(&g.4, "mean_usd") / f(&g.4, "sharpe") * 252f64.sqrt();
        println!("{:>3} {:>5} {:>5} | {:>+7.0} {:>5.0}% {:>6.0}% {:>8.0} | {:>6.2} {:>8.0}", g.0, g.1, g.2, f(&g.3, "ev_per_eval"), 100.0 * f(&g.3, "pass_rate"), 100.0 * f(&g.3, "any_payout"), f(&g.3, "mean_paid_usd"), f(&g.4, "sharpe"), sd);
    }
    let b = &grid[0];
    let line = |n: &str, e: &serde_json::Value| println!("{:<16} attempts {:>4}  EV/eval {:>+7.0} $ (sd {:>5.0})  pass {:>3.0}%  ≥1 payout {:>3.0}%  paid {:>6.0} $  ends {}", n, e["attempts"], f(e, "ev_per_eval"), f(e, "ev_sd"), 100.0 * f(e, "pass_rate"), 100.0 * f(e, "any_payout"), f(e, "mean_paid_usd"), e["ends"]);
    let (oos, h1, h2) = (pr::ev(&b.5, oos0, end, end, every, horizon, &r), pr::ev(&b.5, oos0, d(2023, 1, 1), end, every, horizon, &r), pr::ev(&b.5, d(2023, 1, 1), end, end, every, horizon, &r));
    let usd = pr::session_usd(&b.5);
    let so = pr::sharpe(&usd, oos0, oos1);
    println!("\nchosen on IS: P3 {} · B_overnight ${} · B_trend ${} per product", b.0, b.1, b.2);
    println!("book $ Sharpe: IS {:.2} · OOS {:.2} (t {:.2}, ${:.0}/yr, max DD ${:.0})", f(&b.4, "sharpe"), f(&so, "sharpe"), f(&so, "t"), f(&so, "usd_per_year"), f(&so, "maxdd_usd"));
    line("IS", &b.3);
    line("OOS 2019–2026", &oos);
    line("OOS 2019–2022", &h1);
    line("OOS 2023–2026", &h2);
    let goal = f(&h1, "ev_per_eval") > 0.0 && f(&h2, "ev_per_eval") > 0.0;
    println!("goal (EV > 0 in both OOS halves): {}", if goal { "MET" } else { "NOT MET" });
    let og: Vec<serde_json::Value> = grid.iter().map(|g| { let e = pr::ev(&g.5, oos0, end, end, every, horizon, &r); json!({"p3": g.0, "b_on": g.1, "b_tr": g.2, "is_ev": g.3["ev_per_eval"], "is_sr": g.4["sharpe"], "oos_ev": e["ev_per_eval"], "oos_pass": e["pass_rate"], "oos_sr": pr::sharpe(&pr::session_usd(&g.5), oos0, oos1)["sharpe"]}) }).collect();
    let mut gv: Vec<f64> = og.iter().map(|x| f(x, "oos_ev")).collect();
    gv.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("OOS EV over all {} grid points: min {:.0}  median {:.0}  max {:.0}", gv.len(), gv[0], gv[gv.len() / 2], gv[gv.len() - 1]);
    std::fs::write(out, serde_json::to_string(&json!({"legs": legrep, "chosen": {"p3": b.0, "b_on": b.1, "b_tr": b.2}, "is": b.3, "is_sr": b.4, "oos": oos, "oos_h1": h1, "oos_h2": h2, "oos_sr": so, "goal_met": goal, "grid": og}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn prop_n(data: &std::path::Path, nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::pair::{ES, NQ};
    use q22_research::prop as pr;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let (is0, is1, oos0, oos1, end) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9), d(2026, 7, 10));
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let p = load_pair(nq, es, "contract")?;
    let nyse: Vec<NaiveDate> = pr::load_daily(&data.join("SPY.csv"))?.keys().copied().collect();
    let cal = pr::calendar_flags(&nyse);
    let is_tom = |x: NaiveDate| cal.get(&x).is_some_and(|c| c.0);
    let is_pre = |x: NaiveDate| cal.get(&x).is_some_and(|c| c.1);
    let event = |x: NaiveDate| is_tom(x) || is_pre(x);
    println!("calendar: {} TOM sessions, {} pre-holiday sessions in {}–{}", cal.values().filter(|c| c.0).count(), cal.values().filter(|c| c.1).count(), nyse[0], nyse[nyse.len() - 1]);
    let full = [("NQ", pr::hold_usd(&p, NQ, pr::MNQ, 0.50, 1319)), ("ES", pr::hold_usd(&p, ES, pr::MES, 0.50, 1319))];
    let night = [("NQ", pr::hold_usd(&p, NQ, pr::MNQ, 0.50, 929)), ("ES", pr::hold_usd(&p, ES, pr::MES, 0.50, 929))];
    let p3 = pr::load_p3(&[std::path::Path::new("reports/is_p3_contract.json"), std::path::Path::new("reports/oos_P3_contract.json")]);
    // per-leg report at $100 (Sharpe on the calendar of all sessions, zero when flat)
    let all_dates: Vec<NaiveDate> = full[0].1.keys().copied().collect();
    let on_calendar = |s: &std::collections::BTreeMap<NaiveDate, f64>| -> std::collections::BTreeMap<NaiveDate, f64> { all_dates.iter().map(|x| (*x, s.get(x).copied().unwrap_or(0.0))).collect() };
    println!("{:<26} | {:>6} {:>6} {:>8} | {:>6} {:>6} {:>8} | {:>9}", "leg ($100 budget)", "IS SR", "IS t", "IS $/yr", "OOS SR", "OOS t", "OOS $/yr", "mean/sess");
    let mut legrep = vec![];
    type Keep<'a> = &'a dyn Fn(NaiveDate) -> bool;
    let not_event = |x: NaiveDate| !event(x);
    let always = |_: NaiveDate| true;
    let legs_def: Vec<(&str, usize, bool, Keep)> = vec![("N1 turn of month", 0, true, &is_tom), ("N2 pre-holiday", 0, true, &is_pre), ("N1+N2 events", 0, true, &event), ("N3 overnight, other days", 0, false, &not_event), ("(ref) overnight, all days", 0, false, &always), ("(ref) full session, all days", 0, true, &always)];
    for (name, _, is_full, keep) in &legs_def {
        for k in 0..2 {
            let src = if *is_full { &full[k] } else { &night[k] };
            let s = pr::size_filtered(name, "x", &src.1, 100.0, *keep).usd();
            let (i, o) = (pr::sharpe(&on_calendar(&s), is0, is1), pr::sharpe(&on_calendar(&s), oos0, oos1));
            let ms = s.values().sum::<f64>() / s.len().max(1) as f64;
            println!("{:<22} {} | {:>6.2} {:>6.2} {:>8.0} | {:>6.2} {:>6.2} {:>8.0} | {:>9.2}", name, src.0, f(&i, "sharpe"), f(&i, "t"), f(&i, "usd_per_year"), f(&o, "sharpe"), f(&o, "t"), f(&o, "usd_per_year"), ms);
            legrep.push(json!({"leg": name, "inst": src.0, "is": i, "oos": o, "n_sessions": s.len()}));
        }
    }
    let r = pr::LUCID_FLEX_50K;
    let (every, horizon) = (5usize, 250usize);
    let build = |be: f64, bo: f64, k3: f64| -> Vec<pr::Session> {
        let mut legs = vec![];
        for k in 0..2 {
            if be > 0.0 { legs.push(pr::size_filtered("event", "event", &full[k].1, be, &event)); }
            if bo > 0.0 { legs.push(pr::size_filtered("night", "overnight", &night[k].1, bo, &|x| !event(x))); }
        }
        let refs: Vec<&pr::SizedLeg> = legs.iter().collect();
        pr::sessions(&refs, &p3, k3, is0, &all_dates)
    };
    let mut grid = vec![];
    for k3 in [0.0, 1.0] {
        for be in [0.0, 100.0, 200.0, 300.0, 400.0] {
            for bo in [0.0, 100.0, 200.0, 300.0] {
                if be == 0.0 && bo == 0.0 && k3 == 0.0 { continue; }
                let s = build(be, bo, k3);
                let e = pr::ev(&s, is0, is1, d(2019, 1, 1), every, horizon, &r);
                let sr = pr::sharpe(&pr::session_usd(&s), is0, is1);
                grid.push((k3, be, bo, e, sr, s));
            }
        }
    }
    grid.sort_by(|a, b| f(&b.3, "ev_per_eval").partial_cmp(&f(&a.3, "ev_per_eval")).unwrap());
    println!("\nIS grid (LucidFlex 50K), top 10:");
    println!("{:>3} {:>5} {:>5} | {:>7} {:>6} {:>7} {:>8} | {:>6}", "P3", "B_ev", "B_on", "EV $", "pass", "payout", "paid $", "IS SR");
    for g in grid.iter().take(10) {
        println!("{:>3} {:>5} {:>5} | {:>+7.0} {:>5.0}% {:>6.0}% {:>8.0} | {:>6.2}", g.0, g.1, g.2, f(&g.3, "ev_per_eval"), 100.0 * f(&g.3, "pass_rate"), 100.0 * f(&g.3, "any_payout"), f(&g.3, "mean_paid_usd"), f(&g.4, "sharpe"));
    }
    let b = &grid[0];
    let line = |n: &str, e: &serde_json::Value| println!("{:<16} attempts {:>4}  EV/eval {:>+7.0} $ (sd {:>5.0})  pass {:>3.0}%  ≥1 payout {:>3.0}%  paid {:>6.0} $  ends {}", n, e["attempts"], f(e, "ev_per_eval"), f(e, "ev_sd"), 100.0 * f(e, "pass_rate"), 100.0 * f(e, "any_payout"), f(e, "mean_paid_usd"), e["ends"]);
    let (oos, h1, h2) = (pr::ev(&b.5, oos0, end, end, every, horizon, &r), pr::ev(&b.5, oos0, d(2023, 1, 1), end, every, horizon, &r), pr::ev(&b.5, d(2023, 1, 1), end, end, every, horizon, &r));
    let so = pr::sharpe(&pr::session_usd(&b.5), oos0, oos1);
    println!("\nchosen on IS: P3 {} · B_event ${} · B_overnight ${}", b.0, b.1, b.2);
    println!("book $ Sharpe: IS {:.2} · OOS {:.2} (t {:.2}, ${:.0}/yr, max DD ${:.0})", f(&b.4, "sharpe"), f(&so, "sharpe"), f(&so, "t"), f(&so, "usd_per_year"), f(&so, "maxdd_usd"));
    line("IS", &b.3);
    line("OOS 2019–2026", &oos);
    line("OOS 2019–2022", &h1);
    line("OOS 2023–2026", &h2);
    let goal = f(&h1, "ev_per_eval") > 0.0 && f(&h2, "ev_per_eval") > 0.0;
    println!("goal (EV > 0 in both OOS halves): {}", if goal { "MET" } else { "NOT MET" });
    let og: Vec<serde_json::Value> = grid.iter().map(|g| { let e = pr::ev(&g.5, oos0, end, end, every, horizon, &r); json!({"p3": g.0, "b_ev": g.1, "b_on": g.2, "is_ev": g.3["ev_per_eval"], "is_sr": g.4["sharpe"], "oos_ev": e["ev_per_eval"], "oos_pass": e["pass_rate"], "oos_sr": pr::sharpe(&pr::session_usd(&g.5), oos0, oos1)["sharpe"]}) }).collect();
    let mut gv: Vec<f64> = og.iter().map(|x| f(x, "oos_ev")).collect();
    gv.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("OOS EV over all {} grid points: min {:.0}  median {:.0}  max {:.0}", gv.len(), gv[0], gv[gv.len() / 2], gv[gv.len() - 1]);
    std::fs::write(out, serde_json::to_string(&json!({"legs": legrep, "chosen": {"p3": b.0, "b_event": b.1, "b_on": b.2}, "is": b.3, "is_sr": b.4, "oos": oos, "oos_h1": h1, "oos_h2": h2, "oos_sr": so, "goal_met": goal, "grid": og}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn prop_o(data: &std::path::Path, nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path, horizon: usize) -> Result<()> {
    use q22_research::prop as pr;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let (is0, is1, oos0, end) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 10));
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let p = load_pair(nq, es, "contract")?;
    let nyse: Vec<NaiveDate> = pr::load_daily(&data.join("SPY.csv"))?.keys().copied().collect();
    let cal = pr::calendar_flags(&nyse);
    let full = pr::hold_usd(&p, q22_research::pair::NQ, pr::MNQ, 0.50, 1319);
    let u = pr::units(&full, &|x| if cal.get(&x).is_some_and(|c| c.0 || c.1) { 2.0 } else { 1.0 });
    let r = pr::LUCID_FLEX_50K;
    let every = 5usize;
    let mut grid = vec![];
    for kappa in [0.05, 0.10, 0.15, 0.20, f64::INFINITY] {
        for b_max in [100.0, 200.0, 300.0, 400.0] {
            let pol = pr::Policy { kappa, b_max };
            let e = pr::ev_policy(&u, is0, is1, d(2019, 1, 1), every, horizon, &r, &pol);
            grid.push((pol, e));
        }
    }
    let best_of = |flat: bool| grid.iter().filter(|g| g.0.kappa.is_infinite() == flat).max_by(|a, b| f(&a.1, "ev_per_eval").partial_cmp(&f(&b.1, "ev_per_eval")).unwrap()).unwrap().clone();
    println!("IS grid (LucidFlex 50K, {horizon}-session life):");
    println!("{:>6} {:>6} | {:>7} {:>6} {:>7} {:>8} | {:>7} {:>6} {:>7} | {:>7} {:>7}", "κ", "B_max", "IS EV", "pass", "payout", "paid $", "OOS EV", "pass", "payout", "19–22", "23–26");
    let mut rows = vec![];
    for (pol, e) in &grid {
        let o = pr::ev_policy(&u, oos0, end, end, every, horizon, &r, pol);
        let h1 = pr::ev_policy(&u, oos0, d(2023, 1, 1), end, every, horizon, &r, pol);
        let h2 = pr::ev_policy(&u, d(2023, 1, 1), end, end, every, horizon, &r, pol);
        println!("{:>6} {:>6} | {:>+7.0} {:>5.0}% {:>6.0}% {:>8.0} | {:>+7.0} {:>5.0}% {:>6.0}% | {:>+7.0} {:>+7.0}", if pol.kappa.is_infinite() { "flat".into() } else { format!("{:.2}", pol.kappa) }, pol.b_max, f(e, "ev_per_eval"), 100.0 * f(e, "pass_rate"), 100.0 * f(e, "any_payout"), f(e, "mean_paid_usd"), f(&o, "ev_per_eval"), 100.0 * f(&o, "pass_rate"), 100.0 * f(&o, "any_payout"), f(&h1, "ev_per_eval"), f(&h2, "ev_per_eval"));
        rows.push(json!({"kappa": if pol.kappa.is_infinite() { json!("flat") } else { json!(pol.kappa) }, "b_max": pol.b_max, "is": e, "oos": o, "oos_h1": h1, "oos_h2": h2}));
    }
    let (bp, bf) = (best_of(false), best_of(true));
    let get = |pol: &pr::Policy| rows.iter().find(|x| x["b_max"].as_f64() == Some(pol.b_max) && (if pol.kappa.is_infinite() { x["kappa"] == json!("flat") } else { x["kappa"].as_f64() == Some(pol.kappa) })).unwrap().clone();
    let (rp, rf) = (get(&bp.0), get(&bf.0));
    println!("\nIS choice, policy: κ {} B_max {} → OOS EV {:+.0} (19–22 {:+.0}, 23–26 {:+.0})", bp.0.kappa, bp.0.b_max, f(&rp["oos"], "ev_per_eval"), f(&rp["oos_h1"], "ev_per_eval"), f(&rp["oos_h2"], "ev_per_eval"));
    println!("IS choice, flat:   B {} → OOS EV {:+.0} (19–22 {:+.0}, 23–26 {:+.0})", bf.0.b_max, f(&rf["oos"], "ev_per_eval"), f(&rf["oos_h1"], "ev_per_eval"), f(&rf["oos_h2"], "ev_per_eval"));
    let g1 = f(&rp["oos"], "ev_per_eval") > f(&rf["oos"], "ev_per_eval");
    let g2 = f(&rp["oos_h1"], "ev_per_eval") > 0.0 && f(&rp["oos_h2"], "ev_per_eval") > 0.0;
    println!("gate 1 (policy beats flat OOS): {} · gate 2 (EV > 0 both halves): {}", if g1 { "PASS" } else { "FAIL" }, if g2 { "MET" } else { "NOT MET" });
    std::fs::write(out, serde_json::to_string(&json!({"grid": rows, "policy_choice": rp, "flat_choice": rf, "gate_policy_beats_flat": g1, "goal_met": g2, "horizon": horizon}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn prop_scale(data: &std::path::Path, nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::prop as pr;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let p = load_pair(nq, es, "contract")?;
    let nyse: Vec<NaiveDate> = pr::load_daily(&data.join("SPY.csv"))?.keys().copied().collect();
    let cal = pr::calendar_flags(&nyse);
    let full = pr::hold_usd(&p, q22_research::pair::NQ, pr::MNQ, 0.50, 1319);
    let u = pr::units(&full, &|x| if cal.get(&x).is_some_and(|c| c.0 || c.1) { 2.0 } else { 1.0 });
    let (r, pol) = (pr::LUCID_FLEX_50K, pr::Policy { kappa: 0.20, b_max: 400.0 });
    let wins = [("IS 2010–2018", d(2010, 6, 7), d(2018, 12, 31)), ("OOS 2019–2026", d(2019, 1, 2), d(2026, 7, 9)), ("OOS 2019–2022", d(2019, 1, 2), d(2022, 12, 31)), ("OOS 2023–2026", d(2023, 1, 1), d(2026, 7, 9))];
    println!("Real book (Addendum O strategy), $1,000 start, payouts reinvested:");
    println!("{:<15} {:>4} | {:>9} {:>8} {:>8} {:>6} {:>6} {:>8} {:>9}", "window", "cap", "cash end", "fees", "payouts", "evals", "passed", "funded·mo", "worst DD");
    let mut res = vec![];
    let mut gate = true;
    for (name, a, b) in wins {
        for cap in [5usize, 10, 20] {
            let s = pr::scale(&u, a, b, 1000.0, cap, &r, &pol);
            println!("{:<15} {:>4} | {:>9.0} {:>8.0} {:>8.0} {:>6} {:>6} {:>8.1} {:>9.0}", name, cap, f(&s, "cash_end"), f(&s, "fees"), f(&s, "paid"), s["evals_bought"], s["passed"], f(&s, "funded_account_months"), f(&s, "worst_cash_dd"));
            if name.starts_with("OOS 20") && name != "OOS 2019–2026" {
                gate &= f(&s, "cash_end") > 1000.0;
            }
            res.push(json!({"window": name, "result": s}));
        }
    }
    println!("gate (cash end > $1,000 in both OOS halves at every cap): {}", if gate { "PASS" } else { "FAIL" });
    // D-P2 / D-P3 (diagnostics added after the first result): flat budget vs policy, rolling starts
    println!("\nD-P3 rolling starts (every 21 sessions, 2-year runs, $1,000 bankroll), share of runs ending above $1,000 and median end:");
    let flat = pr::Policy { kappa: f64::INFINITY, b_max: 200.0 };
    let mut roll = vec![];
    for (pname, pp) in [("policy κ0.20/$400", &pol), ("flat $200 (D-P2)", &flat)] {
        for (wname, a, b) in [("IS", d(2010, 6, 7), d(2016, 12, 31)), ("OOS", d(2019, 1, 2), d(2024, 7, 9))] {
            for cap in [5usize, 10, 20] {
                let starts: Vec<NaiveDate> = u.iter().map(|x| x.date).filter(|x| *x >= a && *x <= b).step_by(21).collect();
                let mut ends: Vec<f64> = starts.iter().map(|s0| { let s1 = *s0 + chrono::Duration::days(730); let rr = pr::scale(&u, *s0, s1, 1000.0, cap, &r, pp); f(&rr, "cash_end") }).collect();
                ends.sort_by(|x, y| x.partial_cmp(y).unwrap());
                let up = ends.iter().filter(|x| **x > 1000.0).count() as f64 / ends.len() as f64;
                let mean = ends.iter().sum::<f64>() / ends.len() as f64;
                println!("   {:<18} {:<3} cap {:>2}: runs {:>3}  ends > $1,000: {:>3.0}%  median ${:>7.0}  mean ${:>8.0}  p10 ${:>5.0}  p90 ${:>8.0}", pname, wname, cap, ends.len(), 100.0 * up, ends[ends.len() / 2], mean, ends[ends.len() / 10], ends[ends.len() * 9 / 10]);
                roll.push(json!({"policy": pname, "window": wname, "cap": cap, "runs": ends.len(), "share_up": up, "median": ends[ends.len() / 2], "mean": mean}));
            }
        }
    }
    println!("\nD-P4 staggered: at most one new evaluation every 21 sessions (same rolling starts, cap 10):");
    for (pname, pp) in [("policy κ0.20/$400", &pol), ("flat $200", &flat)] {
        for (wname, a, b) in [("IS", d(2010, 6, 7), d(2016, 12, 31)), ("OOS", d(2019, 1, 2), d(2024, 7, 9))] {
            let starts: Vec<NaiveDate> = u.iter().map(|x| x.date).filter(|x| *x >= a && *x <= b).step_by(21).collect();
            let runs: Vec<serde_json::Value> = starts.iter().map(|s0| pr::scale_gap(&u, *s0, *s0 + chrono::Duration::days(730), 1000.0, 10, 21, &r, pp)).collect();
            let mut ends: Vec<f64> = runs.iter().map(|x| f(x, "cash_end")).collect();
            ends.sort_by(|x, y| x.partial_cmp(y).unwrap());
            let up = ends.iter().filter(|x| **x > 1000.0).count() as f64 / ends.len() as f64;
            let mean = ends.iter().sum::<f64>() / ends.len() as f64;
            let evals = runs.iter().map(|x| f(x, "evals_bought")).sum::<f64>() / runs.len() as f64;
            println!("   {:<18} {:<3}: runs {:>3}  ends > $1,000: {:>3.0}%  median ${:>6.0}  mean ${:>7.0}  p10 ${:>5.0}  p90 ${:>7.0}  evals/run {:.1}", pname, wname, ends.len(), 100.0 * up, ends[ends.len() / 2], mean, ends[ends.len() / 10], ends[ends.len() * 9 / 10], evals);
            roll.push(json!({"policy": pname, "window": wname, "staggered": 21, "share_up": up, "median": ends[ends.len() / 2], "mean": mean}));
        }
    }
    res.push(json!({"rolling": roll}));
    println!("\nIllustration: same process on synthetic Gaussian books ($300/day σ, flat 1 contract, 1,890 sessions ≈ 7.5 years, cap 10, 50 runs):");
    let pol = pr::Policy { kappa: f64::INFINITY, b_max: 300.0 };
    let mut illus = vec![];
    for sr in [0.0, 0.5, 1.0, 1.5] {
        let mut ends: Vec<f64> = (0..50u64).map(|seed| { let g = pr::gaussian_units(1890, sr, 300.0, d(2019, 1, 2), seed); let s = pr::scale(&g, d(2019, 1, 2), d(2030, 1, 1), 1000.0, 10, &r, &pol); f(&s, "cash_end") }).collect();
        ends.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!("   Sharpe {:.1}: cash end median ${:.0}  (10th pct ${:.0}, 90th pct ${:.0})", sr, ends[25], ends[5], ends[45]);
        illus.push(json!({"sharpe": sr, "median": ends[25], "p10": ends[5], "p90": ends[45]}));
    }
    std::fs::write(out, serde_json::to_string(&json!({"policy": {"kappa": 0.2, "b_max": 400.0}, "runs": res, "gate": gate, "illustration": illus}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn prop_q(data: &std::path::Path, nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::prop as pr;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let (is0, is1, oos0, end) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 10));
    let p = load_pair(nq, es, "contract")?;
    let nyse: Vec<NaiveDate> = pr::load_daily(&data.join("SPY.csv"))?.keys().copied().collect();
    let cal = pr::calendar_flags(&nyse);
    let full = pr::hold_usd(&p, q22_research::pair::NQ, pr::MNQ, 0.50, 1319);
    let u = pr::units(&full, &|x| if cal.get(&x).is_some_and(|c| c.0 || c.1) { 2.0 } else { 1.0 });
    let r = pr::LUCID_FLEX_50K;
    let (every, horizon, cap) = (5usize, 500usize, 40.0);
    let flat = |b: f64| pr::Policy { kappa: f64::INFINITY, b_max: b };
    let ev = |be: f64, bf: f64, a: NaiveDate, b: NaiveDate, stop: NaiveDate| pr::ev_two(&u, a, b, stop, every, horizon, &r, &flat(be), &flat(bf), cap);
    let mut grid = vec![];
    for be in [200.0, 400.0, 700.0, 1000.0, 1500.0] {
        for bf in [50.0, 100.0, 150.0, 200.0, 300.0] {
            grid.push((be, bf, ev(be, bf, is0, is1, d(2019, 1, 1))));
        }
    }
    println!("IS grid, EV per LucidFlex 50K evaluation ($), 500-session life (rows: evaluation budget, columns: funded budget):");
    print!("{:>8}", "Be\\Bf");
    for bf in [50, 100, 150, 200, 300] { print!(" {:>12}", bf); }
    println!();
    for be in [200.0, 400.0, 700.0, 1000.0, 1500.0] {
        print!("{:>8}", be);
        for g in grid.iter().filter(|g| g.0 == be) { print!(" {:>+6.0}/{:>3.0}%", f(&g.2, "ev_per_eval"), 100.0 * f(&g.2, "pass_rate")); }
        println!();
    }
    let best_two = grid.iter().max_by(|a, b| f(&a.2, "ev_per_eval").partial_cmp(&f(&b.2, "ev_per_eval")).unwrap()).unwrap().clone();
    let mut singles: Vec<(f64, serde_json::Value)> = [50.0, 100.0, 150.0, 200.0, 300.0, 400.0, 700.0, 1000.0, 1500.0].iter().map(|b| (*b, ev(*b, *b, is0, is1, d(2019, 1, 1)))).collect();
    singles.sort_by(|a, b| f(&b.1, "ev_per_eval").partial_cmp(&f(&a.1, "ev_per_eval")).unwrap());
    let best_one = singles[0].clone();
    let report = |name: &str, be: f64, bf: f64, is: &serde_json::Value| -> serde_json::Value {
        let o = ev(be, bf, oos0, end, end);
        let h1 = ev(be, bf, oos0, d(2023, 1, 1), end);
        let h2 = ev(be, bf, d(2023, 1, 1), end, end);
        println!("{:<34} IS {:>+5.0} | OOS {:>+5.0} (pass {:>3.0}%, ≥1 payout {:>3.0}%, payouts/eval {:.2}) | 2019–22 {:>+5.0} ({} att.) | 2023– {:>+5.0} ({} att.)", name, f(is, "ev_per_eval"), f(&o, "ev_per_eval"), 100.0 * f(&o, "pass_rate"), 100.0 * f(&o, "any_payout"), f(&o, "mean_payouts"), f(&h1, "ev_per_eval"), h1["attempts"], f(&h2, "ev_per_eval"), h2["attempts"]);
        json!({"be": be, "bf": bf, "is": is, "oos": o, "h1": h1, "h2": h2})
    };
    println!();
    let two = report(&format!("two-phase  Be ${} / Bf ${}", best_two.0, best_two.1), best_two.0, best_two.1, &best_two.2);
    let one = report(&format!("single-phase B ${}", best_one.0), best_one.0, best_one.0, &best_one.1);
    let g1 = f(&two["h1"], "ev_per_eval") > 0.0 && f(&two["h2"], "ev_per_eval") > 0.0;
    let g2 = f(&two["oos"], "ev_per_eval") > f(&one["oos"], "ev_per_eval");
    // waves
    println!("\nBankroll $1,000, rolling starts every 21 sessions, 2-year runs, two-phase sizing above:");
    let mut wv = vec![];
    let mut g3 = false;
    for (wname, a, b) in [("IS", is0, d(2016, 12, 31)), ("OOS", oos0, d(2024, 7, 9))] {
        for (mode, wave) in [("waves of 3 (V5)", 3usize), ("buy as cash allows", 0)] {
            let starts: Vec<NaiveDate> = u.iter().map(|x| x.date).filter(|x| *x >= a && *x <= b).step_by(21).collect();
            let mut ends: Vec<f64> = starts.iter().map(|s0| f(&pr::scale_waves(&u, *s0, *s0 + chrono::Duration::days(730), 1000.0, wave, 10, &r, &flat(best_two.0), &flat(best_two.1), cap), "cash_end")).collect();
            ends.sort_by(|x, y| x.partial_cmp(y).unwrap());
            let up = ends.iter().filter(|x| **x > 1000.0).count() as f64 / ends.len() as f64;
            let mean = ends.iter().sum::<f64>() / ends.len() as f64;
            println!("   {:<3} {:<20} runs {:>3}  ends > $1,000: {:>3.0}%  median ${:>6.0}  mean ${:>7.0}  p10 ${:>5.0}  p90 ${:>7.0}", wname, mode, ends.len(), 100.0 * up, ends[ends.len() / 2], mean, ends[ends.len() / 10], ends[ends.len() * 9 / 10]);
            if wname == "OOS" && wave == 3 { g3 = up >= 0.5; }
            wv.push(json!({"window": wname, "mode": mode, "share_up": up, "median": ends[ends.len() / 2], "mean": mean}));
        }
    }
    println!("\ngate 1 (EV > 0 both OOS halves): {} · gate 2 (two-phase beats single OOS): {} · gate 3 (waves end up in ≥ 50% OOS runs): {}", if g1 { "MET" } else { "NOT MET" }, if g2 { "PASS" } else { "FAIL" }, if g3 { "PASS" } else { "FAIL" });
    std::fs::write(out, serde_json::to_string(&json!({"grid": grid.iter().map(|g| json!({"be": g.0, "bf": g.1, "is": g.2})).collect::<Vec<_>>(), "two_phase": two, "single_phase": one, "waves": wv, "gates": [g1, g2, g3]}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn prop_r(data: &std::path::Path, nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use chrono::Datelike;
    use q22_research::pair::{ES, NQ};
    use q22_research::prop as pr;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let (is0, is1, oos0, end) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 10));
    let p = load_pair(nq, es, "contract")?;
    let nyse: Vec<NaiveDate> = pr::load_daily(&data.join("SPY.csv"))?.keys().copied().collect();
    let cal = pr::calendar_flags(&nyse);
    let wfn = |x: NaiveDate| if cal.get(&x).is_some_and(|c| c.0 || c.1) { 2.0 } else { 1.0 };
    let (lnq, les) = (pr::hold_usd(&p, NQ, pr::MNQ, 0.50, 1319), pr::hold_usd(&p, ES, pr::MES, 0.50, 1319));
    // granularity: σ of 1 contract by year
    println!("1-contract full-session daily σ ($) by year:");
    for y in 2010..=2026 {
        let s = |m: &std::collections::BTreeMap<NaiveDate, (pr::Leg, f64)>| { let v: Vec<f64> = m.iter().filter(|x| x.0.year() == y).map(|x| x.1 .0.pnl).collect(); let n = v.len() as f64; let mu = v.iter().sum::<f64>() / n; (v.iter().map(|x| (x - mu).powi(2)).sum::<f64>() / (n - 1.0)).sqrt() };
        print!("{y}: MNQ {:>4.0} MES {:>4.0}   ", s(&lnq), s(&les));
        if y % 3 == 0 { println!(); }
    }
    println!();
    let r = pr::LUCID_FLEX_50K;
    let (every, horizon) = (5usize, 500usize);
    let mut summary = vec![];
    let mut chosen = vec![];
    for (name, use_es) in [("NQ only", false), ("NQ + ES", true)] {
        let mut grid = vec![];
        for b in [150.0, 200.0, 300.0, 400.0, 600.0] {
            let (u, used) = pr::combo_units(&lnq, &les, &wfn, b, use_es);
            let pol = pr::Policy { kappa: f64::INFINITY, b_max: b };
            let e = pr::ev_two(&u, is0, is1, d(2019, 1, 1), every, horizon, &r, &pol, &pol, 40.0);
            grid.push((b, e, u, used));
        }
        println!("{name}: IS EV by budget: {}", grid.iter().map(|g| format!("${} {:+.0} ({:.0}% pass)", g.0, f(&g.1, "ev_per_eval"), 100.0 * f(&g.1, "pass_rate"))).collect::<Vec<_>>().join(" · "));
        let g = grid.iter().max_by(|a, b| f(&a.1, "ev_per_eval").partial_cmp(&f(&b.1, "ev_per_eval")).unwrap()).unwrap();
        let pol = pr::Policy { kappa: f64::INFINITY, b_max: g.0 };
        let o = pr::ev_two(&g.2, oos0, end, end, every, horizon, &r, &pol, &pol, 40.0);
        let h1 = pr::ev_two(&g.2, oos0, d(2023, 1, 1), end, every, horizon, &r, &pol, &pol, 40.0);
        let h2 = pr::ev_two(&g.2, d(2023, 1, 1), end, end, every, horizon, &r, &pol, &pol, 40.0);
        println!("   chosen B ${}: IS {:+.0} | OOS {:+.0} (pass {:.0}%, ≥1 payout {:.0}%) | 2019–22 {:+.0} | 2023– {:+.0} ({} att.)", g.0, f(&g.1, "ev_per_eval"), f(&o, "ev_per_eval"), 100.0 * f(&o, "pass_rate"), 100.0 * f(&o, "any_payout"), f(&h1, "ev_per_eval"), f(&h2, "ev_per_eval"), h2["attempts"]);
        print!("   sessions traded / mean MNQ / mean MES by year: ");
        for y in [2012, 2015, 2018, 2019, 2021, 2023, 2024, 2025, 2026] {
            let v: Vec<&(NaiveDate, f64, f64)> = g.3.iter().filter(|x| x.0.year() == y).collect();
            let n = v.len().max(1) as f64;
            print!("{y} {:.0}%/{:.1}/{:.1}  ", 100.0 * v.iter().filter(|x| x.1 + x.2 > 0.0).count() as f64 / n, v.iter().map(|x| x.1).sum::<f64>() / n, v.iter().map(|x| x.2).sum::<f64>() / n);
        }
        println!();
        let usd: std::collections::BTreeMap<NaiveDate, f64> = g.2.iter().map(|x| (x.date, x.pnl)).collect();
        let (si, so) = (pr::sharpe(&usd, is0, is1), pr::sharpe(&usd, oos0, end));
        println!("   book $ Sharpe IS {:.2} · OOS {:.2} (t {:.2})", f(&si, "sharpe"), f(&so, "sharpe"), f(&so, "t"));
        summary.push(json!({"book": name, "b": g.0, "is": g.1, "oos": o, "h1": h1, "h2": h2, "sharpe_is": si, "sharpe_oos": so}));
        chosen.push((g.0, g.2.clone()));
    }
    let g1 = f(&summary[1]["h1"], "ev_per_eval") > 0.0 && f(&summary[1]["h2"], "ev_per_eval") > 0.0;
    let g2 = f(&summary[1]["oos"], "ev_per_eval") > f(&summary[0]["oos"], "ev_per_eval");
    println!("\nWaves of 3, $1,000 bankroll, rolling 2-year runs (NQ + ES book):");
    let (b, u) = (&chosen[1].0, &chosen[1].1);
    let pol = pr::Policy { kappa: f64::INFINITY, b_max: *b };
    let mut wv = vec![];
    for (wname, a, z) in [("IS", is0, d(2016, 12, 31)), ("OOS", oos0, d(2024, 7, 9))] {
        let starts: Vec<NaiveDate> = u.iter().map(|x| x.date).filter(|x| *x >= a && *x <= z).step_by(21).collect();
        let mut ends: Vec<f64> = starts.iter().map(|s0| f(&pr::scale_waves(u, *s0, *s0 + chrono::Duration::days(730), 1000.0, 3, 10, &r, &pol, &pol, 40.0), "cash_end")).collect();
        ends.sort_by(|x, y| x.partial_cmp(y).unwrap());
        let up = ends.iter().filter(|x| **x > 1000.0).count() as f64 / ends.len() as f64;
        let mean = ends.iter().sum::<f64>() / ends.len() as f64;
        println!("   {wname}: runs {:>3}  ends > $1,000: {:>3.0}%  median ${:>6.0}  mean ${:>7.0}  p90 ${:>7.0}", ends.len(), 100.0 * up, ends[ends.len() / 2], mean, ends[ends.len() * 9 / 10]);
        wv.push(json!({"window": wname, "share_up": up, "median": ends[ends.len() / 2], "mean": mean}));
    }
    println!("\ngate 1 (NQ+ES EV > 0 both OOS halves): {} · gate 2 (NQ+ES beats NQ only OOS): {}", if g1 { "MET" } else { "NOT MET" }, if g2 { "PASS" } else { "FAIL" });
    std::fs::write(out, serde_json::to_string(&json!({"books": summary, "waves": wv, "gates": [g1, g2]}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn leadlag_cli(nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::leadlag as ll;
    use q22_research::pair::{ES, NQ};
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let p = load_pair(nq, es, "contract")?;
    println!("Part 1 — correlation of 1-minute moves (RTH). ES→NQ k = corr(ES now, NQ k minutes later); NQ→ES the reverse.");
    println!("{:>5} {:>8} | {:>6} | {:>7} {:>7} {:>7} | {:>7} {:>7} {:>7} | {:>7} {:>7}", "year", "minutes", "same", "ES→NQ1", "ES→NQ2", "ES→NQ3", "NQ→ES1", "NQ→ES2", "NQ→ES3", "NQ auto", "ES auto");
    let lead = ll::who_leads(&p);
    for r in &lead {
        println!("{:>5} {:>8} | {:>6.3} | {:>+7.3} {:>+7.3} {:>+7.3} | {:>+7.3} {:>+7.3} {:>+7.3} | {:>+7.3} {:>+7.3}", r["year"], r["n"], f(r, "es_to_nq_0"), f(r, "es_to_nq_1"), f(r, "es_to_nq_2"), f(r, "es_to_nq_3"), f(r, "nq_to_es_1"), f(r, "nq_to_es_2"), f(r, "nq_to_es_3"), f(r, "nq_auto_1"), f(r, "es_auto_1"));
    }
    let (is0, is1, oos0, oos1) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9));
    let mut res = vec![];
    let mut best = vec![];
    for (late, name, cost) in [(NQ, "NQ late (trade MNQ)", 1.0), (ES, "ES late (trade MES)", 0.7)] {
        println!("\nPart 2 — {name}, cost {cost} pt per round trip. IS 2010–2018, all 36 rules:");
        println!("{:>3} {:>4} {:>3} | {:>7} {:>9} {:>8} {:>6}", "L", "Z", "H", "trades", "gross pt", "net pt", "t");
        let mut rows = vec![];
        for l in [1usize, 3, 5, 15] {
            for z in [1.5, 2.0, 3.0] {
                for h in [1usize, 5, 15] {
                    let r = ll::Rule { late, l, z, h };
                    let t = ll::trades(&p, &r, cost);
                    let s = ll::stats(&t, is0, is1);
                    println!("{:>3} {:>4} {:>3} | {:>7} {:>+9.3} {:>+8.3} {:>6.2}", l, z, h, s["n"], f(&s, "gross_pts"), f(&s, "net_pts"), f(&s, "t"));
                    rows.push((r, s, t));
                }
            }
        }
        let b = rows.iter().max_by(|a, b| f(&a.1, "t").partial_cmp(&f(&b.1, "t")).unwrap_or(std::cmp::Ordering::Equal)).unwrap();
        let o = ll::stats(&b.2, oos0, oos1);
        println!("IS-best rule L {} Z {} H {} → OOS: trades {}  gross {:+.3} pt  net {:+.3} pt  t {:.2}  win {:.0}%", b.0.l, b.0.z, b.0.h, o["n"], f(&o, "gross_pts"), f(&o, "net_pts"), f(&o, "t"), 100.0 * f(&o, "win"));
        let gross_any = rows.iter().map(|x| f(&ll::stats(&x.2, oos0, oos1), "gross_pts")).fold(f64::NEG_INFINITY, f64::max);
        println!("largest OOS GROSS edge among all 36 rules (before costs): {:+.3} pt per trade (cost is {cost} pt)", gross_any);
        best.push(o.clone());
        res.push(json!({"late": name, "is_rules": rows.iter().map(|x| json!({"l": x.0.l, "z": x.0.z, "h": x.0.h, "is": x.1})).collect::<Vec<_>>(), "best": {"l": b.0.l, "z": b.0.z, "h": b.0.h, "oos": o}, "max_oos_gross": gross_any}));
    }
    let gate = f(&best[0], "net_pts") > 0.0 && f(&best[0], "t") >= 2.0 && f(&best[1], "net_pts") > 0.0;
    println!("\ngate (NQ-late rule net > 0, t ≥ 2 OOS, ES-late replication > 0): {}", if gate { "PASS" } else { "FAIL" });
    std::fs::write(out, serde_json::to_string(&json!({"who_leads": lead, "rules": res, "gate": gate}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn smt_cli(nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::smt as sm;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let (is0, is1, oos0, oos1) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9));
    let p = load_pair(nq, es, "contract")?;
    let flat = sm::flat_index(&p);
    let names = ["NQ", "ES"];
    let tfs: [(u16, &str); 6] = [(5, "5m"), (15, "15m"), (30, "30m"), (60, "1h"), (240, "4h"), (0, "daily")];
    let refs = [sm::Ref::N(4), sm::Ref::N(12), sm::Ref::Swing];
    let ny = |i: usize| p.ts[i].with_timezone(&chrono_tz::America::New_York).format("%Y-%m-%d %H:%M").to_string();
    let weeks = p.days.len() as f64 / 5.0;
    let mut part_a = vec![];
    let mut part_b = vec![];
    let mut rows: Vec<serde_json::Value> = vec![];
    println!("PART A — how often does one index break its level while the other holds? (2010-06 → 2026-07, {} sessions)", p.days.len());
    println!("{:<6} {:<4} {:<22} | {:>10} {:>10} | {:>12}", "TF", "ref", "case", "SMT/week", "both/week", "SMT share");
    for (tf, tfn) in tfs {
        let b = sm::bars(&p, tf);
        let a = sm::atr(&b);
        let daily = tf == 0;
        for r in refs {
            for sw in [1usize, 0] {
                let mut div = vec![];
                let (mut nboth, mut ndiv) = (0usize, 0usize);
                // control: per side, bucket → [hits per H] / count, IS and OOS separately
                let hs: Vec<usize> = if daily { vec![1, 2, 4, 8] } else { vec![1, 2, 4, 8] };
                let bucket = |x: f64| if x < 0.25 { 0 } else if x < 0.5 { 1 } else if x < 1.0 { 2 } else if x < 2.0 { 3 } else { 4 };
                let mut ctl = vec![[[[0usize; 2]; 5]; 4]; 2]; // [period][h][bucket][hits, n]
                let mut dvb = vec![[[[0usize; 2]; 5]; 4]; 2];
                // D-T1: holder's range over the next 4 bars (same session) in ATR, [period][bucket] = (sum, n)
                let mut rg_c = vec![[(0.0f64, 0usize); 5]; 2];
                let mut rg_d = vec![[(0.0f64, 0usize); 5]; 2];
                let fwd_range = |e: &sm::Event| -> Option<f64> {
                    let (mut hi, mut lo) = (f64::NEG_INFINITY, f64::INFINITY);
                    for u in e.t + 1..=(e.t + 4).min(b.len() - 1) {
                        if !daily && b[u].day != b[e.t].day { break; }
                        hi = hi.max(b[u].h[e.holder]);
                        lo = lo.min(b[u].l[e.holder]);
                    }
                    (hi > lo).then(|| (hi - lo) / a[e.t][e.holder])
                };
                for side in [-1i8, 1] {
                    for (k, e) in sm::scan(&b, &a, r, sw, side) {
                        let per = if p.days[b[e.t].day as usize].date <= is1 { 0 } else { 1 };
                        match k {
                            sm::Kind::Divergence => {
                                ndiv += 1;
                                if let Some(x) = fwd_range(&e) { let c = &mut rg_d[per][bucket(e.dist_atr)]; c.0 += x; c.1 += 1; }
                                for (hi, h) in hs.iter().enumerate() {
                                    let c = &mut dvb[per][hi][bucket(e.dist_atr)];
                                    c[0] += sm::follows(&b, &e, *h, daily) as usize;
                                    c[1] += 1;
                                }
                                div.push(e);
                            }
                            sm::Kind::BothSwept => nboth += 1,
                            sm::Kind::Neither => {
                                if let Some(x) = fwd_range(&e) { let c = &mut rg_c[per][bucket(e.dist_atr)]; c.0 += x; c.1 += 1; }
                                for (hi, h) in hs.iter().enumerate() {
                                    let c = &mut ctl[per][hi][bucket(e.dist_atr)];
                                    c[0] += sm::follows(&b, &e, *h, daily) as usize;
                                    c[1] += 1;
                                }
                            }
                        }
                    }
                }
                div.sort_by_key(|e| e.t);
                let case = format!("{} breaks, {} holds", names[sw], names[1 - sw]);
                println!("{:<6} {:<4} {:<22} | {:>10.2} {:>10.2} | {:>11.0}%", tfn, r.name(), case, ndiv as f64 / weeks, nboth as f64 / weeks, 100.0 * ndiv as f64 / (ndiv + nboth).max(1) as f64);
                part_a.push(json!({"tf": tfn, "ref": r.name(), "sweeper": names[sw], "smt_per_week": ndiv as f64 / weeks, "both_per_week": nboth as f64 / weeks, "n_smt": ndiv, "n_both": nboth}));
                // PART B numbers: actual vs bucket-matched expected, per period and H
                let mut pb = json!({"tf": tfn, "ref": r.name(), "sweeper": names[sw]});
                for (per, pname) in [(0usize, "is"), (1, "oos")] {
                    let mut v = vec![];
                    for hi in 0..4 {
                        let (mut hit, mut n, mut exp) = (0usize, 0usize, 0.0f64);
                        for bk in 0..5 {
                            let (dh, dn) = (dvb[per][hi][bk][0], dvb[per][hi][bk][1]);
                            let (ch, cn) = (ctl[per][hi][bk][0], ctl[per][hi][bk][1]);
                            hit += dh;
                            n += dn;
                            if cn > 0 {
                                exp += dn as f64 * ch as f64 / cn as f64;
                            }
                        }
                        v.push(json!({"h": hs[hi], "n": n, "actual": hit as f64 / n.max(1) as f64, "expected": exp / n.max(1) as f64}));
                    }
                    pb[pname] = json!(v);
                    let (mut ra, mut re, mut rn) = (0.0, 0.0, 0usize);
                    for bk in 0..5 {
                        let (ds, dn) = rg_d[per][bk];
                        let (cs, cn) = rg_c[per][bk];
                        ra += ds;
                        rn += dn;
                        if cn > 0 { re += dn as f64 * cs / cn as f64; }
                    }
                    pb[format!("{pname}_range")] = json!({"actual": ra / rn.max(1) as f64, "expected": re / rn.max(1) as f64});
                }
                part_b.push(pb);
                // examples (15m, swing, ES breaks a low, NQ holds), raw U26 prices from 2026-06-16
                if tf == 15 && r == sm::Ref::Swing && sw == 1 {
                    let ex: Vec<&sm::Event> = div.iter().filter(|e| e.side < 0 && p.days[b[e.t].day as usize].date >= d(2026, 6, 16)).collect();
                    println!("\n   Examples to check on a chart (15m candles, ESU2026 / NQU2026, times New York; the 'swing' is the 15m candle at that time):");
                    for e in ex.iter().rev().take(5).rev() {
                        let nqx = sm::trade(&p, &b, &flat, e, 0, 4, false);
                        let fol = sm::follows(&b, e, 4, false);
                        let move_txt = match nqx {
                            Some(x) => format!("next hour NQ {} {:+.2} pts (next open → +1h)", if x.2 >= 0.0 { "rose" } else { "fell" }, x.2),
                            None => "no trade (signal after 16:44 ET, prop flat time)".to_string(),
                        };
                        println!("   • candle {}: ES low {:.2} < ES swing low {:.2} (candle {})  |  NQ low {:.2} ≥ NQ low {:.2}  →  {}; NQ {} its own low within 1h",
                            ny(b[e.t].first), b[e.t].l[1], e.ref_sw, ny(b[e.ref_bar].first), b[e.t].l[0], e.ref_ho, move_txt, if fol { "DID break" } else { "did not break" });
                    }
                    println!();
                }
                // PART C/D variants
                for traded_holder in [true, false] {
                    for h in if daily { vec![1usize] } else { vec![1, 2, 4, 8] } {
                        for reclaim in [false, true] {
                            let tr = sm::variant_trades(&p, &b, &a, &flat, &div, traded_holder, h, reclaim, daily);
                            let x = if traded_holder { 1 - sw } else { sw };
                            for dir in [1.0f64, -1.0] {
                                let (si, so) = (sm::stats(&tr, is0, is1, dir, sm::COST_PTS[x]), sm::stats(&tr, oos0, oos1, dir, sm::COST_PTS[x]));
                                rows.push(json!({"tf": tfn, "ref": r.name(), "sweeper": names[sw], "traded": names[x], "role": if traded_holder { "holder" } else { "sweeper" }, "h": h, "reclaim": reclaim, "dir": if dir > 0.0 { "REV" } else { "FOLLOW" }, "is": si, "oos": so}));
                            }
                        }
                    }
                }
            }
        }
    }
    // PART B print
    println!("\nPART B — after 'X breaks, Y holds', does Y break its own level within H bars? actual vs expected from matched control bars (all years)");
    println!("{:<6} {:<4} {:<18} | {:>15} {:>15} {:>15} {:>15}", "TF", "ref", "case", "H=1", "H=2", "H=4", "H=8");
    for pb in &part_b {
        let cell = |hi: usize| {
            let (i, o) = (&pb["is"][hi], &pb["oos"][hi]);
            let n = f(i, "n") + f(o, "n");
            let act = (f(i, "actual") * f(i, "n") + f(o, "actual") * f(o, "n")) / n.max(1.0);
            let exp = (f(i, "expected") * f(i, "n") + f(o, "expected") * f(o, "n")) / n.max(1.0);
            format!("{:>5.1}% vs {:>4.1}%", 100.0 * act, 100.0 * exp)
        };
        let rr = |k: &str| (f(&pb[k], "actual"), f(&pb[k], "expected"));
        let ((ia, ie), (oa, oe)) = (rr("is_range"), rr("oos_range"));
        println!("{:<6} {:<4} {:<18} | {} {} {} {} | range next 4 bars (ATR) IS {:.2} vs {:.2}, OOS {:.2} vs {:.2}", pb["tf"].as_str().unwrap(), pb["ref"].as_str().unwrap(), format!("{} breaks", pb["sweeper"].as_str().unwrap()), cell(0), cell(1), cell(2), cell(3), ia, ie, oa, oe);
    }
    // PART C — the two primary tests
    let find = |tf: &str, r: &str, sw: &str, role: &str, h: u64, rec: bool, dir: &str| rows.iter().find(|x| x["tf"] == tf && x["ref"] == r && x["sweeper"] == sw && x["role"] == role && x["h"].as_u64() == Some(h) && x["reclaim"].as_bool() == Some(rec) && x["dir"] == dir).cloned();
    println!("\nPART C — primary tests (15m, swing, ES breaks & NQ holds, trade NQ, hold 1 hour, cost 1.0 pt):");
    let mut prim = vec![];
    for (lab, dir) in [("H1 FOLLOW (NQ catches up)", "FOLLOW"), ("H2 REV (SMT reversal)", "REV")] {
        let v = find("15m", "SW", "ES", "holder", 4, false, dir).unwrap();
        let (i, o) = (&v["is"], &v["oos"]);
        let pass = f(i, "net_pts") > 0.0 && f(o, "net_pts") > 0.0 && f(o, "t") >= 2.0;
        println!("   {:<28} IS n {:>5} gross {:>+6.2} net {:>+6.2} pt t {:>5.2} | OOS n {:>5} gross {:>+6.2} net {:>+6.2} pt t {:>5.2} win {:>3.0}% → {}", lab, i["n"], f(i, "gross_pts"), f(i, "net_pts"), f(i, "t"), o["n"], f(o, "gross_pts"), f(o, "net_pts"), f(o, "t"), 100.0 * f(o, "win"), if pass { "PASS" } else { "FAIL" });
        prim.push(json!({"test": lab, "row": v, "pass": pass}));
    }
    // raw information content: gross in ATR units, swing ref, no reclaim, trade the holder
    println!("\nGross move of the HOLDER after the divergence, REV sign (+ = reversal, − = the holder follows), in ATR of the bar and points; swing ref, no confirmation:");
    println!("{:<6} {:<10} {:>2} | {:>8} {:>8} {:>6} | {:>8} {:>8} {:>6} | {:>6}", "TF", "case", "H", "IS ATR", "IS pts", "t", "OOS ATR", "OOS pts", "t", "cost");
    for (_, tfn) in tfs {
        for sw in ["ES", "NQ"] {
            for h in [1u64, 2, 4, 8] {
                if let Some(v) = find(tfn, "SW", sw, "holder", h, false, "REV") {
                    let (i, o) = (&v["is"], &v["oos"]);
                    let tr = v["traded"].as_str().unwrap();
                    println!("{:<6} {:<10} {:>2} | {:>+8.3} {:>+8.2} {:>6.2} | {:>+8.3} {:>+8.2} {:>6.2} | {:>6.1}", tfn, format!("{sw} breaks"), h, f(i, "gross_atr"), f(i, "gross_pts"), f(i, "t_gross_atr"), f(o, "gross_atr"), f(o, "gross_pts"), f(o, "t_gross_atr"), if tr == "NQ" { 1.0 } else { 0.7 });
                }
            }
        }
    }
    // PART D — exploratory grid
    let elig: Vec<&serde_json::Value> = {
        let mut e: Vec<&serde_json::Value> = rows
            .iter()
            .filter(|v| {
                let i = &v["is"];
                if f(i, "n") < 100.0 || f(i, "t") < 3.0 {
                    return false;
                }
                let msw = if v["sweeper"] == "ES" { "NQ" } else { "ES" };
                rows.iter().any(|m| m["tf"] == v["tf"] && m["ref"] == v["ref"] && m["sweeper"] == msw && m["role"] == v["role"] && m["h"] == v["h"] && m["reclaim"] == v["reclaim"] && m["dir"] == v["dir"] && f(&m["is"], "net_pts") > 0.0)
            })
            .collect();
        e.sort_by(|a, b| f(&b["is"], "t").partial_cmp(&f(&a["is"], "t")).unwrap());
        e
    };
    let pos_is = rows.iter().filter(|v| f(&v["is"], "net_pts") > 0.0).count();
    let best_is = rows.iter().map(|v| f(&v["is"], "t")).filter(|x| x.is_finite()).fold(f64::NEG_INFINITY, f64::max);
    let gmax = rows.iter().map(|v| f(&v["is"], "gross_atr")).filter(|x| x.is_finite()).fold(f64::NEG_INFINITY, f64::max);
    println!("\nPART D — {} variants: {} net-positive in IS; best IS t {:.2}; largest IS gross {:+.3} ATR; eligible (t ≥ 3 + mirror > 0): {}", rows.len(), pos_is, best_is, gmax, elig.len());
    let mut oos_res = vec![];
    for v in elig.iter().take(3) {
        let msw = if v["sweeper"] == "ES" { "NQ" } else { "ES" };
        let m = rows.iter().find(|m| m["tf"] == v["tf"] && m["ref"] == v["ref"] && m["sweeper"] == msw && m["role"] == v["role"] && m["h"] == v["h"] && m["reclaim"] == v["reclaim"] && m["dir"] == v["dir"]).unwrap();
        let (i, o) = (&v["is"], &v["oos"]);
        let pass = f(o, "net_pts") > 0.0 && f(o, "t") >= 2.4 && f(&m["oos"], "net_pts") > 0.0;
        println!("   {} {} {} breaks, trade {} ({}), H {}, reclaim {}, {} | IS n {} net {:+.2} t {:.2} | OOS n {} gross {:+.2} net {:+.2} t {:.2} | mirror OOS net {:+.2} → {}", v["tf"].as_str().unwrap(), v["ref"].as_str().unwrap(), v["sweeper"].as_str().unwrap(), v["traded"].as_str().unwrap(), v["role"].as_str().unwrap(), v["h"], v["reclaim"], v["dir"].as_str().unwrap(), i["n"], f(i, "net_pts"), f(i, "t"), o["n"], f(o, "gross_pts"), f(o, "net_pts"), f(o, "t"), f(&m["oos"], "net_pts"), if pass { "PASS" } else { "FAIL" });
        oos_res.push(json!({"variant": v, "mirror": m, "pass": pass}));
    }
    // top of the IS ranking regardless of eligibility (for transparency)
    let mut by_t: Vec<&serde_json::Value> = rows.iter().filter(|v| f(&v["is"], "n") >= 100.0).collect();
    by_t.sort_by(|a, b| f(&b["is"], "t").partial_cmp(&f(&a["is"], "t")).unwrap_or(std::cmp::Ordering::Equal));
    println!("   top 5 by IS net t (n ≥ 100), shown for transparency:");
    for v in by_t.iter().take(5) {
        println!("     {} {} {} breaks, trade {}, H {}, reclaim {}, {} | IS n {} net {:+.2} t {:.2} | OOS net {:+.2} t {:.2}", v["tf"].as_str().unwrap(), v["ref"].as_str().unwrap(), v["sweeper"].as_str().unwrap(), v["traded"].as_str().unwrap(), v["h"], v["reclaim"], v["dir"].as_str().unwrap(), v["is"]["n"], f(&v["is"], "net_pts"), f(&v["is"], "t"), f(&v["oos"], "net_pts"), f(&v["oos"], "t"));
    }
    std::fs::write(out, serde_json::to_string(&json!({"part_a": part_a, "part_b": part_b, "primary": prim, "rows": rows, "eligible_oos": oos_res}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn smt_u_cli(nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::smt as sm;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let (is0, is1, oos0, oos1) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9));
    let p = load_pair(nq, es, "contract")?;
    let names = ["NQ", "ES"];
    let levels = [sm::Level::Pd, sm::Level::On, sm::Level::As, sm::Level::Lo];
    let mut rows: Vec<serde_json::Value> = vec![];
    println!("Events (first SMT per level/side/day in 08:30–11:00 ET, 5m candles), {} sessions:", p.days.len());
    for lv in levels {
        let evs = sm::session_events(&p, lv);
        let n_es = evs.iter().filter(|e| e.sweeper == 1).count();
        let n_nq = evs.len() - n_es;
        println!("   {:<16} {:>5} events ({:.2}/week): ES takes & NQ holds {:>5}, NQ takes & ES holds {:>5}; reclaim {:.0}%", lv.name(), evs.len(), evs.len() as f64 / (p.days.len() as f64 / 5.0), n_es, n_nq, 100.0 * evs.iter().filter(|e| e.reclaim).count() as f64 / evs.len().max(1) as f64);
        for (swn, swf) in [("ES", Some(1usize)), ("NQ", Some(0)), ("either", None)] {
            let keep = move |e: &sm::SessEvent| swf.map_or(true, |s| e.sweeper == s);
            for traded_holder in [true, false] {
                for ex in [30i64, 60, 120, 0] {
                    for rec in [false, true] {
                        let tr = sm::session_trades(&p, &evs, &keep, traded_holder, ex, rec);
                        for dir in [1.0f64, -1.0] {
                            rows.push(json!({"level": lv.name(), "sweeper": swn, "role": if traded_holder { "holder" } else { "sweeper" }, "exit": if ex == 0 { "15:59".to_string() } else { format!("{ex}m") }, "reclaim": rec, "dir": if dir > 0.0 { "REV" } else { "FOLLOW" },
                                "is": sm::stats_usd(&tr, is0, is1, dir), "oos": sm::stats_usd(&tr, oos0, oos1, dir)}));
                        }
                    }
                }
            }
        }
    }
    let _ = names;
    let get = |lv: &str, sw: &str, role: &str, ex: &str, rec: bool, dir: &str| rows.iter().find(|r| r["level"] == lv && r["sweeper"] == sw && r["role"] == role && r["exit"] == ex && r["reclaim"].as_bool() == Some(rec) && r["dir"] == dir).cloned();
    let line = |lab: &str, r: &serde_json::Value| {
        let (i, o) = (&r["is"], &r["oos"]);
        println!("   {:<44} IS n {:>4} gross ${:>+6.2} net ${:>+6.2} t {:>5.2} | OOS n {:>4} gross ${:>+6.2} net ${:>+6.2} t {:>5.2} win {:>3.0}%", lab, i["n"], f(i, "gross_usd"), f(i, "net_usd"), f(i, "t"), o["n"], f(o, "gross_usd"), f(o, "net_usd"), f(o, "t"), 100.0 * f(o, "win"));
    };
    println!("\nPrimary (London H/L, either index sweeps, trade the holder, REV, 60 min, $ per micro contract):");
    let pr_rev = get("LO London", "either", "holder", "60m", false, "REV").unwrap();
    line("REV (ICT reading)", &pr_rev);
    line("FOLLOW (the holder catches up)", &get("LO London", "either", "holder", "60m", false, "FOLLOW").unwrap());
    let prim_pass = f(&pr_rev["is"], "net_usd") > 0.0 && f(&pr_rev["oos"], "net_usd") > 0.0 && f(&pr_rev["oos"], "t") >= 2.0;
    println!("   primary: {}", if prim_pass { "PASS" } else { "FAIL" });
    println!("\nGross $ per micro contract by level, holder traded, REV sign, no reclaim (either sweeper):");
    for lv in levels {
        for ex in ["30m", "60m", "120m", "15:59"] {
            if let Some(r) = get(lv.name(), "either", "holder", ex, false, "REV") {
                line(&format!("{} exit {}", lv.name(), ex), &r);
            }
        }
    }
    // selection
    let mirror_ok = |r: &serde_json::Value, per: &str| -> bool {
        let sws: Vec<&str> = match r["sweeper"].as_str().unwrap() { "ES" => vec!["NQ"], "NQ" => vec!["ES"], _ => vec!["ES", "NQ"] };
        sws.iter().all(|m| rows.iter().any(|x| x["level"] == r["level"] && x["sweeper"] == *m && x["role"] == r["role"] && x["exit"] == r["exit"] && x["reclaim"] == r["reclaim"] && x["dir"] == r["dir"] && f(&x[per], "net_usd") > 0.0))
    };
    let mut elig: Vec<&serde_json::Value> = rows.iter().filter(|r| f(&r["is"], "n") >= 100.0 && f(&r["is"], "t") >= 3.0 && mirror_ok(r, "is")).collect();
    elig.sort_by(|a, b| f(&b["is"], "t").partial_cmp(&f(&a["is"], "t")).unwrap());
    let pos = rows.iter().filter(|r| f(&r["is"], "net_usd") > 0.0).count();
    let best = rows.iter().filter(|r| f(&r["is"], "n") >= 100.0).map(|r| f(&r["is"], "t")).fold(f64::NEG_INFINITY, f64::max);
    println!("\nGrid: {} variants, {} net-positive IS, best IS t (n ≥ 100) {:.2}, eligible {}", rows.len(), pos, best, elig.len());
    let mut oos = vec![];
    for r in elig.iter().take(3) {
        let pass = f(&r["oos"], "net_usd") > 0.0 && f(&r["oos"], "t") >= 2.4 && mirror_ok(r, "oos");
        line(&format!("{} {} sweeps, {}, {}, rec {}, {}", r["level"].as_str().unwrap(), r["sweeper"].as_str().unwrap(), r["role"].as_str().unwrap(), r["exit"].as_str().unwrap(), r["reclaim"], r["dir"].as_str().unwrap()), r);
        println!("      → {}", if pass { "PASS" } else { "FAIL" });
        oos.push(json!({"row": r, "pass": pass}));
    }
    let mut by_t: Vec<&serde_json::Value> = rows.iter().filter(|r| f(&r["is"], "n") >= 100.0).collect();
    by_t.sort_by(|a, b| f(&b["is"], "t").partial_cmp(&f(&a["is"], "t")).unwrap_or(std::cmp::Ordering::Equal));
    println!("   top 5 by IS t (transparency):");
    for r in by_t.iter().take(5) {
        line(&format!("{} {} sweeps, {}, {}, rec {}, {}", r["level"].as_str().unwrap(), r["sweeper"].as_str().unwrap(), r["role"].as_str().unwrap(), r["exit"].as_str().unwrap(), r["reclaim"], r["dir"].as_str().unwrap()), r);
    }
    std::fs::write(out, serde_json::to_string(&json!({"rows": rows, "primary_pass": prim_pass, "eligible_oos": oos}))?)?;
    println!("written {}", out.display());
    Ok(())
}

#[derive(Clone)]
struct Cell {
    round: u8,
    base: usize,
    x: usize,
    dir: usize,
    /// rounds 1–2: exit 0..3; round 3: entry * 2 + target
    model: usize,
    filters: Vec<(usize, u8)>,
    is: q22_research::smtx::St,
    oos: q22_research::smtx::St,
}

fn smt_layers_cli(nq: &std::path::Path, es: &std::path::Path, data: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::smt as sm;
    use q22_research::smtx as sx;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let (is0, is1, oos0, oos1) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9));
    let t0 = std::time::Instant::now();
    let p = load_pair(nq, es, "contract")?;
    let ex = sx::extras(&p, nq, es)?;
    let pv = sx::prefix_vol(&ex);
    let flat = sm::flat_index(&p);
    let bar_of = |b: &[sm::Bar]| -> Vec<u32> {
        let mut v = vec![0u32; p.ts.len()];
        for (k, bb) in b.iter().enumerate() {
            for slot in v.iter_mut().take(bb.last + 1).skip(bb.first) {
                *slot = k as u32;
            }
        }
        v
    };
    let (b5, b15, b60, b240, bd) = (sm::bars(&p, 5), sm::bars(&p, 15), sm::bars(&p, 60), sm::bars(&p, 240), sm::bars(&p, 0));
    let (a5, a15, a60, a240, ad) = (sm::atr(&b5), sm::atr(&b15), sm::atr(&b60), sm::atr(&b240), sm::atr(&bd));
    let (o5, o15, o60) = (bar_of(&b5), bar_of(&b15), bar_of(&b60));
    // 1-minute "bars" for the EKZ entry model (LTF = 1m)
    let b1: Vec<sm::Bar> = (0..p.ts.len()).map(|i| sm::Bar { day: p.day_of[i], first: i, last: i, h: [p.px[0][i].h, p.px[1][i].h], l: [p.px[0][i].l, p.px[1][i].l], c: [p.px[0][i].c, p.px[1][i].c] }).collect();
    let o1: Vec<u32> = (0..p.ts.len() as u32).collect();
    let evs = [sx::swing_events(&p, &b15, &a15, &pv, 0), sx::swing_events(&p, &b60, &a60, &pv, 1), sx::swing_events(&p, &b240, &a240, &pv, 2), sx::killzone_events(&p, &b5, &a5, &o5, &pv)];
    let evd = sx::swing_events(&p, &bd, &ad, &pv, 9);
    let htf = |v: &[sx::Ev]| -> Vec<(usize, i8)> {
        let mut h: Vec<(usize, i8)> = v.iter().map(|e| (e.dec, e.side)).collect();
        h.sort();
        h
    };
    let htfs = [(htf(&evs[1]), 240i64), (htf(&evs[2]), 480), (htf(&evd), 4320), (htf(&evs[0]), 60)];
    let vix = q22_research::prop::load_daily(&data.join("VIX.csv"))?;
    let mut iv: Vec<f64> = p.days.iter().filter(|x| x.date >= is0 && x.date <= is1).filter_map(|x| q22_research::prop::prior(&vix, x.date)).collect();
    iv.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let vt = (iv[iv.len() / 3], iv[2 * iv.len() / 3]);
    let cal = q22_research::factory::events(&p);
    let va = sx::value_areas(&p, &ex);
    let feats: Vec<Vec<sx::Feat>> = (0..4).map(|k| sx::features(&p, &ex, &evs[k], &b240, &b60, &va, &vix, &cal, &htfs[k].0, htfs[k].1)).collect();
    let meds: Vec<sx::Medians> = (0..4).map(|k| sx::medians(&evs[k], &p, is1)).collect();
    let outs: Vec<Vec<sx::Out>> = (0..4).map(|k| sx::outcomes(&p, &evs[k], &flat)).collect();
    let mss: Vec<Vec<sx::Out>> = vec![sx::mss_outcomes(&p, &evs[0], &flat, &b5, &o5), sx::mss_outcomes(&p, &evs[1], &flat, &b15, &o15), sx::mss_outcomes(&p, &evs[2], &flat, &b60, &o60), sx::mss_outcomes(&p, &evs[3], &flat, &b1, &o1)];
    drop(b1);
    // round 4b: persistence events (divergence still holding one event-TF candle later)
    let b240_of = bar_of(&b240);
    let evp = [sx::persist(&p, &evs[0], &b15, &o15), sx::persist(&p, &evs[1], &b60, &o60), sx::persist(&p, &evs[2], &b240, &b240_of), sx::persist(&p, &evs[3], &b5, &o5)];
    let feats_p: Vec<Vec<sx::Feat>> = (0..4).map(|k| sx::features(&p, &ex, &evp[k], &b240, &b60, &va, &vix, &cal, &htfs[k].0, htfs[k].1)).collect();
    let outs_p: Vec<Vec<sx::Out>> = (0..4).map(|k| sx::outcomes(&p, &evp[k], &flat)).collect();
    println!("prepared in {:.1}s; VIX IS terciles {:.2} / {:.2}", t0.elapsed().as_secs_f64(), vt.0, vt.1);
    let weeks = |a: NaiveDate, b: NaiveDate| p.days.iter().filter(|x| x.date >= a && x.date <= b).count() as f64 / 5.0;
    let (wk_is, wk_oos) = (weeks(is0, is1), weeks(oos0, oos1));
    for k in 0..4 {
        let n_is = evs[k].iter().filter(|e| p.days[e.day].date <= is1).count();
        println!("   {:<5} {:>6} events ({:.1}/week IS, {:.1}/week OOS)", sx::BASES[k], evs[k].len(), n_is as f64 / wk_is, (evs[k].len() - n_is) as f64 / wk_oos);
    }
    let names = ["NQ", "ES"];
    let dirs = ["REV", "FOLLOW"];
    let models3 = ["MSS market, 2R", "MSS market, liquidity", "MSS FVG limit, 2R", "MSS FVG limit, liquidity"];
    // evaluation of one cell
    let eval = |round: u8, base: usize, x: usize, dir: usize, model: usize, filters: &[(usize, u8)]| -> (Cell, Vec<sx::Trade>) {
        let ev: &Vec<sx::Ev> = if round == 5 { &evp[base] } else { &evs[base] };
        let f = if round == 5 { &feats_p[base] } else { &feats[base] };
        let slot = |i: usize| if round == 3 { ((i * 2 + x) * 2 + model / 2) * 2 + model % 2 } else { ((i * 2 + x) * 2 + dir) * 4 + model };
        let side = |i: usize| if dir == 0 { -(ev[i].side as f64) } else { ev[i].side as f64 };
        let keep = |i: usize| filters.iter().all(|(l, v)| sx::layer_value(*l, &ev[i], &f[i], x, side(i), &meds[base], vt) == *v);
        let o = if round == 3 { &mss[base] } else if round == 5 { &outs_p[base] } else { &outs[base] };
        let tr = sx::trades(&p, ev, o, &slot, &keep);
        let c = Cell { round, base, x, dir, model, filters: filters.to_vec(), is: sx::st(&tr, x, is0, is1), oos: sx::st(&tr, x, oos0, oos1) };
        (c, tr)
    };
    let mut cells: Vec<Cell> = vec![];
    // ROUNDS 1 & 2
    for base in 0..4 {
        for x in 0..2 {
            for dir in 0..2 {
                for exit in 0..4 {
                    cells.push(eval(1, base, x, dir, exit, &[]).0);
                    for (l, (_, vals)) in sx::LAYERS.iter().enumerate().take(20) {
                        for v in 0..vals.len() as u8 {
                            let c = eval(1, base, x, dir, exit, &[(l, v)]).0;
                            if c.is.n > 0 || c.oos.n > 0 {
                                cells.push(c);
                            }
                        }
                    }
                    // greedy stacking, depth 1..3, IS only
                    let mut cur: Vec<(usize, u8)> = vec![];
                    for _depth in 0..3 {
                        let mut best: Option<Cell> = None;
                        for (l, (_, vals)) in sx::LAYERS.iter().enumerate().take(20) {
                            if cur.iter().any(|c| c.0 == l) {
                                continue;
                            }
                            for v in 0..vals.len() as u8 {
                                let mut fl = cur.clone();
                                fl.push((l, v));
                                let c = eval(2, base, x, dir, exit, &fl).0;
                                if c.is.n >= 150 && best.as_ref().map_or(true, |b| c.is.t > b.is.t) {
                                    best = Some(c);
                                }
                            }
                        }
                        let Some(b) = best else { break };
                        cur = b.filters.clone();
                        cells.push(b);
                    }
                }
            }
        }
    }
    // ROUND 3: ICT entry model (REV), unfiltered + greedy depth 2
    for base in 0..4 {
        for x in 0..2 {
            for model in 0..4 {
                cells.push(eval(3, base, x, 0, model, &[]).0);
                let mut cur: Vec<(usize, u8)> = vec![];
                for _depth in 0..2 {
                    let mut best: Option<Cell> = None;
                    for (l, (_, vals)) in sx::LAYERS.iter().enumerate().take(20) {
                        if cur.iter().any(|c| c.0 == l) {
                            continue;
                        }
                        for v in 0..vals.len() as u8 {
                            let mut fl = cur.clone();
                            fl.push((l, v));
                            let c = eval(3, base, x, 0, model, &fl).0;
                            if c.is.n >= 150 && best.as_ref().map_or(true, |b| c.is.t > b.is.t) {
                                best = Some(c);
                            }
                        }
                    }
                    let Some(b) = best else { break };
                    cur = b.filters.clone();
                    cells.push(b);
                }
            }
        }
    }
    let key = |c: &Cell| {
        let mut f = c.filters.clone();
        f.sort();
        format!("{} {} {} {} {} {:?}", match c.round { 3 => "mss", 5 => "persist", _ => "std" }, c.base, c.x, c.dir, c.model, f)
    };
    let old_keys: std::collections::BTreeSet<String> = cells.iter().map(key).collect();
    // ROUND 4a: layers 21–22 on the 64 original contexts + greedy stacks over all 22 layers (depth 3)
    for base in 0..4 {
        for x in 0..2 {
            for dir in 0..2 {
                for exit in 0..4 {
                    for l in 20..22usize {
                        for v in 0..2u8 {
                            let c = eval(4, base, x, dir, exit, &[(l, v)]).0;
                            if c.is.n > 0 || c.oos.n > 0 {
                                cells.push(c);
                            }
                        }
                    }
                    let mut cur: Vec<(usize, u8)> = vec![];
                    for _depth in 0..3 {
                        let mut best: Option<Cell> = None;
                        for (l, (_, vals)) in sx::LAYERS.iter().enumerate() {
                            if cur.iter().any(|c| c.0 == l) {
                                continue;
                            }
                            for v in 0..vals.len() as u8 {
                                let mut fl = cur.clone();
                                fl.push((l, v));
                                let c = eval(4, base, x, dir, exit, &fl).0;
                                if c.is.n >= 150 && best.as_ref().map_or(true, |b| c.is.t > b.is.t) {
                                    best = Some(c);
                                }
                            }
                        }
                        let Some(b) = best else { break };
                        cur = b.filters.clone();
                        cells.push(b);
                    }
                }
            }
        }
    }
    // ROUND 4b: persistence entry, unfiltered + greedy stacks over all 22 layers (depth 2)
    for base in 0..4 {
        for x in 0..2 {
            for dir in 0..2 {
                for exit in 0..4 {
                    cells.push(eval(5, base, x, dir, exit, &[]).0);
                    let mut cur: Vec<(usize, u8)> = vec![];
                    for _depth in 0..2 {
                        let mut best: Option<Cell> = None;
                        for (l, (_, vals)) in sx::LAYERS.iter().enumerate() {
                            if cur.iter().any(|c| c.0 == l) {
                                continue;
                            }
                            for v in 0..vals.len() as u8 {
                                let mut fl = cur.clone();
                                fl.push((l, v));
                                let c = eval(5, base, x, dir, exit, &fl).0;
                                if c.is.n >= 150 && best.as_ref().map_or(true, |b| c.is.t > b.is.t) {
                                    best = Some(c);
                                }
                            }
                        }
                        let Some(b) = best else { break };
                        cur = b.filters.clone();
                        cells.push(b);
                    }
                }
            }
        }
    }
    println!("evaluated {} cells in {:.1}s ({} in rounds 1–3)", cells.len(), t0.elapsed().as_secs_f64(), old_keys.len());
    let fdesc = |fl: &[(usize, u8)]| if fl.is_empty() { "no filter".to_string() } else { fl.iter().map(|(l, v)| format!("{}={}", sx::LAYERS[*l].0, sx::LAYERS[*l].1[*v as usize])).collect::<Vec<_>>().join(" + ") };
    let cdesc = |c: &Cell| format!("{}{} {} {} {}", if c.round == 5 { "persist " } else { "" }, sx::BASES[c.base], if c.round == 3 { "REV" } else { dirs[c.dir] }, names[c.x], if c.round == 3 { models3[c.model] } else { sx::EXITS[c.model] });
    let stl = |s: &sx::St| format!("n {:>5} net {:>+6.2} pt ${:>+7.2} t {:>5.2}", s.n, s.net, s.usd, s.t);
    // unfiltered baselines
    println!("\nBASELINES (no filter), per context — IS | OOS:");
    for c in cells.iter().filter(|c| c.filters.is_empty() && (c.round == 1 || c.round == 3)) {
        println!("   {:<36} IS {} | OOS {}", cdesc(c), stl(&c.is), stl(&c.oos));
    }
    // LAYER TABLE (round 1): per layer value, best context by IS t
    println!("\nLAYER TABLE (round 1 single layers; for each value the context with the best IS t among the 64; OOS shown for transparency, not used to select):");
    println!("{:<26} {:<20} | {:>7} | {:<36} | {:>34} | {:>34}", "layer", "value", "ctx t≥2", "best context (by IS t)", "IS", "OOS");
    let mut layer_rows = vec![];
    for (l, (lname, vals)) in sx::LAYERS.iter().enumerate() {
        for (v, vname) in vals.iter().enumerate() {
            let cs: Vec<&Cell> = cells.iter().filter(|c| c.round == 1 && c.filters.len() == 1 && c.filters[0] == (l, v as u8) && c.is.n >= 100).collect();
            if cs.is_empty() {
                continue;
            }
            let good = cs.iter().filter(|c| c.is.t >= 2.0).count();
            let b = cs.iter().max_by(|a, b| a.is.t.partial_cmp(&b.is.t).unwrap()).unwrap();
            println!("{:<26} {:<20} | {:>3}/{:<3} | {:<36} | {} | {}", lname, vname, good, cs.len(), cdesc(b), stl(&b.is), stl(&b.oos));
            layer_rows.push(json!({"layer": lname, "value": vname, "contexts_is_t_ge_2": good, "contexts": cs.len(), "best": cdesc(b), "is": sx::st_json(&b.is), "oos": sx::st_json(&b.oos)}));
        }
    }
    // greedy stacks: best per context at each depth
    println!("\nSTACKS (round 2 greedy, IS only) — the 15 deepest-best by IS t:");
    let mut st2: Vec<&Cell> = cells.iter().filter(|c| c.round == 2).collect();
    let mut st4: Vec<&Cell> = cells.iter().filter(|c| c.round >= 4 && !c.filters.is_empty()).collect();
    st4.sort_by(|a, b| b.is.t.partial_cmp(&a.is.t).unwrap());
    st2.sort_by(|a, b| b.is.t.partial_cmp(&a.is.t).unwrap());
    for c in st2.iter().take(15) {
        println!("   {:<36} {:<70} IS {} | OOS {}", cdesc(c), fdesc(&c.filters), stl(&c.is), stl(&c.oos));
    }
    println!("\nROUND 3 (ICT MSS entry model, REV) — unfiltered and best stacks:");
    for c in cells.iter().filter(|c| c.round == 3) {
        println!("   {:<44} {:<60} IS {} | OOS {}", cdesc(c), fdesc(&c.filters), stl(&c.is), stl(&c.oos));
    }
    // FINALISTS (IS only) → OOS once
    let mut fin: Vec<&Cell> = cells.iter().filter(|c| c.round <= 3 && c.is.n >= 150 && c.is.net > 0.0 && c.is.t >= 3.0).collect();
    fin.sort_by(|a, b| b.is.t.partial_cmp(&a.is.t).unwrap());
    let mut seen = std::collections::BTreeSet::new();
    fin.retain(|c| seen.insert(format!("{} {} {:?}", c.round.min(2), cdesc(c), c.filters)));
    let n_cand = fin.len();
    fin.truncate(10);
    println!("\nFINALISTS: {} cells reach IS n ≥ 150, net > 0, t ≥ 3.0; top {} go to OOS once:", n_cand, fin.len());
    let mut passes = vec![];
    for c in &fin {
        let pass = c.oos.net > 0.0 && c.oos.t >= 3.0;
        println!("   {:<36} {:<70} IS {} | OOS {} → {}", cdesc(c), fdesc(&c.filters), stl(&c.is), stl(&c.oos), if pass { "PASS" } else { "FAIL" });
        if pass {
            passes.push((*c).clone());
        }
    }
    // ROUND 4 report and finalists (IS only, new definitions only) → OOS once
    println!("\nROUND 4a — single new layers (best context by IS t):");
    for l in 20..22usize {
        for v in 0..2u8 {
            let cs: Vec<&Cell> = cells.iter().filter(|c| c.round == 4 && c.filters.len() == 1 && c.filters[0] == (l, v) && c.is.n >= 100).collect();
            if let Some(b) = cs.iter().max_by(|a, b| a.is.t.partial_cmp(&b.is.t).unwrap()) {
                println!("   {:<18} {:<8} | ctx t≥2: {:>2}/{:<2} | {:<36} IS {} | OOS {}", sx::LAYERS[l].0, sx::LAYERS[l].1[v as usize], cs.iter().filter(|c| c.is.t >= 2.0).count(), cs.len(), cdesc(b), stl(&b.is), stl(&b.oos));
            }
        }
    }
    println!("\nROUND 4b — persistence baselines (no filter):");
    for c in cells.iter().filter(|c| c.round == 5 && c.filters.is_empty()) {
        println!("   {:<44} IS {} | OOS {}", cdesc(c), stl(&c.is), stl(&c.oos));
    }
    println!("\nROUND 4 stacks — the 15 best by IS t:");
    for c in st4.iter().take(15) {
        println!("   {:<44} {:<70} IS {} | OOS {}", cdesc(c), fdesc(&c.filters), stl(&c.is), stl(&c.oos));
    }
    let mut fin4: Vec<&Cell> = cells.iter().filter(|c| c.round >= 4 && c.is.n >= 150 && c.is.net > 0.0 && c.is.t >= 3.0 && !old_keys.contains(&key(c))).collect();
    fin4.sort_by(|a, b| b.is.t.partial_cmp(&a.is.t).unwrap());
    let mut seen4 = std::collections::BTreeSet::new();
    fin4.retain(|c| seen4.insert(key(c)));
    let n_cand4 = fin4.len();
    fin4.truncate(10);
    println!("\nROUND 4 FINALISTS: {} new cells reach IS n ≥ 150, net > 0, t ≥ 3.0; top {} go to OOS once:", n_cand4, fin4.len());
    for c in &fin4 {
        let pass = c.oos.net > 0.0 && c.oos.t >= 3.0;
        println!("   {:<44} {:<70} IS {} | OOS {} → {}", cdesc(c), fdesc(&c.filters), stl(&c.is), stl(&c.oos), if pass { "PASS" } else { "FAIL" });
        if pass {
            passes.push((*c).clone());
        }
    }
    // closest (post hoc, uses OOS: labelled, not a test)
    let mut close: Vec<&Cell> = cells.iter().filter(|c| c.is.n >= 150 && c.oos.n >= 100 && c.is.net > 0.0 && c.oos.net > 0.0).collect();
    close.sort_by(|a, b| b.is.t.min(b.oos.t).partial_cmp(&a.is.t.min(a.oos.t)).unwrap());
    println!("\nCLOSEST (post hoc, ranked by min(IS t, OOS t) over all {} cells — uses OOS, so it is a description, not a test):", cells.len());
    for c in close.iter().take(5) {
        println!("   {:<36} {:<70} IS {} | OOS {}", cdesc(c), fdesc(&c.filters), stl(&c.is), stl(&c.oos));
    }
    // EXAMPLES: for finalists, passes and the best closest cell
    let ny = |i: usize| p.ts[i].with_timezone(&chrono_tz::America::New_York).format("%Y-%m-%d %H:%M").to_string();
    let mut ex_json = vec![];
    let mut show: Vec<Cell> = fin.iter().chain(fin4.iter()).map(|c| (*c).clone()).collect();
    if let Some(c) = close.first() {
        show.push((*c).clone());
    }
    println!("\nWORKED EXAMPLES (raw contract prices = Databento price − roll offset; U26 window first):");
    for c in &show {
        let (_, tr) = eval(c.round, c.base, c.x, c.dir, c.model, &c.filters);
        let mut pick: Vec<&sx::Trade> = tr.iter().filter(|t| t.date >= d(2026, 6, 16)).collect();
        if pick.len() < 2 {
            pick = tr.iter().filter(|t| t.date >= oos0).collect::<Vec<_>>().into_iter().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
        }
        println!("  [{}] {} | {}", cdesc(c), fdesc(&c.filters), if c.oos.n > 0 { format!("{:.2} trades/week OOS", c.oos.n as f64 / wk_oos) } else { String::new() });
        for t in pick.iter().take(3) {
            let e = if c.round == 5 { &evp[c.base][t.ev] } else { &evs[c.base][t.ev] };
            let (sw, ho, x) = (e.sweeper, 1 - e.sweeper, c.x);
            let raw = |inst: usize, v: f64| v - ex.off[inst][e.dec] as f64;
            let con = |inst: usize| ex.names[inst][ex.con[inst][e.dec] as usize].clone();
            let s = if c.dir == 0 || c.round == 3 { -(e.side as f64) } else { e.side as f64 };
            let entry_px = t.entry_px;
            let exit_px = entry_px + s * t.gross;
            let lowhigh = if e.side < 0 { "low" } else { "high" };
            let level_desc = if e.base == 3 { ["previous-day RTH", "overnight", "Asia", "London"][e.level as usize].to_string() } else { format!("{} swing {} (candle {})", ["15m", "1h", "4h"][e.base], lowhigh, ny(e.ref_bar_first)) };
            let ho_ext = if e.side < 0 { e.bar_l[ho] } else { e.bar_h[ho] };
            let line = format!("{} candle {}: {} {} {} {:.2} beyond its {} {} {:.2}; {} {} {} {:.2} held vs {:.2}. Trade {} {} from {} at {:.2} → exit {} at {:.2}: {:+.2} pts gross, {:+.2} net = ${:+.2} per micro.",
                ["15m", "1h", "4h", "5m"][e.base], ny(e.bar_first), con(sw), names[sw], lowhigh, raw(sw, e.sw_ext), level_desc, lowhigh, raw(sw, e.ref_sw),
                con(ho), names[ho], lowhigh, raw(ho, ho_ext), raw(ho, e.ref_ho),
                if s > 0.0 { "LONG" } else { "SHORT" }, con(x), ny(t.entry), raw(x, entry_px), ny(t.exit), raw(x, exit_px), t.gross, t.gross - sx::COST[x], (t.gross - sx::COST[x]) * sx::MULT[x]);
            println!("     • {line}");
            ex_json.push(json!({"cell": cdesc(c), "filters": fdesc(&c.filters), "example": line}));
        }
    }
    let cj = |c: &Cell| json!({"round": c.round, "context": cdesc(c), "filters": fdesc(&c.filters), "is": sx::st_json(&c.is), "oos": sx::st_json(&c.oos)});
    std::fs::write(out, serde_json::to_string(&json!({
        "cells": cells.iter().map(cj).collect::<Vec<_>>(), "layer_table": layer_rows, "n_finalist_candidates": n_cand,
        "finalists": fin.iter().map(|c| cj(c)).collect::<Vec<_>>(), "n_finalist_candidates_round4": n_cand4, "finalists_round4": fin4.iter().map(|c| cj(c)).collect::<Vec<_>>(), "passes": passes.iter().map(cj).collect::<Vec<_>>(),
        "closest": close.iter().take(5).map(|c| cj(c)).collect::<Vec<_>>(), "examples": ex_json, "vix_terciles": [vt.0, vt.1]}))?)?;
    println!("written {} ({:.1}s)", out.display(), t0.elapsed().as_secs_f64());
    Ok(())
}

fn spread_cli(nq: &std::path::Path, es: &std::path::Path, fut: &std::path::Path, out: &std::path::Path) -> Result<()> {
    use q22_research::pair::{ES, NQ};
    use q22_research::prop as pr;
    use q22_research::spread as sx;
    use std::collections::BTreeMap;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let (is0, is1, oos0, oos1) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9));
    let p = load_pair(nq, es, "contract")?;
    let plans = sx::plans(&p);
    let mean_k = plans.iter().map(|s| s.k).sum::<f64>() / plans.len() as f64;
    println!("Spread unit = 1 MNQ against k MES (k = rounded 60-session beta): mean k {:.2} over {} sessions; cost per round trip ${:.2} at k = 2", mean_k, plans.len(), sx::spread_cost(2.0));
    // risk profile: spread vs 1 MNQ alone, per session (gross, 18:01 → 15:59)
    let sp = sx::session_spread(&p, &plans);
    let spm: BTreeMap<NaiveDate, f64> = plans.iter().zip(&sp).map(|(s, v)| (s.date, *v)).collect();
    let nq1: BTreeMap<NaiveDate, f64> = pr::hold_usd(&p, NQ, pr::MNQ, 0.0, 1319).into_iter().map(|(dt, x)| (dt, x.0.pnl)).filter(|(dt, _)| spm.contains_key(dt)).collect();
    let es1: BTreeMap<NaiveDate, f64> = pr::hold_usd(&p, ES, pr::MES, 0.0, 1319).into_iter().map(|(dt, x)| (dt, x.0.pnl)).collect();
    println!("\nRISK PROFILE per session (gross, no signal):");
    for (name, a, b) in [("IS 2010–2018", is0, is1), ("OOS 2019–2026", oos0, oos1)] {
        let (s1, s2) = (sx::daily_stats(&nq1, a, b), sx::daily_stats(&spm, a, b));
        println!("   {name}: 1 MNQ alone σ ${:.0}, worst ${:.0} ({}), days < −$1,000 {:.1}% | spread σ ${:.0}, worst ${:.0} ({}), days < −$1,000 {:.2}%", f(&s1, "sd_usd"), f(&s1, "worst_usd"), s1["worst_date"].as_str().unwrap_or(""), 100.0 * f(&s1, "share_below_1000"), f(&s2, "sd_usd"), f(&s2, "worst_usd"), s2["worst_date"].as_str().unwrap_or(""), 100.0 * f(&s2, "share_below_1000"));
    }
    let cy = sx::corr_by_year(&nq1, &es1, 2010, 2026);
    println!("   NQ–ES daily correlation by year: {}", cy.iter().map(|(y, c)| format!("{y} {c:.2}")).collect::<Vec<_>>().join(" · "));
    // X1–X3
    let mut rows = vec![];
    let mut pass_any = false;
    println!("\nX1–X3 (net $ per spread trade, costs on both legs):");
    println!("{:<44} | {:>5} {:>8} {:>8} {:>6} | {:>5} {:>8} {:>8} {:>6} | {:>6} | gate", "variant", "IS n", "gross", "net", "t", "OOS n", "gross", "net", "t", "/week");
    let mut run = |name: String, tr: Vec<sx::Tr>, rows: &mut Vec<serde_json::Value>| {
        let (i, o) = (sx::stats(&tr, is0, is1), sx::stats(&tr, oos0, oos1));
        let pass = f(&i, "net_usd") > 0.0 && f(&i, "t") >= 3.0 && f(&o, "net_usd") > 0.0 && f(&o, "t") >= 3.0;
        pass_any |= pass;
        println!("{:<44} | {:>5} {:>+8.2} {:>+8.2} {:>6.2} | {:>5} {:>+8.2} {:>+8.2} {:>6.2} | {:>6.2} | {}", name, i["n"], f(&i, "gross_usd"), f(&i, "net_usd"), f(&i, "t"), o["n"], f(&o, "gross_usd"), f(&o, "net_usd"), f(&o, "t"), f(&o, "per_week"), if pass { "PASS" } else { "fail" });
        rows.push(json!({"variant": name, "is": i, "oos": o, "pass": pass}));
    };
    for w in [30usize, 60, 120] {
        for z in [2.0, 3.0] {
            run(format!("X1 mean reversion W{w} Z{z}"), sx::x1(&p, &plans, w, z), &mut rows);
        }
    }
    for (t, tn) in [(960u16, "10:00"), (1020, "11:00"), (1080, "12:00")] {
        for (dir, dn) in [(1.0, "MOM"), (-1.0, "REV")] {
            run(format!("X2 open→{tn} sign, {dn}, hold to 15:59"), sx::x2(&p, &plans, t, dir), &mut rows);
        }
    }
    for n in [1usize, 5, 20] {
        for (dir, dn) in [(1.0, "MOM"), (-1.0, "REV")] {
            run(format!("X3 previous {n} session(s), {dn}"), sx::x3(&p, &plans, n, dir), &mut rows);
        }
    }
    // X4 daily (Yahoo session bars, no 15% filter)
    let (x4is0, x4is1, x4o0, x4o1) = (is0, is1, oos0, d(2026, 12, 7));
    let lb = |s: &str| sx::load_bars_raw(&fut.join(format!("{s}.csv")));
    let (bnq, b6e, b6s, b6j, bgc) = (lb("NQ")?, lb("6E")?, lb("6S")?, lb("6J")?, lb("GC")?);
    let nqd = sx::session_usd(&bnq, 2.0);
    println!("\nX4a — long 1 MNQ every session, hedged with the minimum-variance amount (previous 60 sessions) of an 'inverse' asset; net of costs:");
    let mut x4 = vec![];
    for (name, bars, mult, rt) in [("6E (euro = mirror of the dollar index)", &b6e, 125_000.0, 17.3), ("6J (yen, safe haven)", &b6j, 12_500_000.0, 17.3), ("MGC (micro gold)", &bgc, 10.0, 3.6)] {
        let hg = sx::session_usd(bars, mult);
        let cyr = sx::corr_by_year(&nqd, &hg, 2010, 2026);
        let (un, he, mh) = sx::hedged(&nqd, &hg, rt);
        println!("   {name}: mean |hedge| {:.2} contracts per MNQ; daily correlation with NQ by year: {}", mh, cyr.iter().map(|(y, c)| format!("{y} {c:+.2}")).collect::<Vec<_>>().join(" "));
        for (pn, a, b) in [("IS", x4is0, x4is1), ("OOS", x4o0, x4o1)] {
            let (su, sh) = (sx::daily_stats(&un, a, b), sx::daily_stats(&he, a, b));
            println!("      {pn:<3} unhedged: net ${:>+6.2}/session σ ${:>5.0} Sharpe {:>5.2} worst ${:>6.0} | hedged: net ${:>+6.2} σ ${:>5.0} Sharpe {:>5.2} t {:>5.2} worst ${:>6.0} ({})", f(&su, "mean_usd"), f(&su, "sd_usd"), f(&su, "sharpe"), f(&su, "worst_usd"), f(&sh, "mean_usd"), f(&sh, "sd_usd"), f(&sh, "sharpe"), f(&sh, "t"), f(&sh, "worst_usd"), sh["worst_date"].as_str().unwrap_or(""));
            x4.push(json!({"hedge": name, "period": pn, "unhedged": su, "hedged": sh}));
        }
        let (hi, ho) = (sx::daily_stats(&he, x4is0, x4is1), sx::daily_stats(&he, x4o0, x4o1));
        let pass = f(&hi, "mean_usd") > 0.0 && f(&hi, "t") >= 3.0 && f(&ho, "mean_usd") > 0.0 && f(&ho, "t") >= 3.0;
        pass_any |= pass;
        println!("      gate (hedged net > 0 and t ≥ 3 in both): {}", if pass { "PASS" } else { "fail" });
    }
    println!("\nX4b — EUR/USD vs USD/CHF ('inversely correlated pair'): long both = long 6E + short 6S at equal notional = synthetic EUR/CHF; net of 2-leg costs:");
    let r6e: BTreeMap<NaiveDate, f64> = b6e.iter().map(|(dt, b)| (*dt, b.c / b.o - 1.0)).collect();
    let rusdchf: BTreeMap<NaiveDate, f64> = b6s.iter().map(|(dt, b)| (*dt, b.o / b.c - 1.0)).collect();
    let cyf = sx::corr_by_year(&r6e, &rusdchf, 2010, 2026);
    println!("   EUR/USD vs USD/CHF daily correlation by year: {}", cyf.iter().map(|(y, c)| format!("{y} {c:+.2}")).collect::<Vec<_>>().join(" "));
    for (dir, dn) in [(1.0, "long EUR/CHF (long EUR/USD + long USD/CHF; carry side)"), (-1.0, "short EUR/CHF (short both)")] {
        let (syn, e_alone) = sx::eurchf(&b6e, &b6s, dir, 17.3);
        for (pn, a, b) in [("IS", x4is0, x4is1), ("OOS", x4o0, x4o1)] {
            let (ss, se) = (sx::daily_stats(&syn, a, b), sx::daily_stats(&e_alone, a, b));
            println!("   {dn:<56} {pn:<3}: net ${:>+7.2}/session t {:>5.2} σ ${:>5.0} (6E alone σ ${:>5.0}) worst ${:>8.0} ({})", f(&ss, "mean_usd"), f(&ss, "t"), f(&ss, "sd_usd"), f(&se, "sd_usd"), f(&ss, "worst_usd"), ss["worst_date"].as_str().unwrap_or(""));
            x4.push(json!({"pair": dn, "period": pn, "synthetic": ss, "eur_alone": se}));
        }
        let (si, so) = (sx::daily_stats(&syn, x4is0, x4is1), sx::daily_stats(&syn, x4o0, x4o1));
        let pass = f(&si, "mean_usd") > 0.0 && f(&si, "t") >= 3.0 && f(&so, "mean_usd") > 0.0 && f(&so, "t") >= 3.0;
        pass_any |= pass;
        println!("   gate: {}", if pass { "PASS" } else { "fail" });
    }
    println!("\nany variant passes the gate: {}", if pass_any { "YES" } else { "NO" });
    std::fs::write(out, serde_json::to_string(&json!({"mean_k": mean_k, "nq_es_corr_by_year": cy, "x1_x3": rows, "x4": x4, "any_pass": pass_any}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn prop_synthetic(horizon: usize) -> Result<()> {
    let r = q22_research::prop::LUCID_FLEX_50K;
    let sigmas = [100.0, 150.0, 200.0, 300.0, 400.0, 600.0, 800.0];
    println!("EV per LucidFlex 50K evaluation ($), Gaussian daily P&L, {horizon}-session life, 4,000 accounts each");
    print!("{:>8}", "SR \\ σ$");
    for s in sigmas { print!(" {:>9}", s); }
    println!();
    for sr in [-0.5, -0.25, 0.0, 0.5, 1.0, 1.5, 2.0, 3.0] {
        print!("{:>8.2}", sr);
        for s in sigmas {
            let (ev, pass, _) = q22_research::prop::synthetic_ev(sr, s, horizon, 4000, 7, &r);
            print!(" {:>+5.0}/{:>2.0}%", ev, 100.0 * pass);
        }
        println!();
    }
    Ok(())
}

fn prop_cli(data: &std::path::Path, nq: &std::path::Path, es: &std::path::Path, out: &std::path::Path, horizon: usize) -> Result<()> {
    use q22_research::prop as pr;
    use std::collections::BTreeMap;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let (is0, is1, oos0, oos1) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9));
    let p = load_pair(nq, es, "contract")?; // Panama-adjusted: point differences are exact
    let nights_nq = pr::overnight_usd(&p, q22_research::pair::NQ, pr::MNQ);
    let nights_es = pr::overnight_usd(&p, q22_research::pair::ES, pr::MES);
    let vix = pr::load_daily(&data.join("VIX.csv"))?;
    let vix3m = pr::load_daily(&data.join("VIX3M.csv"))?;
    let mut iv: Vec<f64> = vix.range(is0..=is1).map(|x| *x.1).collect();
    iv.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let vbar = iv[iv.len() / 2];
    println!("IS median VIX (V̄) = {vbar:.2}");
    let (vx, v3) = (&vix, &vix3m);
    let variants: Vec<(&str, pr::Weight)> = vec![
        ("L1 overnight, always", Box::new(|_, _| 1.0)),
        ("L2 VIX-managed size", Box::new(move |dt, _| pr::prior(vx, dt).map_or(1.0, |v| (vbar / v).powi(2).min(2.0)))),
        ("L3 VIX < VIX3M only", Box::new(move |dt, _| match (pr::prior(vx, dt), pr::prior(v3, dt)) { (Some(a), Some(b)) => (a < b) as u8 as f64, _ => 0.0 })),
        ("L4 after a down RTH only", Box::new(|_, x| (x.prev_rth < 0.0) as u8 as f64)),
    ];
    let f = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    println!("{:<26} | {:>7} {:>6} {:>9} | {:>7} {:>6} {:>9} {:>9} | ES OOS SR", "variant (1 micro)", "IS SR", "IS t", "IS $/yr", "OOS SR", "OOS t", "OOS $/yr", "OOS DD$");
    let mut rows = vec![];
    for (name, w) in &variants {
        let (a, b) = (pr::leg_series(&nights_nq, w), pr::leg_series(&nights_es, w));
        let (i, o, oe) = (pr::sharpe(&a, is0, is1), pr::sharpe(&a, oos0, oos1), pr::sharpe(&b, oos0, oos1));
        println!("{:<26} | {:>7.2} {:>6.2} {:>9.0} | {:>7.2} {:>6.2} {:>9.0} {:>9.0} | {:>6.2}", name, f(&i, "sharpe"), f(&i, "t"), f(&i, "usd_per_year"), f(&o, "sharpe"), f(&o, "t"), f(&o, "usd_per_year"), f(&o, "maxdd_usd"), f(&oe, "sharpe"));
        rows.push(json!({"variant": name, "nq_is": i, "nq_oos": o, "es_is": pr::sharpe(&b, is0, is1), "es_oos": oe}));
    }
    let srs = |k: usize, w: &str| f(&rows[k][w], "sharpe");
    let pass: Vec<bool> = (0..rows.len()).map(|k| srs(k, "nq_oos") >= 0.5 && f(&rows[k]["nq_oos"], "t") >= 2.0 && (k == 0 || (srs(k, "nq_is") > srs(0, "nq_is") && srs(k, "nq_oos") > srs(0, "nq_oos")))).collect();
    for (k, (name, _)) in variants.iter().enumerate() {
        println!("{name}: {}", if pass[k] { "PASS" } else { "FAIL" });
    }
    // overnight variant for the book: the passing variant with the highest IS Sharpe (L1 if none)
    let pick = (0..rows.len()).filter(|&k| pass[k]).max_by(|&a, &b| srs(a, "nq_is").partial_cmp(&srs(b, "nq_is")).unwrap()).unwrap_or(0);
    println!("overnight leg used in the book: {}", variants[pick].0);
    let p3 = pr::load_p3(&[std::path::Path::new("reports/is_p3_contract.json"), std::path::Path::new("reports/oos_P3_contract.json")]);
    let p3s: BTreeMap<NaiveDate, f64> = p3.clone();
    println!("P3 alone: IS {} | OOS {}", pr::sharpe(&p3s, is0, is1)["sharpe"], pr::sharpe(&p3s, oos0, oos1)["sharpe"]);
    let r = pr::LUCID_FLEX_50K;
    let every = 5usize;
    let w = &variants[pick].1;
    let mut grid = vec![];
    for k3 in [0.0, 1.0] {
        for nn in 0..=4usize {
            for ne in 0..=4usize {
                if k3 == 0.0 && nn == 0 && ne == 0 {
                    continue;
                }
                let days = pr::book(&nights_nq, &nights_es, &p3, w, nn, ne, k3);
                let e = pr::ev(&days, is0, is1, d(2019, 1, 1), every, horizon, &r);
                grid.push((k3, nn, ne, e));
            }
        }
    }
    grid.sort_by(|a, b| f(&b.3, "ev_per_eval").partial_cmp(&f(&a.3, "ev_per_eval")).unwrap());
    println!("\nIS grid (LucidFlex 50K, start every {every} sessions, {horizon}-session horizon), top 8:");
    println!("{:>3} {:>4} {:>4} | {:>8} {:>6} {:>7} {:>9} {:>8}", "P3", "MNQ", "MES", "EV $", "pass", "payout", "paid $", "days→pass");
    for g in grid.iter().take(8) {
        println!("{:>3} {:>4} {:>4} | {:>8.0} {:>5.0}% {:>6.0}% {:>9.0} {:>8}", g.0, g.1, g.2, f(&g.3, "ev_per_eval"), 100.0 * f(&g.3, "pass_rate"), 100.0 * f(&g.3, "any_payout"), f(&g.3, "mean_paid_usd"), g.3["median_days_to_pass"]);
    }
    let best = grid[0].clone();
    let days = pr::book(&nights_nq, &nights_es, &p3, w, best.1, best.2, best.0);
    let end = d(2026, 7, 10);
    let oos = pr::ev(&days, oos0, end, end, every, horizon, &r);
    let h1 = pr::ev(&days, oos0, d(2023, 1, 1), end, every, horizon, &r);
    let h2 = pr::ev(&days, d(2023, 1, 1), end, end, every, horizon, &r);
    let line = |n: &str, e: &serde_json::Value| println!("{:<16} attempts {:>4}  EV/eval {:>+7.0} $ (sd {:>5.0})  pass {:>3.0}%  ≥1 payout {:>3.0}%  paid {:>6.0} $  ends {}", n, e["attempts"], f(e, "ev_per_eval"), f(e, "ev_sd"), 100.0 * f(e, "pass_rate"), 100.0 * f(e, "any_payout"), f(e, "mean_paid_usd"), e["ends"]);
    println!("\nchosen on IS: P3 {} · MNQ {} · MES {}", best.0, best.1, best.2);
    line("IS", &best.3);
    line("OOS 2019–2026", &oos);
    line("OOS 2019–2022", &h1);
    line("OOS 2023–2026", &h2);
    let goal = f(&h1, "ev_per_eval") > 0.0 && f(&h2, "ev_per_eval") > 0.0;
    println!("goal (EV > 0 in both OOS halves): {}", if goal { "MET" } else { "NOT MET" });
    // the same, for every grid point, OOS (diagnostic: is the IS choice near the OOS optimum?)
    let mut oos_grid = vec![];
    for g in &grid {
        let dd = pr::book(&nights_nq, &nights_es, &p3, w, g.1, g.2, g.0);
        let e = pr::ev(&dd, oos0, end, end, every, horizon, &r);
        oos_grid.push(json!({"p3": g.0, "mnq": g.1, "mes": g.2, "is_ev": g.3["ev_per_eval"], "oos_ev": e["ev_per_eval"], "oos_pass": e["pass_rate"], "oos_any_payout": e["any_payout"]}));
    }
    let gv: Vec<f64> = oos_grid.iter().map(|x| f(x, "oos_ev")).collect();
    println!("OOS EV over all {} grid points: min {:.0}  median {:.0}  max {:.0}", gv.len(), gv.iter().cloned().fold(f64::INFINITY, f64::min), { let mut s = gv.clone(); s.sort_by(|a, b| a.partial_cmp(b).unwrap()); s[s.len() / 2] }, gv.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
    std::fs::write(out, serde_json::to_string(&json!({"vbar": vbar, "variants": rows, "pass": pass, "pick": variants[pick].0, "chosen": {"p3": best.0, "mnq": best.1, "mes": best.2}, "is": best.3, "oos": oos, "oos_h1": h1, "oos_h2": h2, "goal_met": goal, "grid": oos_grid}))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn trend_cli(data: &std::path::Path, nq: &std::path::Path, out: &std::path::Path) -> Result<()> {
    let res = q22_research::trend::run(data, Some(nq))?;
    q22_research::trend::print(&res);
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(out, serde_json::to_string(&res)?)?;
    println!("written {}", out.display());
    Ok(())
}

struct PrintReporter;
impl q22_research::factory::Reporter for PrintReporter {
    fn phase(&self, _agent: &str, _progress: f64) {}
    fn log(&self, agent: &str, en: String, _fr: String) {
        println!("[{agent:>12}] {en}");
    }
}

fn confirm_cli(nq: &std::path::Path, es: &std::path::Path, ids: &str, t_pass: f64, out: &std::path::Path) -> Result<()> {
    let ids: Vec<usize> = ids.split(',').map(|x| x.trim().parse()).collect::<Result<_, _>>()?;
    let mut all = serde_json::Map::new();
    let mut verdict: std::collections::BTreeMap<usize, bool> = ids.iter().map(|i| (*i, true)).collect();
    for cost in ["bps", "contract"] {
        let p = load_pair(nq, es, cost)?;
        let res = q22_research::factory::confirm(&p, &ids);
        println!("── costs: {cost} ──");
        for r in &res {
            let f = |k: &str| format!("n {:>4}  {:>+7.3} R  t {:>5.2}  win {:>4.1}%  maxDD {:>5.1}R  total {:>+7.1}R", r[k]["n"], r[k]["mean_r"].as_f64().unwrap_or(0.0), r[k]["t"].as_f64().unwrap_or(0.0), 100.0 * r[k]["win"].as_f64().unwrap_or(0.0), r[k]["maxdd_r"].as_f64().unwrap_or(0.0), r[k]["total_r"].as_f64().unwrap_or(0.0));
            println!("[{}] {}\n   IS      {}\n   OOS NQ  {}\n   OOS ES  {}", r["id"], r["name"].as_str().unwrap_or(""), f("is"), f("oos"), f("oos_es"));
            let years: Vec<String> = r["oos_years"].as_array().map(|a| a.iter().map(|y| format!("{} {:+.1}R", y["year"], y["r"].as_f64().unwrap_or(0.0))).collect()).unwrap_or_default();
            println!("   OOS by year: {}", years.join(" · "));
            let id = r["id"].as_u64().unwrap_or(0) as usize;
            let ok = r["oos"]["mean_r"].as_f64().unwrap_or(0.0) > 0.0 && r["oos_es"]["mean_r"].as_f64().unwrap_or(0.0) > 0.0 && (cost != "bps" || r["oos"]["t"].as_f64().unwrap_or(0.0) >= t_pass);
            if let Some(v) = verdict.get_mut(&id) {
                *v &= ok;
            }
        }
        all.insert(cost.into(), json!(res));
    }
    for (id, ok) in &verdict {
        println!("spec {id}: {}", if *ok { "PASS (Addendum G)" } else { "FAIL (Addendum G)" });
    }
    all.insert("verdict".into(), json!(verdict));
    std::fs::write(out, serde_json::to_string_pretty(&serde_json::Value::Object(all))?)?;
    println!("written {}", out.display());
    Ok(())
}

fn factory_cli(nq: &std::path::Path, es: &std::path::Path, cost: &str, seed: u64, out: &std::path::Path) -> Result<()> {
    let p = load_pair(nq, es, cost)?;
    let cal = q22_research::factory::calendar_check(&p);
    println!("calendar: {} FOMC days, {} NFP days; 08:30 spike on {:.0}% of NFP days vs {:.0}% of other Fridays; NFP days without spike: {}", cal["fomc_days"], cal["nfp_days"], 100.0 * cal["nfp_spike_share"].as_f64().unwrap_or(0.0), 100.0 * cal["other_friday_spike_share"].as_f64().unwrap_or(0.0), cal["nfp_without_spike"]);
    let mut res = q22_research::factory::run(&p, cost, seed, &PrintReporter);
    res["calendar_check"] = cal;
    let run_id = chrono::Utc::now().format("%Y%m%d_%H%M%S").to_string();
    res["run_id"] = json!(run_id);
    std::fs::create_dir_all(out)?;
    let path = out.join(format!("factory_{run_id}.json"));
    std::fs::write(&path, serde_json::to_string(&res)?)?;
    println!("written {}", path.display());
    Ok(())
}

/// Addendum D. IS: grid, criteria, selection (≤ 3). OOS: only the selected variants, once.
fn cycle_smt(nq: &std::path::Path, es: &std::path::Path, phase: &str, out: &std::path::Path) -> Result<()> {
    use q22_core::stats::deflated_sharpe;
    use q22_research::cycle_smt::{self as cs, Dir, Key, News, Sess, Stop, Target, VarStats};
    use q22_research::pair::{ES, NQ};
    let t0 = std::time::Instant::now();
    let pc = load_pair(nq, es, "contract")?;
    let pb = load_pair(nq, es, "bps")?;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let sel_path = out.join("cycle_smt_selected.json");
    let (label, days) = match phase {
        "is" => ("IS 2010-06 → 2018-12", pc.usable_days(d(2010, 6, 7), d(2018, 12, 31))),
        "oos" => ("OOS 2019-01 → 2026-07", pc.usable_days(d(2019, 1, 2), d(2026, 7, 9))),
        x => anyhow::bail!("--phase must be is or oos, got {x}"),
    };
    let grid = cs::grid();
    let keys: Vec<Key> = if phase == "is" {
        grid.clone()
    } else {
        let v: serde_json::Value = serde_json::from_str(&anyhow::Context::with_context(std::fs::read_to_string(&sel_path), || format!("{} missing: run --phase is first", sel_path.display()))?)?;
        let ids: Vec<String> = v["selected"].as_array().map(|a| a.iter().filter_map(|x| x["id"].as_str().map(String::from)).collect()).unwrap_or_default();
        if ids.is_empty() {
            println!("IS selected nothing — by the pre-registration there is no OOS run.");
            return Ok(());
        }
        grid.iter().filter(|k| ids.contains(&k.id())).copied().collect()
    };
    println!("{label}: {} sessions, {} variants (loaded in {:.1}s)", days.len(), keys.len(), t0.elapsed().as_secs_f64());
    let rel_c = cs::release_map(&pc, &days);
    let rel_b = cs::release_map(&pb, &days);
    println!("news releases detected (08:30/10:00/14:00 ET, NQ range ≥ 3× prior 30-min mean): {} on {} sessions", rel_c.values().map(|v| v.len()).sum::<usize>(), rel_c.len());
    let s_nq_c = cs::all_signals(&pc, NQ, ES, &days);
    let s_nq_b = cs::all_signals(&pb, NQ, ES, &days);
    let s_es_c = cs::all_signals(&pc, ES, NQ, &days);
    for (k, v) in &s_nq_c {
        println!("  signals {:>3}m {:?} {:<6}: {:>6}", k.0, k.1, if k.2 { "engulf" } else { "raw" }, v.len());
    }
    let c = cs::run_grid(&pc, NQ, &s_nq_c, &rel_c, &keys);
    let b = cs::run_grid(&pb, NQ, &s_nq_b, &rel_b, &keys);
    let e = cs::run_grid(&pc, ES, &s_es_c, &rel_c, &keys);
    println!("grid simulated in {:.1}s", t0.elapsed().as_secs_f64());
    let n_trials = grid.len() + 36; // 1,080 registered variants (Addendum D; D-9 corrects the count) + 36 earlier
    let srs: Vec<f64> = c.iter().filter(|s| s.n >= 30).map(|s| s.sr).collect();
    let msr = srs.iter().sum::<f64>() / srs.len().max(1) as f64;
    let var_sr = srs.iter().map(|x| (x - msr).powi(2)).sum::<f64>() / (srs.len().max(2) - 1) as f64;
    let dsr = |s: &VarStats| if s.n >= 2 { deflated_sharpe(s.sr, s.n, n_trials, var_sr, s.skew, s.kurt) } else { (0.0, 0.0) };
    // plateau: median net R of the 15 stop × target siblings
    let mut cells: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
    for (k, s) in keys.iter().zip(&c) {
        cells.entry(k.cell()).or_default().push(if s.n > 0 { s.mean_r } else { f64::NAN });
    }
    let median = |v: &[f64]| {
        let mut w: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
        w.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if w.is_empty() { f64::NAN } else { w[w.len() / 2] }
    };
    let crit = |i: usize| -> Vec<(&'static str, bool)> {
        let (sc, sb, se) = (&c[i], &b[i], &e[i]);
        vec![
            ("n>=100", sc.n >= 100),
            ("both_costs>0", sc.mean_r > 0.0 && sb.mean_r > 0.0),
            ("t>=3", sc.t >= 3.0),
            ("years>=60%", sc.years_pos >= 0.6),
            ("x2>0", sc.mean_r_x2 > 0.0),
            ("ES>0", se.n >= 30 && se.mean_r > 0.0),
            ("plateau", median(&cells[&keys[i].cell()]) > 0.0),
            ("DSR>=.95", dsr(sc).0 >= 0.95),
        ]
    };
    let row = |i: usize| {
        let (sc, sb, se) = (&c[i], &b[i], &e[i]);
        let fails: Vec<&str> = crit(i).into_iter().filter(|x| !x.1).map(|x| x.0).collect();
        format!(
            "{:<42} {:>5} {:>5.1}/y {:>+7.3} {:>6.2} {:>5.1}% {:>+7.3} {:>+7.3} {:>+7.3} {:>4.0}% {:>5.2} {:>9.0}  {}",
            keys[i].id(),
            sc.n,
            sc.per_year,
            sc.mean_r,
            sc.t,
            sc.win * 100.0,
            sb.mean_r,
            sc.mean_r_x2,
            se.mean_r,
            sc.years_pos * 100.0,
            dsr(sc).0,
            sc.usd,
            if fails.is_empty() { "ELIGIBLE".to_string() } else { format!("fail: {}", fails.join(",")) }
        )
    };
    let head = format!("{:<42} {:>5} {:>7} {:>7} {:>6} {:>6} {:>7} {:>7} {:>7} {:>5} {:>5} {:>9}", "variant (contract costs, MNQ)", "n", "freq", "netR", "t", "win", "bpsR", "x2R", "ES_R", "yrs+", "DSR", "$ total");
    let mut report = serde_json::Map::new();
    if phase == "is" {
        let pos = c.iter().filter(|s| s.n >= 30 && s.mean_r > 0.0).count();
        let with_n = c.iter().filter(|s| s.n >= 30).count();
        println!("\nvariants with n ≥ 30: {with_n}; net positive (contract): {pos} ({:.0}%); t ≥ 2: {}; t ≥ 3: {}", 100.0 * pos as f64 / with_n.max(1) as f64, c.iter().filter(|s| s.n >= 30 && s.t >= 2.0).count(), c.iter().filter(|s| s.n >= 30 && s.t >= 3.0).count());
        println!("cross-grid SD of per-trade Sharpe {:.4}; best-of-{n_trials}-noise benchmark SR {:.4}", var_sr.sqrt(), q22_core::stats::expected_max_sharpe(n_trials, var_sr));
        // confirmation ladder (descriptive)
        println!("\n══ confirmation ladder (IS, NQ, contract costs, STRUCT stop, 2R unless noted) ══");
        let find = |cy: u16, dir: Dir, en: bool, nw: News, ss: Sess, tg: Target| grid.iter().position(|k| k.cycle == cy && k.dir == dir && k.engulf == en && k.news == nw && k.sess == ss && k.stop == Stop::Struct && k.target == tg).unwrap();
        for cy in [360u16, 90, 60] {
            for dir in [Dir::Rev, Dir::Cont] {
                println!("── {cy}m {dir:?} ──");
                for (lbl, en, nw, ss, tg) in [
                    ("divergence only", false, News::Any, Sess::All, Target::R(2.0)),
                    ("+ engulfing", true, News::Any, Sess::All, Target::R(2.0)),
                    ("+ engulfing + NY", true, News::Any, Sess::Ny, Target::R(2.0)),
                    ("+ engulfing + post-news", true, News::Post, Sess::All, Target::R(2.0)),
                    ("+ engulfing + quiet", true, News::Quiet, Sess::All, Target::R(2.0)),
                    ("+ engulfing + NY + LIQ target", true, News::Any, Sess::Ny, Target::Liq),
                    ("+ engulfing + post-news + LIQ", true, News::Post, Sess::All, Target::Liq),
                ] {
                    let i = find(cy, dir, en, nw, ss, tg);
                    println!("   {:<32} n {:>5}  net {:>+7.3}R  t {:>6.2}  win {:>5.1}%  gross {:>+7.3}R  (bps net {:>+7.3}R)", lbl, c[i].n, c[i].mean_r, c[i].t, c[i].win * 100.0, c[i].gross_r, b[i].mean_r);
                }
            }
        }
        // marginal effect of each confirmation, averaged over everything else (n ≥ 30)
        println!("\n══ average net R across the grid, by confirmation (IS, contract, variants with n ≥ 30) ══");
        let avg = |f: &dyn Fn(&Key) -> bool| {
            let v = keys.iter().zip(&c).filter(|(k, s)| s.n >= 30 && f(k)).map(|(_, s)| (s.mean_r, s.gross_r)).collect::<Vec<_>>();
            let n = v.len().max(1) as f64;
            (v.len(), v.iter().map(|z| z.0).sum::<f64>() / n, v.iter().map(|z| z.1).sum::<f64>() / n)
        };
        type Pred = Box<dyn Fn(&Key) -> bool>;
        let groups: Vec<(&str, Pred)> = vec![
            ("cycle 6h", Box::new(|k: &Key| k.cycle == 360)),
            ("cycle 90m", Box::new(|k: &Key| k.cycle == 90)),
            ("cycle 60m", Box::new(|k: &Key| k.cycle == 60)),
            ("REV (fade the divergence)", Box::new(|k: &Key| k.dir == Dir::Rev)),
            ("CONT (follow the leader)", Box::new(|k: &Key| k.dir == Dir::Cont)),
            ("no engulfing", Box::new(|k: &Key| !k.engulf)),
            ("engulfing", Box::new(|k: &Key| k.engulf)),
            ("news: any", Box::new(|k: &Key| k.news == News::Any)),
            ("news: post (1–20 min after)", Box::new(|k: &Key| k.news == News::Post)),
            ("news: quiet so far", Box::new(|k: &Key| k.news == News::Quiet)),
            ("session: all", Box::new(|k: &Key| k.sess == Sess::All)),
            ("session: NY 07:00–15:30", Box::new(|k: &Key| k.sess == Sess::Ny)),
            ("stop STRUCT", Box::new(|k: &Key| k.stop == Stop::Struct)),
            ("stop CANDLE", Box::new(|k: &Key| k.stop == Stop::Candle)),
            ("stop ATR", Box::new(|k: &Key| k.stop == Stop::Atr)),
            ("target 1R", Box::new(|k: &Key| k.target == Target::R(1.0))),
            ("target 1.5R", Box::new(|k: &Key| k.target == Target::R(1.5))),
            ("target 2R", Box::new(|k: &Key| k.target == Target::R(2.0))),
            ("target 3R", Box::new(|k: &Key| k.target == Target::R(3.0))),
            ("target LIQ (untaken level)", Box::new(|k: &Key| k.target == Target::Liq)),
        ];
        for (lbl, f) in &groups {
            let (n, m, g) = avg(f.as_ref());
            println!("   {lbl:<30} {n:>5} variants   mean net R {m:>+7.3}   gross R {g:>+7.3}");
        }
        // D-9 (exploratory): first divergence in the 20 minutes after a detected release
        println!("\n══ D-9 post-news: first NQ/ES divergence at previous-cycle levels within 20 min after a release (IS) ══");
        println!("   drift signed for a FADE (+ = reversal works, − = the break continues), daily-ATR units");
        let mut pn = vec![];
        for (x, y, lbl) in [(NQ, ES, "NQ"), (ES, NQ, "ES")] {
            for spec in q22_research::cycles::SPECS {
                let r = cs::post_news_drift(&pc, x, y, &days, &rel_c, spec);
                println!("   {lbl} {:>3}m  n {:>4}   +15m {:>+7.4} ({:>5.2})   +30m {:>+7.4} ({:>5.2})   +60m {:>+7.4} ({:>5.2})   15:55 {:>+7.4} ({:>5.2})", r.cycle, r.n, r.mean[0], r.t[0], r.mean[1], r.t[1], r.mean[2], r.t[2], r.mean[3], r.t[3]);
                pn.push(json!({"instrument": lbl, "drift": r}));
            }
        }
        report.insert("d9_post_news".into(), json!(pn));
        let mut order: Vec<usize> = (0..keys.len()).filter(|&i| c[i].n >= 30).collect();
        order.sort_by(|a, b2| c[*b2].t.partial_cmp(&c[*a].t).unwrap());
        println!("\n══ top 30 IS variants by t (contract costs) ══\n{head}");
        for &i in order.iter().take(30) {
            println!("{}", row(i));
        }
        let eligible: Vec<usize> = order.iter().copied().filter(|&i| crit(i).iter().all(|x| x.1)).collect();
        println!("\neligible (all 8 criteria): {}", eligible.len());
        let selected: Vec<usize> = eligible.iter().copied().take(3).collect();
        for &i in &selected {
            println!("SELECTED → {}", row(i));
        }
        if selected.is_empty() {
            println!("nothing selected → by the pre-registration: no edge, no OOS run.");
        }
        let sel_json: Vec<serde_json::Value> = selected.iter().map(|&i| json!({"id": keys[i].id(), "key": keys[i], "is_contract": c[i], "is_bps": b[i], "is_es": e[i], "dsr": dsr(&c[i]).0})).collect();
        std::fs::create_dir_all(out)?;
        std::fs::write(&sel_path, serde_json::to_string_pretty(&json!({"selected": sel_json, "eligible": eligible.len(), "n_trials": n_trials, "var_sr": var_sr}))?)?;
        report.insert("variants".into(), json!(keys.iter().enumerate().map(|(i, k)| json!({"id": k.id(), "contract": c[i], "bps": b[i], "es": e[i], "dsr": dsr(&c[i]).0})).collect::<Vec<_>>()));
    } else {
        println!("\n══ OOS, selected variants only (pass: net R > 0 both costs, t ≥ 2.4, ES > 0) ══\n{head}");
        for i in 0..keys.len() {
            let pass = c[i].mean_r > 0.0 && b[i].mean_r > 0.0 && c[i].t >= 2.4 && e[i].mean_r > 0.0;
            println!("{}  → OOS {}", row(i), if pass { "PASS" } else { "FAIL" });
            for (y, (n, r)) in &c[i].years {
                print!("  {y}: {n} tr {r:+.1}R");
            }
            println!();
        }
        report.insert("oos".into(), json!(keys.iter().enumerate().map(|(i, k)| json!({"id": k.id(), "contract": c[i], "bps": b[i], "es": e[i]})).collect::<Vec<_>>()));
    }
    let path = out.join(format!("cycle_smt_{phase}.json"));
    std::fs::write(&path, serde_json::to_string_pretty(&serde_json::Value::Object(report))?)?;
    println!("\nwritten {} ({:.1}s)", path.display(), t0.elapsed().as_secs_f64());
    Ok(())
}

fn cycles(nq: &std::path::Path, es: &std::path::Path, cost: &str, out: &std::path::Path) -> Result<()> {
    use q22_research::cycles::{self as c, Drift};
    let t0 = std::time::Instant::now();
    let p = load_pair(nq, es, cost)?;
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let periods = [("IS 2010-18", p.usable_days(d(2010, 6, 7), d(2018, 12, 31))), ("OOS 2019-26", p.usable_days(d(2019, 1, 2), d(2026, 7, 9)))];
    println!("aligned {} minutes, {} sessions; IS {} / OOS {} usable days; costs: {cost} ({:.1}s)", p.ts.len(), p.days.len(), periods[0].1.len(), periods[1].1.len(), t0.elapsed().as_secs_f64());
    let dr = |x: &Drift| format!("{:>5} {:>+7.4} {:>+7.4} {:>+7.4} {:>6.2} {:>5.1}%", x.n, x.mean[0], x.mean[1], x.mean[2], x.t[2], x.hit * 100.0);
    let mut all = vec![];
    for spec in c::SPECS {
        println!("\n══ {} (confirmation W = {} min) ══", spec.name, spec.w);
        for x in [q22_research::pair::NQ, q22_research::pair::ES] {
            for (name, days) in &periods {
                let r = c::run(&p, x, days, spec, name, 22);
                println!("── {} {} ──", r.instrument, r.period);
                let rc = &r.reach;
                println!(
                    "  C1 reach  transitions {:>6}  took prev high or low {:>5.1}%  (null ATR {:>5.1}%, null range {:>5.1}%)  high {:>5.1}%  low {:>5.1}%  both {:>5.1}% (nulls {:>5.1}% / {:>5.1}%)",
                    rc.transitions,
                    rc.any * 100.0,
                    rc.null_any * 100.0,
                    rc.null_range_any * 100.0,
                    rc.high * 100.0,
                    rc.low * 100.0,
                    rc.both * 100.0,
                    rc.null_both * 100.0,
                    rc.null_range_both * 100.0
                );
                println!("  takes {:>6}  held at +W {:>5.1}%", r.takes, r.held_share * 100.0);
                println!("  {:<22} {:>5} {:>7} {:>7} {:>7} {:>6} {:>6}", "signed drift (ATR)", "n", "+W", "+2W", "end", "t_end", "hit");
                println!("  {:<22} {}", "hold → continuation", dr(&r.hold));
                println!("  {:<22} {}", "  placebo levels", dr(&r.placebo_hold));
                println!("  {:<22} {}", "raid → reversal", dr(&r.raid));
                println!("  {:<22} {}", "  placebo levels", dr(&r.placebo_raid));
                for (lbl, s, g) in [("raid-reversal trades", &r.raid_trades, r.raid_trades_gross_r), ("hold-continuation", &r.hold_trades, r.hold_trades_gross_r)] {
                    println!("  {:<22} n {:>5}  net {:>+7.3}R  t {:>5.2}  win {:>5.1}%  gross {:>+7.3}R  $/trade {:>7.2}  total ${:>9.0}", lbl, s.n, s.mean_r, s.t, s.win_rate * 100.0, g, s.usd_per_trade, s.usd_total);
                }
                all.push(r);
            }
        }
    }
    use q22_research::pair::{ES, NAMES, NQ};
    // D-8 (exploratory): per-slot breakdown with a replication rule
    println!("\n══ D-8 per cycle slot: drift to cycle end (ATR), t — a slot counts only if IS and OOS both reach |t| ≥ 2, same sign ══");
    let mut slots = vec![];
    for spec in c::SPECS {
        for x in [NQ, ES] {
            let rows: Vec<_> = periods.iter().map(|(_, days)| c::by_slot(&p, x, days, spec)).collect();
            println!("── {} {} ──  {:<14} {:>6} {:>6} | {:>16} {:>16} | {:>16} {:>16}", NAMES[x], spec.name, "slot", "takes", "held", "hold→cont IS", "OOS", "raid→rev IS", "OOS");
            for (a, b) in rows[0].iter().zip(&rows[1]) {
                let rep = |u: &Drift, v: &Drift| if u.t[2].abs() >= 2.0 && v.t[2].abs() >= 2.0 && u.t[2].signum() == v.t[2].signum() { " ◀ replicates" } else { "" };
                println!(
                    "    {:<28} {:>6} {:>5.1}% | {:>+8.4} ({:>5.2}) {:>+8.4} ({:>5.2}) | {:>+8.4} ({:>5.2}) {:>+8.4} ({:>5.2}){}{}",
                    a.slot,
                    a.takes + b.takes,
                    (a.held_share + b.held_share) * 50.0,
                    a.hold.mean[2],
                    a.hold.t[2],
                    b.hold.mean[2],
                    b.hold.t[2],
                    a.raid.mean[2],
                    a.raid.t[2],
                    b.raid.mean[2],
                    b.raid.t[2],
                    rep(&a.hold, &b.hold),
                    rep(&a.raid, &b.raid)
                );
            }
            slots.push(json!({"instrument": NAMES[x], "spec": spec.name, "is": rows[0], "oos": rows[1]}));
        }
    }
    // D-8: the SMT refinement — does the other index confirm the take?
    println!("\n══ D-8 SMT split: drift to cycle end (ATR units, t) ══");
    println!("  {:<6} {:<16} {:<12} {:>24} {:>24} {:>24} {:>24}", "", "cycle", "period", "hold, peer confirms", "hold, peer doesn't", "raid + SMT (peer no)", "raid, peer took too");
    let mut smt = vec![];
    for spec in c::SPECS {
        for (x, y) in [(NQ, ES), (ES, NQ)] {
            for (name, days) in &periods {
                let s = c::smt_split(&p, x, y, days, spec);
                let f = |d: &Drift| format!("{:>5} {:>+8.4} ({:>5.2})", d.n, d.mean[2], d.t[2]);
                println!("  {:<6} {:<16} {:<12} {:>24} {:>24} {:>24} {:>24}", NAMES[x], spec.name, name, f(&s.hold_confirmed), f(&s.hold_unconfirmed), f(&s.raid_smt), f(&s.raid_peer_took));
                if spec.len == 360 {
                    let six = ["Asia", "London", "NY AM", "NY PM"];
                    let by: Vec<String> = s.hold_unconfirmed_by_cycle.iter().map(|(k, d)| format!("{}→{} {}", six[k - 1], six[*k], f(d).trim_start())).collect();
                    println!("         └ hold, peer doesn't, by transition: {}", by.join("  |  "));
                }
                smt.push(json!({"instrument": NAMES[x], "spec": spec.name, "period": name, "split": s}));
            }
        }
    }
    // D-8: when do the RTH high and low print, against the arcsine law
    println!("\n══ D-8 when does the RTH high / low print? (share of sessions; arcsine law for a random walk) ══");
    let mut timing = vec![];
    for x in [NQ, ES] {
        for (name, days) in &periods {
            let (n, rows) = c::extreme_timing(&p, x, days, 30);
            println!("── {} {} ({} full sessions) ──   {:>7} {:>7} {:>9} {:>9}", NAMES[x], name, n, "high", "low", "RW clock", "RW vol-t");
            for r in &rows {
                println!("    {:<14} {:>6.1}% {:>6.1}% {:>8.1}% {:>8.1}%", r.bucket, r.high * 100.0, r.low * 100.0, r.arcsine_clock * 100.0, r.arcsine_vol * 100.0);
            }
            timing.push(json!({"instrument": NAMES[x], "period": name, "sessions": n, "rows": rows}));
        }
    }
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&json!({"cost": cost, "reports": all, "d8_slots": slots, "d8_smt": smt, "d8_timing": timing}))?)?;
    println!("\nwritten {} ({:.1}s)", out.display(), t0.elapsed().as_secs_f64());
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn study(nq: &std::path::Path, es: &std::path::Path, from: NaiveDate, to: NaiveDate, force_oos: bool, only: Option<String>, cost: &str, out: &std::path::Path) -> Result<()> {
    use q22_research::studies::{self as s, BVariant, Leg};
    let is_end = NaiveDate::from_ymd_opt(2018, 12, 31).unwrap();
    if to > is_end && !force_oos {
        anyhow::bail!("{to} is in the out-of-sample period (after {is_end}). The OOS data is reserved for the frozen portfolio; pass --force-oos and log the run in research/PREREGISTRATION.md §7 if you really mean it.");
    }
    let t0 = std::time::Instant::now();
    let ratio = |x: &std::path::Path| -> PathBuf {
        // `--cost bps` on the default Panama files → use the ratio-adjusted siblings
        let s = x.to_string_lossy();
        if s.ends_with("_c1_1m.csv") { PathBuf::from(s.replace("_c1_1m.csv", "_c1_1m_ratio.csv")) } else { x.to_path_buf() }
    };
    let mut p = match cost {
        "contract" => q22_research::pair::Pair::load(nq, es)?,
        "bps" => {
            let mut p = q22_research::pair::Pair::load(&ratio(nq), &ratio(es))?;
            p.cost = q22_research::sim::CostModel::Bps(q22_research::sim::BPS_TODAY);
            p
        }
        x => anyhow::bail!("--cost must be contract or bps, got {x}"),
    };
    let _ = &mut p;
    let days = p.usable_days(from, to);
    println!("aligned {} minutes, {} sessions; {} usable in {from} → {to} ({:.1}s)", p.ts.len(), p.days.len(), days.len(), t0.elapsed().as_secs_f64());
    println!("{}", if cost == "bps" { "costs: today-calibrated basis points per side (MNQ 0.25 bp, MES 0.615 bp), ratio-adjusted prices".to_string() } else { s::cost_note() });
    type Build<'a> = Box<dyn Fn() -> s::StudyTrades + 'a>;
    let reg: Vec<(&str, Build)> = vec![
        ("A1-X", Box::new(|| s::a1_prev_session(&p, &days, Leg::X))),
        ("A1-Y", Box::new(|| s::a1_prev_session(&p, &days, Leg::Y))),
        ("A1n", Box::new(|| s::a1n_confirmed_failure(&p, &days))),
        ("A2-X", Box::new(|| s::a2_overnight(&p, &days, Leg::X))),
        ("A2-Y", Box::new(|| s::a2_overnight(&p, &days, Leg::Y))),
        ("A3-X", Box::new(|| s::a3_opening_range(&p, &days, Leg::X))),
        ("A3-Y", Box::new(|| s::a3_opening_range(&p, &days, Leg::Y))),
        ("A4-X", Box::new(|| s::a4_micro(&p, &days, Leg::X))),
        ("A4-Y", Box::new(|| s::a4_micro(&p, &days, Leg::Y))),
        ("B1-short-leader", Box::new(|| s::b_spread(&p, &days, BVariant::ReversionShortLeader))),
        ("B1-long-laggard", Box::new(|| s::b_spread(&p, &days, BVariant::ReversionLongLaggard))),
        ("B2-long-leader", Box::new(|| s::b_spread(&p, &days, BVariant::MomentumLongLeader))),
        ("B2-short-laggard", Box::new(|| s::b_spread(&p, &days, BVariant::MomentumShortLaggard))),
        ("C1", Box::new(|| s::c1_lead_lag(&p, &days))),
        ("D2", Box::new(|| s::d2_fade_divergent(&p, &days))),
        ("E1", Box::new(|| s::e1_gap_divergence(&p, &days))),
    ];
    let wanted: Option<Vec<String>> = only.map(|o| o.split(',').map(|x| x.trim().to_string()).collect());
    let mut results = vec![];
    let mut drift = vec![];
    for (id, build) in &reg {
        if wanted.as_ref().is_some_and(|w| !w.iter().any(|x| x == id)) {
            continue;
        }
        let st = build();
        drift.push((id.to_string(), q22_research::forward_drift(&p, &st.trades), (!st.null_trades.is_empty()).then(|| q22_research::forward_drift(&p, &st.null_trades))));
        results.push(q22_research::evaluate(&p, &st, &days));
    }
    q22_research::print_table(&results);
    println!("\nforward drift in the trade direction, daily-ATR units (t-stat) — +30m / +60m / +120m / 15:55 — events vs null");
    for (id, (n, m, t), null) in &drift {
        let f = |m: &[f64; 4], t: &[f64; 4]| (0..4).map(|k| format!("{:+.3}({:+.1})", m[k], t[k])).collect::<Vec<_>>().join(" ");
        println!("{id:<18} n={n:<5} {}{}", f(m, t), null.as_ref().map(|(nn, nm, nt)| format!("   | null n={nn:<5} {}", f(nm, nt))).unwrap_or_default());
    }
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(out, serde_json::to_vec_pretty(&json!({"from": from, "to": to, "sessions": days.len(), "results": results}))?)?;
    println!("written {} ({:.1}s)", out.display(), t0.elapsed().as_secs_f64());
    Ok(())
}

fn databento(input: &std::path::Path, root: &str, out: &std::path::Path, adjust: &str) -> Result<()> {
    use q22_core::databento::{build_continuous, read_contracts, write_continuous, Adjust};
    let mode = match adjust {
        "panama" => Adjust::Panama,
        "ratio" => Adjust::Ratio,
        x => anyhow::bail!("--adjust must be panama or ratio, got {x}"),
    };
    use std::io::Write;
    let t0 = std::time::Instant::now();
    let f = std::fs::File::open(input).map_err(|e| anyhow::anyhow!("opening {}: {e}", input.display()))?;
    let (contracts, st) = read_contracts(std::io::BufReader::with_capacity(1 << 20, f), root)?;
    println!(
        "{}: {} rows, {} spread rows dropped, {} other-root rows, {} {root} contracts ({:.1}s)",
        input.display(), st.rows, st.spread_rows, st.other_root_rows, st.contracts, t0.elapsed().as_secs_f64()
    );
    let (bars, rolls, sessions) = build_continuous(&contracts, mode)?;
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut w = std::io::BufWriter::new(std::fs::File::create(out)?);
    write_continuous(&mut w, &bars, mode)?;
    let log = out.with_extension("rolls.csv");
    let mut lw = std::io::BufWriter::new(std::fs::File::create(&log)?);
    writeln!(lw, "first_session,from,to,gap_points,measured_at_utc")?;
    for r in &rolls {
        writeln!(lw, "{},{},{},{},{}", r.day, r.from, r.to, r.gap, r.at.to_rfc3339())?;
    }
    let cum: f64 = rolls.iter().map(|r| r.gap).sum();
    println!(
        "continuous {root}: {} bars, {sessions} sessions, {} rolls (cumulative back-adjustment {cum:+.2} pts), {} → {}",
        bars.len(), rolls.len(), bars.first().map(|b| b.bar.ts.to_rfc3339()).unwrap_or_default(), bars.last().map(|b| b.bar.ts.to_rfc3339()).unwrap_or_default()
    );
    println!("written {} and {} ({:.1}s)", out.display(), log.display(), t0.elapsed().as_secs_f64());
    Ok(())
}

fn token() -> String {
    if let Ok(t) = std::env::var("Q22_DASH_TOKEN") {
        if t.len() >= 12 {
            return t;
        }
    }
    let mut rng = rand::thread_rng();
    (0..24).map(|_| {
        const A: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        A[rng.gen_range(0..A.len())] as char
    }).collect()
}

fn checklist(cfg: &appcfg::AppConfig) -> Result<()> {
    let rules = cfg.engine.account.resolve_rules()?;
    println!("rules: {} — {}", rules.name, rules.firm);
    println!("  automation: {:?} | mode: {:?} | broker: {:?} | feed: {:?}", rules.automation, cfg.engine.mode, cfg.runtime.broker, cfg.runtime.feed);
    println!("  max loss ${:.0} ({:?}) | target {:?} | DLL {:?} | consistency {:?} {:?}", rules.max_loss, rules.drawdown_mode, rules.profit_target, rules.daily_loss_limit, rules.consistency_share, rules.consistency_mode);
    let opt = |o: Option<String>| o.unwrap_or_else(|| "—".into());
    println!(
        "  flat by {} CT | overnight {} | stop required within {} | max risk/trade {}",
        opt(rules.flat_by_ct.clone()), rules.overnight_allowed, opt(rules.stop_required_within_s.map(|s| format!("{s}s"))), opt(rules.max_risk_per_trade_pct.map(|p| format!("{:.1}%", p * 100.0)))
    );
    for n in &rules.notes {
        println!("  • {n}");
    }
    let live = cfg.runtime.broker != appcfg::BrokerKind::Paper;
    if live && cfg.engine.mode == q22_engine::config::Mode::Auto && rules.automation != q22_engine::prop::Automation::Full {
        println!("  ✗ this firm does not allow fully automated trading on funded accounts → set mode = \"assist\"");
    }
    if rules.vps_vpn_prohibited {
        println!("  ! run on your own computer: VPS/VPN/remote servers are prohibited by this firm");
    }
    let e = q22_engine::Engine::new(cfg.engine.clone(), false)?;
    for rt in &e.instruments {
        println!("  instrument {} ({} min): strategies {:?}", rt.spec.symbol, rt.tf_minutes, rt.strategies.iter().map(|s| s.id().to_string()).collect::<Vec<_>>());
    }
    println!("  CME futures only: flatten at {} ET; entries {}–{} ET (crypto trades 24/7)", q22_core::session::fmt_hhmm(e.guard.flatten_minute_et()), cfg.engine.guard.entry_start_et, cfg.engine.guard.entry_end_et);
    println!("config OK");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,hyper=warn,reqwest=warn".into())).with_target(false).init();
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Rules { name } => match name {
            Some(n) => {
                let r = PropRules::preset(&n, None).ok_or_else(|| anyhow::anyhow!("unknown preset {n}"))?;
                println!("{}", serde_json::to_string_pretty(&r)?);
            }
            None => {
                for n in PropRules::preset_names() {
                    let r = PropRules::preset(n, None).unwrap();
                    println!("{:<26} {:<44} automation {:?}", n, r.firm, r.automation);
                }
            }
        },
        Cmd::Backtest { config, data, from, to, no_replay, trials, label, out } => {
            let cfg = appcfg::AppConfig::load(&config)?;
            let args = backtest::BacktestArgs { data, from, to, replay: !no_replay, trials, label: label.clone() };
            let rep = tokio::task::spawn_blocking(move || backtest::run(cfg.engine, &args)).await??;
            backtest::print_report(&rep);
            let path = out.unwrap_or_else(|| backtest::default_report_path("reports", &label));
            backtest::save(&rep, &path)?;
        }
        Cmd::Compare { config, data, from, to, no_replay, label, out_dir } => {
            let cfg = appcfg::AppConfig::load(&config)?;
            let args = backtest::BacktestArgs { data, from, to, replay: !no_replay, trials: 1, label };
            tokio::task::spawn_blocking(move || backtest::compare(cfg.engine, &args, &out_dir)).await??;
        }
        Cmd::Passrate { config, data, from, to, every, warmup, max_days, label, out } => {
            let cfg = appcfg::AppConfig::load(&config)?;
            let args = backtest::BacktestArgs { data, from, to, replay: true, trials: 1, label: label.clone() };
            let opts = q22_engine::sim::PassRateOptions { every_days: every, warmup_days: warmup, max_days, label: label.clone() };
            let rep = tokio::task::spawn_blocking(move || backtest::pass_rate(cfg.engine, &args, opts)).await??;
            backtest::print_pass_rate(&rep);
            backtest::save_json(&rep, &out.unwrap_or_else(|| backtest::default_report_path("reports", &label)))?;
        }
        Cmd::FetchData { out } => fetch_data(&out).await?,
        Cmd::BrokerCheck { config } => {
            let cfg = appcfg::AppConfig::load(&config)?;
            runner::broker_check(&cfg).await?;
        }
        Cmd::Databento { input, root, out, adjust } => tokio::task::spawn_blocking(move || databento(&input, &root, &out, &adjust)).await??,
        Cmd::Study { nq, es, from, to, force_oos, only, cost, out } => tokio::task::spawn_blocking(move || study(&nq, &es, from, to, force_oos, only, &cost, &out)).await??,
        Cmd::Cycles { nq, es, cost, out } => tokio::task::spawn_blocking(move || cycles(&nq, &es, &cost, &out)).await??,
        Cmd::Edges { data, nq, es, p3, out } => tokio::task::spawn_blocking(move || edges_cli(&data, &nq, &es, &p3, &out)).await??,
        Cmd::Prop { data, nq, es, out, horizon, synthetic } => tokio::task::spawn_blocking(move || if synthetic { prop_synthetic(horizon) } else { prop_cli(&data, &nq, &es, &out, horizon) }).await??,
        Cmd::FetchFutures { out } => fetch_futures(&out).await?,
        Cmd::PropM { futures, nq, es, out } => tokio::task::spawn_blocking(move || prop_m(&futures, &nq, &es, &out)).await??,
        Cmd::PropN { data, nq, es, out } => tokio::task::spawn_blocking(move || prop_n(&data, &nq, &es, &out)).await??,
        Cmd::PropO { data, nq, es, out, horizon } => tokio::task::spawn_blocking(move || prop_o(&data, &nq, &es, &out, horizon)).await??,
        Cmd::PropScale { data, nq, es, out } => tokio::task::spawn_blocking(move || prop_scale(&data, &nq, &es, &out)).await??,
        Cmd::PropQ { data, nq, es, out } => tokio::task::spawn_blocking(move || prop_q(&data, &nq, &es, &out)).await??,
        Cmd::PropR { data, nq, es, out } => tokio::task::spawn_blocking(move || prop_r(&data, &nq, &es, &out)).await??,
        Cmd::Leadlag { nq, es, out } => tokio::task::spawn_blocking(move || leadlag_cli(&nq, &es, &out)).await??,
        Cmd::Smt { nq, es, out } => tokio::task::spawn_blocking(move || smt_cli(&nq, &es, &out)).await??,
        Cmd::SmtU { nq, es, out } => tokio::task::spawn_blocking(move || smt_u_cli(&nq, &es, &out)).await??,
        Cmd::SmtLayers { nq, es, data, out } => tokio::task::spawn_blocking(move || smt_layers_cli(&nq, &es, &data, &out)).await??,
        Cmd::Spread { nq, es, futures, out } => tokio::task::spawn_blocking(move || spread_cli(&nq, &es, &futures, &out)).await??,
        Cmd::FetchCrypto { out, only, to } => crypto_fetch::fetch(&out, only, to).await?,
        Cmd::CryptoArb { data, out } => tokio::task::spawn_blocking(move || crypto_cli::run(&data, &out)).await??,
        Cmd::BreakEven { nq, es, out } => tokio::task::spawn_blocking(move || crypto_cli::break_even_nq(&load_pair(&nq, &es, "contract")?, &out)).await??,
        Cmd::FetchCarry { out, to } => crypto_fetch::fetch_carry(&out, to).await?,
        Cmd::FetchCryptoDaily { out, last, list } => {
            use q22_research::crypto_trend as ct;
            let file = out.join("binance_daily.csv");
            if !file.exists() {
                crypto_fetch::fetch_daily(&out, last).await?;
            }
            // every coin that was among the 40 most traded at some month end
            let coins = ct::load(&file, last)?;
            let mut set = std::collections::BTreeSet::new();
            for t in (ct::idx(chrono::NaiveDate::from_ymd_opt(2018, 12, 1).unwrap())..=ct::idx(last)).filter(|t| ct::month_end(*t)) {
                set.extend(ct::pick(&coins, t, 40, false));
            }
            let bases: Vec<String> = set.into_iter().map(|i| coins[i].base.clone()).collect();
            println!("{} coins after exclusions; {} were ever in the top 40: {}", coins.len(), bases.len(), bases.join(" "));
            if !list {
                crypto_fetch::fetch_funding(&out, &bases).await?;
            }
        }
        Cmd::CryptoTrend { data, out } => tokio::task::spawn_blocking(move || trend_cli_aa::run(&data, &out)).await??,
        Cmd::FetchPerps { out, wide } => if wide {
            perp_fetch::wide(&out).await?
        } else {
            perp_fetch::run(&out, false).await?;
            perp_fetch::etfs(&out).await?
        },
        Cmd::FetchMarketCaps { out, fill } => if fill { perp_fetch::fill_caps(&out).await? } else { perp_fetch::market_caps(&out).await? },
        Cmd::FetchBybit { out } => bybit_fetch::run(&out).await?,
        Cmd::FetchFlow { out } => perp_fetch::flow(&out).await?,
        Cmd::Clock { data, check, out } => clock_cli::run(&data, check, &out)?,
        Cmd::PayerDays { data, calendars, check, out } => payer_days_cli::run(&data, &calendars, check, &out)?,
        Cmd::Nights { data, minutes, table, calendars, bot, check, out } => nights_cli::run(&data, &minutes, &table, &calendars, &bot, check, &out)?,
        Cmd::InstantToday { account, days, prices, at } => instant_cli::today(&days, &prices, &account, at).await?,
        Cmd::InstantStudy { data, minutes, table, days, out } => instant_cli::study(&data, &minutes, &table, &days, &out)?,
        Cmd::Cheapest { data, minutes, table, check, out } => cheapest_cli::run(&data, &minutes, &table, check, &out)?,
        Cmd::TrendDay { data, minutes, table, calendars, check, out } => trend_day_cli::run(&data, &minutes, &table, &calendars, check, &out)?,
        Cmd::FtmoCosts { table, out } => ftmo_costs::run(&table, &out).await?,
        Cmd::PuzzleAtFtmo { data, costs, out } => payers_cli::at_ftmo(&data, &costs, &out)?,
        Cmd::FetchCfd { symbol, from, to, out } => {
            let month = |s: &str| s.split_once('-').and_then(|(y, m)| Some((y.parse().ok()?, m.parse().ok()?))).ok_or_else(|| anyhow::anyhow!("a month is written 2026-05"));
            clock_fetch::cfd(&out, &symbol, month(&from)?, month(&to)?).await?
        }
        Cmd::FetchPayers { calendars, prices } => payer_fetch::fetch(&calendars, &prices).await?,
        Cmd::FtmoPolicy { busy } => clock_cli::policy(busy)?,
        Cmd::FetchFixings { out, ticks } => if ticks.is_empty() { clock_fetch::fetch(&out).await? } else { clock_fetch::ticks(&out, &ticks).await? },
        Cmd::Divergences { data, minutes, table, check, out } => divergence_cli::run(&data, &minutes, &table, check, &out)?,
        Cmd::FetchDollar { out } => clock_fetch::dollar(&out).await?,
        Cmd::FetchMacro { out } => macro_fetch::fetch(&out).await?,
        Cmd::MacroWhy { data } => macro_cli::why(&data)?,
        Cmd::MacroData { data } => macro_cli::data(&data)?,
        Cmd::Macro { data, out } => macro_cli::book(&data, &out)?,
        Cmd::MacroPolicy => macro_cli::policy()?,
        Cmd::Puzzle { data, minutes, out } => payers_cli::puzzle(&data, &minutes, &out)?,
        Cmd::PuzzleLayers { data, out } => payers_cli::layers(&data, &out)?,
        Cmd::PuzzleToday { data, balance, equity, held } => payers_cli::today(&data, balance, equity, held.as_deref())?,
        Cmd::PayersWhy { data, minutes } => payers_cli::why(&data, &minutes)?,
        Cmd::Payers { data, minutes, out } => payers_cli::book(&data, &minutes, &out)?,
        Cmd::FetchShares { out } => shares_cli::fetch(&out).await?,
        Cmd::SharesToday { market, balance, held } => shares_cli::today(&market, balance, held).await?,
        Cmd::SharesAbove { data, shares, caps, out } => tokio::task::spawn_blocking(move || shares_cli::above(&data, &shares, &caps, &out)).await??,
        Cmd::Shares { data, shares, caps, out } => tokio::task::spawn_blocking(move || shares_cli::run(&data, &shares, &caps, &out)).await??,
        Cmd::Flow { data, caps, out } => tokio::task::spawn_blocking(move || flow_cli::run(&data, &caps, &out)).await??,
        Cmd::EvenBetas { data, caps, out } => tokio::task::spawn_blocking(move || betas_cli::run(&data, &caps, &out)).await??,
        Cmd::CoinPairs { data, caps, out } => tokio::task::spawn_blocking(move || coin_pairs_cli::run(&data, &caps, &out)).await??,
        Cmd::Follow { data, caps, out } => tokio::task::spawn_blocking(move || betas_cli::follow(&data, &caps, &out)).await??,
        Cmd::FetchForward { out, now } => forward_cli::fetch(&out, now).await?,
        Cmd::Forward { data, caps, from, to, frozen, out } => tokio::task::spawn_blocking(move || forward_cli::run(&data, &caps, from, to, &frozen, &out)).await??,
        Cmd::Positions { data, caps, balance, day, out } => tokio::task::spawn_blocking(move || forward_cli::positions(&data, &caps, balance, day, &out)).await??,
        Cmd::FundingArb { data, out } => tokio::task::spawn_blocking(move || funding_arb_cli::run(&data, &out)).await??,
        Cmd::Rankings { data, caps, out } => tokio::task::spawn_blocking(move || rankings_cli::run(&data, &caps, &out)).await??,
        Cmd::FetchZone { out } => zone_cli::fetch(&out).await?,
        Cmd::Zone { data, caps, out } => tokio::task::spawn_blocking(move || zone_cli::run(&data, &caps, &out)).await??,
        Cmd::Patience { data, caps, out } => patience_cli::run(data, caps, out).await?,
        Cmd::Issuance { data, caps, out } => tokio::task::spawn_blocking(move || issuance_cli::run(&data, &caps, &out)).await??,
        Cmd::CarryBook { data, caps, bybit, by_risk, until_median, out } => {
            let name = match (bybit, by_risk, until_median) {
                (false, false, false) => "carry_book_AD",
                (true, false, false) => "carry_bybit_AE",
                (true, true, false) => "carry_risk_AF",
                (false, true, false) => "carry_risk_AF_binance",
                (true, _, true) => "carry_patient_AG",
                (false, _, true) => "carry_patient_AG_binance",
            };
            let out = out.unwrap_or_else(|| PathBuf::from(format!("results/{name}.json")));
            let style = carry_book_cli::Style { by_risk, until_median };
            tokio::task::spawn_blocking(move || if bybit { carry_bybit_cli::run(&data, &caps, style, &out) } else { carry_book_cli::run(&data, &caps, style, &out) }).await??
        }
        Cmd::CryptoPremia { data, out } => tokio::task::spawn_blocking(move || premia_cli::run(&data, &out)).await??,
        Cmd::CryptoContract { data, out } => tokio::task::spawn_blocking(move || contract_cli::run(&data, &out)).await??,
        Cmd::Carry { data, out } => tokio::task::spawn_blocking(move || crypto_cli::carry(&data, &out)).await??,
        Cmd::FetchMarkets { out } => fetch_markets(&out).await?,
        Cmd::Trend { data, nq, out } => tokio::task::spawn_blocking(move || trend_cli(&data, &nq, &out)).await??,
        Cmd::Lab { nq, es, results, bind } => {
            let lab = Arc::new(lab::Lab { token: token(), nq, es, results, state: std::sync::Mutex::new(json!({"status": "idle", "phase": null, "progress": 0.0, "log": [], "error": null, "result": null})) });
            lab::serve(lab, &bind).await?;
        }
        Cmd::Confirm { nq, es, ids, t_pass, out } => tokio::task::spawn_blocking(move || confirm_cli(&nq, &es, &ids, t_pass, &out)).await??,
        Cmd::Factory { nq, es, cost, seed, out } => tokio::task::spawn_blocking(move || factory_cli(&nq, &es, &cost, seed, &out)).await??,
        Cmd::CycleSmt { nq, es, phase, out } => tokio::task::spawn_blocking(move || cycle_smt(&nq, &es, &phase, &out)).await??,
        Cmd::Check { config } => {
            let cfg = appcfg::AppConfig::load(&config)?;
            checklist(&cfg)?;
        }
        Cmd::Serve { reports, bind } => {
            let (tx, _rx) = mpsc::unbounded_channel();
            let shared = Arc::new(runner::Shared { snapshot: RwLock::new(json!({})), meta: RwLock::new(json!({"feed": "none", "broker": "none", "warnings": ["reports-only mode: no engine running"]})), ctrl: tx, token: token(), reports_dir: reports });
            dashboard::serve(shared, &bind).await?;
        }
        Cmd::Run { config } => {
            let cfg = appcfg::AppConfig::load(&config)?;
            checklist(&cfg)?;
            let (tx, rx) = mpsc::unbounded_channel();
            let shared = Arc::new(runner::Shared { snapshot: RwLock::new(json!({})), meta: RwLock::new(json!({})), ctrl: tx, token: token(), reports_dir: cfg.rel(&cfg.dashboard.reports_dir) });
            let bind = cfg.dashboard.bind.clone();
            let sh = shared.clone();
            tokio::spawn(async move {
                if let Err(e) = dashboard::serve(sh, &bind).await {
                    tracing::error!("dashboard: {e:#}");
                }
            });
            let r = runner::Runner::new(cfg, shared, rx).await?;
            r.run().await?;
        }
    }
    Ok(())
}

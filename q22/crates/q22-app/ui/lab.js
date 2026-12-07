// q22 · Strategy Lab — vanilla JS, no build step. Untrusted strings only ever go through textContent.
// Contract: docs/lab_api.md.  `?mock=1` (dev only) reads ./mock_state.json instead of /api — see Mock below.
'use strict';
(() => {
  const LWC = window.LightweightCharts;
  const $ = (id) => document.getElementById(id);
  const QS = new URLSearchParams(location.search);
  const MOCK = QS.get('mock') === '1';
  const TOKEN = QS.get('token') || '';

  // ---------- domain constants (contract order)
  const AGENTS = ['scout', 'builder', 'backtester', 'risk', 'statistician', 'devil', 'judge', 'portfolio'];
  const GATES = ['trades', 'positive', 't3', 'dsr', 'years', 'costs2', 'es', 'plateau', 'drawdown', 'oos'];
  const GATE_OWNER = { trades: 'backtester', positive: 'risk', drawdown: 'risk', t3: 'statistician', dsr: 'statistician', costs2: 'devil', es: 'devil', plateau: 'devil', years: 'devil', oos: 'judge' };
  const agentVar = (id) => (AGENTS.includes(id) ? `var(--a-${id})` : 'var(--text-muted)');

  // ---------- i18n
  const I18N = {
    en: {
      brand_lab: 'Strategy Lab',
      nav_supervision: '← Supervision',
      lang_label: 'Language',
      theme_toggle: 'Toggle light / dark theme',
      status_connecting: 'connecting…', status_idle: 'idle', status_running: 'running', status_done: 'done', status_error: 'error', status_offline: 'offline',
      controls_title: 'Run the lab',
      cost_label: 'Cost model', cost_bps: "Today's costs (bps)", cost_contract: 'Per-contract micro costs',
      seed_label: 'Seed',
      run_btn: 'Run 2,000+ strategies', run_btn_running: 'Running…',
      load_label: 'Load previous run', load_current: '— current run —', load_none: '— no saved runs —',
      controls_idle: 'Deterministic: same seed + same data = same result. Everything runs on this machine.',
      viewing_saved: 'Viewing saved run {name}. Pick “current run” to go back.',
      run_started: 'Run started.',
      run_conflict: 'A run is already going — wait for it to finish.',
      run_failed: 'Could not start the run (HTTP {code}).',
      load_failed: 'Could not load {name} (HTTP {code}).',
      data_missing: 'Market data not found — the lab cannot run yet.',
      error_banner: 'The run failed:',
      net_err: 'Cannot reach the lab server — retrying…',
      team_title: 'Agent team', team_sub: '8 deterministic Rust components — no LLM, no API key',
      io_title: 'strategies in → strategies out',
      progress: 'Progress',
      c_tested: 'Strategies tested', c_killed: 'Killed', c_passed: 'Passed',
      c_killed_sub: 'failed at least one gate', c_passed_sub: 'survived every gate, out-of-sample included',
      c_tested_sub: 'in-sample {from} → {to}',
      verdict_edge: 'Edge found',
      verdict_edge_text_one: '1 strategy out of {total} survived every gate, including the sealed out-of-sample test. Treat it as a candidate to paper-trade, not as a guarantee.',
      verdict_edge_text: '{n} strategies out of {total} survived every gate, including the sealed out-of-sample test. Treat them as candidates to paper-trade, not as a guarantee.',
      verdict_none: 'No edge found',
      verdict_none_text: 'Nothing survived all the gates. This is an honest outcome, not a bug: every gate was applied, and most ideas that shine in-sample are luck. Better to learn it here than with real money.',
      verdict_wait: 'No result yet',
      verdict_wait_text: 'Press “Run” to send 2,000+ strategies through the eight agents, or load a previous run.',
      verdict_running: 'The agents are working…',
      verdict_running_text: 'Each agent kills what it can; the verdict appears when the judge and the portfolio manager are done.',
      meta: 'run {id} · {cost} · seed {seed} · IS {is} · OOS {oos} · DSR benchmark Sharpe {bench}',
      funnel_title: 'Kill funnel', funnel_sub: 'strategies still alive after each gate',
      funnel_all: 'All strategies', funnel_empty: 'The funnel appears once a run has finished.',
      gate_trades: '≥150 trades', gate_positive: 'Profitable after costs', gate_t3: 't ≥ 3', gate_dsr: 'Deflated Sharpe ≥ 0.95',
      gate_years: '≥60% winning years', gate_costs2: 'Survives 2× costs', gate_es: 'Works on ES too', gate_plateau: 'Neighbours profitable',
      gate_drawdown: 'Max DD ≤ 8R', gate_oos: 'Out-of-sample 2019–26',
      gate_by: 'by {agent}',
      log_title: 'Live agent log', log_empty: 'Nothing yet — the agents will report here while they work.',
      board_title: 'Leaderboard', board_sub: 'top 300 by in-sample t-stat', filter_ph: 'Filter by name…',
      board_count: '{shown} of {total}', board_empty: 'No strategies to show.',
      col_name: 'Strategy', col_n: 'Trades', col_per_year: 'Trades/yr', col_mean_r: 'Mean R', col_t: 't', col_win: 'Win %', col_dsr: 'DSR',
      col_es: 'ES R', col_dd: 'Max DD R', col_stage: 'Stage reached', col_gates: 'Gates',
      gate_ok: 'passed', gate_ko: 'failed', gate_na: 'not reached',
      gates_summary: '{n} of 10 gates passed',
      sort_by: 'Sort by {col}',
      finalists_title: 'Finalists', finalists_sub: 'in-sample vs the sealed out-of-sample period, opened once',
      finalists_empty: 'No finalist reached the judge.',
      pass: 'PASS', fail: 'FAIL',
      is_label: 'In-sample', oos_label: 'Out-of-sample',
      st_n: 'Trades', st_mean_r: 'Mean R', st_t: 't-stat', st_win: 'Win rate', st_sr: 'Sharpe (per trade)', st_maxdd: 'Max drawdown (R)', st_total: 'Total R',
      equity_r: 'Cumulative R', years_label: 'R per year', years_tip: '{year}: {r} R · {n} trades',
      split_is: 'IS', split_oos: 'OOS',
      portfolio_title: 'Portfolio', portfolio_sub: 'out-of-sample survivors combined',
      pf_members: 'Members', pf_total: 'OOS result', pf_trades: 'OOS trades', pf_dd: 'OOS max drawdown',
      pf_pass: 'Prop pass rate', pf_pass_sub: '{attempts} simulated {firm} evaluations · fail {fail}',
      pf_usd: '{usd} per R', pf_equity: 'Out-of-sample equity ($)',
      footer: 'Backtests are not a promise of future results. Research software — not financial advice.',
      charts_by: 'Charts by',
      auth_title: 'Session token missing or rejected',
    },
    fr: {
      brand_lab: 'Labo de stratégies',
      nav_supervision: '← Supervision',
      lang_label: 'Langue',
      theme_toggle: 'Basculer entre thème clair et sombre',
      status_connecting: 'connexion…', status_idle: 'au repos', status_running: 'en cours', status_done: 'terminé', status_error: 'erreur', status_offline: 'hors ligne',
      controls_title: 'Lancer le labo',
      cost_label: 'Modèle de coûts', cost_bps: 'Coûts actuels (pb)', cost_contract: 'Coûts micro par contrat',
      seed_label: 'Graine',
      run_btn: 'Tester 2 000+ stratégies', run_btn_running: 'En cours…',
      load_label: 'Charger un run précédent', load_current: '— run actuel —', load_none: '— aucun run sauvegardé —',
      controls_idle: 'Déterministe : même graine + mêmes données = même résultat. Tout tourne sur cette machine.',
      viewing_saved: 'Affichage du run sauvegardé {name}. Choisissez « run actuel » pour revenir.',
      run_started: 'Run lancé.',
      run_conflict: 'Un run est déjà en cours — attendez qu’il se termine.',
      run_failed: 'Impossible de lancer le run (HTTP {code}).',
      load_failed: 'Impossible de charger {name} (HTTP {code}).',
      data_missing: 'Données de marché introuvables — le labo ne peut pas encore tourner.',
      error_banner: 'Le run a échoué :',
      net_err: 'Serveur du labo injoignable — nouvelle tentative…',
      team_title: 'L’équipe d’agents', team_sub: '8 composants Rust déterministes — pas de LLM, pas de clé API',
      io_title: 'stratégies en entrée → stratégies en sortie',
      progress: 'Progression',
      c_tested: 'Stratégies testées', c_killed: 'Éliminées', c_passed: 'Validées',
      c_killed_sub: 'ont échoué à au moins un filtre', c_passed_sub: 'ont franchi tous les filtres, hors échantillon compris',
      c_tested_sub: 'en échantillon du {from} au {to}',
      verdict_edge: 'Avantage détecté',
      verdict_edge_text_one: '1 stratégie sur {total} a franchi tous les filtres, y compris le test hors échantillon scellé. Considérez-la comme une candidate à tester en simulé, pas comme une garantie.',
      verdict_edge_text: '{n} stratégies sur {total} ont franchi tous les filtres, y compris le test hors échantillon scellé. Considérez-les comme des candidates à tester en simulé, pas comme une garantie.',
      verdict_none: 'Aucun avantage détecté',
      verdict_none_text: 'Rien n’a survécu à tous les filtres. C’est un résultat honnête, pas un bug : chaque filtre a été appliqué, et la plupart des idées qui brillent en échantillon ne sont que de la chance. Mieux vaut l’apprendre ici qu’avec de l’argent réel.',
      verdict_wait: 'Pas encore de résultat',
      verdict_wait_text: 'Cliquez sur « Tester » pour faire passer plus de 2 000 stratégies devant les huit agents, ou chargez un run précédent.',
      verdict_running: 'Les agents travaillent…',
      verdict_running_text: 'Chaque agent élimine ce qu’il peut ; le verdict s’affiche quand le juge et le gérant de portefeuille ont terminé.',
      meta: 'run {id} · {cost} · graine {seed} · en échantillon {is} · hors échantillon {oos} · Sharpe de référence du DSR {bench}',
      funnel_title: 'Entonnoir d’élimination', funnel_sub: 'stratégies encore en vie après chaque filtre',
      funnel_all: 'Toutes les stratégies', funnel_empty: 'L’entonnoir s’affiche à la fin d’un run.',
      gate_trades: '≥ 150 trades', gate_positive: 'Rentable après coûts', gate_t3: 't ≥ 3', gate_dsr: 'Sharpe dégonflé ≥ 0,95',
      gate_years: '≥ 60 % d’années gagnantes', gate_costs2: 'Résiste à des coûts ×2', gate_es: 'Fonctionne aussi sur l’ES', gate_plateau: 'Voisins rentables',
      gate_drawdown: 'DD max ≤ 8R', gate_oos: 'Hors échantillon 2019–26',
      gate_by: 'par {agent}',
      log_title: 'Journal des agents en direct', log_empty: 'Rien pour l’instant — les agents écriront ici pendant qu’ils travaillent.',
      board_title: 'Classement', board_sub: 'top 300 par t-stat en échantillon', filter_ph: 'Filtrer par nom…',
      board_count: '{shown} sur {total}', board_empty: 'Aucune stratégie à afficher.',
      col_name: 'Stratégie', col_n: 'Trades', col_per_year: 'Trades/an', col_mean_r: 'R moyen', col_t: 't', col_win: '% gagnants', col_dsr: 'DSR',
      col_es: 'R sur ES', col_dd: 'DD max R', col_stage: 'Étape atteinte', col_gates: 'Filtres',
      gate_ok: 'réussi', gate_ko: 'échoué', gate_na: 'non atteint',
      gates_summary: '{n} filtres réussis sur 10',
      sort_by: 'Trier par {col}',
      finalists_title: 'Finalistes', finalists_sub: 'en échantillon vs la période hors échantillon scellée, ouverte une seule fois',
      finalists_empty: 'Aucune finaliste n’a atteint le juge.',
      pass: 'VALIDÉE', fail: 'ÉCHEC',
      is_label: 'En échantillon', oos_label: 'Hors échantillon',
      st_n: 'Trades', st_mean_r: 'R moyen', st_t: 't-stat', st_win: 'Taux de réussite', st_sr: 'Sharpe (par trade)', st_maxdd: 'Drawdown max (R)', st_total: 'R total',
      equity_r: 'R cumulé', years_label: 'R par année', years_tip: '{year} : {r} R · {n} trades',
      split_is: 'ÉCH.', split_oos: 'HORS ÉCH.',
      portfolio_title: 'Portefeuille', portfolio_sub: 'survivantes hors échantillon combinées',
      pf_members: 'Membres', pf_total: 'Résultat hors échantillon', pf_trades: 'Trades hors échantillon', pf_dd: 'Drawdown max hors échantillon',
      pf_pass: 'Taux de réussite prop', pf_pass_sub: '{attempts} évaluations {firm} simulées · échec {fail}',
      pf_usd: '{usd} par R', pf_equity: 'Équité hors échantillon ($)',
      footer: 'Les backtests ne promettent en rien les résultats futurs. Logiciel de recherche — ceci n’est pas un conseil financier.',
      charts_by: 'Graphiques :',
      auth_title: 'Jeton de session absent ou refusé',
    },
  };
  const AGENT_TEXT = {
    en: {
      scout: ['Scout', 'Proposes ~64 entry ideas from documented intraday effects', 'Proposes ~64 entry ideas from documented intraday effects (ORB, gaps, prior-day / overnight levels, momentum, mean reversion, time cycles, NQ/ES divergence, turn of month, NR7, inside days, last-half-hour momentum…)'],
      builder: ['Builder', 'Crosses each idea with 6 filters × 3 stops × 3 targets', 'Crosses each idea with 6 filters × 3 stops × 3 targets → ~3,456 strategies'],
      backtester: ['Backtester', 'Runs everything on 2010–2018 NQ, costs included', 'Runs every strategy on 2010–2018 (IS) 1-minute NQ with costs'],
      risk: ['Risk manager', 'Kills anything a prop firm would kill', 'Kills anything a prop firm would kill'],
      statistician: ['Statistician', 'Kills luck: t ≥ 3, Deflated Sharpe over all trials', 'Kills luck: t ≥ 3, Deflated Sharpe over all trials'],
      devil: ["Devil's advocate", 'Tries to break survivors: 2× costs, ES, neighbours, years', 'Tries to break survivors: costs ×2, same rule on ES, neighbouring parameters, year by year'],
      judge: ['Judge', 'Opens the sealed 2019–2026 data once', 'Opens the sealed 2019–2026 data once for ≤ 5 finalists'],
      portfolio: ['Portfolio manager', 'Combines OOS survivors; LucidFlex 50K pass rate', 'Combines OOS survivors; LucidFlex 50K pass rate'],
    },
    fr: {
      scout: ['Éclaireur', 'Propose ~64 idées d’entrée tirées d’effets intrajournaliers documentés', 'Propose ~64 idées d’entrée tirées d’effets intrajournaliers documentés (ORB, gaps, niveaux de la veille et de la nuit, momentum, retour à la moyenne, cycles horaires, divergence NQ/ES, tournant du mois, NR7, inside days, momentum de dernière demi-heure…)'],
      builder: ['Constructeur', 'Croise chaque idée avec 6 filtres × 3 stops × 3 objectifs', 'Croise chaque idée avec 6 filtres × 3 stops × 3 objectifs → ~3 456 stratégies'],
      backtester: ['Backtesteur', 'Teste tout sur le NQ 2010–2018, coûts inclus', 'Teste chaque stratégie sur le NQ en 1 minute de 2010 à 2018 (en échantillon), coûts inclus'],
      risk: ['Gestionnaire de risque', 'Élimine tout ce qu’une prop firm éliminerait', 'Élimine tout ce qu’une prop firm éliminerait'],
      statistician: ['Statisticien', 'Élimine la chance : t ≥ 3, Sharpe dégonflé sur tous les essais', 'Élimine la chance : t ≥ 3, Sharpe dégonflé calculé sur tous les essais'],
      devil: ['Avocat du diable', 'Tente de casser les survivantes : coûts ×2, ES, voisins, années', 'Tente de casser les survivantes : coûts ×2, même règle sur l’ES, paramètres voisins, année par année'],
      judge: ['Juge', 'Ouvre une seule fois les données scellées 2019–2026', 'Ouvre une seule fois les données scellées 2019–2026 pour ≤ 5 finalistes'],
      portfolio: ['Gérant de portefeuille', 'Combine les survivantes ; taux de réussite LucidFlex 50K', 'Combine les survivantes hors échantillon ; taux de réussite LucidFlex 50K'],
    },
  };
  const AUTH_MSG = {
    en: 'Open the exact URL printed in the terminal by “q22 lab” — it ends with ?token=…. This page needs that token to talk to the lab server.',
    fr: 'Ouvrez l’URL exacte affichée dans le terminal par « q22 lab » — elle se termine par ?token=…. Cette page a besoin de ce jeton pour dialoguer avec le serveur du labo.',
  };

  let LANG = 'en';
  try { const s = localStorage.getItem('q22.lab.lang'); if (s === 'en' || s === 'fr') LANG = s; else throw 0; }
  catch (_) { LANG = String(navigator.language || '').toLowerCase().startsWith('fr') ? 'fr' : 'en'; }
  const LOCALE = () => (LANG === 'fr' ? 'fr-FR' : 'en-US');
  function t(key, vars) {
    const d = I18N[LANG] || I18N.en;
    let s = (vars && vars.n === 1 && d[key + '_one']) || d[key] || I18N.en[key] || key;
    if (vars) s = s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] != null ? String(vars[k]) : m));
    return s;
  }
  const agentName = (id) => ((AGENT_TEXT[LANG] || AGENT_TEXT.en)[id] || [id])[0];
  const gateLabel = (g) => { const k = 'gate_' + g; const s = t(k); return s === k ? String(g) : s; };

  // ---------- formatting (Intl for the current language)
  const NF = new Map();
  function nf(d, extra) {
    const key = LANG + '|' + d + '|' + (extra ? JSON.stringify(extra) : '');
    if (!NF.has(key)) NF.set(key, new Intl.NumberFormat(LOCALE(), { minimumFractionDigits: d, maximumFractionDigits: d, ...(extra || {}) }));
    return NF.get(key);
  }
  const ok = (x) => x != null && x !== '' && isFinite(Number(x));
  const num = (x, d = 2) => (ok(x) ? nf(d).format(Number(x)) : '—');
  const int = (x) => num(x, 0);
  const pct = (x, d = 0) => (ok(x) ? nf(d, { style: 'percent' }).format(Number(x)) : '—');
  const signed = (x, d = 1) => (ok(x) ? nf(d, { signDisplay: 'exceptZero' }).format(Number(x)) : '—');
  const usd = (x, d = 0) => (ok(x) ? nf(d, { style: 'currency', currency: 'USD', signDisplay: 'auto' }).format(Number(x)) : '—');
  const parseDay = (s) => { const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(String(s || '')); return m ? new Date(Date.UTC(+m[1], +m[2] - 1, +m[3])) : null; };
  const dayFmt = (s) => { const d = parseDay(s); return d ? new Intl.DateTimeFormat(LOCALE(), { year: 'numeric', month: 'short', day: 'numeric', timeZone: 'UTC' }).format(d) : '—'; };
  const clockFmt = (s) => { const d = new Date(s); return isNaN(d) ? '' : d.toLocaleTimeString(LOCALE(), { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false }); };
  const css = (v) => getComputedStyle(document.documentElement).getPropertyValue(v).trim();
  const arr = (x) => (Array.isArray(x) ? x : []);

  function el(tag, attrs = {}, ...kids) {
    const n = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v == null || v === false) continue;
      if (k === 'class') n.className = v;
      else if (k === 'style') n.setAttribute('style', v);
      else if (k === 'text') n.textContent = v;
      else if (k.startsWith('on')) n.addEventListener(k.slice(2), v);
      else n.setAttribute(k, v === true ? '' : v);
    }
    for (const c of kids.flat()) if (c != null && c !== false) n.append(c instanceof Node ? c : document.createTextNode(String(c)));
    return n;
  }
  const SVGNS = 'http://www.w3.org/2000/svg';
  // Small hand-drawn icons (24×24, stroke = agent colour).
  const ICONS = {
    scout: '<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5.5 5.5"/><path d="M7.8 10.5a2.7 2.7 0 0 1 2.7-2.7"/>',
    builder: '<rect x="3" y="13" width="8" height="8" rx="1"/><rect x="13" y="13" width="8" height="8" rx="1"/><rect x="8" y="3" width="8" height="8" rx="1"/>',
    backtester: '<path d="M3 3v18h18"/><path d="M6.5 15.5l4-4.5 3 3 5.5-6.5"/><path d="M15.5 7.5H19V11"/>',
    risk: '<path d="M12 3l8 3v6c0 4.6-3.4 8-8 9-4.6-1-8-4.4-8-9V6z"/><path d="M12 8v5"/><path d="M12 16.3v.2" stroke-width="2.4"/>',
    statistician: '<path d="M3 20h18"/><path d="M3 19c3.2 0 4.3-13 9-13s5.8 13 9 13"/><path d="M12 7v13" stroke-dasharray="2 2"/>',
    devil: '<path d="M6 3.5c-.4 3.2 1 5.4 3 6.3M18 3.5c.4 3.2-1 5.4-3 6.3"/><circle cx="12" cy="14.5" r="6"/><path d="M9.6 13.5h.01M14.4 13.5h.01" stroke-width="2.6"/><path d="M9.3 16.6c1.7 1.2 3.7 1.2 5.4 0"/>',
    judge: '<path d="M12 3v17M7.5 20.5h9M5 6.5h14"/><path d="M5 6.5L2.3 12.5a2.8 2.8 0 0 0 5.4 0z"/><path d="M19 6.5l-2.7 6a2.8 2.8 0 0 0 5.4 0z"/>',
    portfolio: '<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2M3 12.5h18M12 11v3"/>',
  };
  function icon(id) {
    const s = document.createElementNS(SVGNS, 'svg');
    s.setAttribute('viewBox', '0 0 24 24'); s.setAttribute('fill', 'none'); s.setAttribute('stroke', 'currentColor');
    s.setAttribute('stroke-width', '1.7'); s.setAttribute('stroke-linecap', 'round'); s.setAttribute('stroke-linejoin', 'round');
    s.setAttribute('aria-hidden', 'true');
    s.innerHTML = ICONS[id] || '<circle cx="12" cy="12" r="8"/>'; // static, trusted markup
    return s;
  }

  // ---------- mock backend (only with ?mock=1; inert otherwise)
  const Mock = !MOCK ? null : (() => {
    const stateFile = './' + (QS.get('mockstate') || 'mock_state.json').replace(/[^\w.-]/g, '');
    const DURATION = 14000;
    let base = null, sim = null;
    const getJSON = async (f) => { const r = await fetch(f, { cache: 'no-store' }); if (!r.ok) throw new Error(f + ' ' + r.status); return r.json(); };
    const LINES = {
      scout: [['Reading the literature: ORB, gaps, overnight levels, momentum…', 'Lecture de la littérature : ORB, gaps, niveaux de la nuit, momentum…'], ['{out} entry ideas proposed.', '{out} idées d’entrée proposées.']],
      builder: [['Crossing ideas × filters × stops × targets…', 'Croisement idées × filtres × stops × objectifs…'], ['{out} strategies built.', '{out} stratégies construites.']],
      backtester: [['Backtesting on 2010–2018 1-minute NQ with costs…', 'Backtest sur le NQ 1 minute 2010–2018, coûts inclus…'], ['{out} of {in} have ≥ 150 trades.', '{out} sur {in} ont ≥ 150 trades.']],
      risk: [['Checking drawdowns against prop rules…', 'Vérification des drawdowns face aux règles prop…'], ['{out} of {in} still alive.', '{out} sur {in} encore en vie.']],
      statistician: [['Deflating Sharpe ratios over all trials…', 'Dégonflage des ratios de Sharpe sur tous les essais…'], ['Luck killed: {out} of {in} remain.', 'Chance éliminée : il en reste {out} sur {in}.']],
      devil: [['Doubling costs, trying ES, shaking parameters…', 'Coûts doublés, test sur l’ES, paramètres secoués…'], ['{out} of {in} survived my attacks.', '{out} sur {in} ont survécu à mes attaques.']],
      judge: [['Opening the sealed 2019–2026 data — once.', 'Ouverture des données scellées 2019–2026 — une seule fois.'], ['{out} of {in} pass out-of-sample.', '{out} sur {in} passent hors échantillon.']],
      portfolio: [['Combining survivors, simulating prop evaluations…', 'Combinaison des survivantes, simulation des évaluations prop…'], ['Portfolio ready.', 'Portefeuille prêt.']],
    };
    function simState() {
      const p = Math.min(1, (Date.now() - sim.start) / DURATION);
      const res = base.result || {};
      const io = Object.fromEntries(arr(res.agents).map((a) => [a.id, a]));
      const log = [];
      const steps = Math.floor(p * AGENTS.length * 2);
      for (let i = 0; i < Math.min(steps + 1, AGENTS.length * 2); i++) {
        const id = AGENTS[i >> 1], L = LINES[id][i & 1], a = io[id] || {};
        const sub = (s) => s.replace('{in}', int(a.in)).replace('{out}', int(a.out));
        log.push({ t: new Date(sim.start + (i * DURATION) / (AGENTS.length * 2)).toISOString(), agent: id, en: sub(L[0]), fr: sub(L[1]) });
      }
      if (p >= 1) return { ...base, status: 'done', phase: null, progress: 1, log, result: base.result };
      return { ...base, status: 'running', phase: AGENTS[Math.min(7, Math.floor(p * 8))], progress: p, log, result: null };
    }
    return async function handle(path, opts = {}) {
      if (!base) base = await getJSON(stateFile);
      if (path === '/api/lab/state') return { status: 200, data: sim ? simState() : base };
      if (path === '/api/lab/runs') return { status: 200, data: await getJSON('./mock_runs.json').catch(() => []) };
      if (path.startsWith('/api/lab/run/')) {
        try { return { status: 200, data: await getJSON('./mock_run.json') }; } catch (_) { return { status: 404, data: null }; }
      }
      if (path === '/api/lab/run' && opts.method === 'POST') {
        if (sim && Date.now() - sim.start < DURATION) return { status: 409, data: null };
        sim = { start: Date.now() };
        return { status: 200, data: { ok: true } };
      }
      return { status: 404, data: null };
    };
  })();

  // ---------- API
  class AuthError extends Error {}
  async function api(path, opts = {}) {
    if (Mock) return Mock(path, opts);
    const r = await fetch(path, { ...opts, cache: 'no-store', headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + TOKEN, ...(opts.headers || {}) } });
    if (r.status === 401 || r.status === 403) throw new AuthError(String(r.status));
    let data = null;
    try { data = await r.json(); } catch (_) {}
    return { status: r.status, data };
  }

  // ---------- app state
  let state = null;          // last LabState
  let viewing = null;        // a saved Result loaded from /api/lab/runs
  let viewingName = '';
  let authFailed = false;
  let offline = false;
  let lastStatus = null;
  let pollTimer = 0;
  let resultKey = '';
  let charts = [];
  let msg = { key: 'controls_idle', vars: null, err: false };
  const sort = { key: 't', dir: -1 };

  function currentResult() { return viewing || (state && state.result) || null; }

  // ---------- static texts
  function applyI18n() {
    document.documentElement.lang = LANG;
    document.querySelectorAll('[data-i18n]').forEach((n) => { n.textContent = t(n.dataset.i18n); });
    document.querySelectorAll('[data-i18n-aria]').forEach((n) => n.setAttribute('aria-label', t(n.dataset.i18nAria)));
    document.querySelectorAll('[data-i18n-title]').forEach((n) => n.setAttribute('title', t(n.dataset.i18nTitle)));
    document.querySelectorAll('[data-i18n-ph]').forEach((n) => n.setAttribute('placeholder', t(n.dataset.i18nPh)));
    document.querySelectorAll('.lang-btn').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.lang === LANG)));
    document.title = 'q22 · ' + t('brand_lab');
    if ($('runs').options.length === 1 && $('runs').dataset.empty === '1') $('runs').options[0].textContent = t('load_none');
  }
  function setLang(l) {
    if (l === LANG) return;
    LANG = l;
    try { localStorage.setItem('q22.lab.lang', l); } catch (_) {}
    applyI18n();
    buildAgents();
    buildBoardHead();
    renderAll(true);
  }
  document.querySelectorAll('.lang-btn').forEach((b) => b.addEventListener('click', () => setLang(b.dataset.lang)));

  // ---------- theme (shared with the supervision page)
  $('btn-theme').addEventListener('click', () => {
    const cur = document.documentElement.getAttribute('data-theme') || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
    const next = cur === 'dark' ? 'light' : 'dark';
    document.documentElement.setAttribute('data-theme', next);
    try { localStorage.setItem('q22.theme', next); } catch (_) {}
    renderResult(currentResult(), true); // charts read the colour tokens at creation
  });
  try { matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => renderResult(currentResult(), true)); } catch (_) {}

  // ---------- banners & status
  function showAuth() {
    authFailed = true;
    const b = $('auth-banner'); b.textContent = '';
    b.append(
      el('p', { lang: 'en' }, el('strong', {}, I18N.en.auth_title + '. '), AUTH_MSG.en),
      el('p', { lang: 'fr' }, el('strong', {}, I18N.fr.auth_title + '. '), AUTH_MSG.fr),
    );
    b.hidden = false;
    updateControls();
  }
  function setStatusPill() {
    const st = authFailed ? 'error' : offline ? 'offline' : state ? state.status : null;
    const p = $('status');
    p.className = 'pill ' + (st || '');
    p.lastElementChild.textContent = t(st ? 'status_' + st : 'status_connecting');
    p.lastElementChild.removeAttribute('data-i18n');
  }
  function setMsg(key, vars, err) { msg = { key, vars, err: !!err }; renderMsg(); }
  function renderMsg() {
    const m = $('controls-msg');
    m.textContent = viewing && msg.key === 'controls_idle' ? t('viewing_saved', { name: viewingName }) : t(msg.key, msg.vars);
    m.classList.toggle('err', msg.err);
  }
  function updateControls() {
    const running = !!state && state.status === 'running';
    const dataBad = !!state && state.data_ok === false;
    const b = $('btn-run');
    b.disabled = running || dataBad || authFailed || !state;
    b.textContent = t(running ? 'run_btn_running' : 'run_btn');
    b.setAttribute('aria-busy', String(running));
    $('data-banner').hidden = !dataBad;
    $('data-hint').textContent = dataBad ? String(state.data_hint || '') : '';
    $('data-hint').hidden = !(dataBad && state.data_hint);
    const err = !!state && state.status === 'error';
    $('error-banner').hidden = !err;
    $('error-text').textContent = err ? String(state.error || '') : '';
    $('net-banner').hidden = !offline || authFailed;
  }

  // ---------- agents row
  function buildAgents() {
    const ol = $('agents'); ol.textContent = '';
    AGENTS.forEach((id, i) => {
      const [name, job, long] = (AGENT_TEXT[LANG] || AGENT_TEXT.en)[id];
      ol.append(el('li', { class: 'agent', id: 'agent-' + id, style: `--agent:${agentVar(id)}`, title: long },
        el('span', { class: 'step' }, `${i + 1}/8`),
        el('div', { class: 'head' }, icon(id), el('span', { class: 'name' }, name)),
        el('div', { class: 'job' }, job),
        el('div', { class: 'io', title: t('io_title'), 'aria-label': t('io_title') }, '—'),
      ));
    });
  }
  function renderAgents() {
    const running = !!state && state.status === 'running';
    const phaseIdx = state ? AGENTS.indexOf(state.phase) : -1;
    const res = running && !viewing ? null : currentResult();
    const io = Object.fromEntries(arr(res && res.agents).map((a) => [a.id, a]));
    AGENTS.forEach((id, i) => {
      const card = $('agent-' + id); if (!card) return;
      card.classList.toggle('active', running && i === phaseIdx);
      card.classList.toggle('pending', running && phaseIdx >= 0 && i > phaseIdx);
      card.setAttribute('aria-current', running && i === phaseIdx ? 'step' : 'false');
      const a = io[id];
      const ioEl = card.querySelector('.io'); ioEl.textContent = '';
      if (a && (ok(a.in) || ok(a.out))) ioEl.append(int(a.in), el('span', { class: 'arrow' }, ' → '), int(a.out));
      else ioEl.textContent = '—';
    });
    let p = state && ok(state.progress) ? Math.max(0, Math.min(1, Number(state.progress))) : 0;
    if (state && state.status === 'done' && !ok(state.progress)) p = 1;
    $('progress').firstElementChild.style.width = p * 100 + '%';
    $('progress').setAttribute('aria-valuenow', String(Math.round(p * 100)));
    $('progress-pct').textContent = pct(p);
  }

  // ---------- counters + verdict
  const reduceMotion = (() => { try { return matchMedia('(prefers-reduced-motion: reduce)').matches; } catch (_) { return false; } })();
  function countTo(node, to) {
    node.classList.toggle('dash', !ok(to));
    if (!ok(to)) { node.textContent = '—'; node.dataset.v = ''; return; }
    const from = ok(node.dataset.v) ? Number(node.dataset.v) : 0;
    node.dataset.v = String(to);
    if (reduceMotion || from === to) { node.textContent = int(to); return; }
    const t0 = performance.now(), dur = 1200;
    const step = (now) => {
      if (node.dataset.v !== String(to)) return; // superseded
      const k = Math.min(1, (now - t0) / dur), e = 1 - Math.pow(1 - k, 3);
      node.textContent = int(Math.round(from + (to - from) * e));
      if (k < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }
  function passedCount(res) {
    if (res.portfolio && Array.isArray(res.portfolio.members)) return res.portfolio.members.length;
    return arr(res.finalists).filter((f) => f && f.oos_pass).length;
  }
  function renderCounters(res) {
    const tested = res ? (ok(res.n_strategies) ? Number(res.n_strategies) : arr(res.strategies).length) : null;
    const passed = res ? passedCount(res) : null;
    countTo($('c-tested'), tested);
    countTo($('c-passed'), passed);
    countTo($('c-killed'), res ? Math.max(0, tested - passed) : null);
    $('c-tested-sub').textContent = res && res.is ? t('c_tested_sub', { from: dayFmt(res.is.from), to: dayFmt(res.is.to) }) : '';
    const v = $('verdict'), running = state && state.status === 'running' && !viewing;
    let title, text;
    if (res && !running) {
      const edge = res.verdict === 'edge_found';
      v.className = 'verdict ' + (edge ? 'edge' : 'none');
      title = t(edge ? 'verdict_edge' : 'verdict_none');
      text = edge ? t('verdict_edge_text', { n: passed, total: int(tested) }) : t('verdict_none_text');
      $('verdict-meta').textContent = t('meta', {
        id: res.run_id || '—', cost: res.cost ? t('cost_' + res.cost) : '—', seed: res.seed ?? '—',
        is: res.is ? `${dayFmt(res.is.from)} → ${dayFmt(res.is.to)}` : '—',
        oos: res.oos ? `${dayFmt(res.oos.from)} → ${dayFmt(res.oos.to)}` : '—',
        bench: num(res.dsr_benchmark_sr, 2),
      });
    } else {
      v.className = 'verdict';
      title = t(running ? 'verdict_running' : 'verdict_wait');
      text = t(running ? 'verdict_running_text' : 'verdict_wait_text');
      $('verdict-meta').textContent = '';
    }
    $('verdict-title').textContent = title;
    $('verdict-text').textContent = text;
  }

  // ---------- funnel
  function renderFunnel(res) {
    const box = $('funnel'); box.textContent = '';
    const rows = arr(res && res.funnel).filter((f) => f && f.gate != null);
    if (!res || !rows.length) { box.append(el('div', { class: 'empty' }, t('funnel_empty'))); return; }
    const total = ok(res.n_strategies) ? Number(res.n_strategies) : Math.max(...rows.map((r) => Number(r.passed) || 0), 1);
    const mk = (label, owner, n, prev, isTotal) => {
      const frac = total > 0 ? Math.max(0, Math.min(1, (Number(n) || 0) / total)) : 0;
      const inside = frac > 0.55 && !isTotal;
      const count = el('span', { class: 'count' + (inside ? ' inside' : ''), style: inside || isTotal ? '' : `left:calc(${(frac * 100).toFixed(2)}% + 6px)` }, int(n));
      if (ok(prev) && ok(n) && prev - n > 0) count.append(el('span', { class: 'drop' }, '−' + int(prev - n)));
      return el('div', { class: 'frow', style: owner ? `--agent:${agentVar(owner)}` : '' },
        el('div', { class: 'flabel' }, label, owner ? el('span', { class: 'owner' }, el('i'), t('gate_by', { agent: agentName(owner) })) : null),
        el('div', { class: 'track', role: 'img', 'aria-label': `${label}: ${int(n)}` }, el('div', { class: 'bar' + (isTotal ? ' total' : ''), style: `width:${(frac * 100).toFixed(2)}%` }), count),
      );
    };
    box.append(mk(t('funnel_all'), null, total, null, true));
    let prev = total;
    for (const r of rows) { box.append(mk(gateLabel(r.gate), GATE_OWNER[r.gate], r.passed, prev, false)); if (ok(r.passed)) prev = Number(r.passed); }
  }

  // ---------- log (incremental)
  let logCount = 0, logFirst = '';
  function logLine(e) {
    const id = e && e.agent;
    return el('div', { class: 'line', style: `--agent:${agentVar(id)}` },
      el('span', { class: 'time' }, clockFmt(e && e.t)),
      el('span', { class: 'atag' }, el('i'), id ? agentName(id) : '—'),
      el('span', { class: 'msg' }, String((e && (e[LANG] || e.en || e.fr)) || '')));
  }
  function renderLog(force) {
    const box = $('log');
    const log = arr(state && state.log);
    const first = log.length ? (log[0].t || '') + (log[0].en || '') : '';
    if (force || log.length < logCount || first !== logFirst) { box.textContent = ''; logCount = 0; logFirst = first; }
    if (!log.length) { if (!box.firstChild) box.append(el('div', { class: 'empty' }, t('log_empty'))); return; }
    if (logCount === 0) box.textContent = '';
    if (log.length === logCount) return;
    const nearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 40 || logCount === 0;
    const frag = document.createDocumentFragment();
    for (let i = logCount; i < log.length; i++) frag.append(logLine(log[i]));
    box.append(frag);
    logCount = log.length;
    if (nearBottom) box.scrollTop = box.scrollHeight;
  }

  // ---------- leaderboard
  const gatesPassed = (s) => GATES.reduce((a, g) => a + (s && s.gates && s.gates[g] === true ? 1 : 0), 0);
  const COLS = [
    { k: 'name', label: 'col_name', get: (s) => String(s.name || ''), str: true },
    { k: 'n', label: 'col_n', num: true, f: (v) => int(v) },
    { k: 'per_year', label: 'col_per_year', num: true, f: (v) => num(v, 1) },
    { k: 'mean_r', label: 'col_mean_r', num: true, f: (v) => num(v, 3) },
    { k: 't', label: 'col_t', num: true, f: (v) => num(v, 2) },
    { k: 'win', label: 'col_win', num: true, f: (v) => pct(v, 1) },
    { k: 'dsr', label: 'col_dsr', num: true, f: (v) => num(v, 2) },
    { k: 'es_r', label: 'col_es', num: true, f: (v) => num(v, 3) },
    { k: 'maxdd_r', label: 'col_dd', num: true, f: (v) => num(v, 1) },
    { k: 'stage', label: 'col_stage', get: (s) => AGENTS.indexOf(s.stage) },
    { k: 'gates', label: 'col_gates', get: gatesPassed },
  ];
  function buildBoardHead() {
    const tr = $('board-head'); tr.textContent = '';
    for (const c of COLS) {
      const th = el('th', { class: c.num ? 'num' : '', scope: 'col' });
      if (sort.key === c.k) th.setAttribute('aria-sort', sort.dir > 0 ? 'ascending' : 'descending');
      th.append(el('button', { type: 'button', 'aria-label': t('sort_by', { col: t(c.label) }), onclick: () => {
        if (sort.key === c.k) sort.dir = -sort.dir; else { sort.key = c.k; sort.dir = c.str ? 1 : -1; }
        buildBoardHead(); renderBoard();
      } }, t(c.label), el('span', { class: 'arr', 'aria-hidden': 'true' }, sort.key === c.k ? (sort.dir > 0 ? '▲' : '▼') : '↕')));
      tr.append(th);
    }
  }
  function gateStrip(s) {
    const n = gatesPassed(s);
    const box = el('span', { class: 'gates', role: 'img', 'aria-label': t('gates_summary', { n }) });
    for (const g of GATES) {
      const v = s.gates ? s.gates[g] : undefined;
      box.append(el('span', { class: v === true ? 'ok' : v === false ? 'ko' : '', title: `${gateLabel(g)} — ${t(v === true ? 'gate_ok' : v === false ? 'gate_ko' : 'gate_na')}` }));
    }
    return box;
  }
  function renderBoard() {
    const res = currentResult();
    const all = arr(res && res.strategies).filter((s) => s && typeof s === 'object');
    const q = $('board-filter').value.trim().toLowerCase();
    const rows = q ? all.filter((s) => String(s.name || '').toLowerCase().includes(q) || String(s.id) === q) : all.slice();
    const col = COLS.find((c) => c.k === sort.key) || COLS[4];
    const get = col.get || ((s) => s[col.k]);
    rows.sort((a, b) => {
      const x = get(a), y = get(b);
      const xm = x == null || (typeof x === 'number' && !isFinite(x)), ym = y == null || (typeof y === 'number' && !isFinite(y));
      if (xm || ym) return xm === ym ? 0 : xm ? 1 : -1; // missing values always last
      if (col.str) return sort.dir * String(x).localeCompare(String(y), LOCALE());
      return sort.dir * (Number(x) - Number(y));
    });
    const fin = new Set(arr(res && res.finalists).map((f) => f && f.id));
    const body = $('board-body'); body.textContent = '';
    const frag = document.createDocumentFragment();
    for (const s of rows) {
      const tr = el('tr', { class: fin.has(s.id) ? 'finalist' : '' });
      for (const c of COLS) {
        if (c.k === 'name') tr.append(el('td', { class: 'name' }, String(s.name || '#' + s.id)));
        else if (c.k === 'stage') tr.append(el('td', {}, s.stage ? el('span', { class: 'stage', style: `--agent:${agentVar(s.stage)}` }, el('i'), agentName(s.stage)) : '—'));
        else if (c.k === 'gates') tr.append(el('td', {}, gateStrip(s)));
        else tr.append(el('td', { class: 'num' }, c.f(s[c.k])));
      }
      frag.append(tr);
    }
    if (!rows.length) frag.append(el('tr', {}, el('td', { colspan: String(COLS.length), class: 'empty' }, t('board_empty'))));
    body.append(frag);
    $('board-count').textContent = all.length ? t('board_count', { shown: int(rows.length), total: int(all.length) }) : '';
  }
  $('board-filter').addEventListener('input', renderBoard);

  // ---------- charts
  function timeToDate(tm) {
    if (typeof tm === 'string') return parseDay(tm);
    if (typeof tm === 'number') return new Date(tm * 1000);
    if (tm && tm.year) return new Date(Date.UTC(tm.year, tm.month - 1, tm.day));
    return null;
  }
  function timeKey(tm) { const d = timeToDate(tm); return d ? d.toISOString().slice(0, 10) : ''; }
  function chartOptions(fmtPrice) {
    const dFull = new Intl.DateTimeFormat(LOCALE(), { year: 'numeric', month: 'short', day: 'numeric', timeZone: 'UTC' });
    const dYear = new Intl.DateTimeFormat(LOCALE(), { year: 'numeric', timeZone: 'UTC' });
    const dMonth = new Intl.DateTimeFormat(LOCALE(), { month: 'short', year: '2-digit', timeZone: 'UTC' });
    return {
      autoSize: true,
      localization: { locale: LOCALE(), timeFormatter: (tm) => { const d = timeToDate(tm); return d ? dFull.format(d) : ''; }, priceFormatter: fmtPrice },
      layout: { background: { color: css('--surface-1') }, textColor: css('--text-secondary'), fontSize: 11, attributionLogo: true },
      grid: { vertLines: { color: css('--grid') }, horzLines: { color: css('--grid') } },
      rightPriceScale: { borderColor: css('--border') },
      timeScale: { borderColor: css('--border'), minBarSpacing: 0.001, fixLeftEdge: true, fixRightEdge: true, tickMarkFormatter: (tm, type) => { const d = timeToDate(tm); return d ? (type === 0 ? dYear : dMonth).format(d) : null; } },
      crosshair: { mode: LWC.CrosshairMode.Normal },
      handleScroll: { vertTouchDrag: false, horzTouchDrag: false, mouseWheel: false, pressedMouseMove: true },
      handleScale: { mouseWheel: false, pinch: true, axisPressedMouseMove: true },
    };
  }
  function cleanSeries(points, mul = 1) {
    const m = new Map();
    for (const p of arr(points)) {
      if (!p || !ok(p.value)) continue;
      const k = timeKey(p.time); if (!k) continue;
      m.set(k, Number(p.value) * mul);
    }
    return [...m.entries()].sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([time, value]) => ({ time, value }));
  }
  function makeChart(holder, fmtPrice) {
    if (!LWC) return null;
    const ch = LWC.createChart(holder, chartOptions(fmtPrice));
    charts.push(ch);
    ch.timeScale().subscribeSizeChange(() => ch.timeScale().fitContent());
    return ch;
  }
  function attachLegend(ch, holder, series, fmtVal) {
    const lg = el('div', { class: 'legend' }); holder.append(lg);
    ch.subscribeCrosshairMove((p) => {
      lg.textContent = '';
      if (!p || !p.time || !p.seriesData) return;
      for (const s of series) { const d = p.seriesData.get(s); if (d) { lg.append(dayFmt(timeKey(p.time)) + '  ', el('b', {}, fmtVal(d.value))); break; } }
    });
  }
  function equityChart(holder, f) {
    const data = cleanSeries(f.equity);
    if (!data.length) { holder.append(el('div', { class: 'empty' }, '—')); return; }
    const fmtR = (v) => num(v, 1) + ' R';
    const ch = makeChart(holder, fmtR); if (!ch) return;
    const split = timeKey(f.split);
    const isData = split ? data.filter((p) => p.time < split) : data;
    const oosData = split ? data.filter((p) => p.time >= split) : [];
    if (isData.length && oosData.length) oosData.unshift(isData[isData.length - 1]); // continuous line across the split
    const common = { lineWidth: 2, priceLineVisible: false, lastValueVisible: false, crosshairMarkerRadius: 3 };
    const sIs = ch.addSeries(LWC.LineSeries, { ...common, color: css('--text-muted') });
    sIs.setData(isData);
    const series = [sIs];
    if (oosData.length) {
      const sOos = ch.addSeries(LWC.LineSeries, { ...common, color: css('--series-1'), lastValueVisible: true });
      sOos.setData(oosData);
      series.unshift(sOos);
    }
    attachLegend(ch, holder, series, fmtR);
    if (split) splitLine(ch, holder, split);
    ch.timeScale().fitContent();
  }
  // Dashed vertical line at the IS | OOS boundary (Lightweight Charts has no vertical-line primitive).
  function splitLine(ch, holder, split) {
    const line = el('div', { class: 'splitline', 'aria-hidden': 'true' }, el('span', {}, `${t('split_is')} | ${t('split_oos')}`));
    holder.append(line);
    const place = () => {
      const x = ch.timeScale().timeToCoordinate(split);
      if (x == null || x < 0 || x > holder.clientWidth - 40) { line.hidden = true; return; }
      line.hidden = false; line.style.left = x + 'px';
    };
    ch.timeScale().subscribeVisibleLogicalRangeChange(() => requestAnimationFrame(place));
    ch.timeScale().subscribeSizeChange(() => requestAnimationFrame(place));
    requestAnimationFrame(place);
  }

  // ---------- finalists
  function statsTable(isS, oosS) {
    const rows = [
      ['st_n', 'n', int], ['st_mean_r', 'mean_r', (v) => num(v, 3)], ['st_t', 't', (v) => num(v, 2)], ['st_win', 'win', (v) => pct(v, 1)],
      ['st_sr', 'sr', (v) => num(v, 2)], ['st_maxdd', 'maxdd_r', (v) => num(v, 1)], ['st_total', 'total_r', (v) => signed(v, 1)],
    ];
    const tb = el('tbody');
    for (const [label, k, f] of rows) tb.append(el('tr', {}, el('th', { scope: 'row' }, t(label)), el('td', { class: 'num' }, f(isS ? isS[k] : null)), el('td', { class: 'num' }, f(oosS ? oosS[k] : null))));
    return el('table', { class: 'cmp' }, el('thead', {}, el('tr', {}, el('th', { scope: 'col' }), el('th', { class: 'num', scope: 'col' }, t('is_label')), el('th', { class: 'num', scope: 'col' }, t('oos_label')))), tb);
  }
  function yearStrip(years, split) {
    const ys = arr(years).filter((y) => y && ok(y.year)).sort((a, b) => a.year - b.year);
    if (!ys.length) return null;
    const max = Math.max(...ys.map((y) => Math.abs(Number(y.r) || 0)), 1e-9);
    const splitYear = parseDay(split) ? parseDay(split).getUTCFullYear() : null;
    const strip = el('div', { class: 'ystrip' });
    for (const y of ys) {
      const r = Number(y.r) || 0, h = (Math.abs(r) / max) * 100;
      const tip = t('years_tip', { year: y.year, r: signed(r, 1), n: int(y.n) });
      strip.append(el('div', { class: 'ycol' + (splitYear && y.year >= splitYear ? ' oos' : ''), title: tip, role: 'img', 'aria-label': tip },
        el('div', { class: 'up' }, r > 0 ? el('span', { style: `height:${h}%` }) : null),
        el('div', { class: 'dn' }, r < 0 ? el('span', { style: `height:${h}%` }) : null)));
    }
    const axis = el('div', { class: 'yaxis' }, el('span', {}, String(ys[0].year)), el('span', {}, String(ys[ys.length - 1].year)));
    return el('div', { class: 'years' },
      el('div', { class: 'ylabel' }, t('years_label')), strip, axis);
  }
  function renderFinalists(res) {
    const box = $('finalists'); box.textContent = '';
    const fs = arr(res && res.finalists).filter((f) => f && typeof f === 'object');
    if (!fs.length) { box.append(el('div', { class: 'card empty' }, res ? t('finalists_empty') : t('funnel_empty'))); return; }
    for (const f of fs) {
      const pass = !!f.oos_pass;
      const holder = el('div', { class: 'chart' });
      const card = el('article', { class: 'card fcard' },
        el('div', { class: 'ftitle' }, el('h3', {}, String(f.name || '#' + f.id)), el('span', { class: 'badge ' + (pass ? 'pass' : 'fail') }, t(pass ? 'pass' : 'fail'))),
        statsTable(f.is, f.oos),
        el('div', { class: 'keys' },
          el('span', { class: 'key' }, el('i', { style: 'background:var(--text-muted)' }), t('is_label')),
          el('span', { class: 'key' }, el('i', { style: 'background:var(--series-1)' }), t('oos_label')),
          el('span', { class: 'key muted' }, t('equity_r'))),
        holder,
        yearStrip(f.years, f.split));
      box.append(card);
      equityChart(holder, f);
    }
  }

  // ---------- portfolio
  function kpi(label, value, sub) { return el('div', { class: 'kpi' }, el('div', { class: 'label' }, label), el('div', { class: 'value' }, value), sub ? el('div', { class: 'sub' }, sub) : null); }
  function renderPortfolio(res) {
    const pf = res && res.portfolio;
    const sec = $('portfolio-section'), box = $('portfolio');
    box.textContent = '';
    sec.hidden = !pf || typeof pf !== 'object';
    if (sec.hidden) return;
    const o = pf.oos || {}, k = ok(pf.usd_per_r) ? Number(pf.usd_per_r) : null;
    const prop = pf.prop || {};
    const grid = el('div', { class: 'pf-grid' },
      kpi(t('pf_total'), signed(o.total_r, 1) + ' R', k != null && ok(o.total_r) ? usd(o.total_r * k) + ' · ' + t('pf_usd', { usd: usd(k) }) : null),
      kpi(t('pf_trades'), int(o.n), `${t('st_win')} ${pct(o.win, 1)} · t ${num(o.t, 2)}`),
      kpi(t('st_mean_r'), num(o.mean_r, 3), `${t('st_sr')} ${num(o.sr, 2)}`),
      kpi(t('pf_dd'), num(o.maxdd_r, 1) + ' R', k != null && ok(o.maxdd_r) ? usd(o.maxdd_r * k) : null),
      kpi(t('pf_pass'), pct(prop.pass_rate, 0), t('pf_pass_sub', { attempts: int(prop.attempts), firm: prop.firm || '—', fail: pct(prop.fail_rate, 0) })),
    );
    const byId = new Map();
    for (const s of arr(res.strategies)) if (s) byId.set(s.id, s.name);
    for (const f of arr(res.finalists)) if (f) byId.set(f.id, f.name);
    const members = arr(pf.members);
    box.append(grid);
    if (members.length) box.append(el('h3', { class: 'section-title', style: 'font-size:13px' }, t('pf_members')), el('ul', { class: 'members' }, members.map((id) => el('li', {}, String(byId.get(id) || '#' + id)))));
    const holder = el('div', { class: 'chart' });
    box.append(el('h3', { class: 'section-title', style: 'font-size:13px' }, t('pf_equity')), holder);
    const data = cleanSeries(pf.equity, k != null ? k : 1);
    if (!data.length || !LWC) { holder.append(el('div', { class: 'empty' }, '—')); return; }
    const fmt$ = (v) => usd(v);
    const ch = makeChart(holder, fmt$);
    const s = ch.addSeries(LWC.LineSeries, { color: css('--series-1'), lineWidth: 2, priceLineVisible: false });
    s.setData(data);
    attachLegend(ch, holder, [s], fmt$);
    ch.timeScale().fitContent();
  }

  // ---------- result rendering
  function keyOf(res) {
    if (!res) return 'none';
    return [viewing ? 'saved:' + viewingName : 'live', res.run_id, res.n_strategies, arr(res.strategies).length, arr(res.finalists).length, res.verdict, arr(res.funnel).map((f) => f && f.passed).join(',')].join('|');
  }
  function renderResult(res, force) {
    const key = keyOf(res);
    if (!force && key === resultKey) return;
    resultKey = key;
    for (const c of charts) { try { c.remove(); } catch (_) {} }
    charts = [];
    renderCounters(res);
    renderFunnel(res);
    renderBoard();
    renderFinalists(res);
    renderPortfolio(res);
  }
  function renderAll(force) {
    setStatusPill();
    updateControls();
    renderMsg();
    renderAgents();
    renderLog(force);
    if (force) renderResult(currentResult(), true);
    else {
      const k = keyOf(currentResult());
      if (k !== resultKey) renderResult(currentResult(), true);
      else renderCounters(currentResult()); // verdict text depends on status too
    }
  }

  // ---------- previous runs
  async function loadRuns() {
    if (authFailed) return;
    try {
      const r = await api('/api/lab/runs');
      if (r.status !== 200) return;
      const runs = arr(r.data).filter((x) => x && x.name);
      const sel = $('runs'), cur = sel.value;
      sel.textContent = '';
      sel.append(el('option', { value: '' }, runs.length ? t('load_current') : t('load_none')));
      sel.dataset.empty = runs.length ? '0' : '1';
      sel.options[0].setAttribute('data-i18n', runs.length ? 'load_current' : 'load_none');
      for (const x of runs) {
        const d = new Date(x.modified);
        const when = isNaN(d) ? '' : ' · ' + d.toLocaleString(LOCALE(), { dateStyle: 'short', timeStyle: 'short' });
        sel.append(el('option', { value: String(x.name) }, String(x.name) + when));
      }
      if ([...sel.options].some((o) => o.value === cur)) sel.value = cur;
    } catch (e) { if (e instanceof AuthError) showAuth(); }
  }
  $('runs').addEventListener('change', async (ev) => {
    const name = ev.target.value;
    if (!name) { viewing = null; viewingName = ''; setMsg('controls_idle'); renderAll(false); return; }
    try {
      const r = await api('/api/lab/run/' + encodeURIComponent(name));
      if (r.status !== 200 || !r.data || typeof r.data !== 'object') { setMsg('load_failed', { name, code: r.status }, true); return; }
      viewing = r.data; viewingName = name;
      setMsg('controls_idle');
      renderAll(false);
    } catch (e) { if (e instanceof AuthError) showAuth(); else setMsg('load_failed', { name, code: '—' }, true); }
  });

  // ---------- run
  $('btn-run').addEventListener('click', async () => {
    const seedRaw = parseInt($('seed').value, 10);
    const body = { cost: $('cost').value === 'contract' ? 'contract' : 'bps', seed: Number.isFinite(seedRaw) && seedRaw >= 0 ? seedRaw : 22 };
    $('btn-run').disabled = true;
    try {
      const r = await api('/api/lab/run', { method: 'POST', body: JSON.stringify(body) });
      if (r.status === 409) setMsg('run_conflict', null, true);
      else if (r.status < 200 || r.status >= 300) setMsg('run_failed', { code: r.status }, true);
      else {
        viewing = null; viewingName = ''; $('runs').value = '';
        setMsg('run_started');
      }
    } catch (e) { if (e instanceof AuthError) showAuth(); else setMsg('run_failed', { code: '—' }, true); }
    poll();
  });

  // ---------- polling: 1 s while running, 5 s otherwise
  async function poll() {
    clearTimeout(pollTimer);
    if (authFailed) return;
    try {
      const r = await api('/api/lab/state');
      if (r.status !== 200 || !r.data || typeof r.data !== 'object') throw new Error('HTTP ' + r.status);
      offline = false;
      state = r.data;
      const st = state.status;
      if (st === 'running' && lastStatus !== 'running' && viewing) { viewing = null; viewingName = ''; $('runs').value = ''; }
      if (st === 'done' && lastStatus === 'running') { loadRuns(); if (msg.key === 'run_started') setMsg('controls_idle'); }
      lastStatus = st;
      renderAll(false);
    } catch (e) {
      if (e instanceof AuthError) { showAuth(); setStatusPill(); return; }
      offline = true;
      setStatusPill(); updateControls();
    }
    pollTimer = setTimeout(poll, state && state.status === 'running' && !offline ? 1000 : 5000);
  }

  // ---------- boot
  applyI18n();
  buildAgents();
  buildBoardHead();
  renderAll(true);
  if (!TOKEN && !MOCK) { showAuth(); setStatusPill(); }
  else { poll(); loadRuns(); }
})();

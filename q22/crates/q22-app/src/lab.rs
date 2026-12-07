//! Strategy Lab web app (`q22 lab`): runs the strategy factory (Addendum E) in the background
//! and serves a bilingual (EN/FR) UI. Same security model as the supervision dashboard: binds
//! to 127.0.0.1 by default and every `/api` route needs the session token.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

const LAB_HTML: &str = include_str!("../ui/lab.html");
const LAB_JS: &str = include_str!("../ui/lab.js");
const LAB_CSS: &str = include_str!("../ui/lab.css");
const CHARTS: &str = include_str!("../ui/vendor/lightweight-charts.standalone.production.js");

pub struct Lab {
    pub token: String,
    pub nq: PathBuf,
    pub es: PathBuf,
    pub results: PathBuf,
    pub state: Mutex<Value>,
}

impl Lab {
    fn ratio(p: &std::path::Path) -> PathBuf {
        let s = p.to_string_lossy();
        if s.ends_with("_c1_1m.csv") { PathBuf::from(s.replace("_c1_1m.csv", "_c1_1m_ratio.csv")) } else { p.to_path_buf() }
    }
    fn data_check(&self) -> (bool, String) {
        let need = [self.nq.clone(), self.es.clone(), Self::ratio(&self.nq), Self::ratio(&self.es)];
        let missing: Vec<String> = need.iter().filter(|p| !p.exists()).map(|p| p.display().to_string()).collect();
        if missing.is_empty() {
            (true, String::new())
        } else {
            (false, format!("Missing data: {}. Build it with: q22 databento --input \"../NQ DATA/glbx-mdp3-20100606-20260709.ohlcv-1m.csv\" --root NQ --out data/databento/NQ_c1_1m.csv (repeat for ES, and with --adjust ratio --out …_ratio.csv).", missing.join(", ")))
        }
    }
}

struct Rep<'a>(&'a Lab);

impl q22_research::factory::Reporter for Rep<'_> {
    fn phase(&self, agent: &str, progress: f64) {
        let mut s = self.0.state.lock().unwrap();
        s["phase"] = json!(agent);
        s["progress"] = json!(progress);
    }
    fn log(&self, agent: &str, en: String, fr: String) {
        let mut s = self.0.state.lock().unwrap();
        if let Some(a) = s["log"].as_array_mut() {
            a.push(json!({"t": chrono::Utc::now(), "agent": agent, "en": en, "fr": fr}));
        }
    }
}

#[derive(Deserialize)]
struct TokenQ {
    token: Option<String>,
}

fn authorized(lab: &Lab, headers: &HeaderMap, q: &TokenQ) -> bool {
    let bearer = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(|v| v.to_string());
    bearer.or_else(|| q.token.clone()).as_deref() == Some(lab.token.as_str())
}

fn deny() -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({"error": "missing or wrong token — open the URL printed in the terminal"}))).into_response()
}

fn asset(ct: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

async fn state(State(lab): State<Arc<Lab>>, headers: HeaderMap, Query(q): Query<TokenQ>) -> Response {
    if !authorized(&lab, &headers, &q) {
        return deny();
    }
    let (ok, hint) = lab.data_check();
    let mut s = lab.state.lock().unwrap().clone();
    s["data_ok"] = json!(ok);
    s["data_hint"] = json!(hint);
    Json(s).into_response()
}

#[derive(Deserialize)]
struct RunReq {
    cost: Option<String>,
    seed: Option<u64>,
}

async fn run(State(lab): State<Arc<Lab>>, headers: HeaderMap, Query(q): Query<TokenQ>, Json(req): Json<RunReq>) -> Response {
    if !authorized(&lab, &headers, &q) {
        return deny();
    }
    let cost = req.cost.unwrap_or_else(|| "bps".into());
    if cost != "bps" && cost != "contract" {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "cost must be bps or contract"}))).into_response();
    }
    let seed = req.seed.unwrap_or(22);
    {
        let mut s = lab.state.lock().unwrap();
        if s["status"] == "running" {
            return (StatusCode::CONFLICT, Json(json!({"error": "a run is already going"}))).into_response();
        }
        *s = json!({"status": "running", "phase": "scout", "progress": 0.0, "log": [], "error": null, "result": null});
    }
    let lab2 = lab.clone();
    tokio::task::spawn_blocking(move || {
        let lab = lab2;
        let rep = Rep(&lab);
        q22_research::factory::Reporter::log(&rep, "backtester", format!("Loading 16 years of 1-minute NQ and ES ({} prices)…", if cost == "bps" { "ratio-adjusted" } else { "Panama-adjusted" }), format!("Chargement de 16 ans de NQ et ES en 1 minute (prix ajustés {})…", if cost == "bps" { "par ratio" } else { "Panama" }));
        let pair = if cost == "bps" {
            q22_research::pair::Pair::load(&Lab::ratio(&lab.nq), &Lab::ratio(&lab.es)).map(|mut p| {
                p.cost = q22_research::sim::CostModel::Bps(q22_research::sim::BPS_TODAY);
                p
            })
        } else {
            q22_research::pair::Pair::load(&lab.nq, &lab.es)
        };
        let outcome = pair.map(|p| {
            let mut res = q22_research::factory::run(&p, &cost, seed, &rep);
            let run_id = chrono::Utc::now().format("%Y%m%d_%H%M%S").to_string();
            res["run_id"] = json!(run_id);
            let _ = std::fs::create_dir_all(&lab.results);
            let _ = std::fs::write(lab.results.join(format!("factory_{run_id}.json")), serde_json::to_string(&res).unwrap_or_default());
            res
        });
        let mut s = lab.state.lock().unwrap();
        match outcome {
            Ok(res) => {
                s["status"] = json!("done");
                s["progress"] = json!(1.0);
                s["result"] = res;
            }
            Err(e) => {
                s["status"] = json!("error");
                s["error"] = json!(format!("{e:#}"));
            }
        }
    });
    Json(json!({"ok": true})).into_response()
}

async fn runs(State(lab): State<Arc<Lab>>, headers: HeaderMap, Query(q): Query<TokenQ>) -> Response {
    if !authorized(&lab, &headers, &q) {
        return deny();
    }
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(&lab.results) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("factory_") && name.ends_with(".json") {
                let modified = e.metadata().ok().and_then(|m| m.modified().ok()).map(chrono::DateTime::<chrono::Utc>::from);
                out.push(json!({"name": name, "modified": modified}));
            }
        }
    }
    out.sort_by(|a, b| b["name"].as_str().cmp(&a["name"].as_str()));
    Json(Value::Array(out)).into_response()
}

async fn run_file(State(lab): State<Arc<Lab>>, headers: HeaderMap, Query(q): Query<TokenQ>, Path(name): Path<String>) -> Response {
    if !authorized(&lab, &headers, &q) {
        return deny();
    }
    if !name.starts_with("factory_") || !name.ends_with(".json") || name.contains('/') || name.contains("..") {
        return (StatusCode::BAD_REQUEST, "bad name").into_response();
    }
    match std::fs::read(lab.results.join(&name)) {
        Ok(b) => ([(header::CONTENT_TYPE, "application/json")], b).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "no such run").into_response(),
    }
}

pub fn router(lab: Arc<Lab>) -> Router {
    Router::new()
        .route("/", get(|Query(q): Query<TokenQ>| async move { Redirect::to(&format!("/lab?token={}", q.token.unwrap_or_default())) }))
        .route("/lab", get(|| async { Html(LAB_HTML) }))
        .route("/lab.js", get(|| async { asset("text/javascript; charset=utf-8", LAB_JS) }))
        .route("/lab.css", get(|| async { asset("text/css; charset=utf-8", LAB_CSS) }))
        .route("/vendor/lightweight-charts.js", get(|| async { asset("text/javascript; charset=utf-8", CHARTS) }))
        .route("/api/lab/state", get(state))
        .route("/api/lab/run", post(run))
        .route("/api/lab/runs", get(runs))
        .route("/api/lab/run/{name}", get(run_file))
        .with_state(lab)
}

pub async fn serve(lab: Arc<Lab>, bind: &str) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(bind).await?;
    println!("\n  q22 Strategy Lab → http://{bind}/lab?token={}\n  (open it in Chrome; the token protects the API)\n", lab.token);
    axum::serve(listener, router(lab)).await?;
    Ok(())
}

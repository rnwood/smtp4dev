//! Message analysis: bundled Rspamd/Harper WASI scanners, server-side HTML checks (Boa JS
//! engine), unified runner and background queue semantics matching PR #2201.
use crate::config::{ServerOptions, DEFAULT_APPSETTINGS};
use crate::db::{MessageDb, SpamUpdate};
use crate::mime;
use crate::model::*;
use crate::serverlog::ServerLog;
use anyhow::{anyhow, bail, Context, Result};
use boa_engine::{js_string, Context as JsContext, JsString, JsValue, Source};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;
use uuid::Uuid;
use wasmtime::{Engine, Linker, Module, Store};
use wasmtime_wasi::I32Exit;
use wasmtime_wasi::cli::{InputFile, OutputFile};
use wasmtime_wasi::p1::{self, WasiP1Ctx};
use wasmtime_wasi::{FsPerms, WasiCtxBuilder};

pub const ANALYSIS_STAGE: &str = "MessageAnalysis";

// ---------------------------------------------------------------------------
// WASI scanning helpers
// ---------------------------------------------------------------------------

struct RspamdInner {
    engine: Engine,
    module: Module,
    linker: Linker<WasiP1Ctx>,
    runtime_dir: PathBuf,
    config_path: String,
    semaphore: Arc<Semaphore>,
}

pub struct RspamdService {
    inner: Option<Arc<RspamdInner>>,
    temp_dir: Option<PathBuf>,
    pub is_available: bool,
}

#[derive(Debug, Clone, Default)]
pub struct RspamdScanResult {
    pub score: f64,
    pub threshold: f64,
    pub thresholds: BTreeMap<String, f64>,
    pub action: String,
    pub is_spam: bool,
    pub rules: Vec<String>,
    pub symbols: Vec<SpamSymbol>,
}

impl RspamdService {
    pub fn new(custom_config_path: &str, log: &ServerLog) -> Self {
        let mut svc = Self { inner: None, temp_dir: None, is_available: false };
        match Self::find_runtime() {
            Some((wasm, runtime)) => {
                match prepare_runtime_directory(&runtime, custom_config_path, log) {
                    Ok((prepared_runtime, config_path, temp)) => {
                        svc.temp_dir = temp;
                        match Self::build_inner(&wasm, &prepared_runtime, &config_path) {
                            Ok(inner) => { svc.inner = Some(Arc::new(inner)); svc.is_available = true; }
                            Err(e) => {
                                log.warn(ANALYSIS_STAGE, format!("Failed to initialise bundled Rspamd WASI runtime; spam scoring will be skipped: {e}"));
                                svc.cleanup();
                            }
                        }
                    }
                    Err(e) => {
                        log.warn(ANALYSIS_STAGE, format!("Failed to prepare Rspamd WASI runtime; spam scoring will be skipped: {e}"));
                    }
                }
            }
            None => log.info(ANALYSIS_STAGE, "Bundled Rspamd WASI runtime not found; spam scoring will be skipped"),
        }
        svc
    }

    pub fn cleanup(&mut self) {
        if let Some(t) = self.temp_dir.take() {
            let _ = std::fs::remove_dir_all(t);
        }
    }

    fn build_inner(wasm: &Path, runtime_dir: &Path, config: &str) -> Result<RspamdInner> {
        if !wasm.is_file() { bail!("Rspamd WASI module not found: {}", wasm.display()); }
        if !runtime_dir.is_dir() { bail!("Rspamd WASI runtime directory not found: {}", runtime_dir.display()); }
        let mut config_engine = wasmtime::Config::new();
        config_engine.wasm_exceptions(true);
        let engine = Engine::new(&config_engine)?;
        let module = Module::from_file(&engine, wasm)?;
        let mut linker = Linker::<WasiP1Ctx>::new(&engine);
        p1::add_to_linker_sync(&mut linker, |t| t)?;
        let conc = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 4) as usize;
        Ok(RspamdInner {
            engine,
            module,
            linker,
            runtime_dir: runtime_dir.to_path_buf(),
            config_path: config.to_string(),
            semaphore: Arc::new(Semaphore::new(conc)),
        })
    }

    pub fn find_runtime() -> Option<(PathBuf, PathBuf)> {
        let mut candidates = Vec::new();
        if let Ok(dir) = std::env::var("SMTP4DEV_RSPAMD_WASI_DIR") { if !dir.trim().is_empty() { candidates.push(PathBuf::from(dir)); } }
        if let Ok(exe) = std::env::current_exe() { if let Some(p) = exe.parent() { candidates.push(p.join("rspamd-wasi")); } }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("rspamd-wasi"));
            candidates.push(cwd.join("assets").join("rspamd-wasi"));
        }
        candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rspamd-wasi"));
        for dir in candidates {
            let wasm = dir.join("rspamd-wasi-scan.wasm");
            let runtime = dir.join("runtime");
            if wasm.is_file() && runtime.is_dir() {
                return Some((std::fs::canonicalize(&wasm).unwrap_or(wasm), std::fs::canonicalize(&runtime).unwrap_or(runtime)));
            }
        }
        None
    }

    pub async fn check(&self, data: &[u8]) -> Result<Option<RspamdScanResult>> {
        let Some(inner) = self.inner.clone() else { return Ok(None) };
        let permit = inner.semaphore.clone().acquire_owned().await?;
        let data = data.to_vec();
        let json = tokio::task::spawn_blocking(move || { let _permit = permit; inner.scan_rspamd(&data) }).await??;
        Ok(Some(parse_rspamd_response(&json)?))
    }

    pub fn score_update(result: &RspamdScanResult) -> SpamUpdate {
        SpamUpdate {
            score: Some(result.score),
            threshold: Some(result.threshold),
            is_spam: Some(result.is_spam),
            action: Some(result.action.clone()),
            rules: Some(serde_json::to_string(&result.rules).unwrap_or_else(|_| "[]".into())),
            symbols: Some(serde_json::to_string(&result.symbols).unwrap_or_else(|_| "[]".into())),
            thresholds: Some(serde_json::to_string(&result.thresholds).unwrap_or_else(|_| "{}".into())),
        }
    }
}

impl RspamdInner {
    fn scan_rspamd(&self, data: &[u8]) -> Result<String> {
        let temp_dir = std::env::temp_dir().join("smtp4dev-rspamd-wasm").join(Uuid::new_v4().simple().to_string());
        std::fs::create_dir_all(&temp_dir)?;
        let result = (|| -> Result<String> {
            let input = temp_dir.join("message.eml");
            let output = temp_dir.join("result.json");
            let stderr = temp_dir.join("stderr.log");
            std::fs::write(&input, data)?;
            let args = vec![
                "rspamd-wasi-scan".to_string(),
                "--config".into(), self.config_path.clone(),
                "--from".into(), "".into(),
                "--rcpt".into(), "".into(),
                "--helo".into(), "".into(),
                "--ip".into(), "127.0.0.1".into(),
                "--hostname".into(), "".into(),
                "--queue-id".into(), "".into(),
            ];
            let mut builder = WasiCtxBuilder::new();
            builder.args(&args);
            builder.stdin(InputFile::new(std::fs::File::open(&input)?));
            builder.stdout(OutputFile::new(std::fs::File::create(&output)?));
            builder.stderr(OutputFile::new(std::fs::File::create(&stderr)?));
            builder.preopened_dir(&self.runtime_dir, "/", FsPerms::ReadOnly)?;
            let wasi = builder.build_p1();
            let mut store = Store::new(&self.engine, wasi);
            let instance = self.linker.instantiate(&mut store, &self.module)?;
            let start = instance.get_typed_func::<(), ()>(&mut store, "_start").map_err(|_| anyhow!("Rspamd WASI module exports no _start"))?;
            let call = start.call(&mut store, ());
            let exit_code = match call {
                Ok(()) => 0,
                Err(e) => match e.downcast_ref::<I32Exit>() {
                    Some(code) => code.0,
                    None => return Err(anyhow!("Rspamd WASI scan failed: {e}\n{}", read_stderr(&stderr))),
                },
            };
            if exit_code != 0 {
                bail!("Rspamd WASI scan failed (exit {exit_code}): {}\n{}", "process exited", read_stderr(&stderr));
            }
            if !output.is_file() { bail!("Rspamd WASI scan produced no output"); }
            let json = std::fs::read_to_string(&output)?.trim().to_string();
            if json.is_empty() { bail!("Rspamd WASI scan returned an empty result.\n{}", read_stderr(&stderr)); }
            serde_json::from_str::<Value>(&json).context("Rspamd output was not valid JSON")?;
            Ok(json)
        })();
        let _ = std::fs::remove_dir_all(&temp_dir);
        result
    }
}

fn read_stderr(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else { return String::new() };
    let text = text.trim().to_string();
    if text.chars().count() > 4000 {
        text.chars().skip(text.chars().count() - 4000).collect()
    } else { text }
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

fn prepare_runtime_directory(bundled: &Path, custom: &str, log: &ServerLog) -> Result<(PathBuf, String, Option<PathBuf>)> {
    const DEFAULT_CONFIG: &str = "/usr/local/etc/rspamd/rspamd.conf";
    if custom.trim().is_empty() {
        return Ok((bundled.to_path_buf(), DEFAULT_CONFIG.into(), None));
    }
    let Ok(full) = std::fs::canonicalize(custom) else {
        log.warn(ANALYSIS_STAGE, format!("Spam scoring config path '{custom}' does not exist; using bundled default"));
        return Ok((bundled.to_path_buf(), DEFAULT_CONFIG.into(), None));
    };
    if !full.is_file() && !full.is_dir() {
        log.warn(ANALYSIS_STAGE, format!("Spam scoring config path '{}' does not exist; using bundled default", full.display()));
        return Ok((bundled.to_path_buf(), DEFAULT_CONFIG.into(), None));
    }
    let temp_root = std::env::temp_dir().join("smtp4dev-rspamd-config").join(Uuid::new_v4().simple().to_string());
    let res = (|| -> Result<()> {
        copy_dir_all(bundled, &temp_root)?;
        let config_dir = temp_root.join("usr").join("local").join("etc").join("rspamd");
        if full.is_file() {
            std::fs::create_dir_all(&config_dir)?;
            std::fs::copy(&full, config_dir.join("rspamd.conf"))?;
        } else {
            let nested = full.join("usr").join("local").join("etc").join("rspamd");
            if nested.is_dir() { copy_dir_all(&full, &temp_root)?; } else { copy_dir_all(&full, &config_dir)?; }
        }
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&temp_root);
        return Err(e);
    }
    Ok((temp_root.clone(), DEFAULT_CONFIG.into(), Some(temp_root)))
}

fn json_f64(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

pub fn parse_rspamd_response(json: &str) -> Result<RspamdScanResult> {
    let root: Value = serde_json::from_str(json)?;
    let score = json_f64(root.get("score"));
    let required = json_f64(root.get("required_score"));
    let mut thresholds = BTreeMap::new();
    if let Some(Value::Object(obj)) = root.get("thresholds") {
        for (k, v) in obj {
            if let Value::Number(n) = v {
                if let Some(f) = n.as_f64() { thresholds.insert(k.clone(), f); }
            }
        }
    }
    let threshold = *thresholds.iter().find(|(k, _)| k.eq_ignore_ascii_case("add header")).map(|(_, v)| v).unwrap_or(&required);
    let action = root.get("action").and_then(Value::as_str).unwrap_or("").to_string();
    let is_skipped = root.get("is_skipped").and_then(Value::as_bool).unwrap_or(false);
    let mut symbols = Vec::new();
    if let Some(Value::Object(obj)) = root.get("symbols") {
        for (name, val) in obj {
            let (symbol_score, description) = match val {
                Value::Object(o) => (json_f64(o.get("score")), o.get("description").and_then(Value::as_str).unwrap_or("").to_string()),
                _ => (0.0, String::new()),
            };
            if symbol_score.abs() > 0.0001 {
                symbols.push(SpamSymbol { name: name.clone(), score: symbol_score, description });
            }
        }
    }
    symbols.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let action_lower = action.to_ascii_lowercase();
    let mut is_spam = !is_skipped && matches!(action_lower.as_str(), "add header" | "rewrite subject" | "reject" | "soft reject");
    if action.is_empty() {
        is_spam = score >= threshold && threshold > 0.0;
    }
    let rules: Vec<String> = symbols.iter().map(|s| s.name.clone()).collect();
    Ok(RspamdScanResult { score, threshold, thresholds, action, is_spam, rules, symbols })
}

// ---------------------------------------------------------------------------
// Harper grammar WASI scanner
// ---------------------------------------------------------------------------

pub struct HarperService {
    engine: Engine,
    module: Module,
    linker: Linker<WasiP1Ctx>,
    semaphore: Arc<Semaphore>,
    pub is_available: bool,
}

impl HarperService {
    pub fn new(log: &ServerLog) -> Option<Self> {
        let Some(wasm) = Self::find_runtime() else {
            log.info(ANALYSIS_STAGE, "Bundled Harper WASI runtime not found; grammar checking will be skipped");
            return None;
        };
        match Self::build(&wasm) {
            Ok(s) => Some(s),
            Err(e) => {
                log.warn(ANALYSIS_STAGE, format!("Failed to initialise bundled Harper WASI runtime; grammar checking will be skipped: {e}"));
                None
            }
        }
    }

    fn build(wasm: &Path) -> Result<Self> {
        let mut config_engine = wasmtime::Config::new();
        config_engine.wasm_exceptions(true);
        let engine = Engine::new(&config_engine)?;
        let module = Module::from_file(&engine, wasm)?;
        let mut linker = Linker::<WasiP1Ctx>::new(&engine);
        p1::add_to_linker_sync(&mut linker, |t| t)?;
        let conc = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 4) as usize;
        Ok(Self { engine, module, linker, semaphore: Arc::new(Semaphore::new(conc)), is_available: true })
    }

    pub fn find_runtime() -> Option<PathBuf> {
        let mut candidates = Vec::new();
        if let Ok(dir) = std::env::var("SMTP4DEV_HARPER_WASI_DIR") { if !dir.trim().is_empty() { candidates.push(PathBuf::from(dir)); } }
        if let Ok(exe) = std::env::current_exe() { if let Some(p) = exe.parent() { candidates.push(p.join("harper-wasi")); } }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("harper-wasi"));
            candidates.push(cwd.join("assets").join("harper-wasi"));
        }
        candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/harper-wasi"));
        for dir in candidates {
            let wasm = dir.join("harper-wasi-scan.wasm");
            if wasm.is_file() { return Some(wasm); }
        }
        None
    }

    pub async fn check(&self, text: &str, dialect: &str) -> Result<HarperScanResult> {
        if text.trim().is_empty() {
            return Ok(HarperScanResult { status: "complete".into(), error: None, lints: Vec::new(), count: 0 });
        }
        let _permit = self.semaphore.acquire().await?;
        let text = text.to_string();
        let dialect = if dialect.trim().is_empty() { "american".to_string() } else { dialect.to_string() };
        let engine = self.engine.clone();
        let module = self.module.clone();
        let linker = self.linker.clone();
        let json = tokio::task::spawn_blocking(move || scan_harper_blocking(&engine, &module, &linker, &text, &dialect)).await??;
        Ok(parse_harper_response(&json))
    }
}

fn scan_harper_blocking(engine: &Engine, module: &Module, linker: &Linker<WasiP1Ctx>, text: &str, dialect: &str) -> Result<String> {
    let temp_dir = std::env::temp_dir().join("smtp4dev-harper-wasm").join(Uuid::new_v4().simple().to_string());
    std::fs::create_dir_all(&temp_dir)?;
    let result = (|| -> Result<String> {
        let input = temp_dir.join("input.txt");
        let output = temp_dir.join("result.json");
        let stderr = temp_dir.join("stderr.log");
        std::fs::write(&input, text.as_bytes())?;
        let args = vec!["harper-wasi-scan".to_string(), "--dialect".into(), dialect.to_string()];
        let mut builder = WasiCtxBuilder::new();
        builder.args(&args);
        builder.stdin(InputFile::new(std::fs::File::open(&input)?));
        builder.stdout(OutputFile::new(std::fs::File::create(&output)?));
        builder.stderr(OutputFile::new(std::fs::File::create(&stderr)?));
        let wasi = builder.build_p1();
        let mut store = Store::new(engine, wasi);
        let instance = linker.instantiate(&mut store, module)?;
        let start = instance.get_typed_func::<(), ()>(&mut store, "_start").map_err(|_| anyhow!("Harper WASI module exports no _start"))?;
        let call = start.call(&mut store, ());
        let exit_code = match call {
            Ok(()) => 0,
            Err(e) => match e.downcast_ref::<I32Exit>() {
                Some(code) => code.0,
                None => bail!("Harper WASI check failed: {e}\n{}", read_stderr(&stderr)),
            },
        };
        if exit_code != 0 { bail!("Harper WASI check failed (exit {exit_code}): {}\n{}", "process exited", read_stderr(&stderr)); }
        if !output.is_file() { bail!("Harper WASI check produced no output"); }
        let json = std::fs::read_to_string(&output)?.trim().to_string();
        if json.is_empty() { bail!("Harper WASI check returned an empty result.\n{}", read_stderr(&stderr)); }
        Ok(json)
    })();
    let _ = std::fs::remove_dir_all(&temp_dir);
    result
}

pub fn parse_harper_response(json: &str) -> HarperScanResult {
    let Ok(root) = serde_json::from_str::<Value>(json) else {
        return HarperScanResult { status: "complete".into(), error: None, lints: Vec::new(), count: 0 };
    };
    let mut lints = Vec::new();
    if let Some(arr) = root.get("lints").and_then(Value::as_array) {
        for item in arr {
            let suggestions = item.get("suggestions").and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default();
            lints.push(HarperLint {
                message: item.get("message").and_then(Value::as_str).unwrap_or("").into(),
                kind: item.get("kind").and_then(Value::as_str).unwrap_or("").into(),
                problem_text: item.get("problem_text").and_then(Value::as_str).unwrap_or("").into(),
                suggestions,
                start: item.get("start").and_then(Value::as_i64).unwrap_or(0) as i32,
                end: item.get("end").and_then(Value::as_i64).unwrap_or(0) as i32,
            });
        }
    }
    let count = lints.len() as i32;
    HarperScanResult { status: "complete".into(), error: None, lints, count }
}

// ---------------------------------------------------------------------------
// Server-side HTML compatibility / validation via Boa running html-validate + doiuse-email
// ---------------------------------------------------------------------------


async fn run_big_stack<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("smtp4dev-html-checks".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || { let _ = tx.send(f()); })
        .map_err(|e| anyhow!("Failed to spawn HTML checks thread: {e}"))?;
    rx.await.map_err(|e| anyhow!("HTML checks thread failed: {e}"))?
}

const HTML_CHECKS_BUNDLE: &str = include_str!("../../../assets/html-checks/server-checks.bundle.js");
const SHIM: &str = r#"var console = { log(){}, warn(){}, error(){}, debug(){}, info(){} };
var process = { env: {}, version: '', platform: 'browser', nextTick: function(fn){ fn(); } };
var performance = { now: function(){ return Date.now(); } };
// ES2023 change-array-by-copy and grouping helpers used by the html-validate bundle;
// Boa 0.22 does not implement these yet.
if (typeof Array.prototype.toSorted !== "function") Object.defineProperty(Array.prototype, "toSorted", { value: function(compareFn){ var copy = Array.prototype.slice.call(this); copy.sort(compareFn); return copy; }, writable: true, configurable: true });
if (typeof Array.prototype.toReversed !== "function") Object.defineProperty(Array.prototype, "toReversed", { value: function(){ return Array.prototype.slice.call(this).reverse(); }, writable: true, configurable: true });
if (typeof Array.prototype.toSpliced !== "function") Object.defineProperty(Array.prototype, "toSpliced", { value: function(){ var copy = Array.prototype.slice.call(this); Array.prototype.splice.apply(copy, arguments); return copy; }, writable: true, configurable: true });
if (typeof Array.prototype.with !== "function") Object.defineProperty(Array.prototype, "with", { value: function(index, value){ var copy = Array.prototype.slice.call(this); var i = index < 0 ? copy.length + index : index; copy[i] = value; return copy; }, writable: true, configurable: true });
if (typeof Object.groupBy !== "function") Object.groupBy = function(items, callback){ var out = Object.create(null); var n = 0; for (var item of items) { var key = callback(item, n++); if (!Object.prototype.hasOwnProperty.call(out, key)) out[key] = []; out[key].push(item); } return out; };
if (typeof Map.groupBy !== "function") Map.groupBy = function(items, callback){ var out = new Map(); var n = 0; for (var item of items) { var key = callback(item, n++); if (!out.has(key)) out.set(key, []); out.get(key).push(item); } return out; };
"#;

#[derive(Clone, Default)]
pub struct HtmlChecksService;

impl HtmlChecksService {
    pub async fn check_compatibility(&self, html: &str) -> Result<Vec<HtmlCompatibilityWarning>> {
        let html = html.to_string();
        let json = run_big_stack(move || -> Result<String> {
            let mut ctx = JsContext::default();
            let source = format!("{SHIM}\n{HTML_CHECKS_BUNDLE}");
            ctx.eval(Source::from_bytes(source.as_bytes())).map_err(|e| anyhow!("HTML checks bundle failed: {e}"))?;
            let global = ctx.global_object();
            let checks = global.get(js_string!("smtp4devChecks"), &mut ctx).map_err(|e| anyhow!("smtp4devChecks missing: {e}"))?;
            let checks_obj = checks.as_object().ok_or_else(|| anyhow!("smtp4devChecks is not an object"))?;
            let func = checks_obj.get(js_string!("checkCompatibility"), &mut ctx).map_err(|e| anyhow!("checkCompatibility missing: {e}"))?;
            let func = func.as_object().ok_or_else(|| anyhow!("checkCompatibility not callable"))?;
            let arg = JsValue::from(JsString::from(html.as_str()));
            let res = func.call(&JsValue::undefined(), &[arg], &mut ctx).map_err(|e| anyhow!("checkCompatibility failed: {e}"))?;
            let s = res.as_string().ok_or_else(|| anyhow!("checkCompatibility returned non-string"))?.to_std_string_escaped();
            Ok(s)
        }).await?;
        // Bundle returns grouped items with {type, feature, message, url, browsers, isError}
        let arr: Vec<HtmlCompatibilityWarning> = serde_json::from_str(&json).unwrap_or_default();
        Ok(arr)
    }

    pub async fn validate_html(&self, html: &str, config_json: &str) -> Result<Value> {
        let html = html.to_string();
        let config = if config_json.trim().is_empty() { "{}".to_string() } else { config_json.to_string() };
        let json = run_big_stack(move || -> Result<String> {
            let mut ctx = JsContext::default();
            let source = format!("{SHIM}\n{HTML_CHECKS_BUNDLE}");
            ctx.eval(Source::from_bytes(source.as_bytes())).map_err(|e| anyhow!("HTML checks bundle failed: {e}"))?;
            let global = ctx.global_object();
            let checks = global.get(js_string!("smtp4devChecks"), &mut ctx).map_err(|e| anyhow!("smtp4devChecks missing: {e}"))?;
            let checks_obj = checks.as_object().ok_or_else(|| anyhow!("smtp4devChecks is not an object"))?;
            let func = checks_obj.get(js_string!("validateHtml"), &mut ctx).map_err(|e| anyhow!("validateHtml missing: {e}"))?;
            let func = func.as_object().ok_or_else(|| anyhow!("validateHtml not callable"))?;
            let args = [JsValue::from(JsString::from(html.as_str())), JsValue::from(JsString::from(config.as_str()))];
            let res = func.call(&JsValue::undefined(), &args, &mut ctx).map_err(|e| anyhow!("validateHtml failed: {e}"))?;
            Ok(res.as_string().ok_or_else(|| anyhow!("validateHtml returned non-string"))?.to_std_string_escaped())
        }).await?;
        let v: Value = serde_json::from_str(&json).unwrap_or_else(|_| Value::Array(Vec::new()));
        Ok(v)
    }
}

// ---------------------------------------------------------------------------
// Unified analysis runner
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct AnalysisResult {
    pub summary: AnalysisSummary,
    pub results: MessageAnalysisResults,
}

#[derive(Clone)]
pub struct AnalysisServices {
    pub rspamd: Option<Arc<RspamdService>>,
    pub harper: Option<Arc<HarperService>>,
    pub html: HtmlChecksService,
}

fn build_category(status: &str, count: i32, summary: Option<String>, details: Vec<String>) -> AnalysisCategorySummary {
    AnalysisCategorySummary {
        status: status.into(),
        count,
        summary,
        details: details.into_iter().filter(|d| !d.trim().is_empty()).take(5).collect(),
    }
}

fn status_or_default(s: &str) -> String {
    if s.trim().is_empty() { "pending".into() } else { s.into() }
}

pub fn build_summary(checks: &MessageAnalysisChecks) -> AnalysisSummary {
    let mut categories = BTreeMap::new();
    let mut total = 0;

    // mime
    let wc = checks.mime.warnings.len() as i32;
    total += wc;
    categories.insert("mime".into(), build_category("complete", wc, None, checks.mime.warnings.iter().map(|w| w.details.clone()).collect()));

    // spam
    let spam_failed = checks.spam.status == "failed";
    let spam_count = if checks.spam.status == "complete" && checks.spam.is_spam == Some(true) { 1 } else { 0 } + if spam_failed { 1 } else { 0 };
    let spam_summary = match checks.spam.status.as_str() {
        "complete" => Some(format!("Score {:.1} (threshold {:.1}): {}", checks.spam.score.unwrap_or(0.0), checks.spam.threshold.unwrap_or(0.0), if checks.spam.is_spam == Some(true) { "spam" } else { "not spam" })),
        "disabled" => Some("Spam scoring disabled".into()),
        "skipped" => Some("Spam scoring unavailable".into()),
        "failed" => Some("Spam scoring failed".into()),
        _ => None,
    };
    let mut spam_details = Vec::new();
    if checks.spam.status == "complete" {
        if let Some(a) = checks.spam.action.as_ref().filter(|a| !a.trim().is_empty()) { spam_details.push(format!("Action: {a}")); }
        if !checks.spam.rules.is_empty() { spam_details.push(format!("Symbols: {}", checks.spam.rules.iter().take(5).cloned().collect::<Vec<_>>().join(", "))); }
    }
    if spam_failed { spam_details.push("The spam scoring check failed.".into()); }
    total += spam_count;
    categories.insert("spam".into(), build_category(&status_or_default(&checks.spam.status), spam_count, spam_summary, spam_details));

    // grammar
    let grammar_failed = checks.grammar.status == "failed";
    let mut grammar_details: Vec<String> = checks.grammar.lints.iter().map(|l| {
        let kind = if l.kind.trim().is_empty() { "Grammar" } else { l.kind.trim() };
        let text = if l.problem_text.trim().is_empty() { String::new() } else { format!(" ({})", l.problem_text) };
        format!("{kind}: {}{text}", l.message)
    }).collect();
    if grammar_failed { grammar_details.push("The grammar check failed.".into()); }
    let grammar_count = checks.grammar.lints.len() as i32 + if grammar_failed { 1 } else { 0 };
    total += grammar_count;
    categories.insert("grammar".into(), build_category(&status_or_default(&checks.grammar.status), grammar_count, None, grammar_details));

    // html compatibility
    let compat_failed = checks.html_compatibility.status == "failed";
    let mut compat_details: Vec<String> = checks.html_compatibility.warnings.iter().map(|w| w.get_message()).collect();
    if compat_failed { compat_details.push("The HTML compatibility check failed.".into()); }
    let compat_count = checks.html_compatibility.warnings.len() as i32 + if compat_failed { 1 } else { 0 };
    total += compat_count;
    categories.insert("htmlCompatibility".into(), build_category(&status_or_default(&checks.html_compatibility.status), compat_count, None, compat_details));

    // html validation
    let val_failed = checks.html_validation.status == "failed";
    let messages = checks.html_validation.messages.as_ref().and_then(Value::as_array).cloned().unwrap_or_default();
    let mut val_details: Vec<String> = messages.iter().filter_map(|m| m.get("message").and_then(Value::as_str).map(String::from).filter(|s| !s.trim().is_empty())).collect();
    if val_failed { val_details.push("The HTML validation check failed.".into()); }
    let val_count = messages.len() as i32 + if val_failed { 1 } else { 0 };
    total += val_count;
    categories.insert("htmlValidation".into(), build_category(&status_or_default(&checks.html_validation.status), val_count, None, val_details));

    let statuses: Vec<&str> = [&checks.mime.status, &checks.spam.status, &checks.grammar.status, &checks.html_compatibility.status, &checks.html_validation.status].iter().map(|s| s.as_str()).collect();
    let any_failed = statuses.contains(&"failed");
    let any_complete = statuses.contains(&"complete");
    let status = if !any_failed { "complete" } else if any_complete { "partial" } else { "failed" };
    AnalysisSummary { status: status.into(), warning_count: total, categories }
}

fn format_score(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.1}")).unwrap_or_else(|| "-".into())
}

fn fmt_html_warning_for_finding(w: &HtmlCompatibilityWarning) -> Value {
    serde_json::to_value(w).unwrap_or(Value::Null)
}

pub async fn run_analysis(message: &MessageDb, options: &ServerOptions, services: &AnalysisServices, log: &ServerLog) -> AnalysisResult {
    let mut checks = MessageAnalysisChecks::default();
    let mut findings: Vec<AnalysisFinding> = Vec::new();
    let api_message = mime::build_message_dto(message);

    // MIME check (always complete)
    checks.mime.status = "complete".into();
    let mut mime_warnings = api_message.warnings.clone();
    fn collect_part_warnings(parts: &[MessageEntitySummary], out: &mut Vec<MessageWarning>) {
        for p in parts {
            out.extend(p.warnings.iter().cloned());
            collect_part_warnings(&p.child_parts, out);
        }
    }
    collect_part_warnings(&api_message.parts, &mut mime_warnings);
    for w in &mime_warnings {
        if w.details.trim().is_empty() { continue; }
        checks.mime.warnings.push(w.clone());
        findings.push(AnalysisFinding { category: "mime".into(), severity: "warning".into(), title: "MIME warning".into(), detail: w.details.clone(), data: None });
    }

    // Spam
    if !options.spam_scoring_enabled {
        checks.spam.status = "disabled".into();
    } else if services.rspamd.as_ref().map(|r| r.is_available).unwrap_or(false) && !message.data.is_empty() {
        match services.rspamd.as_ref().unwrap().check(&message.data).await {
            Ok(Some(r)) => {
                checks.spam = SpamAnalysisCheck {
                    status: "complete".into(),
                    score: Some(r.score),
                    threshold: Some(r.threshold),
                    thresholds: r.thresholds.clone(),
                    is_spam: Some(r.is_spam),
                    action: Some(r.action.clone()),
                    rules: r.rules.clone(),
                    symbols: r.symbols.clone(),
                };
            }
            Ok(None) => checks.spam.status = "skipped".into(),
            Err(e) => { log.warn(ANALYSIS_STAGE, format!("Spam scoring failed for message {}: {e}", message.id)); checks.spam.status = "failed".into(); }
        }
    } else {
        checks.spam.status = "skipped".into();
    }
    if checks.spam.status == "complete" && checks.spam.is_spam == Some(true) {
        let mut detail = format!("Score {} (threshold {})", format_score(checks.spam.score), format_score(checks.spam.threshold));
        if let Some(a) = checks.spam.action.as_ref().filter(|a| !a.trim().is_empty()) { detail.push_str(&format!(", action: {a}")); }
        findings.push(AnalysisFinding { category: "spam".into(), severity: "warning".into(), title: "Message classified as spam".into(), detail, data: None });
    }

    // Grammar
    let text_for_grammar = grammar_text_text(&message, &api_message);
    if services.harper.is_none() || !services.harper.as_ref().unwrap().is_available || text_for_grammar.trim().is_empty() {
        checks.grammar.status = "skipped".into();
    } else {
        match services.harper.as_ref().unwrap().check(&text_for_grammar, "american").await {
            Ok(result) if result.status.eq_ignore_ascii_case("unavailable") => checks.grammar.status = "skipped".into(),
            Ok(result) if result.status.eq_ignore_ascii_case("failed") => checks.grammar.status = "failed".into(),
            Ok(result) => {
                checks.grammar.status = "complete".into();
                checks.grammar.lints = result.lints.clone();
                for lint in &result.lints {
                    let kind = if lint.kind.trim().is_empty() { "Grammar" } else { lint.kind.trim() };
                    findings.push(AnalysisFinding {
                        category: "grammar".into(),
                        severity: "warning".into(),
                        title: format!("{kind}: {}", lint.message),
                        detail: lint.problem_text.clone(),
                        data: Some(serde_json::to_value(lint).unwrap_or(Value::Null)),
                    });
                }
            }
            Err(e) => { log.warn(ANALYSIS_STAGE, format!("Grammar check failed for message {}: {e}", message.id)); checks.grammar.status = "failed".into(); }
        }
    }

    let html = mime::get_html_body(&message.data).unwrap_or_default();
    let has_html = api_message.has_html_body && !html.is_empty();

    // HTML compatibility
    if !has_html {
        checks.html_compatibility.status = "skipped".into();
    } else if options.disable_html_compatibility_check {
        checks.html_compatibility.status = "disabled".into();
    } else {
        match services.html.check_compatibility(&html).await {
            Ok(warnings) => {
                checks.html_compatibility.status = "complete".into();
                for w in &warnings {
                    let typ = w.get_type();
                    let title = if w.get_feature().trim().is_empty() { typ.clone() } else { format!("{}: {typ}", w.get_feature()) };
                    findings.push(AnalysisFinding {
                        category: "htmlCompatibility".into(),
                        severity: if w.get_is_error() { "error".into() } else { "warning".into() },
                        title,
                        detail: w.get_message(),
                        data: Some(fmt_html_warning_for_finding(w)),
                    });
                }
                checks.html_compatibility.warnings = warnings;
            }
            Err(e) => { log.warn(ANALYSIS_STAGE, format!("Server-side HTML compatibility check failed: {e}")); checks.html_compatibility.status = "failed".into(); }
        }
    }

    // HTML validation
    if !has_html {
        checks.html_validation.status = "skipped".into();
    } else if options.disable_html_validation {
        checks.html_validation.status = "disabled".into();
    } else {
        let config = options.html_validate_config.clone().unwrap_or_else(|| "{}".into());
        match services.html.validate_html(&html, &config).await {
            Ok(Value::Array(items)) => {
                checks.html_validation.status = "complete".into();
                for item in &items {
                    let msg = item.get("message").and_then(Value::as_str).unwrap_or("");
                    let rule = item.get("ruleId").and_then(Value::as_str).unwrap_or("");
                    let line = item.get("line").and_then(Value::as_i64);
                    let column = item.get("column").and_then(Value::as_i64);
                    let loc = match line {
                        Some(l) => format!("Line {l}{}", column.map(|c| format!(", column {c}")).unwrap_or_default()),
                        None => String::new(),
                    };
                    let detail = [rule.to_string(), loc].into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join(" — ");
                    let severity = item.get("severity").and_then(Value::as_i64).unwrap_or(0);
                    findings.push(AnalysisFinding {
                        category: "htmlValidation".into(),
                        severity: if severity == 2 { "error".into() } else { "warning".into() },
                        title: if msg.trim().is_empty() { "HTML validation issue".into() } else { msg.to_string() },
                        detail,
                        data: Some(item.clone()),
                    });
                }
                checks.html_validation.messages = Some(Value::Array(items));
            }
            Ok(other) => {
                checks.html_validation.status = "complete".into();
                checks.html_validation.messages = Some(other);
            }
            Err(e) => { log.warn(ANALYSIS_STAGE, format!("Server-side HTML validation failed: {e}")); checks.html_validation.status = "failed".into(); }
        }
    }

    // Failed-check findings
    if checks.spam.status == "failed" { findings.push(AnalysisFinding { category: "spam".into(), severity: "error".into(), title: "Spam scoring failed".into(), detail: "The spam scoring check failed for this message.".into(), data: None }); }
    if checks.grammar.status == "failed" { findings.push(AnalysisFinding { category: "grammar".into(), severity: "error".into(), title: "Grammar check failed".into(), detail: "The grammar check failed for this message.".into(), data: None }); }
    if checks.html_compatibility.status == "failed" { findings.push(AnalysisFinding { category: "htmlCompatibility".into(), severity: "error".into(), title: "HTML compatibility check failed".into(), detail: "The HTML compatibility check failed for this message.".into(), data: None }); }
    if checks.html_validation.status == "failed" { findings.push(AnalysisFinding { category: "htmlValidation".into(), severity: "error".into(), title: "HTML validation failed".into(), detail: "The HTML validation check failed for this message.".into(), data: None }); }

    let summary = build_summary(&checks);
    AnalysisResult { summary, results: MessageAnalysisResults { checks, findings } }
}

fn grammar_text_text(message: &MessageDb, api_message: &Message) -> String {
    // Matches upstream MessageAnalysisRunner: MimeProcessingService.ExtractBodyText(apiMessage.MimeMessage).
    if let Ok(parsed) = mailparse::parse_mail(&message.data) {
        return mime::extract_body_text(&parsed);
    }
    if api_message.has_html_body || api_message.has_plain_text_body {
        return message.body_text.clone().unwrap_or_default();
    }
    String::new()
}

pub fn failed_analysis_result() -> AnalysisResult {
    let failed_cat = |s: &str| AnalysisCategorySummary { status: s.into(), count: 0, summary: Some("Analysis failed".into()), details: Vec::new() };
    let mut categories = BTreeMap::new();
    for k in ["mime", "spam", "grammar", "htmlCompatibility", "htmlValidation"] {
        categories.insert(k.to_string(), failed_cat("failed"));
    }
    let summary = AnalysisSummary { status: "failed".into(), warning_count: 1, categories };
    let checks = MessageAnalysisChecks {
        mime: MimeAnalysisCheck { status: "failed".into(), warnings: Vec::new() },
        spam: SpamAnalysisCheck { status: "failed".into(), ..Default::default() },
        grammar: GrammarAnalysisCheck { status: "failed".into(), lints: Vec::new() },
        html_compatibility: HtmlCompatibilityAnalysisCheck { status: "failed".into(), warnings: Vec::new() },
        html_validation: HtmlValidationAnalysisCheck { status: "failed".into(), messages: None },
    };
    AnalysisResult {
        summary,
        results: MessageAnalysisResults {
            checks,
            findings: vec![AnalysisFinding {
                category: "analysis".into(),
                severity: "error".into(),
                title: "Message analysis failed".into(),
                detail: "The background message analysis job failed.".into(),
                data: None,
            }],
        },
    }
}

impl HtmlCompatibilityWarning {
    pub fn get_message(&self) -> String { self.message.clone() }
    pub fn get_feature(&self) -> String { self.feature.clone() }
    pub fn get_type(&self) -> String { self.warning_type.clone() }
    pub fn get_url(&self) -> String { self.url.clone() }
    pub fn get_browsers(&self) -> Vec<String> { self.browsers.clone() }
    pub fn get_is_error(&self) -> bool { self.is_error }
}

// ---------------------------------------------------------------------------
// Queue with dedupe + rerun semantics
// ---------------------------------------------------------------------------

pub struct AnalysisQueue {
    tx: tokio::sync::mpsc::UnboundedSender<Uuid>,
    pending: Mutex<HashSet<Uuid>>,
    rerun: Mutex<HashSet<Uuid>>,
}

impl AnalysisQueue {
    pub fn new() -> (Arc<Self>, tokio::sync::mpsc::UnboundedReceiver<Uuid>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (Arc::new(Self { tx, pending: Mutex::new(HashSet::new()), rerun: Mutex::new(HashSet::new()) }), rx)
    }

    pub fn enqueue(&self, id: Uuid, force_rerun: bool) -> bool {
        let mut pending = self.pending.lock();
        if pending.contains(&id) {
            if force_rerun { self.rerun.lock().insert(id); }
            return true;
        }
        pending.insert(id);
        if self.tx.send(id).is_err() {
            pending.remove(&id);
            self.rerun.lock().remove(&id);
            return false;
        }
        true
    }

    pub fn mark_completed(&self, id: Uuid) -> bool {
        if self.rerun.lock().remove(&id) {
            return true;
        }
        self.pending.lock().remove(&id);
        false
    }
}

pub fn analysis_delay() -> Option<Duration> {
    let raw = std::env::var("SMTP4DEV_ANALYSIS_DELAY_MS").ok()?;
    let ms: u64 = raw.trim().parse().ok()?;
    if ms > 0 { Some(Duration::from_millis(ms)) } else { None }
}

pub fn parse_summary_json(raw: Option<&str>) -> Option<AnalysisSummary> {
    raw.filter(|s| !s.trim().is_empty()).and_then(|s| serde_json::from_str(s).ok())
}

pub fn parse_results_json(raw: Option<&str>) -> Option<MessageAnalysisResults> {
    raw.filter(|s| !s.trim().is_empty()).and_then(|s| serde_json::from_str(s).ok())
}

pub fn build_analysis_details(message: &MessageDb, status_override: Option<&str>) -> MessageAnalysisDetails {
    let mut summary = parse_summary_json(message.analysis_summary_json.as_deref()).unwrap_or_else(|| {
        let fallback = if message.analysis_status.as_deref() == Some("complete") || message.analysis_status.as_deref() == Some("partial") { message.analysis_warning_count } else { 0 };
        let status = message.analysis_status.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "notAnalyzed".into());
        AnalysisSummary { status, warning_count: fallback, categories: Default::default() }
    });
    let results = parse_results_json(message.analysis_results_json.as_deref()).unwrap_or_default();
    let status = status_override.map(String::from).unwrap_or_else(|| if summary.status.trim().is_empty() { "notAnalyzed".into() } else { summary.status.clone() });
    summary.status = status.clone();
    MessageAnalysisDetails {
        message_id: message.id,
        status,
        warning_count: summary.warning_count,
        warnings: results.findings,
        checks: results.checks,
        summary,
    }
}

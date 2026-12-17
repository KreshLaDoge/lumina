use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use chrono::{DateTime, Local, Utc};
use directories::BaseDirs;
use serde::Deserialize;

const GCP_STATUS_URL: &str = "https://status.cloud.google.com/incidents.json";
const COLAB_CCU_URL: &str = "https://colab.research.google.com/tun/m/ccu-info?authuser=0";
const COLAB_USER_INFO_URL: &str = "https://colab.pa.googleapis.com/v1/user-info";
const OLLAMA_TAGS_URL: &str = "http://127.0.0.1:11434/api/tags";
const API_KEY_ENV_VARS: &[&str] = &[
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
];

/// Live Google Cloud service status parsed from public incidents feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceStatus {
    Checking,
    Operational,
    ActiveIncidents(usize),
    Offline,
}

impl ServiceStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Checking => "Checking GCP...".to_string(),
            Self::Operational => "GCP Operational".to_string(),
            Self::ActiveIncidents(1) => "1 GCP Incident".to_string(),
            Self::ActiveIncidents(n) => format!("{n} GCP Incidents"),
            Self::Offline => "Status Offline".to_string(),
        }
    }
}

/// Billing account summary returned by `gcloud billing accounts list --format=json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BillingAccountInfo {
    pub name: String,
    #[serde(rename = "displayName", default)]
    pub display_name: String,
    #[serde(default)]
    pub open: bool,
    #[serde(rename = "currencyCode", default)]
    pub currency_code: String,
}

/// Live Colab Compute Unit payload returned by `GET /tun/m/ccu-info`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ColabLiveInfo {
    #[serde(rename = "currentBalance")]
    pub current_balance: f64,
    #[serde(rename = "consumptionRateHourly", default)]
    pub consumption_rate_hourly: f64,
    #[serde(rename = "assignmentsCount", default)]
    pub assignments_count: u32,
    #[serde(rename = "eligibleGpus", default)]
    pub eligible_gpus: Vec<String>,
    #[serde(rename = "eligibleTpus", default)]
    pub eligible_tpus: Vec<String>,
    #[serde(skip)]
    pub subscription_tier: Option<String>,
}

/// Response from `GET https://colab.pa.googleapis.com/v1/user-info`.
#[derive(Debug, Clone, PartialEq)]
pub struct ColabUserInfo {
    pub subscription_tier: Option<String>,
    pub paid_compute_units_balance: Option<f64>,
    pub eligible_gpus: Vec<String>,
}

/// Live Google Colab Compute Units connection state.
#[derive(Debug, Clone, PartialEq)]
pub enum ColabLiveState {
    Checking,
    NeedsAuth,
    Connected(ColabLiveInfo),
    Error(String),
}

/// A single quota window (`5h` or `weekly`) returned by `agy usage --json`.
#[derive(Debug, Clone, PartialEq)]
pub struct AgyQuotaBucket {
    pub id: String,
    pub name: String,
    pub window: String,
    pub remaining_fraction: f32,
    pub reset_time: Option<String>,
    pub description: Option<String>,
}

/// A model group (`Gemini Models` or `Claude and GPT models`) returned by `agy usage --json`.
#[derive(Debug, Clone, PartialEq)]
pub struct AgyQuotaGroup {
    pub name: String,
    pub description: String,
    pub buckets: Vec<AgyQuotaBucket>,
}

/// Live quota & account summary collected from the Antigravity CLI (`agy`).
#[derive(Debug, Clone, PartialEq)]
pub struct AgyUsageInfo {
    pub binary_path: String,
    pub account: Option<String>,
    pub paid_models_unlocked: bool,
    pub groups: Vec<AgyQuotaGroup>,
}

/// Live Antigravity CLI (`agy`) authentication and quota state.
#[derive(Debug, Clone, PartialEq)]
pub enum AgyLiveState {
    Checking,
    NotInstalled,
    NotAuthenticated { binary_path: String },
    Connected(AgyUsageInfo),
    Error { binary_path: String, message: String },
}

/// Local AI runtimes, API key env var presence (names only), and installed developer CLIs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalDevEnv {
    pub ollama_models: Option<Vec<String>>,
    pub lm_studio_running: bool,
    pub api_keys: Vec<&'static str>,
    pub installed_clis: Vec<&'static str>,
}

/// GCP project summary returned by `gcloud projects list --format=json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProjectInfo {
    #[serde(rename = "projectId")]
    pub project_id: String,
    #[serde(default)]
    pub name: String,
}

/// Current state of Google Cloud CLI discovery and authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GcloudState {
    Checking,
    NotInstalled,
    NotAuthenticated {
        binary_path: String,
    },
    Authenticated {
        binary_path: String,
        account: String,
        project: Option<String>,
        projects: Vec<ProjectInfo>,
        billing_accounts: Vec<BillingAccountInfo>,
    },
}

/// Non-blocking environment and Google Cloud status snapshot.
#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub gcloud: GcloudState,
    pub colab: ColabLiveState,
    pub agy: AgyLiveState,
    pub colab_cli_path: Option<String>,
    pub local_env: LocalDevEnv,
    pub vertex_ai_enabled: bool,
    pub gemini_api_enabled: bool,
    pub gemini_api_key_set: bool,
    pub gcp_status: ServiceStatus,
    pub last_updated: String,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            gcloud: GcloudState::Checking,
            colab: ColabLiveState::Checking,
            agy: AgyLiveState::Checking,
            colab_cli_path: None,
            local_env: LocalDevEnv::default(),
            vertex_ai_enabled: false,
            gemini_api_enabled: false,
            gemini_api_key_set: env_key_present(),
            gcp_status: ServiceStatus::Checking,
            last_updated: "Syncing...".to_string(),
        }
    }
}

fn find_cli_binary(
    custom_path: &str,
    exe_names: &[&str],
    common_locations: Vec<PathBuf>,
) -> Option<PathBuf> {
    let trimmed = custom_path.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            return Some(p);
        }
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in exe_names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    common_locations
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// Resolves the `gcloud` CLI executable across custom override, `PATH`, and common SDK paths.
pub fn find_gcloud_binary(custom_path: &str) -> Option<PathBuf> {
    find_cli_binary(custom_path, gcloud_exe_names(), common_gcloud_locations())
}

/// Resolves the Antigravity CLI (`agy`) executable across custom override, `PATH`, and common paths.
pub fn find_agy_binary(custom_path: &str) -> Option<PathBuf> {
    find_cli_binary(custom_path, agy_exe_names(), common_agy_locations())
}

/// Resolves the Google Colab CLI (`colab`) executable across `PATH` and common install paths.
pub fn find_colab_binary() -> Option<PathBuf> {
    find_cli_binary("", colab_exe_names(), common_colab_locations())
}

fn colab_exe_names() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &["colab.exe", "colab.cmd", "colab"]
    }
    #[cfg(not(windows))]
    {
        &["colab"]
    }
}

fn common_colab_locations() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let home = BaseDirs::new().map(|b| b.home_dir().to_path_buf());

    #[cfg(windows)]
    {
        if let Some(h) = &home {
            paths.push(h.join(".local").join("bin").join("colab.exe"));
            paths.push(h.join(".cargo").join("bin").join("colab.exe"));
        }
        if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
            paths.push(
                PathBuf::from(local_app)
                    .join("Programs")
                    .join("colab")
                    .join("colab.exe"),
            );
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            paths.push(
                PathBuf::from(appdata)
                    .join("Python")
                    .join("Scripts")
                    .join("colab.exe"),
            );
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(h) = &home {
            paths.push(h.join(".local").join("bin").join("colab"));
            paths.push(h.join(".cargo").join("bin").join("colab"));
        }
        for sys in ["/usr/local/bin/colab", "/opt/homebrew/bin/colab", "/usr/bin/colab"] {
            paths.push(PathBuf::from(sys));
        }
    }

    paths
}

fn find_generic_cli(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    let exe_names: Vec<String> = vec![
        format!("{name}.exe"),
        format!("{name}.cmd"),
        name.to_string(),
    ];
    #[cfg(not(windows))]
    let exe_names: Vec<String> = vec![name.to_string()];

    let exe_refs: Vec<&str> = exe_names.iter().map(String::as_str).collect();
    let mut common = Vec::new();
    let home = BaseDirs::new().map(|b| b.home_dir().to_path_buf());

    #[cfg(windows)]
    {
        if let Some(h) = &home {
            common.push(h.join(".local").join("bin").join(format!("{name}.exe")));
            common.push(h.join(".cargo").join("bin").join(format!("{name}.exe")));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            common.push(PathBuf::from(appdata).join("npm").join(format!("{name}.cmd")));
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(h) = &home {
            common.push(h.join(".local").join("bin").join(name));
            common.push(h.join(".cargo").join("bin").join(name));
        }
        for dir in ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"] {
            common.push(PathBuf::from(dir).join(name));
        }
    }

    find_cli_binary("", &exe_refs, common)
}

fn agy_exe_names() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &["agy.exe", "agy.cmd", "agy"]
    }
    #[cfg(not(windows))]
    {
        &["agy"]
    }
}

fn common_agy_locations() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let home = BaseDirs::new().map(|b| b.home_dir().to_path_buf());

    #[cfg(windows)]
    {
        if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
            paths.push(
                PathBuf::from(local_app)
                    .join("Programs")
                    .join("Antigravity")
                    .join("bin")
                    .join("agy.exe"),
            );
        }
        if let Some(h) = &home {
            paths.push(h.join(".local").join("bin").join("agy.exe"));
            paths.push(
                h.join(".gemini")
                    .join("antigravity")
                    .join("bin")
                    .join("agy.exe"),
            );
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(h) = &home {
            paths.push(h.join(".local").join("bin").join("agy"));
            paths.push(
                h.join(".gemini")
                    .join("antigravity")
                    .join("bin")
                    .join("agy"),
            );
            paths.push(
                h.join(".config")
                    .join("Antigravity")
                    .join("bin")
                    .join("agy"),
            );
        }
        for sys in ["/usr/local/bin/agy", "/opt/homebrew/bin/agy", "/usr/bin/agy"] {
            paths.push(PathBuf::from(sys));
        }
    }

    paths
}

fn gcloud_exe_names() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &["gcloud.cmd", "gcloud.exe", "gcloud"]
    }
    #[cfg(not(windows))]
    {
        &["gcloud"]
    }
}

fn common_gcloud_locations() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let home = BaseDirs::new().map(|b| b.home_dir().to_path_buf());

    #[cfg(windows)]
    {
        if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
            paths.push(
                PathBuf::from(local_app)
                    .join("Google")
                    .join("Cloud SDK")
                    .join("google-cloud-sdk")
                    .join("bin")
                    .join("gcloud.cmd"),
            );
        }
        for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(pf) = std::env::var_os(env_key) {
                paths.push(
                    PathBuf::from(pf)
                        .join("Google")
                        .join("Cloud SDK")
                        .join("google-cloud-sdk")
                        .join("bin")
                        .join("gcloud.cmd"),
                );
            }
        }
        if let Some(h) = &home {
            paths.push(h.join("google-cloud-sdk").join("bin").join("gcloud.cmd"));
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(h) = &home {
            paths.push(h.join("google-cloud-sdk").join("bin").join("gcloud"));
            paths.push(
                h.join("Downloads")
                    .join("google-cloud-sdk")
                    .join("bin")
                    .join("gcloud"),
            );
            paths.push(h.join(".local").join("bin").join("gcloud"));
        }
        for sys in [
            "/usr/lib/google-cloud-sdk/bin/gcloud",
            "/usr/local/bin/gcloud",
            "/usr/bin/gcloud",
            "/snap/bin/gcloud",
            "/opt/homebrew/bin/gcloud",
            "/opt/homebrew/share/google-cloud-sdk/bin/gcloud",
            "/usr/local/share/google-cloud-sdk/bin/gcloud",
        ] {
            paths.push(PathBuf::from(sys));
        }
    }

    paths
}

/// Spawns a background thread to collect `gcloud`, Colab, Antigravity (`agy`), local AI/CLI
/// environment health, and GCP status telemetry and notifies `egui::Context` when ready.
pub fn spawn_refresh(
    ctx: eframe::egui::Context,
    custom_gcloud_path: String,
    custom_agy_path: String,
) -> Receiver<TelemetrySnapshot> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        collect_and_stream_snapshot(&ctx, &tx, &custom_gcloud_path, &custom_agy_path);
    });
    rx
}

/// Runs `colab stop --all` in the background to immediately stop all active Colab VMs.
pub fn spawn_colab_stop_all(
    ctx: eframe::egui::Context,
    colab_bin: String,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = match run_command_checked(Path::new(&colab_bin), &["stop", "--all"]) {
            Ok(_) => Ok("Stopped all active Colab VMs".to_string()),
            Err(err) => Err(err),
        };
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// Launches `agy login` in the background so the user can sign in to Antigravity.
pub fn spawn_agy_login(
    ctx: eframe::egui::Context,
    binary_path: String,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = match run_interactive_command(Path::new(&binary_path), &["login"]) {
            Ok(_) => Ok("Signed in to Antigravity (agy)".to_string()),
            Err(err) => Err(err),
        };
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// Launches `agy logout` in the background to clear saved Antigravity CLI credentials.
pub fn spawn_agy_logout(
    ctx: eframe::egui::Context,
    binary_path: String,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = match run_interactive_command(Path::new(&binary_path), &["logout"]) {
            Ok(_) => Ok("Signed out of Antigravity (agy)".to_string()),
            Err(err) => Err(err),
        };
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// Launches `gcloud auth login` in the background so the user can sign in via browser.
pub fn spawn_gcloud_login(
    ctx: eframe::egui::Context,
    binary_path: String,
    force_switch: bool,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut args = vec!["auth", "login", "--brief"];
        if force_switch {
            args.push("--force");
        }
        let res = match run_interactive_command(Path::new(&binary_path), &args) {
            Ok(_) => Ok("Signed in to Google Cloud".to_string()),
            Err(err) => Err(err),
        };
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// Launches `gcloud auth application-default login` with Colab scopes to enable live CCU fetching.
pub fn spawn_colab_adc_login(
    ctx: eframe::egui::Context,
    binary_path: String,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let args = [
            "auth",
            "application-default",
            "login",
            "--scopes=openid,https://www.googleapis.com/auth/cloud-platform,https://www.googleapis.com/auth/userinfo.email,https://www.googleapis.com/auth/colaboratory",
        ];
        let res = match run_interactive_command(Path::new(&binary_path), &args) {
            Ok(_) => Ok("Connected Google Colab live balance".to_string()),
            Err(err) => Err(err),
        };
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// Revokes the active `gcloud` credentials for `account`.
pub fn spawn_gcloud_logout(
    ctx: eframe::egui::Context,
    binary_path: String,
    account: String,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = match run_command_checked(
            Path::new(&binary_path),
            &["auth", "revoke", &account, "--quiet"],
        ) {
            Ok(_) => Ok(format!("Signed out {account}")),
            Err(err) => Err(err),
        };
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// Updates the active `gcloud` project configuration.
pub fn spawn_set_project(
    ctx: eframe::egui::Context,
    binary_path: String,
    project_id: String,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = match run_command_checked(
            Path::new(&binary_path),
            &["config", "set", "project", &project_id, "--quiet"],
        ) {
            Ok(_) => Ok(format!("Switched project to {project_id}")),
            Err(err) => Err(err),
        };
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

fn has_adc_credentials() -> bool {
    if let Some(p) = std::env::var_os("GOOGLE_APPLICATION_CREDENTIALS") {
        if Path::new(&p).is_file() {
            return true;
        }
    }
    if let Some(cfg_dir) = std::env::var_os("CLOUDSDK_CONFIG") {
        if Path::new(&cfg_dir)
            .join("application_default_credentials.json")
            .is_file()
        {
            return true;
        }
    }
    if let Some(base) = BaseDirs::new() {
        let candidates = [
            base.config_dir()
                .join("gcloud")
                .join("application_default_credentials.json"),
            base.home_dir()
                .join(".config")
                .join("gcloud")
                .join("application_default_credentials.json"),
        ];
        if candidates.iter().any(|p| p.is_file()) {
            return true;
        }
    }
    false
}

fn collect_and_stream_snapshot(
    ctx: &eframe::egui::Context,
    tx: &mpsc::Sender<TelemetrySnapshot>,
    custom_gcloud_path: &str,
    custom_agy_path: &str,
) {
    let bin = find_gcloud_binary(custom_gcloud_path);
    let bin_ref = bin.as_deref();
    let agy_found = find_agy_binary(custom_agy_path).is_some();
    let colab_bin = find_colab_binary();
    let colab_cli_path = colab_bin.as_ref().map(|p| p.display().to_string());
    let gcloud_found = bin.is_some();
    let colab_found = colab_bin.is_some();
    let gemini_api_key_set = env_key_present();

    thread::scope(|s| {
        // Start agy right at t=0 so its execution overlaps with gcloud, Colab, and local probes.
        let h_agy = s.spawn(|| probe_agy_live(custom_agy_path));

        let (gcloud, colab, gcp_status, local_env) = thread::scope(|s1| {
            let h_gcloud = s1.spawn(|| probe_gcloud(bin_ref));
            let h_colab = s1.spawn(|| probe_colab_live(bin_ref));
            let h_status = s1.spawn(fetch_gcp_status);
            let h_local = s1.spawn(|| probe_local_dev_env(gcloud_found, agy_found, colab_found));
            (
                h_gcloud.join().unwrap_or(GcloudState::NotInstalled),
                h_colab.join().unwrap_or(ColabLiveState::NeedsAuth),
                h_status.join().unwrap_or(ServiceStatus::Offline),
                h_local.join().unwrap_or_default(),
            )
        });

        let _ = tx.send(TelemetrySnapshot {
            gcloud: gcloud.clone(),
            colab: colab.clone(),
            agy: AgyLiveState::Checking,
            colab_cli_path: colab_cli_path.clone(),
            local_env: local_env.clone(),
            vertex_ai_enabled: false,
            gemini_api_enabled: false,
            gemini_api_key_set,
            gcp_status: gcp_status.clone(),
            last_updated: "Syncing...".to_string(),
        });
        ctx.request_repaint();

        let active_project = match &gcloud {
            GcloudState::Authenticated { project, .. } => project.as_deref(),
            _ => None,
        };

        let (vertex_ai_enabled, gemini_api_enabled) = match (bin_ref, active_project) {
            (Some(b), Some(_)) => probe_enabled_ai_apis(b),
            _ => (false, false),
        };

        let agy = h_agy.join().unwrap_or(AgyLiveState::NotInstalled);
        let last_updated = Local::now().format("%H:%M:%S").to_string();

        let _ = tx.send(TelemetrySnapshot {
            gcloud,
            colab,
            agy,
            colab_cli_path,
            local_env,
            vertex_ai_enabled,
            gemini_api_enabled,
            gemini_api_key_set,
            gcp_status,
            last_updated,
        });
        ctx.request_repaint();
    });
}

fn env_key_present() -> bool {
    ["GEMINI_API_KEY", "GOOGLE_API_KEY"]
        .iter()
        .any(|name| is_env_var_non_empty(name))
}

/// Checks whether an environment variable exists and contains non-whitespace characters
/// without ever logging or persisting its value.
fn is_env_var_non_empty(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.to_string_lossy().trim().is_empty())
}

fn detect_present_env_keys<F>(keys: &[&'static str], has_non_empty: F) -> Vec<&'static str>
where
    F: Fn(&str) -> bool,
{
    keys.iter()
        .copied()
        .filter(|name| has_non_empty(name))
        .collect()
}

fn probe_local_dev_env(gcloud_found: bool, agy_found: bool, colab_found: bool) -> LocalDevEnv {
    let (ollama_models, lm_studio_running) = thread::scope(|s| {
        let h_ollama = s.spawn(probe_ollama_models);
        let h_lm = s.spawn(probe_lm_studio_running);
        (
            h_ollama.join().unwrap_or(None),
            h_lm.join().unwrap_or(false),
        )
    });

    let api_keys = detect_present_env_keys(API_KEY_ENV_VARS, is_env_var_non_empty);

    let mut installed_clis = Vec::with_capacity(6);
    if agy_found {
        installed_clis.push("agy");
    }
    if gcloud_found {
        installed_clis.push("gcloud");
    }
    if colab_found {
        installed_clis.push("colab");
    }
    for cli in ["firebase", "docker", "uv"] {
        if find_generic_cli(cli).is_some() {
            installed_clis.push(cli);
        }
    }

    LocalDevEnv {
        ollama_models,
        lm_studio_running,
        api_keys,
        installed_clis,
    }
}

fn probe_ollama_models() -> Option<Vec<String>> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(200))
        .timeout(Duration::from_millis(200))
        .build();
    let resp = agent.get(OLLAMA_TAGS_URL).call().ok()?;
    let body = resp.into_string().ok()?;
    parse_ollama_tags(&body).ok()
}

fn probe_lm_studio_running() -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], 1234));
    TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    #[serde(default)]
    models: Vec<OllamaModelEntry>,
}

#[derive(Debug, Deserialize)]
struct OllamaModelEntry {
    #[serde(default)]
    name: String,
}

/// Parses Ollama `GET /api/tags` JSON response into a list of installed model names.
pub fn parse_ollama_tags(raw: &str) -> Result<Vec<String>, serde_json::Error> {
    let parsed: OllamaTagsResponse = serde_json::from_str(raw)?;
    Ok(parsed
        .models
        .into_iter()
        .map(|m| m.name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect())
}

#[derive(Debug, Deserialize)]
struct GcloudConfigJson {
    #[serde(default)]
    core: GcloudCoreConfig,
}

#[derive(Debug, Default, Deserialize)]
struct GcloudCoreConfig {
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    project: Option<String>,
}

fn probe_gcloud(bin: Option<&Path>) -> GcloudState {
    let Some(bin) = bin else {
        return GcloudState::NotInstalled;
    };
    let binary_path = bin.display().to_string();

    let core = run_gcloud_bin(bin, &["config", "list", "--format=json"])
        .and_then(|raw| serde_json::from_str::<GcloudConfigJson>(&raw).ok())
        .map(|cfg| cfg.core)
        .unwrap_or_default();

    let account = core
        .account
        .as_deref()
        .and_then(parse_gcloud_value);

    let Some(account) = account else {
        return GcloudState::NotAuthenticated { binary_path };
    };

    let project = core.project.as_deref().and_then(parse_gcloud_value);

    let projects = run_gcloud_bin(bin, &["projects", "list", "--limit=15", "--format=json"])
        .and_then(|s| parse_projects_json(&s).ok())
        .unwrap_or_default();

    let billing_accounts = run_gcloud_bin(bin, &["billing", "accounts", "list", "--format=json"])
        .and_then(|s| parse_billing_accounts(&s).ok())
        .unwrap_or_default();

    GcloudState::Authenticated {
        binary_path,
        account,
        project,
        projects,
        billing_accounts,
    }
}

fn probe_enabled_ai_apis(bin: &Path) -> (bool, bool) {
    let Some(out) = run_gcloud_bin(
        bin,
        &[
            "services",
            "list",
            "--enabled",
            "--filter=config.name:(aiplatform.googleapis.com OR generativelanguage.googleapis.com)",
            "--format=value(config.name)",
        ],
    ) else {
        return (false, false);
    };
    let vertex = out.lines().any(|l| l.trim() == "aiplatform.googleapis.com");
    let gemini = out
        .lines()
        .any(|l| l.trim() == "generativelanguage.googleapis.com");
    (vertex, gemini)
}

fn probe_colab_live(bin: Option<&Path>) -> ColabLiveState {
    if !has_adc_credentials() {
        return ColabLiveState::NeedsAuth;
    }
    let Some(bin) = bin else {
        return ColabLiveState::NeedsAuth;
    };
    // Keep access token strictly in memory for these HTTP requests; never log or persist it.
    let Some(raw_token) = run_gcloud_bin(bin, &["auth", "application-default", "print-access-token"])
    else {
        return ColabLiveState::NeedsAuth;
    };
    let token = raw_token.trim();
    if token.is_empty() {
        return ColabLiveState::NeedsAuth;
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(4))
        .build();

    let user_info = agent
        .get(COLAB_USER_INFO_URL)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Accept", "application/json")
        .call()
        .ok()
        .and_then(|r| r.into_string().ok())
        .and_then(|body| parse_colab_user_info(&body).ok());

    let resp = agent
        .get(COLAB_CCU_URL)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Accept", "application/json")
        .set("X-Colab-Client-Agent", "colab-cli")
        .call();

    match resp {
        Ok(ok_resp) => match ok_resp.into_string() {
            Ok(body) => match parse_ccu_info(&body) {
                Ok(mut info) => {
                    if let Some(ui) = user_info {
                        info.subscription_tier = ui.subscription_tier;
                        if info.eligible_gpus.is_empty() && !ui.eligible_gpus.is_empty() {
                            info.eligible_gpus = ui.eligible_gpus;
                        }
                    }
                    ColabLiveState::Connected(info)
                }
                Err(err) => ColabLiveState::Error(format!("Invalid Colab response: {err}")),
            },
            Err(err) => ColabLiveState::Error(format!("Failed reading Colab body: {err}")),
        },
        Err(ureq::Error::Status(code, _)) if code == 401 || code == 403 => {
            if let Some(ui) = user_info {
                if let Some(bal) = ui.paid_compute_units_balance {
                    return ColabLiveState::Connected(ColabLiveInfo {
                        current_balance: bal,
                        consumption_rate_hourly: 0.0,
                        assignments_count: 0,
                        eligible_gpus: ui.eligible_gpus,
                        eligible_tpus: Vec::new(),
                        subscription_tier: ui.subscription_tier,
                    });
                }
            }
            ColabLiveState::NeedsAuth
        }
        Err(ureq::Error::Status(code, _)) => ColabLiveState::Error(format!("HTTP {code}")),
        Err(ureq::Error::Transport(t)) => ColabLiveState::Error(format!("Network: {t}")),
    }
}

fn probe_agy_live(custom_agy_path: &str) -> AgyLiveState {
    let Some(bin) = find_agy_binary(custom_agy_path) else {
        return AgyLiveState::NotInstalled;
    };
    let binary_path = bin.display().to_string();

    let status_out = match configure_command(&bin, &["login", "--status"], false).output() {
        Ok(out) => out,
        Err(err) => {
            return AgyLiveState::Error {
                binary_path,
                message: format!("Failed to run agy: {err}"),
            };
        }
    };

    if !status_out.status.success() {
        return AgyLiveState::NotAuthenticated { binary_path };
    }
    let account = parse_agy_login_status(&String::from_utf8_lossy(&status_out.stdout));

    match run_interactive_command(&bin, &["usage", "--json"]) {
        Ok(raw) => match parse_agy_usage_json(&raw, &binary_path, account) {
            Ok(info) => AgyLiveState::Connected(info),
            Err(message) => AgyLiveState::Error {
                binary_path,
                message,
            },
        },
        Err(message) => AgyLiveState::Error {
            binary_path,
            message,
        },
    }
}

fn configure_command(bin: &Path, args: &[&str], disable_prompts: bool) -> Command {
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(Stdio::null());
    if disable_prompts {
        cmd.env("CLOUDSDK_CORE_DISABLE_PROMPTS", "1");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn run_gcloud_bin(bin: &Path, args: &[&str]) -> Option<String> {
    let output = configure_command(bin, args, true).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn run_command_checked(bin: &Path, args: &[&str]) -> Result<String, String> {
    run_command_with_mode(bin, args, true)
}

fn run_interactive_command(bin: &Path, args: &[&str]) -> Result<String, String> {
    run_command_with_mode(bin, args, false)
}

fn run_command_with_mode(
    bin: &Path,
    args: &[&str],
    disable_prompts: bool,
) -> Result<String, String> {
    let output = configure_command(bin, args, disable_prompts)
        .output()
        .map_err(|e| format!("Failed to launch {}: {e}", bin.display()))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_string());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let msg = stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("command failed");
    Err(msg.to_string())
}

fn parse_gcloud_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "(unset)" {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Strips Colab's leading XSSI protection prefix (`)]}'`) if present.
pub fn strip_xssi_prefix(body: &str) -> &str {
    let trimmed = body.trim_start();
    for prefix in [")]}\'\r\n", ")]}\'\n", ")]}\'"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim_start();
        }
    }
    trimmed
}

/// Parses Google Colab `ccu-info` JSON response (after stripping any XSSI prefix).
pub fn parse_ccu_info(raw: &str) -> Result<ColabLiveInfo, serde_json::Error> {
    serde_json::from_str(strip_xssi_prefix(raw))
}

/// Parses `GET https://colab.pa.googleapis.com/v1/user-info` supporting both integer and string
/// `subscriptionTier` representations.
pub fn parse_colab_user_info(raw: &str) -> Result<ColabUserInfo, serde_json::Error> {
    let val: serde_json::Value = serde_json::from_str(strip_xssi_prefix(raw))?;
    let subscription_tier = match val.get("subscriptionTier") {
        Some(serde_json::Value::Number(n)) => match n.as_u64() {
            Some(0) => Some("Free".to_string()),
            Some(1) => Some("Colab Pro".to_string()),
            Some(2) => Some("Colab Pro+".to_string()),
            Some(other) => Some(format!("Tier {other}")),
            None => None,
        },
        Some(serde_json::Value::String(s)) => {
            let clean = match s.as_str() {
                "SUBSCRIPTION_TIER_NONE" => "Free",
                "SUBSCRIPTION_TIER_PRO" => "Colab Pro",
                "SUBSCRIPTION_TIER_PRO_PLUS" => "Colab Pro+",
                other if !other.trim().is_empty() => other,
                _ => "",
            };
            if clean.is_empty() {
                None
            } else {
                Some(clean.to_string())
            }
        }
        _ => None,
    };

    let paid_compute_units_balance = val
        .get("paidComputeUnitsBalance")
        .and_then(|v| v.as_f64());

    let eligible_gpus = val
        .get("eligibleGpus")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();

    Ok(ColabUserInfo {
        subscription_tier,
        paid_compute_units_balance,
        eligible_gpus,
    })
}

/// Parses `agy login --status` output (e.g., `"Signed in as user@example.com (Google OAuth)."`).
pub fn parse_agy_login_status(stdout: &str) -> Option<String> {
    let trimmed = stdout.trim();
    let rest = trimmed.strip_prefix("Signed in as ")?;
    let email = rest.split_whitespace().next()?.trim();
    if email.is_empty() {
        None
    } else {
        Some(email.to_string())
    }
}

/// Parses `agy usage --json` output into structured model groups and quota buckets.
pub fn parse_agy_usage_json(
    raw: &str,
    binary_path: &str,
    account: Option<String>,
) -> Result<AgyUsageInfo, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw.trim()).map_err(|e| format!("Invalid agy JSON: {e}"))?;

    if let Some(status) = val.get("status").and_then(|v| v.as_str()) {
        if status != "SUCCESS" {
            let msg = val
                .get("response")
                .and_then(|v| v.as_str())
                .unwrap_or("agy usage command failed");
            return Err(msg.to_string());
        }
    }

    let groups_val = val
        .get("command")
        .and_then(|c| c.get("data"))
        .and_then(|d| d.get("groups"))
        .and_then(|g| g.as_array())
        .ok_or_else(|| "Missing command.data.groups in agy usage output".to_string())?;

    let mut groups = Vec::with_capacity(groups_val.len());
    let mut paid_models_unlocked = false;

    for g in groups_val {
        let name = g
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Models")
            .to_string();
        let description = g
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if description.contains("Gemini 4 Neon") || description.contains("Gemini 4 Carbon") {
            paid_models_unlocked = true;
        }

        let buckets = g
            .get("buckets")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|b| AgyQuotaBucket {
                        id: b
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        name: b
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        window: b
                            .get("window")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        remaining_fraction: b
                            .get("remaining_fraction")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0)
                            .clamp(0.0, 1.0) as f32,
                        reset_time: b
                            .get("reset_time")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(String::from),
                        description: b
                            .get("description")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(String::from),
                    })
                    .collect()
            })
            .unwrap_or_default();

        groups.push(AgyQuotaGroup {
            name,
            description,
            buckets,
        });
    }

    Ok(AgyUsageInfo {
        binary_path: binary_path.to_string(),
        account,
        paid_models_unlocked,
        groups,
    })
}

/// Formats a UTC RFC3339 timestamp relative to now (`"1d 3h"`, `"4h 13m"`, `"<1m"`).
pub fn format_reset_eta(iso_utc: &str) -> String {
    format_reset_eta_from(iso_utc, Utc::now()).unwrap_or_else(|| iso_utc.trim().to_string())
}

/// Pure helper computing a compact relative reset ETA from `now` until `iso_utc`.
pub fn format_reset_eta_from(iso_utc: &str, now: DateTime<Utc>) -> Option<String> {
    let target = DateTime::parse_from_rfc3339(iso_utc.trim())
        .ok()?
        .with_timezone(&Utc);
    let secs = (target - now).num_seconds();
    if secs <= 0 {
        return Some("soon".to_string());
    }
    let mins = secs / 60;
    if mins < 1 {
        return Some("<1m".to_string());
    }
    let days = mins / (60 * 24);
    let hours = (mins % (60 * 24)) / 60;
    let rem_mins = mins % 60;
    if days > 0 {
        Some(format!("{days}d {hours}h"))
    } else if hours > 0 {
        Some(format!("{hours}h {rem_mins}m"))
    } else {
        Some(format!("{rem_mins}m"))
    }
}

/// Parses billing accounts JSON output from `gcloud billing accounts list --format=json`.
pub fn parse_billing_accounts(json: &str) -> Result<Vec<BillingAccountInfo>, serde_json::Error> {
    serde_json::from_str(json)
}

/// Parses project list JSON output from `gcloud projects list --format=json`.
pub fn parse_projects_json(json: &str) -> Result<Vec<ProjectInfo>, serde_json::Error> {
    serde_json::from_str(json)
}

#[derive(Debug, Deserialize)]
struct GcpIncident {
    #[serde(default)]
    end: Option<String>,
}

/// Counts active GCP incidents (entries where `end` is `null` or missing).
pub fn parse_active_incidents(json: &str) -> Result<usize, serde_json::Error> {
    let incidents: Vec<GcpIncident> = serde_json::from_str(json)?;
    Ok(incidents.into_iter().filter(|inc| inc.end.is_none()).count())
}

fn fetch_gcp_status() -> ServiceStatus {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(4))
        .build();
    let Ok(resp) = agent.get(GCP_STATUS_URL).call() else {
        return ServiceStatus::Offline;
    };
    let Ok(body) = resp.into_string() else {
        return ServiceStatus::Offline;
    };
    match parse_active_incidents(&body) {
        Ok(0) => ServiceStatus::Operational,
        Ok(n) => ServiceStatus::ActiveIncidents(n),
        Err(_) => ServiceStatus::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_active_incidents_counts_only_open_incidents() {
        let json = r#"[
            {"id": "1", "end": "2026-12-01T10:00:00Z"},
            {"id": "2", "end": null},
            {"id": "3"}
        ]"#;
        assert_eq!(parse_active_incidents(json).unwrap(), 2);
        assert_eq!(parse_active_incidents("[]").unwrap(), 0);
    }

    #[test]
    fn parse_billing_accounts_handles_gcloud_json() {
        let json = r#"[
            {
                "name": "billingAccounts/012345-ABCDEF-678901",
                "displayName": "My Billing Account",
                "open": true,
                "currencyCode": "CZK"
            },
            {
                "name": "billingAccounts/999999-111111-222222",
                "displayName": "Trial Billing",
                "open": false
            }
        ]"#;
        let accounts = parse_billing_accounts(json).unwrap();
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].display_name, "My Billing Account");
        assert_eq!(accounts[0].currency_code, "CZK");
        assert!(accounts[0].open);
        assert!(!accounts[1].open);
    }

    #[test]
    fn parse_ccu_info_strips_xssi_and_extracts_fields() {
        let raw = ")]}'\n{\"currentBalance\": 142.75, \"consumptionRateHourly\": 1.96, \"assignmentsCount\": 1, \"eligibleGpus\": [\"T4\", \"L4\"]}";
        let info = parse_ccu_info(raw).unwrap();
        assert!((info.current_balance - 142.75).abs() < 1e-6);
        assert!((info.consumption_rate_hourly - 1.96).abs() < 1e-6);
        assert_eq!(info.assignments_count, 1);
        assert_eq!(info.eligible_gpus, vec!["T4", "L4"]);
    }

    #[test]
    fn parse_projects_json_handles_gcloud_output() {
        let json = r#"[
            {"projectId": "my-ai-proj", "name": "My AI Project"},
            {"projectId": "sandbox-123"}
        ]"#;
        let projects = parse_projects_json(json).unwrap();
        assert_eq!(projects.len(), 2);
        assert_eq!(projects[0].project_id, "my-ai-proj");
        assert_eq!(projects[0].name, "My AI Project");
        assert_eq!(projects[1].project_id, "sandbox-123");
    }

    #[test]
    fn find_gcloud_binary_prefers_existing_custom_path() {
        let dir = std::env::temp_dir().join(format!("lumina_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake_bin = dir.join("gcloud");
        std::fs::write(&fake_bin, "#!/bin/sh\n").unwrap();

        let found = find_gcloud_binary(&fake_bin.display().to_string());
        assert_eq!(found.as_deref(), Some(fake_bin.as_path()));

        let _ = std::fs::remove_file(&fake_bin);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn parse_gcloud_value_filters_unset() {
        assert_eq!(parse_gcloud_value("(unset)\n"), None);
        assert_eq!(parse_gcloud_value("   "), None);
        assert_eq!(
            parse_gcloud_value("dev@example.com\n"),
            Some("dev@example.com".to_string())
        );
    }

    #[test]
    fn parse_agy_login_and_usage_extracts_groups_and_paid_signal() {
        assert_eq!(
            parse_agy_login_status("Signed in as dev@example.com (Google OAuth).\n"),
            Some("dev@example.com".to_string())
        );
        assert_eq!(parse_agy_login_status("Not signed in"), None);

        let json = r#"{
            "status": "SUCCESS",
            "command": {
                "name": "usage",
                "data": {
                    "groups": [
                        {
                            "name": "Gemini Models",
                            "description": "Models within this group: Gemini 4 Neon, Gemini 4 Carbon, Gemini 4 Hydrogen",
                            "buckets": [
                                {"id": "gemini-weekly", "name": "Weekly Limit Remaining", "window": "weekly", "remaining_fraction": 0.76, "reset_time": "2026-12-17T12:23:54Z"},
                                {"id": "gemini-5h", "name": "Five Hour Limit Remaining", "window": "5h", "remaining_fraction": 0.99, "reset_time": "2026-12-16T13:22:06Z"}
                            ]
                        },
                        {
                            "name": "Claude and GPT models",
                            "description": "Models within this group: Claude Opus 5.5, Claude Sonnet 5.5",
                            "buckets": [
                                {"id": "3p-weekly", "name": "Weekly Limit Remaining", "window": "weekly", "remaining_fraction": 1.0}
                            ]
                        }
                    ]
                }
            }
        }"#;
        let info = parse_agy_usage_json(json, "/usr/bin/agy", Some("dev@example.com".into())).unwrap();
        assert!(info.paid_models_unlocked);
        assert_eq!(info.groups.len(), 2);
        assert_eq!(info.groups[0].buckets.len(), 2);
        assert!((info.groups[0].buckets[0].remaining_fraction - 0.76).abs() < 1e-6);
    }

    #[test]
    fn format_reset_eta_from_computes_relative_durations() {
        let now = DateTime::parse_from_rfc3339("2026-12-16T09:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(
            format_reset_eta_from("2026-12-17T12:23:54Z", now).as_deref(),
            Some("1d 3h")
        );
        assert_eq!(
            format_reset_eta_from("2026-12-16T13:22:06Z", now).as_deref(),
            Some("4h 22m")
        );
    }

    #[test]
    fn parse_colab_user_info_supports_int_and_string_tiers() {
        let int_json = r#")]}'
        {"subscriptionTier": 1, "paidComputeUnitsBalance": 150.5, "eligibleGpus": ["T4", "A100"]}"#;
        let parsed_int = parse_colab_user_info(int_json).unwrap();
        assert_eq!(parsed_int.subscription_tier.as_deref(), Some("Colab Pro"));
        assert_eq!(parsed_int.paid_compute_units_balance, Some(150.5));
        assert_eq!(parsed_int.eligible_gpus, vec!["T4", "A100"]);

        let str_json = r#"{"subscriptionTier": "SUBSCRIPTION_TIER_PRO_PLUS"}"#;
        let parsed_str = parse_colab_user_info(str_json).unwrap();
        assert_eq!(parsed_str.subscription_tier.as_deref(), Some("Colab Pro+"));
    }

    #[test]
    fn parse_ollama_tags_extracts_model_names() {
        let json = r#"{
            "models": [
                {"name": "qwen2.5-coder:7b", "size": 4683087332},
                {"name": "llama3.2:latest"},
                {"name": "   "}
            ]
        }"#;
        let models = parse_ollama_tags(json).unwrap();
        assert_eq!(models, vec!["qwen2.5-coder:7b", "llama3.2:latest"]);
        assert!(parse_ollama_tags(r#"{"models": []}"#).unwrap().is_empty());
    }

    #[test]
    fn detect_present_env_keys_records_only_names() {
        let present = detect_present_env_keys(API_KEY_ENV_VARS, |name| {
            matches!(name, "GEMINI_API_KEY" | "ANTHROPIC_API_KEY")
        });
        assert_eq!(present, vec!["GEMINI_API_KEY", "ANTHROPIC_API_KEY"]);
    }

    #[test]
    fn telemetry_snapshot_default_has_clean_local_env() {
        let snap = TelemetrySnapshot::default();
        assert!(snap.colab_cli_path.is_none());
        assert_eq!(snap.local_env, LocalDevEnv::default());
        assert!(snap.local_env.ollama_models.is_none());
        assert!(!snap.local_env.lm_studio_running);
    }
}

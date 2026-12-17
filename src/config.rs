use std::fs;
use std::path::PathBuf;

use chrono::{Local, NaiveDate};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// Category for developer and AI product quick-launch links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkCategory {
    AiCreative,
    Developer,
    CloudBilling,
    Custom,
}

impl LinkCategory {
    /// Human-readable label for category chips and badges.
    pub fn label(self) -> &'static str {
        match self {
            Self::AiCreative => "AI & Creative",
            Self::Developer => "Developer",
            Self::CloudBilling => "Billing",
            Self::Custom => "Custom",
        }
    }

    /// All categories in display order.
    pub fn all() -> &'static [Self] {
        &[
            Self::AiCreative,
            Self::Developer,
            Self::CloudBilling,
            Self::Custom,
        ]
    }
}

/// Curated or custom product link entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductLink {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub url: String,
    pub category: LinkCategory,
    pub accent_hex: String,
    pub pinned: bool,
}

/// Google Colab compute unit balance configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColabConfig {
    pub manual_override: bool,
    pub remaining_units: f64,
    pub total_units: f64,
    pub plan: String,
    pub renews_on: String,
    pub url: String,
}

impl Default for ColabConfig {
    fn default() -> Self {
        Self {
            manual_override: false,
            remaining_units: 0.0,
            total_units: 100.0,
            plan: String::new(),
            renews_on: String::new(),
            url: "https://colab.research.google.com".to_string(),
        }
    }
}

/// Gemini subscription & AI credits (Flow / Whisk / Veo) configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeminiSubConfig {
    pub configured: bool,
    pub plan_name: String,
    pub ai_credits_remaining: f64,
    pub ai_credits_total: f64,
    pub renews_on: String,
    pub notes: String,
    pub manage_url: String,
}

impl Default for GeminiSubConfig {
    fn default() -> Self {
        Self {
            configured: false,
            plan_name: String::new(),
            ai_credits_remaining: 0.0,
            ai_credits_total: 0.0,
            renews_on: String::new(),
            notes: String::new(),
            manage_url: "https://one.google.com/ai".to_string(),
        }
    }
}

/// Preset definition for Google One / Workspace Gemini subscription tiers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeminiTierPreset {
    pub name: &'static str,
    pub monthly_credits: f64,
    pub notes: &'static str,
}

/// Known Gemini subscription tiers with typical monthly AI credits.
pub fn gemini_tier_presets() -> &'static [GeminiTierPreset] {
    &[
        GeminiTierPreset {
            name: "Free",
            monthly_credits: 0.0,
            notes: "Standard Gemini access",
        },
        GeminiTierPreset {
            name: "Google AI Plus",
            monthly_credits: 200.0,
            notes: "Expanded Gemini access & monthly AI credits",
        },
        GeminiTierPreset {
            name: "Google AI Pro",
            monthly_credits: 1000.0,
            notes: "Gemini Pro, Flow, Whisk, NotebookLM & 2 TB",
        },
        GeminiTierPreset {
            name: "Google AI Ultra",
            monthly_credits: 25000.0,
            notes: "Highest limits across Gemini, Flow, Veo, Whisk & Jules",
        },
        GeminiTierPreset {
            name: "Google Workspace",
            monthly_credits: 1000.0,
            notes: "Workspace Gemini business/enterprise plan",
        },
    ]
}

/// Persistent application configuration stored in `config.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub dark_mode: bool,
    pub always_on_top: bool,
    pub compact_mode: bool,
    pub auto_refresh_secs: u64,
    pub scratchpad: String,
    pub gcloud_path: String,
    pub agy_path: String,
    pub colab: ColabConfig,
    pub gemini: GeminiSubConfig,
    pub links: Vec<ProductLink>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dark_mode: true,
            always_on_top: false,
            compact_mode: false,
            auto_refresh_secs: 300,
            scratchpad: String::new(),
            gcloud_path: String::new(),
            agy_path: String::new(),
            colab: ColabConfig::default(),
            gemini: GeminiSubConfig::default(),
            links: default_product_links(),
        }
    }
}

impl AppConfig {
    /// Returns the OS-appropriate path to `config.json`.
    pub fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("dev", "lumina", "Lumina")
            .map(|dirs| dirs.config_dir().join("config.json"))
    }

    fn legacy_config_path() -> Option<PathBuf> {
        ProjectDirs::from("dev", "gwidget", "gWidget")
            .map(|dirs| dirs.config_dir().join("config.json"))
    }

    /// Loads config from disk (migrating legacy gWidget config if present) or returns defaults.
    pub fn load() -> Self {
        if let Some(path) = Self::config_path() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str(&raw) {
                    return cfg;
                }
            }
        }
        if let Some(legacy_path) = Self::legacy_config_path() {
            if let Ok(raw) = fs::read_to_string(&legacy_path) {
                if let Ok(cfg) = serde_json::from_str(&raw) {
                    return cfg;
                }
            }
        }
        Self::default()
    }

    /// Saves config to disk, creating parent directories if needed.
    pub fn save(&self) -> Result<PathBuf, String> {
        let path = Self::config_path()
            .ok_or_else(|| "Could not determine platform config directory".to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        fs::write(&path, json).map_err(|e| format!("Failed to write config: {e}"))?;
        Ok(path)
    }
}

/// Computes a safe clamped progress ratio in `0.0..=1.0`.
pub fn safe_ratio(remaining: f64, total: f64) -> f32 {
    if !remaining.is_finite() || !total.is_finite() || total <= 0.0 {
        return 0.0;
    }
    (remaining / total).clamp(0.0, 1.0) as f32
}

/// Computes signed days remaining from today until a `YYYY-MM-DD` date string.
pub fn days_until(date_str: &str) -> Option<i64> {
    days_until_from(date_str.trim(), Local::now().date_naive())
}

/// Pure helper computing signed days from `today` until `date_str` (`YYYY-MM-DD`).
pub fn days_until_from(date_str: &str, today: NaiveDate) -> Option<i64> {
    let target = NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d").ok()?;
    Some((target - today).num_days())
}

/// Formats a single-line compact countdown badge from a `YYYY-MM-DD` date.
pub fn format_short_countdown(date_str: &str, prefix: &str) -> String {
    match days_until(date_str) {
        Some(days) if days > 1 => format!("{prefix} {days}d"),
        Some(1) => format!("{prefix} 1d"),
        Some(0) => "Today".to_string(),
        Some(days) => format!("Expired {}d", -days),
        None if date_str.trim().is_empty() => "No date".to_string(),
        None => date_str.trim().to_string(),
    }
}

fn link(
    id: &str,
    name: &str,
    subtitle: &str,
    url: &str,
    category: LinkCategory,
    accent_hex: &str,
    pinned: bool,
) -> ProductLink {
    ProductLink {
        id: id.to_string(),
        name: name.to_string(),
        subtitle: subtitle.to_string(),
        url: url.to_string(),
        category,
        accent_hex: accent_hex.to_string(),
        pinned,
    }
}

/// Default curated set of Google AI, Creative, Developer, and Cloud Billing products.
pub fn default_product_links() -> Vec<ProductLink> {
    vec![
        // AI & Creative
        link(
            "gemini",
            "Gemini",
            "Multimodal AI chat & Deep Research",
            "https://gemini.google.com",
            LinkCategory::AiCreative,
            "#4E8DF5",
            true,
        ),
        link(
            "flow",
            "Flow",
            "AI filmmaking & Veo studio",
            "https://labs.google/fx/tools/flow",
            LinkCategory::AiCreative,
            "#8B5CF6",
            true,
        ),
        link(
            "stitch",
            "Stitch",
            "AI UI design & frontend prototyping",
            "https://stitch.withgoogle.com",
            LinkCategory::AiCreative,
            "#14B8A6",
            true,
        ),
        link(
            "notebooklm",
            "NotebookLM",
            "Source-grounded notes & audio",
            "https://notebooklm.google.com",
            LinkCategory::AiCreative,
            "#10B981",
            false,
        ),
        link(
            "whisk",
            "Whisk",
            "Visual concept & image remixing",
            "https://labs.google/fx/tools/whisk",
            LinkCategory::AiCreative,
            "#F59E0B",
            false,
        ),
        link(
            "jules",
            "Jules",
            "Asynchronous AI coding agent",
            "https://jules.google.com",
            LinkCategory::AiCreative,
            "#6366F1",
            false,
        ),
        link(
            "labs",
            "Google Labs",
            "Experimental AI tools & FX",
            "https://labs.google",
            LinkCategory::AiCreative,
            "#EC4899",
            false,
        ),
        // Developer
        link(
            "aistudio",
            "Google AI Studio",
            "Prompts, models & Gemini API sandbox",
            "https://aistudio.google.com",
            LinkCategory::Developer,
            "#3B82F6",
            true,
        ),
        link(
            "colab",
            "Google Colab",
            "Managed GPU/TPU Jupyter notebooks",
            "https://colab.research.google.com",
            LinkCategory::Developer,
            "#F97316",
            true,
        ),
        link(
            "firebase-studio",
            "Firebase Studio",
            "Agentic full-stack cloud IDE",
            "https://studio.firebase.google.com",
            LinkCategory::Developer,
            "#F59E0B",
            false,
        ),
        link(
            "cloud-console",
            "Cloud Console",
            "GCP projects, IAM & compute",
            "https://console.cloud.google.com",
            LinkCategory::Developer,
            "#0EA5E9",
            true,
        ),
        link(
            "vertex-ai",
            "Vertex AI Studio",
            "Enterprise Gemini & model garden",
            "https://console.cloud.google.com/vertex-ai/studio",
            LinkCategory::Developer,
            "#8B5CF6",
            false,
        ),
        link(
            "cloud-shell",
            "Cloud Shell",
            "Browser terminal with gcloud CLI",
            "https://shell.cloud.google.com",
            LinkCategory::Developer,
            "#10B981",
            false,
        ),
        link(
            "firebase-console",
            "Firebase Console",
            "Auth, Firestore, Hosting & App Check",
            "https://console.firebase.google.com",
            LinkCategory::Developer,
            "#EF4444",
            false,
        ),
        link(
            "cloud-run",
            "Cloud Run",
            "Serverless containers & services",
            "https://console.cloud.google.com/run",
            LinkCategory::Developer,
            "#4285F4",
            false,
        ),
        link(
            "logs-explorer",
            "Logs Explorer",
            "Cloud Logging queries & diagnostics",
            "https://console.cloud.google.com/logs/query",
            LinkCategory::Developer,
            "#06B6D4",
            false,
        ),
        link(
            "gemini-docs",
            "Gemini API Docs",
            "SDK references & model pricing",
            "https://ai.google.dev",
            LinkCategory::Developer,
            "#4E8DF5",
            false,
        ),
        link(
            "antigravity-docs",
            "Antigravity Docs",
            "Agentic IDE, CLI & customization docs",
            "https://antigravity.google/docs",
            LinkCategory::Developer,
            "#8B5CF6",
            false,
        ),
        // Cloud & Billing
        link(
            "cloud-billing",
            "Cloud Billing",
            "Budgets, invoices & cost breakdown",
            "https://console.cloud.google.com/billing",
            LinkCategory::CloudBilling,
            "#0EA5E9",
            false,
        ),
        link(
            "api-keys",
            "AI Studio Keys",
            "Manage Gemini API keys & quotas",
            "https://aistudio.google.com/apikey",
            LinkCategory::CloudBilling,
            "#6366F1",
            false,
        ),
        link(
            "google-one-ai",
            "Google One AI Plan",
            "Manage Gemini plan & AI credits",
            "https://one.google.com/ai",
            LinkCategory::CloudBilling,
            "#8B5CF6",
            false,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_serialization() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string_pretty(&cfg).expect("serialize default config");
        let parsed: AppConfig = serde_json::from_str(&json).expect("deserialize config");
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn default_links_contain_key_products() {
        let links = default_product_links();
        for required in [
            "Gemini",
            "Flow",
            "Stitch",
            "Google AI Studio",
            "Google Colab",
            "Cloud Console",
            "Cloud Run",
            "Logs Explorer",
            "Antigravity Docs",
            "Cloud Billing",
        ] {
            assert!(
                links.iter().any(|l| l.name == required),
                "missing default product link: {required}"
            );
        }
        assert!(
            !links
                .iter()
                .any(|l| l.id == "cloud-credits" || l.name == "Cloud Credits"),
            "cloud-credits link should be removed"
        );
        assert!(links.iter().filter(|l| l.pinned).count() >= 5);
    }

    #[test]
    fn legacy_config_with_cloud_credits_deserializes_cleanly() {
        let legacy_json = r#"{
            "dark_mode": false,
            "always_on_top": true,
            "compact_mode": false,
            "gcloud_path": "/usr/bin/gcloud",
            "agy_path": "",
            "cloud_credits": {
                "configured": true,
                "remaining": 150.0,
                "total": 300.0,
                "currency": "USD",
                "expires_on": "2027-01-01",
                "label": "Cloud Credits",
                "billing_url": "https://console.cloud.google.com/billing/credits",
                "bigquery_billing_table": "proj.ds.tbl"
            }
        }"#;
        let parsed: AppConfig =
            serde_json::from_str(legacy_json).expect("legacy config should deserialize");
        assert!(!parsed.dark_mode);
        assert!(parsed.always_on_top);
        assert_eq!(parsed.gcloud_path, "/usr/bin/gcloud");
        assert_eq!(parsed.auto_refresh_secs, 300);
        assert!(parsed.scratchpad.is_empty());
    }

    #[test]
    fn safe_ratio_guards_edge_cases() {
        assert!((safe_ratio(50.0, 100.0) - 0.5).abs() < 1e-6);
        assert_eq!(safe_ratio(150.0, 100.0), 1.0);
        assert_eq!(safe_ratio(-10.0, 100.0), 0.0);
        assert_eq!(safe_ratio(10.0, 0.0), 0.0);
        assert_eq!(safe_ratio(10.0, -5.0), 0.0);
        assert_eq!(safe_ratio(f64::NAN, 100.0), 0.0);
    }

    #[test]
    fn days_until_from_parses_dates() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        assert_eq!(days_until_from("2026-12-26", today), Some(10));
        assert_eq!(days_until_from("2026-12-16", today), Some(0));
        assert_eq!(days_until_from("2026-12-10", today), Some(-6));
        assert_eq!(days_until_from("not-a-date", today), None);
    }

    #[test]
    fn default_balances_are_unset_until_configured() {
        let cfg = AppConfig::default();
        assert!(!cfg.colab.manual_override);
        assert!(!cfg.gemini.configured);
        assert_eq!(cfg.auto_refresh_secs, 300);
        assert!(cfg.scratchpad.is_empty());
        assert!(gemini_tier_presets().iter().any(|p| p.name == "Google AI Ultra"));
    }
}

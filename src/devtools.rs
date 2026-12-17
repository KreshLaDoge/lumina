/// Estimated character, word, token counts, and approximate input API costs for a prompt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenEstimate {
    pub chars: usize,
    pub words: usize,
    pub est_tokens: usize,
    pub gemini_flash_usd: f64,
    pub gemini_pro_usd: f64,
    pub claude_sonnet_usd: f64,
}

/// Approximate input token pricing (USD per 1M tokens).
const GEMINI_FLASH_USD_PER_M: f64 = 0.15;
const GEMINI_PRO_USD_PER_M: f64 = 1.25;
const CLAUDE_SONNET_USD_PER_M: f64 = 3.00;

/// Estimates token count and approximate input API cost across Gemini Flash, Gemini Pro,
/// and Claude Sonnet for the provided prompt text.
pub fn estimate_tokens(text: &str) -> TokenEstimate {
    let chars = text.chars().count();
    let words = text.split_whitespace().count();

    let est_tokens = if text.trim().is_empty() {
        0
    } else {
        let char_est = chars.div_ceil(4);
        let word_est = (words * 4).div_ceil(3);
        char_est.max(word_est)
    };

    let millions = est_tokens as f64 / 1_000_000.0;
    TokenEstimate {
        chars,
        words,
        est_tokens,
        gemini_flash_usd: millions * GEMINI_FLASH_USD_PER_M,
        gemini_pro_usd: millions * GEMINI_PRO_USD_PER_M,
        claude_sonnet_usd: millions * CLAUDE_SONNET_USD_PER_M,
    }
}

/// Returns `true` if `url` targets `console.cloud.google.com` or `shell.cloud.google.com`.
fn is_project_aware_gcp_host(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let Some(rest) = rest else {
        return false;
    };
    let host_end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let host = &rest[..host_end];
    host.eq_ignore_ascii_case("console.cloud.google.com")
        || host.eq_ignore_ascii_case("shell.cloud.google.com")
}

/// Appends `?project=<id>` (or `&project=<id>`) for `console.cloud.google.com` and
/// `shell.cloud.google.com` URLs when an active project is set and `project=` is not already present.
pub fn project_aware_url(base_url: &str, active_project: Option<&str>) -> String {
    let trimmed_url = base_url.trim();
    let Some(project) = active_project.map(str::trim).filter(|p| !p.is_empty()) else {
        return trimmed_url.to_string();
    };

    if !is_project_aware_gcp_host(trimmed_url) {
        return trimmed_url.to_string();
    }

    let (before_frag, frag) = match trimmed_url.find('#') {
        Some(idx) => (&trimmed_url[..idx], Some(&trimmed_url[idx..])),
        None => (trimmed_url, None),
    };

    if let Some(q_idx) = before_frag.find('?') {
        let query = &before_frag[q_idx + 1..];
        let has_project_param = query
            .split('&')
            .any(|pair| pair.starts_with("project=") || pair == "project");
        if has_project_param {
            return trimmed_url.to_string();
        }
        let sep = if query.is_empty() || query.ends_with('&') {
            ""
        } else {
            "&"
        };
        match frag {
            Some(f) => format!("{before_frag}{sep}project={project}{f}"),
            None => format!("{before_frag}{sep}project={project}"),
        }
    } else {
        match frag {
            Some(f) => format!("{before_frag}?project={project}{f}"),
            None => format!("{before_frag}?project={project}"),
        }
    }
}

/// One-click copyable developer CLI snippet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevSnippet {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub command: String,
}

/// Builds curated 1-click copyable CLI commands tailored to the active GCP project and account.
pub fn quick_dev_snippets(
    active_project: Option<&str>,
    account: Option<&str>,
) -> Vec<DevSnippet> {
    let proj = active_project
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("<PROJECT_ID>");
    let acct = account
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("<ACCOUNT_EMAIL>");

    vec![
        DevSnippet {
            id: "gcloud-set-project",
            label: "Set GCP Project",
            description: "Switch default gcloud CLI project",
            command: format!("gcloud config set project {proj}"),
        },
        DevSnippet {
            id: "export-gcp-project",
            label: "Export Project Env",
            description: "Export GOOGLE_CLOUD_PROJECT in shell",
            command: format!("export GOOGLE_CLOUD_PROJECT={proj}"),
        },
        DevSnippet {
            id: "gcloud-access-token",
            label: "Print Access Token",
            description: "Print short-lived OAuth bearer token",
            command: "gcloud auth print-access-token".to_string(),
        },
        DevSnippet {
            id: "gcloud-set-account",
            label: "Set GCP Account",
            description: "Activate gcloud CLI user account",
            command: format!("gcloud config set account {acct}"),
        },
        DevSnippet {
            id: "agy-usage",
            label: "Antigravity Usage",
            description: "Inspect live Antigravity model quotas",
            command: "agy usage --json".to_string(),
        },
        DevSnippet {
            id: "colab-usage",
            label: "Colab Usage",
            description: "Check Colab compute units & runtimes",
            command: "colab usage".to_string(),
        },
        DevSnippet {
            id: "colab-stop-all",
            label: "Stop All Colab VMs",
            description: "Stop all active Colab runtimes now",
            command: "colab stop --all".to_string(),
        },
        DevSnippet {
            id: "colab-adc-login",
            label: "Colab ADC Login",
            description: "Refresh ADC credentials with Colab scope",
            command: "gcloud auth application-default login --scopes=openid,https://www.googleapis.com/auth/cloud-platform,https://www.googleapis.com/auth/userinfo.email,https://www.googleapis.com/auth/colaboratory".to_string(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_tokens_handles_empty_and_whitespace() {
        let empty = estimate_tokens("");
        assert_eq!(empty.chars, 0);
        assert_eq!(empty.words, 0);
        assert_eq!(empty.est_tokens, 0);
        assert_eq!(empty.gemini_flash_usd, 0.0);
        assert_eq!(empty.gemini_pro_usd, 0.0);
        assert_eq!(empty.claude_sonnet_usd, 0.0);

        let ws = estimate_tokens("   \n\t  ");
        assert_eq!(ws.chars, 7);
        assert_eq!(ws.words, 0);
        assert_eq!(ws.est_tokens, 0);
    }

    #[test]
    fn estimate_tokens_scales_costs_monotonically() {
        let est = estimate_tokens("Explain how Rust ownership and borrowing prevent data races.");
        assert_eq!(est.words, 9);
        assert!(est.chars > 50);
        assert!(est.est_tokens >= 12);
        assert!(est.gemini_flash_usd > 0.0);
        assert!(est.gemini_flash_usd < est.gemini_pro_usd);
        assert!(est.gemini_pro_usd < est.claude_sonnet_usd);
    }

    #[test]
    fn estimate_tokens_handles_dense_code_without_spaces() {
        let dense = "x".repeat(400);
        let est = estimate_tokens(&dense);
        assert_eq!(est.chars, 400);
        assert_eq!(est.words, 1);
        assert_eq!(est.est_tokens, 100);
    }

    #[test]
    fn project_aware_url_appends_project_for_gcp_console_and_shell() {
        assert_eq!(
            project_aware_url("https://console.cloud.google.com/run", Some("my-proj")),
            "https://console.cloud.google.com/run?project=my-proj"
        );
        assert_eq!(
            project_aware_url("https://shell.cloud.google.com", Some("my-proj")),
            "https://shell.cloud.google.com?project=my-proj"
        );
        assert_eq!(
            project_aware_url(
                "https://console.cloud.google.com/logs/query?tab=logs",
                Some("my-proj")
            ),
            "https://console.cloud.google.com/logs/query?tab=logs&project=my-proj"
        );
        assert_eq!(
            project_aware_url(
                "https://console.cloud.google.com/vertex-ai/studio#prompt",
                Some("my-proj")
            ),
            "https://console.cloud.google.com/vertex-ai/studio?project=my-proj#prompt"
        );
    }

    #[test]
    fn project_aware_url_preserves_existing_project_and_non_gcp_hosts() {
        let with_proj = "https://console.cloud.google.com/run?project=existing";
        assert_eq!(project_aware_url(with_proj, Some("other")), with_proj);

        let non_gcp = "https://aistudio.google.com";
        assert_eq!(project_aware_url(non_gcp, Some("my-proj")), non_gcp);

        let spoofed = "https://console.cloud.google.com.example.com/run";
        assert_eq!(project_aware_url(spoofed, Some("my-proj")), spoofed);

        let no_proj = "https://console.cloud.google.com/run";
        assert_eq!(project_aware_url(no_proj, None), no_proj);
        assert_eq!(project_aware_url(no_proj, Some("   ")), no_proj);
    }

    #[test]
    fn quick_dev_snippets_interpolates_project_and_account() {
        let with_ctx = quick_dev_snippets(Some("prod-ai-42"), Some("dev@example.com"));
        assert!(with_ctx.len() >= 6);
        assert!(with_ctx
            .iter()
            .any(|s| s.command == "gcloud config set project prod-ai-42"));
        assert!(with_ctx
            .iter()
            .any(|s| s.command == "export GOOGLE_CLOUD_PROJECT=prod-ai-42"));
        assert!(with_ctx
            .iter()
            .any(|s| s.command == "gcloud config set account dev@example.com"));
        assert!(with_ctx.iter().any(|s| s.command == "colab stop --all"));
        assert!(with_ctx.iter().any(|s| s.command == "agy usage --json"));

        let without_ctx = quick_dev_snippets(None, None);
        assert!(without_ctx
            .iter()
            .any(|s| s.command == "gcloud config set project <PROJECT_ID>"));
        assert!(without_ctx
            .iter()
            .any(|s| s.command == "gcloud config set account <ACCOUNT_EMAIL>"));
    }
}

/// Parsed Gemini subscription tier and AI credit balance from pasted Google One text.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedGeminiPlan {
    pub plan_name: String,
    pub credits_remaining: Option<f64>,
    pub credits_total: Option<f64>,
}

/// Parses pasted Google One / Gemini subscription text into plan name and optional AI credits.
pub fn parse_gemini_plan_clipboard(text: &str) -> Option<ParsedGeminiPlan> {
    let lower = text.to_lowercase();
    let plan_name = if lower.contains("ai ultra") || lower.contains("gemini ultra") {
        "Google AI Ultra"
    } else if lower.contains("ai pro") || lower.contains("gemini pro") {
        "Google AI Pro"
    } else if lower.contains("ai plus") {
        "Google AI Plus"
    } else if lower.contains("gemini advanced") {
        "Gemini Advanced"
    } else if lower.contains("google workspace") || lower.contains("workspace") {
        "Google Workspace"
    } else {
        return None;
    };

    let (credits_remaining, credits_total) = extract_ai_credits(text);

    Some(ParsedGeminiPlan {
        plan_name: plan_name.to_string(),
        credits_remaining,
        credits_total,
    })
}

fn normalize_number_str(s: &str) -> Option<f64> {
    let cleaned: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return None;
    }

    let last_dot = cleaned.rfind('.');
    let last_comma = cleaned.rfind(',');

    let normalized = match (last_dot, last_comma) {
        (Some(d), Some(c)) => {
            if c > d {
                // European: "1.234,56" -> "1234.56"
                cleaned.replace('.', "").replace(',', ".")
            } else {
                // US: "1,234.56" -> "1234.56"
                cleaned.replace(',', "")
            }
        }
        (None, Some(c)) => {
            let decimals = cleaned.len() - c - 1;
            if decimals == 3 && cleaned.matches(',').count() >= 1 {
                // Thousands separator like "25,000"
                cleaned.replace(',', "")
            } else {
                // Decimal comma like "6450,50"
                cleaned.replace(',', ".")
            }
        }
        (Some(d), None) => {
            let decimals = cleaned.len() - d - 1;
            if cleaned.matches('.').count() > 1 || (decimals == 3 && cleaned.len() > 4) {
                cleaned.replace('.', "")
            } else {
                cleaned
            }
        }
        (None, None) => cleaned,
    };

    normalized.parse::<f64>().ok()
}

fn extract_ai_credits(text: &str) -> (Option<f64>, Option<f64>) {
    // Pattern 1: "24,150 / 25,000" or "820/1000"
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for (idx, tok) in tokens.iter().enumerate() {
        if let Some((left, right)) = tok.split_once('/') {
            if let (Some(a), Some(b)) = (normalize_number_str(left), normalize_number_str(right)) {
                return (Some(a), Some(b));
            }
        }
        if *tok == "/" && idx > 0 && idx + 1 < tokens.len() {
            if let (Some(a), Some(b)) = (
                normalize_number_str(tokens[idx - 1]),
                normalize_number_str(tokens[idx + 1]),
            ) {
                return (Some(a), Some(b));
            }
        }
    }

    // Pattern 2: "<number> AI credits" or "<number> credits"
    for win in tokens.windows(2) {
        let second = win[1]
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if second == "credits" || second == "credit" {
            if let Some(val) = normalize_number_str(win[0]) {
                return (Some(val), None);
            }
        }
    }
    for win in tokens.windows(3) {
        let second = win[1].to_lowercase();
        let third = win[2]
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if second == "ai" && (third == "credits" || third == "credit") {
            if let Some(val) = normalize_number_str(win[0]) {
                return (Some(val), None);
            }
        }
    }

    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_gemini_plan_ultra_and_pro() {
        let ultra = parse_gemini_plan_clipboard(
            "Your plan: Google AI Ultra\nAI credits: 24,150 / 25,000 remaining",
        )
        .unwrap();
        assert_eq!(ultra.plan_name, "Google AI Ultra");
        assert_eq!(ultra.credits_remaining, Some(24150.0));
        assert_eq!(ultra.credits_total, Some(25000.0));

        let pro = parse_gemini_plan_clipboard("Google AI Pro · 820 AI credits left").unwrap();
        assert_eq!(pro.plan_name, "Google AI Pro");
        assert_eq!(pro.credits_remaining, Some(820.0));
        assert_eq!(pro.credits_total, None);
    }

    #[test]
    fn parse_gemini_plan_supports_plus_workspace_and_compact_slash() {
        let plus = parse_gemini_plan_clipboard("Google AI Plus: 150/200 credits").unwrap();
        assert_eq!(plus.plan_name, "Google AI Plus");
        assert_eq!(plus.credits_remaining, Some(150.0));
        assert_eq!(plus.credits_total, Some(200.0));

        let ws = parse_gemini_plan_clipboard("Google Workspace Enterprise").unwrap();
        assert_eq!(ws.plan_name, "Google Workspace");
        assert_eq!(ws.credits_remaining, None);
        assert_eq!(ws.credits_total, None);

        assert_eq!(parse_gemini_plan_clipboard("Unrelated clipboard text"), None);
    }
}

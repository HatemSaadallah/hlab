//! Reading and managing sign-in state for Claude Code, Codex, and AGY. Every function
//! here runs a CLI and can take seconds: call them off any UI or workspace thread.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    SignedIn {
        account: Option<String>,
        detail: Option<String>,
    },
    SignedOut,
    Unavailable(String),
}

impl AccountStatus {
    pub fn is_signed_in(&self) -> bool {
        matches!(self, AccountStatus::SignedIn { .. })
    }

    pub fn headline(&self) -> String {
        match self {
            AccountStatus::SignedIn {
                account: Some(account),
                ..
            } => account.clone(),
            AccountStatus::SignedIn { account: None, .. } => "Signed in".to_string(),
            AccountStatus::SignedOut => "Not signed in".to_string(),
            AccountStatus::Unavailable(err) => format!("Unavailable: {err}"),
        }
    }

    pub fn subline(&self) -> Option<&str> {
        match self {
            AccountStatus::SignedIn { detail, .. } => detail.as_deref(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AccountsState {
    pub claude: AccountStatus,
    pub codex: AccountStatus,
    pub agy: AccountStatus,
}

impl Default for AccountsState {
    fn default() -> Self {
        Self {
            claude: AccountStatus::SignedOut,
            codex: AccountStatus::SignedOut,
            agy: AccountStatus::SignedOut,
        }
    }
}

impl AccountsState {
    pub fn refresh_all(&mut self) {
        self.claude = read_claude_account();
        self.codex = read_codex_account();
        self.agy = read_agy_account();
    }
}

pub fn read_claude_account() -> AccountStatus {
    let output = match Command::new("claude").args(["auth", "status"]).output() {
        Ok(output) => output,
        Err(error) => {
            return AccountStatus::Unavailable(format!("Claude CLI unavailable: {error}"));
        }
    };
    let status: Value = match serde_json::from_slice(&output.stdout) {
        Ok(status) => status,
        Err(error) => {
            return AccountStatus::Unavailable(format!("Could not parse auth status: {error}"));
        }
    };
    parse_claude_status(&status, output.status.success())
}

fn parse_claude_status(status: &Value, exited_ok: bool) -> AccountStatus {
    let Some(logged_in) = status.get("loggedIn").and_then(Value::as_bool) else {
        return AccountStatus::Unavailable("Missing loggedIn field.".into());
    };
    if !logged_in {
        return AccountStatus::SignedOut;
    }
    if !exited_ok {
        return AccountStatus::Unavailable("Auth status returned a non-zero exit code.".into());
    }
    let email = status
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(read_claude_fallback_email);
    let mut parts = Vec::new();
    for key in ["orgName", "planTier", "authMethod"] {
        if let Some(val) = status
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(val.to_string());
        }
    }
    if parts.is_empty()
        && let Some(sub) = status.get("subscriptionType").and_then(Value::as_str)
    {
        parts.push(sub.to_string());
    }
    AccountStatus::SignedIn {
        account: email,
        detail: (!parts.is_empty()).then(|| parts.join(" · ")),
    }
}

fn read_claude_fallback_email() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    let text = std::fs::read_to_string(PathBuf::from(home).join(".claude.json")).ok()?;
    let json: Value = serde_json::from_str(&text).ok()?;
    json.get("oauthAccount")?
        .get("emailAddress")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn read_codex_account() -> AccountStatus {
    let output = match Command::new("codex").args(["login", "status"]).output() {
        Ok(output) => output,
        Err(error) => {
            return AccountStatus::Unavailable(format!("Codex CLI unavailable: {error}"));
        }
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let trimmed = combined.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !output.status.success() || lower.contains("not logged in") {
        return AccountStatus::SignedOut;
    }
    let auth_json = read_codex_auth_json();
    parse_codex_account(trimmed, auth_json.as_ref())
}

fn read_codex_auth_json() -> Option<Value> {
    let base = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".codex")))?;
    let text = std::fs::read_to_string(base.join("auth.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn parse_codex_account(status_text: &str, auth: Option<&Value>) -> AccountStatus {
    let mut email = None;
    let mut parts = Vec::new();
    if let Some(auth) = auth {
        if let Some(id_token) = auth
            .get("tokens")
            .and_then(|t| t.get("id_token"))
            .and_then(Value::as_str)
            && let Some(claims) = decode_jwt_payload(id_token)
        {
            email = claims
                .get("email")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if let Some(plan) = claims
                .get("https://api.openai.com/auth")
                .and_then(|a| a.get("chatgpt_plan_type"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                parts.push(format!("ChatGPT {plan}"));
            }
        }
        if parts.is_empty()
            && let Some(mode) = auth.get("auth_mode").and_then(Value::as_str)
        {
            parts.push(mode.to_string());
        }
    }
    if parts.is_empty() && !status_text.is_empty() {
        parts.push(
            status_text
                .lines()
                .next()
                .unwrap_or(status_text)
                .to_string(),
        );
    }
    AccountStatus::SignedIn {
        account: email,
        detail: (!parts.is_empty()).then(|| parts.join(" · ")),
    }
}

pub fn read_agy_account() -> AccountStatus {
    let output = match Command::new("agy").arg("--version").output() {
        Ok(output) if output.status.success() => output,
        Ok(_) => return AccountStatus::SignedOut,
        Err(error) => {
            return AccountStatus::Unavailable(format!("AGY CLI unavailable: {error}"));
        }
    };
    let version = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("Antigravity CLI")
        .trim()
        .to_string();
    let config_dir =
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".gemini/antigravity-cli"));
    let configured = config_dir.as_ref().is_some_and(|dir| {
        dir.join("installation_id").exists() || dir.join("settings.json").exists()
    });
    if configured {
        AccountStatus::SignedIn {
            account: Some("Antigravity account".to_string()),
            detail: Some(format!("{version} · managed by Antigravity CLI/IDE")),
        }
    } else {
        AccountStatus::SignedOut
    }
}

pub fn start_claude_login() -> Result<String, String> {
    spawn_login(
        "claude",
        &["auth", "login"],
        "Claude sign-in started. Complete the browser flow, then click Refresh.",
    )
}

pub fn logout_claude() -> Result<String, String> {
    run_logout("claude", &["auth", "logout"], "Logged out of Claude Code.")
}

pub fn start_codex_login() -> Result<String, String> {
    spawn_login(
        "codex",
        &["login"],
        "Codex sign-in started. Complete the browser flow, then click Refresh.",
    )
}

pub fn logout_codex() -> Result<String, String> {
    run_logout("codex", &["logout"], "Logged out of Codex.")
}

fn spawn_login(program: &str, args: &[&str], success_msg: &str) -> Result<String, String> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .map(|mut child| {
            // Reap the sign-in process when the browser flow ends, so it leaves no zombie.
            std::thread::spawn(move || child.wait());
            success_msg.to_string()
        })
        .map_err(|err| format!("Could not start {program} sign-in: {err}"))
}

fn run_logout(program: &str, args: &[&str], success_msg: &str) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|err| format!("Could not run {program} logout: {err}"))?;
    if output.status.success() {
        return Ok(success_msg.to_string());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    let detail = if detail.trim().is_empty() {
        "No error details were returned.".to_string()
    } else {
        detail.trim().chars().take(240).collect()
    };
    Err(format!(
        "{program} logout failed ({}): {detail}",
        output.status
    ))
}

/// Decode the middle payload segment of a JWT without verifying signatures (display only).
fn decode_jwt_payload(jwt: &str) -> Option<Value> {
    let payload_b64 = jwt.split('.').nth(1)?;
    let bytes = decode_base64url(payload_b64)?;
    serde_json::from_slice(&bytes).ok()
}

fn decode_base64url(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for byte in input.bytes() {
        let val = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => continue,
            _ => return None,
        };
        vals.push(val);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        out.push((chunk[0] << 2) | (chunk[1] >> 4));
        if chunk.len() >= 3 {
            out.push((chunk[1] << 4) | (chunk[2] >> 2));
        }
        if chunk.len() == 4 {
            out.push((chunk[2] << 6) | chunk[3]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_claude_account_email_org_and_plan() {
        let status = json!({
            "loggedIn": true,
            "email": "user@example.com",
            "orgName": "MyOrg",
            "planTier": "max_5x",
            "authMethod": "claude.ai"
        });
        assert_eq!(
            parse_claude_status(&status, true),
            AccountStatus::SignedIn {
                account: Some("user@example.com".into()),
                detail: Some("MyOrg · max_5x · claude.ai".into()),
            }
        );
        assert_eq!(
            parse_claude_status(&json!({"loggedIn": false}), true),
            AccountStatus::SignedOut
        );
    }

    #[test]
    fn a_failed_claude_status_while_logged_in_is_unavailable() {
        assert!(matches!(
            parse_claude_status(&json!({"loggedIn": true}), false),
            AccountStatus::Unavailable(_)
        ));
        assert!(matches!(
            parse_claude_status(&json!({}), true),
            AccountStatus::Unavailable(_)
        ));
    }

    #[test]
    fn claude_detail_falls_back_to_the_subscription_type() {
        let status = json!({"loggedIn": true, "email": " a@b.org ", "subscriptionType": "pro"});
        assert_eq!(
            parse_claude_status(&status, true),
            AccountStatus::SignedIn {
                account: Some("a@b.org".into()),
                detail: Some("pro".into()),
            }
        );
    }

    #[test]
    fn codex_without_a_token_uses_the_auth_mode_then_the_status_line() {
        let auth = json!({"auth_mode": "apikey"});
        assert_eq!(
            parse_codex_account("Logged in using an API key\nmore", Some(&auth)),
            AccountStatus::SignedIn {
                account: None,
                detail: Some("apikey".into()),
            }
        );
        assert_eq!(
            parse_codex_account("Logged in using an API key\nmore", None),
            AccountStatus::SignedIn {
                account: None,
                detail: Some("Logged in using an API key".into()),
            }
        );
    }

    #[test]
    fn headlines_read_plainly() {
        assert_eq!(AccountStatus::SignedOut.headline(), "Not signed in");
        let signed_in = AccountStatus::SignedIn {
            account: None,
            detail: None,
        };
        assert_eq!(signed_in.headline(), "Signed in");
        assert_eq!(
            AccountStatus::Unavailable("no CLI".into()).headline(),
            "Unavailable: no CLI"
        );
    }

    #[test]
    fn base64url_decodes_with_and_without_padding() {
        assert_eq!(decode_base64url("aGk").unwrap(), b"hi");
        assert_eq!(decode_base64url("aGk=").unwrap(), b"hi");
        assert!(decode_base64url("a").is_none());
        assert!(decode_base64url("a$b").is_none());
    }

    #[test]
    fn decodes_codex_id_token_email_and_plan() {
        // payload: {"email":"alice@uni.edu","https://api.openai.com/auth":{"chatgpt_plan_type":"edu"}}
        let payload = "eyJlbWFpbCI6ImFsaWNlQHVuaS5lZHUiLCJodHRwczovL2FwaS5vcGVuYWkuY29tL2F1dGgiOnsiY2hhdGdwdF9wbGFuX3R5cGUiOiJlZHUifX0";
        let auth = json!({
            "auth_mode": "chatgpt",
            "tokens": { "id_token": format!("hdr.{payload}.sig") }
        });
        assert_eq!(
            parse_codex_account("Logged in using ChatGPT", Some(&auth)),
            AccountStatus::SignedIn {
                account: Some("alice@uni.edu".into()),
                detail: Some("ChatGPT edu".into()),
            }
        );
    }
}

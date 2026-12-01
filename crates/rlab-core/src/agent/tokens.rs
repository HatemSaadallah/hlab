//! Token counts per card and per playbook step, read from the card's trace and (for
//! earlier sessions recorded before `TraceKind::Tokens`) from Claude, Codex, and AGY
//! local session logs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use serde_json::Value;

use super::protocol::{TokenUsage, parse_claude_tokens};
use super::registry;
use crate::project::trace::{TraceEvent, TraceKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

struct Cached {
    stamp: Stamp,
    usage: TokenUsage,
}

static FILE_CACHE: LazyLock<Mutex<HashMap<PathBuf, Cached>>> = LazyLock::new(Mutex::default);

/// Sum `TraceKind::Tokens` events across the trace (total and per playbook step).
pub fn from_trace(events: &[TraceEvent]) -> (TokenUsage, HashMap<String, TokenUsage>) {
    let mut total = TokenUsage::default();
    let mut by_step: HashMap<String, TokenUsage> = HashMap::new();
    for event in events {
        if let TraceKind::Tokens {
            input,
            output,
            cache_read,
            cache_write,
            ..
        } = event.kind
        {
            let usage = TokenUsage {
                input,
                output,
                cache_read,
                cache_write,
            };
            total.add(usage);
            by_step.entry(event.step.clone()).or_default().add(usage);
        }
    }
    (total, by_step)
}

/// Token usage for a card: prefers `TraceKind::Tokens` recorded in the trace, falling back
/// to summing the card's saved Claude/Codex/AGY session logs for older cards.
pub fn card_tokens(root: &Path, card_id: &str, events: &[TraceEvent]) -> TokenUsage {
    let (from_events, _) = from_trace(events);
    if !from_events.is_empty() {
        return from_events;
    }
    from_saved_sessions(root, card_id)
}

/// Cached token usage for a card when its trace is not already in memory (e.g. board rows).
pub fn card_tokens_from_files(root: &Path, card_id: &str) -> TokenUsage {
    let trace_path = crate::project::layout::traces_dir(root).join(format!("{card_id}.jsonl"));
    let from_events = read_cached(&trace_path, parse_trace_tokens);
    if !from_events.is_empty() {
        return from_events;
    }
    from_saved_sessions(root, card_id)
}

fn parse_trace_tokens(text: &str) -> TokenUsage {
    let mut total = TokenUsage::default();
    for line in text.lines() {
        if !line.contains("\"tokens\"") {
            continue;
        }
        let Ok(event) = serde_json::from_str::<TraceEvent>(line) else {
            continue;
        };
        if let TraceKind::Tokens {
            input,
            output,
            cache_read,
            cache_write,
            ..
        } = event.kind
        {
            total.add(TokenUsage {
                input,
                output,
                cache_read,
                cache_write,
            });
        }
    }
    total
}

/// Sum token counts across any Claude, Codex, and AGY sessions saved for `card_id`.
pub fn from_saved_sessions(root: &Path, card_id: &str) -> TokenUsage {
    let Ok(sessions) = registry::load(root) else {
        return TokenUsage::default();
    };
    let mut total = TokenUsage::default();
    if let Some(sid) = sessions.get(card_id) {
        total.add(claude_session_tokens(sid));
    }
    if let Some(sid) = sessions.get(&registry::codex_key(card_id)) {
        total.add(codex_session_tokens(sid));
    }
    if let Some(sid) = sessions.get(&registry::agy_key(card_id)) {
        total.add(agy_session_tokens(sid));
    }
    total
}

/// Cumulative tokens recorded in an AGY conversation's `transcript.jsonl`.
pub fn agy_session_tokens(session_id: &str) -> TokenUsage {
    let Some(home) = home_dir() else {
        return TokenUsage::default();
    };
    let path = home
        .join(".gemini/antigravity-cli/brain")
        .join(session_id)
        .join(".system_generated/logs/transcript.jsonl");
    read_cached(&path, parse_agy_transcript)
}

/// Cumulative tokens recorded in a Claude Code session JSONL file.
pub fn claude_session_tokens(session_id: &str) -> TokenUsage {
    let Some(home) = home_dir() else {
        return TokenUsage::default();
    };
    let projects = home.join(".claude/projects");
    let target = format!("{session_id}.jsonl");
    let Ok(entries) = std::fs::read_dir(projects) else {
        return TokenUsage::default();
    };
    for entry in entries.flatten() {
        let candidate = entry.path().join(&target);
        if candidate.is_file() {
            return read_cached(&candidate, parse_claude_transcript);
        }
    }
    TokenUsage::default()
}

/// Cumulative tokens recorded in a Codex session JSONL file.
pub fn codex_session_tokens(thread_id: &str) -> TokenUsage {
    let Some(home) = home_dir() else {
        return TokenUsage::default();
    };
    let suffix = format!("{thread_id}.jsonl");
    let Some(path) = find_codex_session(&home.join(".codex/sessions"), &suffix) else {
        return TokenUsage::default();
    };
    read_cached(&path, parse_codex_transcript)
}

fn find_codex_session(dir: &Path, suffix: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_codex_session(&path, suffix) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(suffix))
        {
            return Some(path);
        }
    }
    None
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn read_cached(path: &Path, parse: fn(&str) -> TokenUsage) -> TokenUsage {
    let Ok(meta) = std::fs::metadata(path) else {
        return TokenUsage::default();
    };
    let stamp = Stamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    };
    {
        let cache = FILE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hit) = cache.get(path).filter(|hit| hit.stamp == stamp) {
            return hit.usage;
        }
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return TokenUsage::default();
    };
    let usage = parse(&text);
    FILE_CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_path_buf(), Cached { stamp, usage });
    usage
}

pub fn parse_agy_transcript(text: &str) -> TokenUsage {
    let mut total = TokenUsage::default();
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let usage = TokenUsage {
            input: value["input_tokens"].as_u64().unwrap_or(0),
            output: value["output_tokens"].as_u64().unwrap_or(0),
            cache_read: value["cache_read_tokens"].as_u64().unwrap_or(0),
            cache_write: value["cache_write_tokens"].as_u64().unwrap_or(0),
        };
        total.add(usage);
    }
    total
}

pub fn parse_claude_transcript(text: &str) -> TokenUsage {
    let mut total = TokenUsage::default();
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(usage) = value
            .pointer("/message/usage")
            .and_then(parse_claude_tokens)
        {
            total.add(usage);
        }
    }
    total
}

pub fn parse_codex_transcript(text: &str) -> TokenUsage {
    let mut latest = TokenUsage::default();
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value["type"] != "event_msg" || value["payload"]["type"] != "token_count" {
            continue;
        }
        let Some(total) = value.pointer("/payload/info/total_token_usage") else {
            continue;
        };
        if let Some(usage) = parse_codex_breakdown(total) {
            latest = usage;
        }
    }
    latest
}

/// Parse Codex token breakdown (`input_tokens` / `inputTokens` includes cached tokens).
pub fn parse_codex_breakdown(value: &Value) -> Option<TokenUsage> {
    let raw_in = value["input_tokens"]
        .as_u64()
        .or_else(|| value["inputTokens"].as_u64())
        .unwrap_or(0);
    let cached = value["cached_input_tokens"]
        .as_u64()
        .or_else(|| value["cachedInputTokens"].as_u64())
        .unwrap_or(0);
    let cache_write = value["cache_write_input_tokens"]
        .as_u64()
        .or_else(|| value["cacheWriteInputTokens"].as_u64())
        .unwrap_or(0);
    let output = value["output_tokens"]
        .as_u64()
        .or_else(|| value["outputTokens"].as_u64())
        .unwrap_or(0);
    let usage = TokenUsage {
        input: raw_in.saturating_sub(cached),
        output,
        cache_read: cached,
        cache_write,
    };
    (!usage.is_empty()).then_some(usage)
}

/// Parse ACP `usage` payload when present in an AGY prompt result or session update.
pub fn parse_acp_usage(usage: &Value) -> Option<TokenUsage> {
    let tokens = TokenUsage {
        input: usage["inputTokens"]
            .as_u64()
            .or_else(|| usage["input_tokens"].as_u64())
            .unwrap_or(0),
        output: usage["outputTokens"]
            .as_u64()
            .or_else(|| usage["output_tokens"].as_u64())
            .unwrap_or(0),
        cache_read: usage["cachedReadTokens"]
            .as_u64()
            .or_else(|| usage["cache_read_tokens"].as_u64())
            .unwrap_or(0),
        cache_write: usage["cachedWriteTokens"]
            .as_u64()
            .or_else(|| usage["cache_write_tokens"].as_u64())
            .unwrap_or(0),
    };
    (!tokens.is_empty()).then_some(tokens)
}

/// Compact token count for badges and tables, e.g. `842`, `14.2k`, `2.4M`.
pub fn format_compact(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 10_000 {
        format!("{}k", (tokens + 500) / 1_000)
    } else if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

/// Readable breakdown for tooltips and headers, e.g. `136k in · 2.2M cached · 21k out`.
pub fn format_breakdown(usage: TokenUsage) -> String {
    let mut parts = Vec::new();
    if usage.input > 0 {
        parts.push(format!("{} in", format_compact(usage.input)));
    }
    if usage.cache_write > 0 {
        parts.push(format!("{} cache write", format_compact(usage.cache_write)));
    }
    if usage.cache_read > 0 {
        parts.push(format!("{} cached", format_compact(usage.cache_read)));
    }
    if usage.output > 0 {
        parts.push(format!("{} out", format_compact(usage.output)));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_trace_tokens_by_step_and_overall() {
        let events = vec![
            TraceEvent::now(
                "e1",
                "work",
                TraceKind::Tokens {
                    input: 1_000,
                    output: 200,
                    cache_read: 5_000,
                    cache_write: 500,
                    cost_usd: 0.0,
                },
            ),
            TraceEvent::now(
                "e1",
                "work",
                TraceKind::Tokens {
                    input: 500,
                    output: 100,
                    cache_read: 1_000,
                    cache_write: 0,
                    cost_usd: 0.0,
                },
            ),
            TraceEvent::now(
                "e1",
                "check",
                TraceKind::Tokens {
                    input: 300,
                    output: 50,
                    cache_read: 0,
                    cache_write: 0,
                    cost_usd: 0.0,
                },
            ),
        ];
        let (total, by_step) = from_trace(&events);
        assert_eq!(total.total(), 8_650);
        assert_eq!(by_step["work"].total(), 8_300);
        assert_eq!(by_step["check"].total(), 350);
    }

    #[test]
    fn parses_claude_codex_and_agy_transcripts() {
        let claude = r#"{"message":{"usage":{"input_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":500,"output_tokens":40}}}"#;
        let parsed = parse_claude_transcript(claude);
        assert_eq!(parsed.input, 10);
        assert_eq!(parsed.cache_write, 100);
        assert_eq!(parsed.cache_read, 500);
        assert_eq!(parsed.output, 40);

        let codex = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":800,"cache_write_input_tokens":0,"output_tokens":50}}}}"#;
        let parsed = parse_codex_transcript(codex);
        assert_eq!(parsed.input, 200);
        assert_eq!(parsed.cache_read, 800);
        assert_eq!(parsed.output, 50);
        assert_eq!(parsed.total(), 1_050);

        let agy = "{\"input_tokens\":500,\"cache_read_tokens\":2000,\"output_tokens\":80}\n{\"input_tokens\":100,\"cache_read_tokens\":500,\"output_tokens\":20}\n";
        let parsed = parse_agy_transcript(agy);
        assert_eq!(parsed.input, 600);
        assert_eq!(parsed.cache_read, 2_500);
        assert_eq!(parsed.output, 100);
    }

    #[test]
    fn formats_compact_numbers_and_breakdowns() {
        assert_eq!(format_compact(850), "850");
        assert_eq!(format_compact(1_450), "1.4k");
        assert_eq!(format_compact(42_600), "43k");
        assert_eq!(format_compact(2_450_000), "2.5M");
        assert_eq!(
            format_breakdown(TokenUsage {
                input: 136_000,
                output: 21_000,
                cache_read: 2_200_000,
                cache_write: 0,
            }),
            "136k in · 2.2M cached · 21k out"
        );
    }
}

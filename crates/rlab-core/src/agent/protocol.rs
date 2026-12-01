//! Claude Code's stream-json protocol: parsing what the CLI writes on stdout into
//! [`AgentEvent`]s, and building the lines the studio writes on its stdin.

use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    Init {
        session_id: String,
        model: String,
        api_key_source: String,
    },
    Text {
        uuid: String,
        text: String,
    },
    ToolUse {
        uuid: String,
        id: String,
        name: String,
        input: Value,
        /// The subagent call this belongs to, if a subagent made it.
        parent: Option<String>,
    },
    ToolResult {
        tool_use_id: String,
        text: String,
        is_error: bool,
        file_path: Option<String>,
    },
    Permission(PermissionRequest),
    /// A control request the studio does not handle; the session declines it.
    UnsupportedRequest {
        request_id: String,
        subtype: String,
    },
    Usage(Usage),
    /// Token counts used by the agent in a turn (incremental, not cumulative).
    Tokens(TokenUsage),
    TurnDone {
        is_error: bool,
        text: String,
        cost_usd: f64,
    },
    /// Something the driver itself wants the researcher to see, e.g. that a saved
    /// conversation could not be resumed and a new one started.
    Notice {
        text: String,
        error: bool,
    },
    Exited {
        code: Option<i32>,
        stderr_tail: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PermissionRequest {
    pub request_id: String,
    pub tool_name: String,
    pub display_name: String,
    pub input: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitStatus {
    Allowed,
    Warning,
    Rejected,
}

/// Plan usage reported by Claude Code. Utilisation is 0.0-1.0; `resets_at` is Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    pub status: LimitStatus,
    pub resets_at: u64,
    pub five_hour: Option<f64>,
    pub seven_day: Option<f64>,
}

/// Token counts for a turn or summed over a step/card.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TokenUsage {
    pub input: u64,
    pub output: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
}

impl TokenUsage {
    pub fn total(self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    pub fn is_empty(self) -> bool {
        self.total() == 0
    }

    pub fn add(&mut self, other: TokenUsage) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
    }

    pub fn saturating_sub(self, earlier: TokenUsage) -> TokenUsage {
        TokenUsage {
            input: self.input.saturating_sub(earlier.input),
            output: self.output.saturating_sub(earlier.output),
            cache_read: self.cache_read.saturating_sub(earlier.cache_read),
            cache_write: self.cache_write.saturating_sub(earlier.cache_write),
        }
    }
}

/// Parse Claude's `usage` object (`input_tokens`, `output_tokens`, cache fields).
pub fn parse_claude_tokens(usage: &Value) -> Option<TokenUsage> {
    let tokens = TokenUsage {
        input: usage["input_tokens"].as_u64().unwrap_or(0),
        output: usage["output_tokens"].as_u64().unwrap_or(0),
        cache_read: usage["cache_read_input_tokens"].as_u64().unwrap_or(0),
        cache_write: usage["cache_creation_input_tokens"].as_u64().unwrap_or(0),
    };
    (!tokens.is_empty()).then_some(tokens)
}

/// Parse one stdout line. Lines the studio has no use for give `None`.
pub fn parse_line(line: &str) -> Result<Vec<AgentEvent>, serde_json::Error> {
    let message: Value = serde_json::from_str(line)?;
    let kind = message["type"].as_str().unwrap_or_default();
    let events = match kind {
        "system" if message["subtype"] == "init" => vec![AgentEvent::Init {
            session_id: string(&message["session_id"]),
            model: string(&message["model"]),
            api_key_source: string(&message["apiKeySource"]),
        }],
        "assistant" => assistant_events(&message),
        "user" => tool_results(&message),
        "control_request" => vec![control_request(&message)],
        "rate_limit_event" => vec![AgentEvent::Usage(usage(&message["rate_limit_info"]))],
        "result" => {
            let mut events = Vec::new();
            if let Some(tokens) = parse_claude_tokens(&message["usage"]) {
                events.push(AgentEvent::Tokens(tokens));
            }
            events.push(AgentEvent::TurnDone {
                is_error: message["is_error"].as_bool().unwrap_or(false),
                text: string(&message["result"]),
                cost_usd: message["total_cost_usd"].as_f64().unwrap_or(0.0),
            });
            events
        }
        _ => Vec::new(),
    };
    Ok(events)
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn assistant_events(message: &Value) -> Vec<AgentEvent> {
    let uuid = string(&message["uuid"]);
    let parent = message["parent_tool_use_id"].as_str().map(str::to_string);
    let Some(blocks) = message
        .pointer("/message/content")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    blocks
        .iter()
        .filter_map(|block| match block["type"].as_str()? {
            "text" => Some(AgentEvent::Text {
                uuid: uuid.clone(),
                text: string(&block["text"]),
            }),
            "tool_use" => Some(AgentEvent::ToolUse {
                uuid: uuid.clone(),
                id: string(&block["id"]),
                name: string(&block["name"]),
                input: block["input"].clone(),
                parent: parent.clone(),
            }),
            _ => None,
        })
        .collect()
}

fn tool_results(message: &Value) -> Vec<AgentEvent> {
    let Some(blocks) = message
        .pointer("/message/content")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let file_path = message
        .pointer("/tool_use_result/filePath")
        .and_then(Value::as_str)
        .map(str::to_string);
    blocks
        .iter()
        .filter(|block| block["type"] == "tool_result")
        .map(|block| AgentEvent::ToolResult {
            tool_use_id: string(&block["tool_use_id"]),
            text: result_text(&block["content"]),
            is_error: block["is_error"].as_bool().unwrap_or(false),
            file_path: file_path.clone(),
        })
        .collect()
}

/// Tool result content is either a string or a list of content blocks.
fn result_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn control_request(message: &Value) -> AgentEvent {
    let request_id = string(&message["request_id"]);
    let request = &message["request"];
    let subtype = string(&request["subtype"]);
    if subtype != "can_use_tool" {
        return AgentEvent::UnsupportedRequest {
            request_id,
            subtype,
        };
    }
    let tool_name = string(&request["tool_name"]);
    let display_name = request["display_name"]
        .as_str()
        .map_or_else(|| tool_name.clone(), str::to_string);
    AgentEvent::Permission(PermissionRequest {
        request_id,
        tool_name,
        display_name,
        input: request["input"].clone(),
    })
}

fn usage(info: &Value) -> Usage {
    let status = match info["status"].as_str() {
        Some("rejected") => LimitStatus::Rejected,
        Some("allowed_warning") => LimitStatus::Warning,
        _ => LimitStatus::Allowed,
    };
    Usage {
        status,
        resets_at: info["resetsAt"].as_u64().unwrap_or(0),
        five_hour: info
            .pointer("/unifiedWindows/five_hour/utilization")
            .and_then(Value::as_f64),
        seven_day: info
            .pointer("/unifiedWindows/seven_day/utilization")
            .and_then(Value::as_f64),
    }
}

pub fn user_message(text: &str) -> String {
    json!({ "type": "user", "message": { "role": "user", "content": text } }).to_string()
}

pub fn control(request_id: &str, request: Value) -> String {
    json!({ "type": "control_request", "request_id": request_id, "request": request }).to_string()
}

pub fn allow(request_id: &str, updated_input: &Value) -> String {
    respond(
        request_id,
        json!({ "behavior": "allow", "updatedInput": updated_input }),
    )
}

pub fn deny(request_id: &str, message: &str) -> String {
    respond(
        request_id,
        json!({ "behavior": "deny", "message": message }),
    )
}

pub fn decline(request_id: &str, subtype: &str) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "error", "request_id": request_id,
                      "error": format!("Assay studio does not handle {subtype}") }
    })
    .to_string()
}

fn respond(request_id: &str, response: Value) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": request_id, "response": response }
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_request_is_parsed() {
        let line = r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"mcp__rlab__ask_user","display_name":"Ask User","input":{"question":"Red?"}}}"#;
        let events = parse_line(line).unwrap();
        let [AgentEvent::Permission(request)] = events.as_slice() else {
            panic!("expected one permission request, got {events:?}");
        };
        assert_eq!(request.tool_name, "mcp__rlab__ask_user");
        assert_eq!(request.input["question"], "Red?");
    }

    #[test]
    fn assistant_message_yields_text_and_tool_use() {
        let line = r#"{"type":"assistant","uuid":"u1","message":{"content":[{"type":"thinking"},{"type":"text","text":"hi"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#;
        let events = parse_line(line).unwrap();
        assert_eq!(events.len(), 2);
        assert!(matches!(&events[0], AgentEvent::Text { text, .. } if text == "hi"));
        assert!(matches!(&events[1], AgentEvent::ToolUse { name, .. } if name == "Bash"));
    }

    #[test]
    fn tool_result_keeps_written_file_path() {
        let line = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]},"tool_use_result":{"type":"create","filePath":"/p/a.txt"}}"#;
        let events = parse_line(line).unwrap();
        assert!(
            matches!(&events[0], AgentEvent::ToolResult { file_path: Some(path), .. } if path == "/p/a.txt")
        );
    }

    #[test]
    fn rejected_rate_limit_is_reported() {
        let line = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1795798800,"unifiedWindows":{"seven_day":{"utilization":1.0}}}}"#;
        let events = parse_line(line).unwrap();
        let [AgentEvent::Usage(usage)] = events.as_slice() else {
            panic!("expected usage");
        };
        assert_eq!(usage.status, LimitStatus::Rejected);
        assert_eq!(usage.seven_day, Some(1.0));
        assert_eq!(usage.resets_at, 1_795_798_800);
    }

    #[test]
    fn allow_response_carries_the_updated_input() {
        let line = allow("r1", &json!({ "answer": "blue" }));
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            value["response"]["response"]["updatedInput"]["answer"],
            "blue"
        );
        assert_eq!(value["response"]["request_id"], "r1");
    }

    #[test]
    fn result_line_emits_turn_tokens_before_turn_done() {
        let line = r#"{"type":"result","is_error":false,"result":"done","total_cost_usd":0.12,"usage":{"input_tokens":120,"output_tokens":45,"cache_read_input_tokens":5000,"cache_creation_input_tokens":300}}"#;
        let events = parse_line(line).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0],
            AgentEvent::Tokens(TokenUsage {
                input: 120,
                output: 45,
                cache_read: 5000,
                cache_write: 300,
            })
        );
        assert!(matches!(events[1], AgentEvent::TurnDone { is_error: false, .. }));
    }
}

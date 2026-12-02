//! One conversation as the screens draw it, shared by a substep's feed and the project
//! chat: the researcher's messages, the agent's replies, answered questions, notices and
//! one readable line per tool call. Also the request the agent waits on, if any.

use hlab_app::agents::live::{ASK_TOOL, ChatItem, LiveSession};
use hlab_app::agents::questions::{self, Question};
use hlab_app::agents::state::describe_tool;
use hlab_app::agents::summaries::first_line;
use hlab_app::workspace::messaging::shown_text;
use hlab_core::agent::PermissionRequest;
use hlab_core::types::AgentBackend;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ToolState {
    Running,
    Done,
    Failed,
    /// Restored from the trace, which keeps no outcome.
    Recorded,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ChatEntry {
    /// The researcher's words, Markdown.
    User {
        text: String,
    },
    /// The agent's reply, Markdown.
    Agent {
        text: String,
    },
    Question {
        text: String,
        answer: String,
    },
    Notice {
        text: String,
        error: bool,
    },
    Tool {
        /// "Reading train.py", never the tool's internal name.
        description: String,
        /// The command or file it works on, for a closer look.
        detail: String,
        /// Full tool input when it does not fit on one line, shown when expanded.
        input: Option<String>,
        /// Full tool output or rejection error when finished, shown when expanded.
        output: Option<String>,
        state: ToolState,
        /// Made by a subagent rather than the agent itself.
        nested: bool,
    },
}

const TOOL_DETAIL_CHARS: usize = 200;

/// The entry for one chat item, or `None` for items another entry already shows (an
/// `ask_user` call appears as its question).
pub fn chat_entry(item: &ChatItem) -> Option<ChatEntry> {
    let entry = match item {
        ChatItem::User(text) => ChatEntry::User {
            text: shown_text(text).to_string(),
        },
        ChatItem::Agent(text) => ChatEntry::Agent { text: text.clone() },
        ChatItem::Question { text, answer } => ChatEntry::Question {
            text: text.clone(),
            answer: answer.clone(),
        },
        ChatItem::Notice { text, error } => ChatEntry::Notice {
            text: text.clone(),
            error: *error,
        },
        ChatItem::Tool { name, .. } if name == ASK_TOOL => return None,
        ChatItem::Tool {
            name,
            summary,
            input,
            result,
            nested,
            ..
        } => ChatEntry::Tool {
            description: describe_tool(name, summary),
            detail: first_line(summary, TOOL_DETAIL_CHARS),
            input: input.clone(),
            output: result
                .as_ref()
                .map(|(text, _)| text.clone())
                .filter(|text| !text.trim().is_empty()),
            state: match result {
                None => ToolState::Running,
                Some((_, true)) => ToolState::Failed,
                Some((_, false)) => ToolState::Done,
            },
            nested: *nested,
        },
        ChatItem::RecordedTool { name, .. } if name == ASK_TOOL => return None,
        ChatItem::RecordedTool { name, summary } => ChatEntry::Tool {
            description: describe_tool(name, summary),
            detail: first_line(summary, TOOL_DETAIL_CHARS),
            input: None,
            output: None,
            state: ToolState::Recorded,
            nested: false,
        },
    };
    Some(entry)
}

/// The last `limit` items of a conversation (all of it with `None`), and how many earlier
/// items were left out.
pub fn chat_entries(live: Option<&LiveSession>, limit: Option<usize>) -> (Vec<ChatEntry>, u32) {
    let Some(live) = live else {
        return (Vec::new(), 0);
    };
    chat_entries_from_items(&live.chat, limit)
}

/// Convert `ChatItem`s (either from a live session or replayed from a saved trace) into
/// `ChatEntry`s, keeping at most the last `limit` items.
pub fn chat_entries_from_items(items: &[ChatItem], limit: Option<usize>) -> (Vec<ChatEntry>, u32) {
    let skip = limit.map_or(0, |limit| items.len().saturating_sub(limit));
    let entries = items.iter().skip(skip).filter_map(chat_entry).collect();
    (entries, skip as u32)
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOptionView {
    /// Sent back to the agent as the answer.
    pub label: String,
    pub shown: String,
    pub description: Option<String>,
    pub recommended: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QuestionView {
    pub text: String,
    pub header: Option<String>,
    pub options: Vec<QuestionOptionView>,
}

pub fn question_view(question: Question) -> QuestionView {
    let options = question
        .options
        .into_iter()
        .map(|option| QuestionOptionView {
            label: option.label,
            shown: option.shown,
            description: option.description,
            recommended: option.recommended,
        })
        .collect();
    QuestionView {
        text: question.text,
        header: question.header,
        options,
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum PendingRequest {
    Question {
        request_id: String,
        question: QuestionView,
    },
    Permission {
        request_id: String,
        /// What it wants to do, e.g. "Running a command". Never the tool's internal name.
        action: String,
        /// Its input, pretty-printed JSON.
        input: String,
    },
}

/// The request the agent waits on first, and how many more wait behind it.
pub fn pending_request(live: Option<&LiveSession>) -> (Option<PendingRequest>, u32) {
    let Some(live) = live else {
        return (None, 0);
    };
    let more = live.pending.len().saturating_sub(1) as u32;
    (live.pending.front().map(request_view), more)
}

fn request_view(request: &PermissionRequest) -> PendingRequest {
    if let Some(question) = questions::question_of(request) {
        return PendingRequest::Question {
            request_id: request.request_id.clone(),
            question: question_view(question),
        };
    }
    let summary = request.input["command"]
        .as_str()
        .or_else(|| request.input["file_path"].as_str())
        // A Codex file change names its files only in the change it is about to make.
        .unwrap_or("files");
    PendingRequest::Permission {
        request_id: request.request_id.clone(),
        action: describe_tool(&request.tool_name, summary),
        input: serde_json::to_string_pretty(&request.input).unwrap_or_default(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Backend {
    Claude,
    Codex,
    Agy,
}

impl From<AgentBackend> for Backend {
    fn from(backend: AgentBackend) -> Self {
        match backend {
            AgentBackend::Claude => Backend::Claude,
            AgentBackend::Codex => Backend::Codex,
            AgentBackend::Agy => Backend::Agy,
        }
    }
}

impl From<Backend> for AgentBackend {
    fn from(backend: Backend) -> Self {
        match backend {
            Backend::Claude => AgentBackend::Claude,
            Backend::Codex => AgentBackend::Codex,
            Backend::Agy => AgentBackend::Agy,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentBackendOption {
    pub backend: Backend,
    pub label: String,
}

pub fn backend_option(backend: AgentBackend) -> AgentBackendOption {
    AgentBackendOption {
        backend: backend.into(),
        label: backend.label().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use hlab_app::workspace::messaging::CHECKING_NOTE;

    use super::*;

    fn tool(name: &str, result: Option<(String, bool)>) -> ChatItem {
        ChatItem::Tool {
            id: "t1".to_string(),
            name: name.to_string(),
            summary: "src/train.py".to_string(),
            input: None,
            result,
            nested: false,
        }
    }

    #[test]
    fn tool_lines_describe_what_the_agent_does() {
        let Some(ChatEntry::Tool {
            description,
            state,
            detail,
            ..
        }) = chat_entry(&tool("Read", None))
        else {
            panic!("a tool line");
        };
        assert_eq!(description, "Reading train.py");
        assert_eq!(detail, "src/train.py");
        assert_eq!(state, ToolState::Running);
        let failed = chat_entry(&tool("Bash", Some(("exit 1".into(), true))));
        assert!(matches!(
            failed,
            Some(ChatEntry::Tool {
                state: ToolState::Failed,
                ..
            })
        ));
    }

    #[test]
    fn the_question_tool_is_shown_as_its_question_only() {
        assert!(chat_entry(&tool(ASK_TOOL, None)).is_none());
    }

    #[test]
    fn a_tool_call_restored_from_the_trace_is_neither_done_nor_failed() {
        let restored = ChatItem::RecordedTool {
            name: "Bash".to_string(),
            summary: "pytest".to_string(),
        };
        assert!(matches!(
            chat_entry(&restored),
            Some(ChatEntry::Tool {
                state: ToolState::Recorded,
                ..
            })
        ));
    }

    fn permission(tool: &str, display: &str, input: serde_json::Value) -> PermissionRequest {
        PermissionRequest {
            request_id: "p1".to_string(),
            tool_name: tool.to_string(),
            display_name: display.to_string(),
            input,
        }
    }

    fn action_of(request: &PermissionRequest) -> String {
        let PendingRequest::Permission { action, .. } = request_view(request) else {
            panic!("a permission request");
        };
        action
    }

    #[test]
    fn a_permission_request_says_what_it_does_in_plain_words() {
        let hlab_tool = permission(
            "mcp__hlab__update_eta",
            "mcp__hlab__update_eta",
            serde_json::json!({ "minutes": 20 }),
        );
        assert_eq!(action_of(&hlab_tool), "Updating its time estimate");
        let edit = permission("Edit", "Edit files", serde_json::json!({ "itemId": "i1" }));
        assert_eq!(action_of(&edit), "Editing files");
        let read = permission(
            "Read",
            "Read",
            serde_json::json!({ "file_path": "src/train.py" }),
        );
        assert_eq!(action_of(&read), "Reading train.py");
    }

    #[test]
    fn the_researcher_sees_their_own_words_without_hlab_s_note() {
        let sent = ChatItem::User(format!("Is it done?\n\n{CHECKING_NOTE}"));
        let Some(ChatEntry::User { text }) = chat_entry(&sent) else {
            panic!("a user message");
        };
        assert_eq!(text, "Is it done?");
    }
}

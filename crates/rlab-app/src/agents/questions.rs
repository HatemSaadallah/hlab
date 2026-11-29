//! Questions agents ask the researcher with `ask_user`: which are waiting, what they say,
//! and which answer a reply gives.

use std::path::PathBuf;

use rlab_core::agent::PermissionRequest;
use serde_json::Value;

use super::Agents;
use super::live::{ASK_TOOL, prompt_with_attachments};

const RECOMMENDED: &str = "(Recommended)";

/// One option the agent offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOption {
    /// What goes back to the agent when it is picked, exactly as the agent wrote it.
    pub label: String,
    /// The label without the "(Recommended)" marker.
    pub shown: String,
    pub description: Option<String>,
    pub recommended: bool,
}

/// A question as the researcher reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    /// A short topic line some agents add above the question.
    pub header: Option<String>,
    pub options: Vec<QuestionOption>,
}

/// A question an agent is waiting on: the first thing its session needs from the researcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingQuestion {
    pub card: String,
    pub request_id: String,
    pub question: Question,
}

/// The question in an `ask_user` request, or `None` for any other permission request.
pub fn question_of(request: &PermissionRequest) -> Option<Question> {
    (request.tool_name == ASK_TOOL).then(|| question_from_input(&request.input))
}

fn question_from_input(input: &Value) -> Question {
    let text = input["question"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .unwrap_or("Your answer is needed")
        .to_string();
    let header = input["header"]
        .as_str()
        .map(str::trim)
        .filter(|header| !header.is_empty())
        .map(str::to_string);
    let options = input["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(option_from)
        .collect();
    Question {
        text,
        header,
        options,
    }
}

fn option_from(option: &Value) -> Option<QuestionOption> {
    let label = option["label"].as_str()?.to_string();
    let recommended = label.contains(RECOMMENDED);
    let shown = label.replace(RECOMMENDED, "").trim().to_string();
    let description = option["description"]
        .as_str()
        .map(str::trim)
        .filter(|description| !description.is_empty())
        .map(str::to_string);
    Some(QuestionOption {
        label,
        shown,
        description,
        recommended,
    })
}

impl Agents {
    /// Every session whose oldest request is a question, by card id. A session asks one
    /// thing at a time from the researcher's side: later requests wait behind the first.
    pub fn waiting_questions(&self) -> Vec<WaitingQuestion> {
        let mut cards: Vec<&String> = self.live.keys().collect();
        cards.sort();
        cards
            .into_iter()
            .filter_map(|card| {
                let request = self.live[card].pending.front()?;
                Some(WaitingQuestion {
                    card: card.clone(),
                    request_id: request.request_id.clone(),
                    question: question_of(request)?,
                })
            })
            .collect()
    }
}

/// The answer a reply gives: what the researcher typed wins over the option they picked.
pub fn chosen_answer(typed: &str, selected: Option<&str>) -> Result<String, String> {
    let typed = typed.trim();
    if !typed.is_empty() {
        return Ok(typed.to_string());
    }
    selected
        .filter(|option| !option.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "Pick an option or write an answer first.".to_string())
}

/// The answer with files the researcher attached to it, listed for the agent to read.
/// Files alone answer too: the agent is asked to look at them.
pub fn answer_with_files(
    typed: &str,
    selected: Option<&str>,
    files: &[PathBuf],
) -> Result<String, String> {
    match chosen_answer(typed, selected) {
        Ok(answer) => Ok(prompt_with_attachments(&answer, files)),
        Err(_) if !files.is_empty() => Ok(prompt_with_attachments("", files)),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn ask(input: Value) -> PermissionRequest {
        PermissionRequest {
            request_id: "r1".to_string(),
            tool_name: ASK_TOOL.to_string(),
            display_name: "Ask".to_string(),
            input,
        }
    }

    #[test]
    fn the_recommended_marker_becomes_a_flag_and_the_label_is_sent_back_unchanged() {
        let question = question_of(&ask(json!({
            "question": "Which split?",
            "options": [{ "label": "Stratified (Recommended)", "description": "Keeps classes balanced" }, { "label": "Random" }]
        })))
        .unwrap();
        let first = &question.options[0];
        assert_eq!(first.shown, "Stratified");
        assert_eq!(first.label, "Stratified (Recommended)");
        assert!(first.recommended);
        assert_eq!(first.description.as_deref(), Some("Keeps classes balanced"));
        assert!(!question.options[1].recommended);
    }

    #[test]
    fn a_question_without_text_still_reads_as_a_question() {
        let question = question_of(&ask(json!({ "header": "  " }))).unwrap();
        assert_eq!(question.text, "Your answer is needed");
        assert_eq!(question.header, None);
    }

    #[test]
    fn other_permission_requests_are_not_questions() {
        let mut request = ask(json!({ "command": "rm -rf build" }));
        request.tool_name = "Bash".to_string();
        assert_eq!(question_of(&request), None);
    }

    #[test]
    fn typed_text_wins_over_the_selected_option() {
        assert_eq!(
            chosen_answer(" mine ", Some("Random")),
            Ok("mine".to_string())
        );
        assert_eq!(chosen_answer("", Some("Random")), Ok("Random".to_string()));
        assert!(chosen_answer("  ", None).is_err());
    }

    #[test]
    fn files_attached_to_an_answer_are_listed_for_the_agent() {
        let files = [PathBuf::from("/data/plot.png")];
        let answer = answer_with_files("", Some("Random"), &files).unwrap();
        assert!(answer.starts_with("Random"));
        assert!(answer.contains("/data/plot.png"));
        let files_only = answer_with_files(" ", None, &files).unwrap();
        assert!(files_only.contains("/data/plot.png"));
        assert_eq!(answer_with_files("Mine", None, &[]), Ok("Mine".to_string()));
        assert!(answer_with_files("", None, &[]).is_err());
    }
}

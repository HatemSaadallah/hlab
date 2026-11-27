//! AGY's own `ask_question` tool, which `agy acp` turns into an `elicitation/create`
//! form request once the client advertises form elicitation. Seen from `agy` 1.5.18:
//!
//! ```json
//! {"mode": "form", "message": "The agent has a question.", "toolCallId": "call_1",
//!  "requestedSchema": {"type": "object", "properties": {
//!    "q1": {"type": "string", "title": "Red or blue?",
//!           "oneOf": [{"const": "1", "title": "(Recommended) Red"}, {"const": "2", "title": "Blue"}]},
//!    "q1_other": {"type": "string", "title": "Other", "description": "Optional free-form answer to: Red or blue?"}}}}
//! ```
//!
//! The studio asks it like `ask_user`; the researcher's answer goes back in the
//! matching option's `const`, or else in the question's free-form `_other` field.

use serde_json::{Map, Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct FormOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FormQuestion {
    pub key: String,
    pub text: String,
    pub options: Vec<FormOption>,
    pub other_key: Option<String>,
}

/// The questions of one form, in schema order.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestionForm {
    pub questions: Vec<FormQuestion>,
}

const OTHER_SUFFIX: &str = "_other";

impl QuestionForm {
    /// Read a form request. `None` when it holds no question rlab can ask.
    pub fn parse(params: &Value) -> Option<QuestionForm> {
        if params["mode"].as_str() != Some("form") {
            return None;
        }
        let properties = params["requestedSchema"]["properties"].as_object()?;
        let questions: Vec<FormQuestion> = properties
            .iter()
            .filter(|(key, _)| !key.ends_with(OTHER_SUFFIX))
            .filter_map(|(key, schema)| question(key, schema, properties))
            .collect();
        (!questions.is_empty()).then_some(QuestionForm { questions })
    }

    /// The `ask_user`-shaped input the studio shows: `question` and `options`.
    pub fn studio_input(&self) -> Value {
        let text = match self.questions.as_slice() {
            [only] => only.text.clone(),
            many => many
                .iter()
                .enumerate()
                .map(|(i, q)| format!("{}. {}", i + 1, q.text))
                .collect::<Vec<_>>()
                .join("\n"),
        };
        let options: Vec<Value> = match self.questions.as_slice() {
            [only] => only
                .options
                .iter()
                .map(|option| json!({ "label": option.label }))
                .collect(),
            _ => Vec::new(),
        };
        json!({ "question": text, "options": options })
    }

    /// The form `content` for the researcher's answer.
    pub fn content(&self, answer: &str) -> Value {
        let mut content = Map::new();
        for question in &self.questions {
            let chosen = question.matching_option(answer);
            match (chosen, &question.other_key) {
                (Some(option), _) => {
                    content.insert(question.key.clone(), json!(option.value));
                }
                (None, Some(other)) => {
                    content.insert(other.clone(), json!(answer));
                }
                (None, None) => {
                    content.insert(question.key.clone(), json!(answer));
                }
            }
        }
        Value::Object(content)
    }
}

impl FormQuestion {
    /// The option the answer names, by label (ignoring a "(Recommended)" tag) or value.
    fn matching_option(&self, answer: &str) -> Option<&FormOption> {
        let wanted = answer.trim().to_lowercase();
        self.options.iter().find(|option| {
            let label = option.label.trim_start_matches("(Recommended)").trim();
            label.to_lowercase() == wanted
                || option.label.to_lowercase() == wanted
                || option.value == wanted
        })
    }
}

fn question(key: &str, schema: &Value, properties: &Map<String, Value>) -> Option<FormQuestion> {
    let text = schema["title"]
        .as_str()
        .or_else(|| schema["description"].as_str())?
        .to_string();
    let options = schema["oneOf"]
        .as_array()
        .map(|list| list.iter().filter_map(option).collect())
        .unwrap_or_default();
    let other = format!("{key}{OTHER_SUFFIX}");
    Some(FormQuestion {
        key: key.to_string(),
        text,
        options,
        other_key: properties.contains_key(&other).then_some(other),
    })
}

fn option(entry: &Value) -> Option<FormOption> {
    let value = entry["const"].as_str()?.to_string();
    let label = entry["title"].as_str().unwrap_or(&value).to_string();
    Some(FormOption { value, label })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real_form() -> Value {
        json!({
            "sessionId": "s",
            "toolCallId": "call_1",
            "mode": "form",
            "message": "The agent has a question.",
            "requestedSchema": {
                "type": "object",
                "properties": {
                    "q1": {
                        "type": "string",
                        "title": "Red or blue?",
                        "oneOf": [
                            { "const": "1", "title": "(Recommended) Red" },
                            { "const": "2", "title": "Blue" }
                        ]
                    },
                    "q1_other": {
                        "type": "string",
                        "title": "Other",
                        "description": "Optional free-form answer to: Red or blue?"
                    }
                }
            }
        })
    }

    #[test]
    fn form_question_is_shown_like_ask_user() {
        let form = QuestionForm::parse(&real_form()).unwrap();
        let input = form.studio_input();
        assert_eq!(input["question"], "Red or blue?");
        assert_eq!(input["options"][1]["label"], "Blue");
    }

    #[test]
    fn answer_naming_an_option_selects_it() {
        let form = QuestionForm::parse(&real_form()).unwrap();
        assert_eq!(form.content("red"), json!({ "q1": "1" }));
        assert_eq!(form.content("Blue"), json!({ "q1": "2" }));
    }

    #[test]
    fn free_answer_goes_in_the_other_field() {
        let form = QuestionForm::parse(&real_form()).unwrap();
        assert_eq!(form.content("green"), json!({ "q1_other": "green" }));
    }

    #[test]
    fn url_mode_is_not_a_question() {
        let params = json!({ "mode": "url", "url": "https://example.com" });
        assert_eq!(QuestionForm::parse(&params), None);
    }
}

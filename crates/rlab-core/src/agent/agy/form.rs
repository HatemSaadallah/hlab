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
//! The studio asks each question like `ask_user`; each answer goes back in the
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
    /// Read a form request. `None` when it holds no question Assay can ask.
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

    /// One `ask_user`-shaped input (`question`, `options`) per question; the studio
    /// asks them one at a time.
    pub fn studio_inputs(&self) -> Vec<Value> {
        self.questions
            .iter()
            .map(FormQuestion::studio_input)
            .collect()
    }

    /// The form `content` for the researcher's answers, one per question in order.
    /// Unanswered (declined) questions are left out.
    pub fn content(&self, answers: &[Option<String>]) -> Value {
        let mut content = Map::new();
        for (question, answer) in self.questions.iter().zip(answers) {
            if let Some(answer) = answer {
                let (key, value) = question.answer_field(answer);
                content.insert(key, value);
            }
        }
        Value::Object(content)
    }
}

impl FormQuestion {
    fn studio_input(&self) -> Value {
        let options: Vec<Value> = self
            .options
            .iter()
            .map(|option| json!({ "label": option.label }))
            .collect();
        json!({ "question": self.text, "options": options })
    }

    /// The matching option's value, else the free-form `_other` field, else the text.
    fn answer_field(&self, answer: &str) -> (String, Value) {
        match (self.matching_option(answer), &self.other_key) {
            (Some(option), _) => (self.key.clone(), json!(option.value)),
            (None, Some(other)) => (other.clone(), json!(answer)),
            (None, None) => (self.key.clone(), json!(answer)),
        }
    }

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
        let inputs = form.studio_inputs();
        let input = &inputs[0];
        assert_eq!(inputs.len(), 1);
        assert_eq!(input["question"], "Red or blue?");
        assert_eq!(input["options"][1]["label"], "Blue");
    }

    #[test]
    fn answer_naming_an_option_selects_it() {
        let form = QuestionForm::parse(&real_form()).unwrap();
        assert_eq!(form.content(&[Some("red".into())]), json!({ "q1": "1" }));
        assert_eq!(form.content(&[Some("Blue".into())]), json!({ "q1": "2" }));
    }

    #[test]
    fn free_answer_goes_in_the_other_field() {
        let form = QuestionForm::parse(&real_form()).unwrap();
        assert_eq!(
            form.content(&[Some("green".into())]),
            json!({ "q1_other": "green" })
        );
    }

    #[test]
    fn each_question_gets_its_own_answer() {
        let params = json!({
            "mode": "form",
            "requestedSchema": { "type": "object", "properties": {
                "q1": { "type": "string", "title": "Colour?" },
                "q1_other": { "type": "string" },
                "q2": { "type": "string", "title": "Size?",
                        "oneOf": [{ "const": "1", "title": "Small" }, { "const": "2", "title": "Large" }] },
                "q2_other": { "type": "string" }
            }}
        });
        let form = QuestionForm::parse(&params).unwrap();
        let inputs = form.studio_inputs();
        assert_eq!(inputs[1]["question"], "Size?");
        assert_eq!(inputs[1]["options"][1]["label"], "Large");
        let content = form.content(&[Some("blue".into()), Some("large".into())]);
        assert_eq!(content, json!({ "q1_other": "blue", "q2": "2" }));
        assert_eq!(
            form.content(&[None, Some("small".into())]),
            json!({ "q2": "1" })
        );
    }

    #[test]
    fn url_mode_is_not_a_question() {
        let params = json!({ "mode": "url", "url": "https://example.com" });
        assert_eq!(QuestionForm::parse(&params), None);
    }
}

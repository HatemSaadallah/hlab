//! Choosing the session's model from Codex's `model/list`.

use serde_json::Value;

/// What the session knows about models: the one it asks for and the account default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ModelState {
    /// The model sent with `thread/start` and `turn/start`; `None` lets Codex choose.
    pub(super) resolved: Option<String>,
    /// The account's default model, once `model/list` has answered.
    pub(super) account_default: Option<String>,
}

/// Use `wanted` if this account lists it; otherwise the account default. The notice is
/// set when the wanted model was replaced, so the researcher is told.
pub(super) fn choose_model(
    wanted: Option<&str>,
    list_result: &Value,
) -> (ModelState, Option<String>) {
    let account_default = default_model_from_list(list_result);
    let listed = listed_models(list_result);
    let Some(wanted) = wanted else {
        let state = ModelState {
            resolved: account_default.clone(),
            account_default,
        };
        return (state, None);
    };
    let available = listed.iter().any(|id| id == wanted);
    let (resolved, notice) = match (&account_default, available) {
        (Some(default), false) => (
            Some(default.clone()),
            Some(format!(
                "Codex does not offer the model “{wanted}” to this account, so this \
                 session uses the account default “{default}” instead."
            )),
        ),
        _ => (Some(wanted.to_string()), None),
    };
    let state = ModelState {
        resolved,
        account_default,
    };
    (state, notice)
}

/// Pick the account's default visible model from a `model/list` result, falling back to
/// the first visible model if none is marked default.
fn default_model_from_list(result: &Value) -> Option<String> {
    let models = result.get("data")?.as_array()?;
    let visible = |model: &&Value| !model["hidden"].as_bool().unwrap_or(false);
    models
        .iter()
        .filter(visible)
        .find(|model| model["isDefault"].as_bool().unwrap_or(false))
        .and_then(model_id)
        .or_else(|| models.iter().filter(visible).find_map(model_id))
}

/// Every model id in the list, hidden ones included: a hidden model can still be used.
fn listed_models(result: &Value) -> Vec<String> {
    result["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(model_id)
        .collect()
}

fn model_id(model: &Value) -> Option<String> {
    model["id"]
        .as_str()
        .or_else(|| model["model"].as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn model_list() -> Value {
        json!({
            "data": [
                { "id": "old-hidden", "isDefault": true, "hidden": true },
                { "id": "gpt-6.0", "isDefault": false, "hidden": false },
                { "id": "gpt-6.1-sol", "isDefault": true, "hidden": false }
            ]
        })
    }

    #[test]
    fn no_wanted_model_uses_the_visible_account_default_quietly() {
        let (state, notice) = choose_model(None, &model_list());
        assert_eq!(state.resolved.as_deref(), Some("gpt-6.1-sol"));
        assert_eq!(state.account_default.as_deref(), Some("gpt-6.1-sol"));
        assert_eq!(notice, None);
    }

    #[test]
    fn listed_wanted_model_is_kept() {
        let (state, notice) = choose_model(Some("gpt-6.0"), &model_list());
        assert_eq!(state.resolved.as_deref(), Some("gpt-6.0"));
        assert_eq!(notice, None);
    }

    #[test]
    fn unlisted_wanted_model_falls_back_to_default_with_a_notice() {
        let (state, notice) = choose_model(Some("gpt-6.2-astra"), &model_list());
        assert_eq!(state.resolved.as_deref(), Some("gpt-6.1-sol"));
        let notice = notice.unwrap();
        assert!(notice.contains("gpt-6.2-astra"));
        assert!(notice.contains("gpt-6.1-sol"));
    }

    #[test]
    fn empty_list_keeps_the_wanted_model() {
        let (state, notice) = choose_model(Some("gpt-6.2-astra"), &json!({ "data": [] }));
        assert_eq!(state.resolved.as_deref(), Some("gpt-6.2-astra"));
        assert_eq!(notice, None);
    }
}

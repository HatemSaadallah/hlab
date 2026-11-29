//! AGY reports a used-up quota only in words ("⚠ Individual quota reached. … Resets in
//! 3h50…", or a failed prompt "quota exhausted"). Turn those into the same usage event
//! Claude sends, so Assay knows AGY is at its limit (and when it resets) and does not move
//! agents onto it.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::agent::protocol::{AgentEvent, LimitStatus, Usage};

/// The usage event for `text`, when it says AGY's quota is used up.
pub fn quota_event(text: &str) -> Option<AgentEvent> {
    let lower = text.to_lowercase();
    let used_up = ["quota reached", "quota exhausted", "quota exceeded"]
        .iter()
        .any(|phrase| lower.contains(phrase));
    if !used_up {
        return None;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let resets_at = resets_in_secs(&lower).map_or(0, |secs| now + secs);
    Some(AgentEvent::Usage(Usage {
        status: LimitStatus::Rejected,
        resets_at,
        five_hour: None,
        seven_day: None,
    }))
}

/// Seconds in "resets in 3h50", "resets in 3h 50m", "resets in 45m" or "resets in 2h".
fn resets_in_secs(lower: &str) -> Option<u64> {
    let after = &lower[lower.find("resets in")? + "resets in".len()..];
    let mut total = 0;
    let mut number = String::new();
    let mut seen_unit = false;
    for c in after.trim_start().chars() {
        match c {
            '0'..='9' => number.push(c),
            'h' | 'm' | 's' if !number.is_empty() => {
                let value: u64 = number.parse().ok()?;
                total += value
                    * match c {
                        'h' => 3600,
                        'm' => 60,
                        _ => 1,
                    };
                number.clear();
                seen_unit = true;
            }
            ' ' => {}
            _ => break,
        }
    }
    // "3h50": the trailing number after hours is minutes.
    if !number.is_empty() && seen_unit {
        total += number.parse::<u64>().ok()? * 60;
    }
    seen_unit.then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agy_quota_messages_read_as_a_limit_with_its_reset_time() {
        let text = "⚠ Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 3h50…";
        let Some(AgentEvent::Usage(usage)) = quota_event(text) else {
            panic!("not read as a limit");
        };
        assert_eq!(usage.status, LimitStatus::Rejected);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(usage.resets_at.abs_diff(now + 3 * 3600 + 50 * 60) < 5);
        assert!(quota_event("AGY error: quota exhausted").is_some());
        assert!(quota_event("The quota for this disk is fine.").is_none());
    }

    #[test]
    fn reset_times_in_several_shapes() {
        assert_eq!(resets_in_secs("resets in 3h 50m."), Some(13800));
        assert_eq!(resets_in_secs("resets in 45m"), Some(2700));
        assert_eq!(resets_in_secs("resets in 2h"), Some(7200));
        assert_eq!(resets_in_secs("resets in soon"), None);
    }
}

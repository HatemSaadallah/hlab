//! Codex rate-limit snapshots (`account/rateLimits/updated`) as studio [`Usage`].

use serde_json::Value;

use crate::agent::protocol::{LimitStatus, Usage};

/// Share of a window (0.0-1.0) from which the studio warns that a limit is near.
const WARNING_THRESHOLD: f64 = 0.8;

/// Map a `rateLimits` snapshot. Codex reports `usedPercent` as 0-100 and `resetsAt` in
/// Unix seconds; the primary window is the five-hour one, the secondary the weekly one.
pub(super) fn usage_from_rate_limits(limits: &Value) -> Usage {
    let primary = window(limits, "primary");
    let secondary = window(limits, "secondary");
    let five_hour = used_share(primary);
    let seven_day = used_share(secondary);
    let full = |share: Option<f64>| share.is_some_and(|v| v >= 1.0);
    let near = |share: Option<f64>| share.is_some_and(|v| v >= WARNING_THRESHOLD);
    let status = if !limits["rateLimitReachedType"].is_null() || full(five_hour) || full(seven_day)
    {
        LimitStatus::Rejected
    } else if near(five_hour) || near(seven_day) {
        LimitStatus::Warning
    } else {
        LimitStatus::Allowed
    };
    Usage {
        status,
        resets_at: reset_time(primary, secondary, full(seven_day)),
        five_hour,
        seven_day,
    }
}

/// The usage to show when a turn fails on a limit: the last real snapshot marked
/// rejected, so its percentages and reset time are kept.
pub(super) fn limit_reached(last: Option<Usage>) -> Usage {
    let mut usage = last.unwrap_or(Usage {
        status: LimitStatus::Rejected,
        resets_at: 0,
        five_hour: None,
        seven_day: None,
    });
    usage.status = LimitStatus::Rejected;
    usage
}

fn window<'a>(limits: &'a Value, name: &str) -> Option<&'a Value> {
    limits.get(name).filter(|value| !value.is_null())
}

fn used_share(window: Option<&Value>) -> Option<f64> {
    let percent = window?["usedPercent"].as_f64()?;
    Some((percent / 100.0).clamp(0.0, 1.0))
}

/// When the binding limit resets: the weekly window once it is full, else the
/// five-hour window, else whichever is known.
fn reset_time(primary: Option<&Value>, secondary: Option<&Value>, weekly_full: bool) -> u64 {
    let resets_at =
        |window: Option<&Value>| window.and_then(|w| w["resetsAt"].as_u64()).unwrap_or(0);
    let primary_reset = resets_at(primary);
    let secondary_reset = resets_at(secondary);
    if weekly_full && secondary_reset > 0 {
        secondary_reset
    } else if primary_reset > 0 {
        primary_reset
    } else {
        secondary_reset
    }
}

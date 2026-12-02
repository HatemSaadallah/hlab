//! Turning what Slurm, ssh and hlab-core say into words for the researcher.

use std::time::{SystemTime, UNIX_EPOCH};

use hlab_core::Error;

/// Unix seconds, as the screens take times.
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64())
}

/// An error without hlab-core's "configuration:" prefix, which means nothing to a researcher.
pub fn say(err: &Error) -> String {
    match err {
        Error::Config(text) => explain_ssh(text),
        Error::InFile { path, inner } => format!("{}: {}", path.display(), say(inner)),
        other => other.to_string(),
    }
}

/// ssh's own messages, with what to do about the common ones.
fn explain_ssh(text: &str) -> String {
    let hints = [
        (
            "Permission denied",
            "The server refused your SSH key. Check that `ssh` to it works in a terminal without a password.",
        ),
        (
            "Could not resolve hostname",
            "That SSH login's machine name is unknown. Check the spelling, or the alias in ~/.ssh/config.",
        ),
        (
            "Connection timed out",
            "The server did not answer. If it is behind a VPN, give this connection its VPN.",
        ),
        (
            "Host key verification failed",
            "This computer does not know the server's host key yet. Connect once with `ssh` in a terminal to accept it.",
        ),
    ];
    match hints.iter().find(|(seen, _)| text.contains(seen)) {
        Some((_, hint)) => format!("{hint} ({text})"),
        None => text.to_string(),
    }
}

/// Why a Slurm job waits, from its reason code.
pub fn wait_reason(code: &str) -> String {
    let known = match code {
        "Resources" => "waiting for free GPUs or CPUs",
        "Priority" => "behind jobs with higher priority",
        "Dependency" => "waiting for another job to finish",
        "QOSMaxGRESPerUser" | "QOSMaxGRESPerAccount" => "at your QoS GPU limit",
        "QOSMaxCpuPerUserLimit" => "at your QoS CPU limit",
        "QOSMaxJobsPerUserLimit" => "at your QoS limit of running jobs",
        "AssocGrpGRES" | "AssocGrpGRESMinutes" => "at your account's GPU limit",
        "ReqNodeNotAvail" => "the nodes it asked for are unavailable",
        "BeginTime" => "scheduled to start later",
        "JobHeldUser" => "held by you",
        "JobHeldAdmin" => "held by an administrator",
        "PartitionTimeLimit" => "asks for more time than the partition allows",
        "None" | "" => "about to be scheduled",
        _ => return code.to_string(),
    };
    known.to_string()
}

/// Seconds in a Slurm duration: `MM:SS`, `HH:MM:SS` or `D-HH:MM:SS`. `None` for
/// `UNLIMITED`, `INVALID` and anything else.
pub fn slurm_seconds(text: &str) -> Option<f64> {
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (days.parse::<f64>().ok()?, clock),
        None => (0.0, text),
    };
    let parts: Vec<f64> = clock
        .split(':')
        .map(|part| part.parse::<f64>().ok())
        .collect::<Option<_>>()?;
    let seconds = match parts.as_slice() {
        [minutes, seconds] => minutes * 60.0 + seconds,
        [hours, minutes, seconds] => hours * 3600.0 + minutes * 60.0 + seconds,
        _ => return None,
    };
    Some(days * 86_400.0 + seconds)
}

/// How far a running job is through its time limit, from 0 to 1.
pub fn time_used(elapsed: &str, limit: &str) -> Option<f64> {
    let limit = slurm_seconds(limit).filter(|limit| *limit > 0.0)?;
    Some((slurm_seconds(elapsed)? / limit).clamp(0.0, 1.0))
}

/// Bytes as "820 MB", "1.2 GB" or "3.4 TB" (powers of 1024, as `df` and Slurm count).
pub fn size_words(bytes: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes.max(0.0);
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    match unit {
        0 | 1 => format!("{value:.0} {}", units[unit]),
        _ if value >= 100.0 => format!("{value:.0} {}", units[unit]),
        _ => format!("{value:.1} {}", units[unit]),
    }
}

/// Seconds in a Slurm duration, readable: "4 h", "1 day 12 h", "45 min".
pub fn duration_words(text: &str) -> String {
    let Some(seconds) = slurm_seconds(text) else {
        return match text {
            "UNLIMITED" | "" => "no limit".to_string(),
            other => other.to_string(),
        };
    };
    let minutes = (seconds / 60.0).round() as u64;
    let (days, hours, minutes) = (minutes / 1440, minutes % 1440 / 60, minutes % 60);
    let mut parts = Vec::new();
    match days {
        0 => {}
        1 => parts.push("1 day".to_string()),
        n => parts.push(format!("{n} days")),
    }
    if hours > 0 {
        parts.push(format!("{hours} h"));
    }
    if minutes > 0 && days == 0 {
        parts.push(format!("{minutes} min"));
    }
    if parts.is_empty() {
        return "under a minute".to_string();
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slurm_durations_are_read_in_every_shape() {
        assert_eq!(slurm_seconds("15:16"), Some(916.0));
        assert_eq!(slurm_seconds("12:00:00"), Some(43_200.0));
        assert_eq!(slurm_seconds("1-00:00:00"), Some(86_400.0));
        assert_eq!(slurm_seconds("UNLIMITED"), None);
        assert_eq!(time_used("6:00:00", "12:00:00"), Some(0.5));
        assert_eq!(time_used("1:00", "UNLIMITED"), None);
    }

    #[test]
    fn durations_read_as_words() {
        assert_eq!(duration_words("1-00:00:00"), "1 day");
        assert_eq!(duration_words("2-12:00:00"), "2 days 12 h");
        assert_eq!(duration_words("04:30:00"), "4 h 30 min");
        assert_eq!(duration_words("45:00"), "45 min");
        assert_eq!(duration_words("UNLIMITED"), "no limit");
    }

    #[test]
    fn sizes_use_the_largest_sensible_unit() {
        assert_eq!(size_words(512.0), "512 B");
        assert_eq!(size_words(1.5 * 1024.0 * 1024.0 * 1024.0), "1.5 GB");
        assert_eq!(size_words(250.0 * 1024.0 * 1024.0 * 1024.0), "250 GB");
        assert_eq!(size_words(3.0 * 1024f64.powi(4)), "3.0 TB");
    }

    #[test]
    fn wait_reasons_are_explained_and_unknown_ones_kept() {
        assert_eq!(wait_reason("QOSMaxGRESPerUser"), "at your QoS GPU limit");
        assert_eq!(wait_reason("Resources"), "waiting for free GPUs or CPUs");
        assert_eq!(wait_reason("NodeDown"), "NodeDown");
    }

    #[test]
    fn errors_lose_the_configuration_prefix_and_ssh_ones_get_a_hint() {
        let err = Error::Config("ssh hpc: me@hpc: Permission denied (publickey).".into());
        let text = say(&err);
        assert!(
            text.starts_with("The server refused your SSH key."),
            "{text}"
        );
        assert!(text.contains("Permission denied (publickey)"));
        assert_eq!(say(&Error::Config("plain".into())), "plain");
    }
}

use chrono::{DateTime, Local, Utc};

/// Format Unix seconds as a local wall-clock time, including the timezone.
pub fn local_clock(unix_seconds: u64) -> Option<String> {
    let seconds = i64::try_from(unix_seconds).ok()?;
    let utc = DateTime::<Utc>::from_timestamp(seconds, 0)?;
    Some(utc.with_timezone(&Local).format("%H:%M %Z").to_string())
}

/// When something will happen, as the researcher reads it: "18:40" today,
/// "tomorrow 09:10", or "Mon 3 Dec 09:10" further out. `now_unix` decides what "today" is.
pub fn local_when(unix_seconds: u64, now_unix: u64) -> Option<String> {
    let local = |seconds: u64| {
        let seconds = i64::try_from(seconds).ok()?;
        Some(DateTime::<Utc>::from_timestamp(seconds, 0)?.with_timezone(&Local))
    };
    let (when, now) = (local(unix_seconds)?, local(now_unix)?);
    let days_ahead = (when.date_naive() - now.date_naive()).num_days();
    Some(match days_ahead {
        0 => when.format("%H:%M").to_string(),
        1 => when.format("tomorrow %H:%M").to_string(),
        _ => when.format("%a %-d %b %H:%M").to_string(),
    })
}

/// A span of minutes in a few characters: "under a minute", "45 min", "3h 20m", "2d 4h".
pub fn span_label(minutes: f64) -> String {
    let minutes = minutes.max(0.0).round() as u64;
    match minutes {
        0 => "under a minute".to_string(),
        1..60 => format!("{minutes} min"),
        60..1440 => format!("{}h {:02}m", minutes / 60, minutes % 60),
        _ => format!("{}d {}h", minutes / 1440, minutes % 1440 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unix_time_in_the_local_timezone() {
        let timestamp = 1_795_798_800;
        let expected = DateTime::<Utc>::from_timestamp(timestamp, 0)
            .unwrap()
            .with_timezone(&Local)
            .format("%H:%M %Z")
            .to_string();

        assert_eq!(
            local_clock(timestamp as u64).as_deref(),
            Some(expected.as_str())
        );
    }

    #[test]
    fn rejects_timestamps_outside_the_supported_range() {
        assert_eq!(local_clock(u64::MAX), None);
    }

    #[test]
    fn spans_read_naturally_at_every_scale() {
        assert_eq!(span_label(0.2), "under a minute");
        assert_eq!(span_label(45.0), "45 min");
        assert_eq!(span_label(200.0), "3h 20m");
        assert_eq!(span_label(3120.0), "2d 4h");
    }

    #[test]
    fn a_time_later_today_is_just_the_clock() {
        let now = 1_795_798_800;
        let later = local_when(now + 60, now).unwrap();
        assert!(later.len() == 5 || later.starts_with("tomorrow"), "{later}");
        let next_week = local_when(now + 7 * 86_400, now).unwrap();
        assert!(
            !next_week.starts_with("tomorrow") && next_week.len() > 5,
            "{next_week}"
        );
    }
}

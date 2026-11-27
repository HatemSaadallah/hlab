use chrono::{DateTime, Local, Utc};

/// Format Unix seconds as a local wall-clock time, including the timezone.
pub fn local_clock(unix_seconds: u64) -> Option<String> {
    let seconds = i64::try_from(unix_seconds).ok()?;
    let utc = DateTime::<Utc>::from_timestamp(seconds, 0)?;
    Some(utc.with_timezone(&Local).format("%H:%M %Z").to_string())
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
}

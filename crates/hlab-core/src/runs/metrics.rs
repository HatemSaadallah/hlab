//! Reading `metrics.jsonl` and the statistics the agent and the claims engine use.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};

/// One logged row: a step and its numeric values.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub step: f64,
    pub values: BTreeMap<String, f64>,
}

/// A line of `metrics.jsonl` that is not a JSON object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadLine {
    /// Counted from 1.
    pub line: usize,
    pub reason: String,
}

/// Read every row with numeric values. Non-numeric fields are ignored.
pub fn read(path: &Path) -> Result<Vec<Row>> {
    let text = std::fs::read_to_string(path).map_err(Error::io(&path))?;
    parse(&text).map_err(|bad| {
        Error::Config(format!(
            "{}:{}: not a JSON object: {}",
            path.display(),
            bad.line,
            bad.reason
        ))
    })
}

/// The rows of a `metrics.jsonl` text. A last line without its newline that does not
/// parse is still being written (by the run, or by a copy from the cluster), so it is
/// left out until it is complete; a bad line anywhere else is an error.
pub fn parse(text: &str) -> std::result::Result<Vec<Row>, BadLine> {
    let lines: Vec<&str> = text.lines().collect();
    let unfinished = !text.is_empty() && !text.ends_with('\n');
    let mut rows = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(line);
        let object = match parsed {
            Ok(object) => object,
            Err(_) if unfinished && index + 1 == lines.len() => break,
            Err(err) => {
                return Err(BadLine {
                    line: index + 1,
                    reason: err.to_string(),
                });
            }
        };
        let step = object
            .get("step")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(index as f64);
        let values = object
            .into_iter()
            .filter(|(key, _)| key != "step" && key != "time")
            .filter_map(|(key, value)| value.as_f64().map(|number| (key, number)))
            .collect();
        rows.push(Row { step, values });
    }
    Ok(rows)
}

/// How a series of values becomes one number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agg {
    Last,
    Min,
    Max,
    Mean,
}

pub fn series(rows: &[Row], metric: &str) -> Vec<f64> {
    rows.iter()
        .filter_map(|row| row.values.get(metric).copied())
        .collect()
}

pub fn aggregate(values: &[f64], agg: Agg) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(match agg {
        Agg::Last => *values.last()?,
        Agg::Min => values.iter().copied().fold(f64::INFINITY, f64::min),
        Agg::Max => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        Agg::Mean => mean(values),
    })
}

pub fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

/// Sample standard deviation (n - 1).
pub fn std_dev(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let centre = mean(values);
    let squares: f64 = values.iter().map(|value| (value - centre).powi(2)).sum();
    (squares / (values.len() - 1) as f64).sqrt()
}

/// 95% bootstrap confidence interval of the mean, with a fixed seed so the same data
/// always gives the same interval.
pub fn bootstrap_ci(values: &[f64], resamples: usize) -> Option<(f64, f64)> {
    if values.len() < 2 {
        return None;
    }
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut means = Vec::with_capacity(resamples);
    for _ in 0..resamples {
        let mut total = 0.0;
        for _ in 0..values.len() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            total += values[(state % values.len() as u64) as usize];
        }
        means.push(total / values.len() as f64);
    }
    means.sort_by(f64::total_cmp);
    let low = means[(resamples as f64 * 0.025) as usize];
    let high = means[((resamples as f64 * 0.975) as usize).min(resamples - 1)];
    Some((low, high))
}

/// Per metric: final value, minimum, maximum and number of rows.
pub fn summary(rows: &[Row]) -> BTreeMap<String, (f64, f64, f64, usize)> {
    let mut keys: Vec<&String> = rows.iter().flat_map(|row| row.values.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .map(|key| {
            let values = series(rows, key);
            let last = *values.last().unwrap_or(&f64::NAN);
            let min = aggregate(&values, Agg::Min).unwrap_or(f64::NAN);
            let max = aggregate(&values, Agg::Max).unwrap_or(f64::NAN);
            (key.clone(), (last, min, max, values.len()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Row> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.jsonl");
        std::fs::write(&path, text).unwrap();
        read(&path).unwrap()
    }

    #[test]
    fn reads_numeric_values_and_skips_others() {
        let rows =
            rows("{\"step\": 1, \"loss\": 2.0, \"tag\": \"a\"}\n{\"step\": 2, \"loss\": 1.0}\n");
        assert_eq!(series(&rows, "loss"), vec![2.0, 1.0]);
        assert!(!rows[0].values.contains_key("tag"));
    }

    #[test]
    fn a_half_written_last_line_is_left_out_until_it_is_complete() {
        let rows = parse("{\"step\": 1, \"loss\": 2.0}\n{\"step\": 2, \"lo").unwrap();
        assert_eq!(series(&rows, "loss"), vec![2.0]);
    }

    #[test]
    fn a_bad_line_in_the_middle_is_reported_with_its_number() {
        let bad = parse("{\"loss\": 2.0}\nnot json\n{\"loss\": 1.0}\n").unwrap_err();
        assert_eq!(bad.line, 2);
        let finished_but_bad = parse("{\"loss\": 2.0}\n{\"lo\n").unwrap_err();
        assert_eq!(finished_but_bad.line, 2);
    }

    #[test]
    fn aggregates_match_their_definitions() {
        let values = [3.0, 1.0, 2.0];
        assert_eq!(aggregate(&values, Agg::Last), Some(2.0));
        assert_eq!(aggregate(&values, Agg::Min), Some(1.0));
        assert_eq!(aggregate(&values, Agg::Mean), Some(2.0));
        assert!((std_dev(&values) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn bootstrap_interval_contains_the_mean_and_is_repeatable() {
        let values = [0.80, 0.82, 0.79, 0.85, 0.81];
        let (low, high) = bootstrap_ci(&values, 2000).unwrap();
        assert!(low <= mean(&values) && mean(&values) <= high);
        assert_eq!(bootstrap_ci(&values, 2000), Some((low, high)));
    }
}

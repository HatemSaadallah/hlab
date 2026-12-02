//! A run's `metrics.jsonl` as tables and charts: per-layer names (`final/dead_frac_l1`…
//! `_l8`) become one row with a column per layer, numbers get a sensible precision, and
//! anything logged more than once can be plotted.

use std::collections::BTreeMap;

use hlab_core::runs::metrics::{Agg, Row, aggregate, series};
use serde::Serialize;

/// Logged on every row to say where training is, not measured.
const PROGRESS_KEYS: [&str; 2] = ["epoch", "seed"];

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MetricCell {
    pub text: String,
    /// "min 0.12 · max 0.31 · 4 samples", when logged more than once.
    pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LayerRow {
    pub name: String,
    /// One per column of the table; `None` where this metric has no such layer.
    pub cells: Vec<Option<MetricCell>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LayerTable {
    /// `l1` … `l8`.
    pub columns: Vec<String>,
    pub rows: Vec<LayerRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ScalarRow {
    pub name: String,
    pub last: String,
    /// Left out when there is a single sample.
    pub min: Option<String>,
    pub max: Option<String>,
    pub samples: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MetricGroup {
    pub id: String,
    pub title: String,
    pub layered: Vec<LayerTable>,
    pub scalars: Vec<ScalarRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChartLine {
    pub label: String,
    pub values: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MetricChart {
    pub id: String,
    pub group: String,
    pub title: String,
    /// "step", or "sample" when steps restart within the file.
    pub x_label: String,
    pub x: Vec<f64>,
    pub lines: Vec<ChartLine>,
}

/// 3–4 significant digits; whole numbers as they are; very small or large in e-notation.
pub fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_string();
    }
    let size = value.abs();
    if value.fract() == 0.0 && size < 1e6 {
        return format!("{value:.0}");
    }
    if !(1e-3..1e5).contains(&size) {
        return format!("{value:.2e}");
    }
    let digits = (3 - size.log10().floor() as i32).clamp(0, 6) as usize;
    let fixed = format!("{value:.digits$}");
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// `final/dead_frac_l3` → (`final/dead_frac`, `l3`): a short letter tag and a number.
pub fn split_layer(name: &str) -> Option<(&str, &str)> {
    let (base, suffix) = name.rsplit_once('_')?;
    let letters = suffix.trim_end_matches(|c: char| c.is_ascii_digit());
    let numbered = letters.len() < suffix.len();
    let short_tag =
        (1..=3).contains(&letters.len()) && letters.chars().all(|c| c.is_ascii_lowercase());
    (numbered && short_tag && !base.is_empty()).then_some((base, suffix))
}

/// `train/loss` → `train`; names without a `/` are in the overall group.
fn group_of(name: &str) -> &str {
    name.split_once('/').map_or("", |(group, _)| group)
}

fn without_group(name: &str) -> &str {
    name.split_once('/').map_or(name, |(_, rest)| rest)
}

pub fn group_title(id: &str) -> String {
    match id {
        "" => "Overall".to_string(),
        "final" => "Final values".to_string(),
        "val" => "Validation".to_string(),
        "train" => "Training".to_string(),
        "test" => "Test".to_string(),
        other => {
            let mut chars = other.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        }
    }
}

fn group_order(id: &str) -> (u8, &str) {
    let rank = match id {
        "final" => 0,
        "val" | "test" => 1,
        "train" => 2,
        "" => 4,
        _ => 3,
    };
    (rank, id)
}

fn layer_order(column: &str) -> (String, u32) {
    let letters = column.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = column[letters.len()..].parse().unwrap_or(0);
    (letters.to_string(), number)
}

/// Every measured name, grouped: base name → its layer columns (empty for plain names).
fn families(rows: &[Row]) -> BTreeMap<String, Vec<String>> {
    let mut names: Vec<&String> = rows.iter().flat_map(|row| row.values.keys()).collect();
    names.sort();
    names.dedup();
    let mut by_base: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for name in names
        .into_iter()
        .filter(|name| !PROGRESS_KEYS.contains(&name.as_str()))
    {
        let (base, layer) = split_layer(name).unwrap_or((name.as_str(), ""));
        let layers = by_base.entry(base.into()).or_default();
        if !layer.is_empty() {
            layers.push(layer.into());
        }
    }
    // A lone `_l1` is part of the name, not a layer.
    let mut families = BTreeMap::new();
    for (base, mut layers) in by_base {
        if layers.len() == 1 {
            families.insert(format!("{base}_{}", layers[0]), Vec::new());
            continue;
        }
        layers.sort_by_key(|layer| layer_order(layer));
        families.insert(base, layers);
    }
    families
}

fn member(base: &str, layer: &str) -> String {
    if layer.is_empty() {
        base.to_string()
    } else {
        format!("{base}_{layer}")
    }
}

fn spread(values: &[f64]) -> Option<String> {
    (values.len() > 1).then(|| {
        let min = aggregate(values, Agg::Min).unwrap_or(f64::NAN);
        let max = aggregate(values, Agg::Max).unwrap_or(f64::NAN);
        format!(
            "min {} · max {} · {} samples",
            format_number(min),
            format_number(max),
            values.len()
        )
    })
}

fn cell(rows: &[Row], name: &str) -> Option<MetricCell> {
    let values = series(rows, name);
    let last = *values.last()?;
    Some(MetricCell {
        text: format_number(last),
        hint: spread(&values),
    })
}

fn scalar(rows: &[Row], name: &str) -> Option<ScalarRow> {
    let values = series(rows, name);
    let last = *values.last()?;
    let many = values.len() > 1;
    let shown = |agg| many.then(|| format_number(aggregate(&values, agg).unwrap_or(f64::NAN)));
    Some(ScalarRow {
        name: without_group(name).to_string(),
        last: format_number(last),
        min: shown(Agg::Min),
        max: shown(Agg::Max),
        samples: values.len() as u32,
    })
}

/// Tables of the last values, by group, families with the same layers in one table.
pub fn groups(rows: &[Row]) -> Vec<MetricGroup> {
    let mut grouped: BTreeMap<(u8, String), MetricGroup> = BTreeMap::new();
    for (base, layers) in families(rows) {
        let id = group_of(&base).to_string();
        let (rank, _) = group_order(&id);
        let group = grouped
            .entry((rank, id.clone()))
            .or_insert_with(|| MetricGroup {
                title: group_title(&id),
                id,
                layered: Vec::new(),
                scalars: Vec::new(),
            });
        if layers.is_empty() {
            group.scalars.extend(scalar(rows, &base));
            continue;
        }
        let cells = layers
            .iter()
            .map(|layer| cell(rows, &member(&base, layer)))
            .collect();
        let row = LayerRow {
            name: without_group(&base).to_string(),
            cells,
        };
        match group
            .layered
            .iter_mut()
            .find(|table| table.columns == layers)
        {
            Some(table) => table.rows.push(row),
            None => group.layered.push(LayerTable {
                columns: layers,
                rows: vec![row],
            }),
        }
    }
    grouped.into_values().collect()
}

/// Whether `steps` never go back, so they can be the x axis.
fn ascending(steps: &[f64]) -> bool {
    steps.windows(2).all(|pair| pair[0] <= pair[1])
}

fn chart(rows: &[Row], base: &str, layers: &[String]) -> Option<MetricChart> {
    let names: Vec<(String, String)> = if layers.is_empty() {
        vec![(base.to_string(), without_group(base).to_string())]
    } else {
        layers
            .iter()
            .map(|layer| (member(base, layer), layer.clone()))
            .collect()
    };
    let plotted: Vec<&(String, String)> = names
        .iter()
        .filter(|(name, _)| series(rows, name).len() > 1)
        .collect();
    if plotted.is_empty() {
        return None;
    }
    let used: Vec<&Row> = rows
        .iter()
        .filter(|row| {
            plotted
                .iter()
                .any(|(name, _)| row.values.contains_key(name))
        })
        .collect();
    let steps: Vec<f64> = used.iter().map(|row| row.step).collect();
    let by_step = ascending(&steps);
    let x = if by_step {
        steps
    } else {
        (1..=used.len()).map(|index| index as f64).collect()
    };
    let lines = plotted
        .iter()
        .map(|(name, label)| ChartLine {
            label: label.clone(),
            values: used
                .iter()
                .map(|row| row.values.get(name).copied())
                .collect(),
        })
        .collect();
    let group = group_of(base);
    Some(MetricChart {
        id: base.to_string(),
        group: group_title(group),
        title: without_group(base).to_string(),
        x_label: if by_step { "step" } else { "sample" }.to_string(),
        x,
        lines,
    })
}

/// A chart for every family or name logged more than once, training first.
pub fn charts(rows: &[Row]) -> Vec<MetricChart> {
    let mut charts: Vec<MetricChart> = families(rows)
        .iter()
        .filter_map(|(base, layers)| chart(rows, base, layers))
        .collect();
    let chart_rank = |chart: &MetricChart| match chart.id.split_once('/').map(|(group, _)| group) {
        Some("train") => 0,
        None => 1,
        Some("val" | "test") => 2,
        Some(_) => 3,
    };
    charts.sort_by_key(|chart| chart_rank(chart));
    charts
}

/// Whether [`charts`] would draw anything (a measurement logged more than once), without
/// building them: the Runs tab asks this for every run on every refresh.
pub fn chartable(rows: &[Row]) -> bool {
    let mut seen = std::collections::HashSet::new();
    rows.iter()
        .flat_map(|row| row.values.keys())
        .filter(|name| !PROGRESS_KEYS.contains(&name.as_str()))
        .any(|name| !seen.insert(name))
}

/// The last epoch the run logged, if it logs epochs.
pub fn last_epoch(rows: &[Row]) -> Option<f64> {
    series(rows, "epoch").last().copied()
}

#[cfg(test)]
#[path = "metrics_tests.rs"]
mod tests;

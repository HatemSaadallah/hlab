//! Reading a data file into a table for the viewer, with per-column statistics.
//! CSV, TSV, JSON Lines and JSON arrays are read directly; Parquet goes through
//! `pyarrow` in a throwaway uv environment.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::error::{Error, Result};

/// At most this many rows are loaded; statistics are over these rows.
pub const MAX_ROWS: usize = 5000;
const DISTINCT_CAP: usize = 1000;

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// True when the file has more rows than were loaded.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnStats {
    pub name: String,
    pub kind: &'static str,
    pub missing: usize,
    /// Distinct values, capped at 1000 ("1000+").
    pub distinct: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub mean: Option<f64>,
}

pub fn is_table(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "csv" | "tsv" | "jsonl" | "ndjson" | "json" | "parquet"
    )
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

pub fn load(path: &Path) -> Result<Table> {
    match extension(path).as_str() {
        "csv" => load_delimited(path, b','),
        "tsv" => load_delimited(path, b'\t'),
        "jsonl" | "ndjson" => {
            let text = read(path)?;
            Ok(from_objects(
                text.lines()
                    .filter(|line| !line.trim().is_empty())
                    .map(|line| serde_json::from_str(line).unwrap_or(Value::Null)),
            ))
        }
        "json" => {
            let value: Value = serde_json::from_str(&read(path)?)
                .map_err(|err| Error::Config(format!("{}: {err}", path.display())))?;
            let items = value.as_array().cloned().unwrap_or_else(|| vec![value]);
            Ok(from_objects(items.into_iter()))
        }
        "parquet" => load_parquet(path),
        other => Err(Error::Config(format!("no table viewer for .{other} files"))),
    }
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn load_delimited(path: &Path, delimiter: u8) -> Result<Table> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_path(path)
        .map_err(|err| Error::Config(format!("{}: {err}", path.display())))?;
    let columns: Vec<String> = reader
        .headers()
        .map_err(|err| Error::Config(format!("{}: {err}", path.display())))?
        .iter()
        .map(str::to_string)
        .collect();
    let mut rows = Vec::new();
    let mut truncated = false;
    for record in reader.records() {
        if rows.len() == MAX_ROWS {
            truncated = true;
            break;
        }
        let record = record.map_err(|err| Error::Config(format!("{}: {err}", path.display())))?;
        rows.push(record.iter().map(str::to_string).collect());
    }
    Ok(Table {
        columns,
        rows,
        truncated,
    })
}

/// A table from JSON objects: columns are every key seen, in first-seen order.
fn from_objects(items: impl Iterator<Item = Value>) -> Table {
    let mut columns: Vec<String> = Vec::new();
    let mut objects = Vec::new();
    let mut truncated = false;
    for item in items {
        if objects.len() == MAX_ROWS {
            truncated = true;
            break;
        }
        let object = match item {
            Value::Object(map) => map,
            other => serde_json::Map::from_iter([("value".to_string(), other)]),
        };
        for key in object.keys() {
            if !columns.contains(key) {
                columns.push(key.clone());
            }
        }
        objects.push(object);
    }
    let rows = objects
        .iter()
        .map(|object| {
            columns
                .iter()
                .map(|column| cell(object.get(column)))
                .collect()
        })
        .collect();
    Table {
        columns,
        rows,
        truncated,
    }
}

fn cell(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn load_parquet(path: &Path) -> Result<Table> {
    let script = format!(
        "import sys, pyarrow.parquet as pq\nt = pq.read_table(sys.argv[1]).slice(0, {limit})\nprint(t.to_pandas().to_json(orient='records', lines=True))",
        limit = MAX_ROWS + 1
    );
    let output = Command::new("uv")
        .args([
            "run",
            "--no-project",
            "--with",
            "pyarrow",
            "--with",
            "pandas",
            "python",
            "-I",
            "-c",
            &script,
        ])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Io {
            path: "uv".into(),
            source,
        })?;
    if !output.status.success() {
        return Err(Error::Config(format!(
            "reading parquet failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(from_objects(
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).unwrap_or(Value::Null)),
    ))
}

pub fn stats(table: &Table) -> Vec<ColumnStats> {
    table
        .columns
        .iter()
        .enumerate()
        .map(|(index, name)| {
            column_stats(
                name,
                table
                    .rows
                    .iter()
                    .map(|row| row.get(index).map_or("", String::as_str)),
            )
        })
        .collect()
}

fn column_stats<'a>(name: &str, values: impl Iterator<Item = &'a str>) -> ColumnStats {
    let mut missing = 0;
    let mut distinct: HashSet<&str> = HashSet::new();
    let mut numbers = Vec::new();
    let mut present = 0;
    for value in values {
        let value = value.trim();
        if value.is_empty()
            || value.eq_ignore_ascii_case("nan")
            || value.eq_ignore_ascii_case("null")
        {
            missing += 1;
            continue;
        }
        present += 1;
        if distinct.len() < DISTINCT_CAP {
            distinct.insert(value);
        }
        if let Ok(number) = value.parse::<f64>() {
            numbers.push(number);
        }
    }
    let numeric = present > 0 && numbers.len() == present;
    let integer = numeric && numbers.iter().all(|n| n.fract() == 0.0);
    let kind = match (numeric, integer, distinct.len()) {
        (true, true, _) => "int",
        (true, false, _) => "float",
        (false, _, 2) => "category",
        (false, _, n) if n <= 20 && present > 40 => "category",
        _ => "text",
    };
    let (min, max, mean) = if numeric {
        let min = numbers.iter().copied().fold(f64::INFINITY, f64::min);
        let max = numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (
            Some(min),
            Some(max),
            Some(numbers.iter().sum::<f64>() / numbers.len() as f64),
        )
    } else {
        (None, None, None)
    };
    ColumnStats {
        name: name.to_string(),
        kind,
        missing,
        distinct: distinct.len(),
        min,
        max,
        mean,
    }
}

/// Files the viewer lists: data, models and research folders, skipping environments.
pub fn data_files(root: &Path) -> Vec<(String, u64)> {
    let mut found = BTreeMap::new();
    for folder in [
        "data",
        "models",
        "research/datasets",
        "research/experiments",
    ] {
        collect(root, &root.join(folder), &mut found, 0);
    }
    found.into_iter().collect()
}

fn collect(root: &Path, dir: &Path, found: &mut BTreeMap<String, u64>, depth: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "__pycache__" {
            continue;
        }
        if path.is_dir() && depth < 4 {
            collect(root, &path, found, depth + 1);
        } else if is_table(&path) {
            let size = entry.metadata().map_or(0, |meta| meta.len());
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            found.insert(relative, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_is_loaded_with_column_types_and_missing_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.csv");
        std::fs::write(&path, "x,label,note\n1.5,1,\"a, b\"\n2.5,0,\n,1,c\n").unwrap();
        let table = load(&path).unwrap();
        assert_eq!(table.columns, vec!["x", "label", "note"]);
        assert_eq!(table.rows[0][2], "a, b");
        let stats = stats(&table);
        assert_eq!(stats[0].kind, "float");
        assert_eq!(stats[0].missing, 1);
        assert_eq!(stats[0].mean, Some(2.0));
        assert_eq!(stats[1].kind, "int");
        assert_eq!(stats[2].missing, 1);
    }

    #[test]
    fn json_lines_with_differing_keys_share_columns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        std::fs::write(&path, "{\"a\": 1}\n{\"a\": 2, \"b\": \"x\"}\n").unwrap();
        let table = load(&path).unwrap();
        assert_eq!(table.columns, vec!["a", "b"]);
        assert_eq!(table.rows[0], vec!["1", ""]);
    }

    #[test]
    fn data_files_skip_hidden_folders() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data/imdb/.cache")).unwrap();
        std::fs::write(dir.path().join("data/imdb/train.csv"), "a\n1\n").unwrap();
        std::fs::write(dir.path().join("data/imdb/.cache/x.csv"), "a\n1\n").unwrap();
        let files = data_files(dir.path());
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "data/imdb/train.csv");
    }
}

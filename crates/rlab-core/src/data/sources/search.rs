//! Searching the Hugging Face Hub and Kaggle.

use std::path::Path;

use serde_json::Value;

use super::{Listing, hf_kind, http_json, license_from_tags, run};
use crate::error::{Error, Result};
use crate::types::Asset;

/// Search the Hugging Face Hub (public API, no sign-in needed), most downloaded first.
pub fn search_hf(query: &str, asset: Asset) -> Result<Vec<Listing>> {
    let query: String = query
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_./ ".contains(*c))
        .collect();
    let url = format!(
        "https://huggingface.co/api/{}?search={}&limit=25&sort=downloads",
        hf_kind(asset),
        query.trim().replace(' ', "%20")
    );
    let items = http_json(&url)?;
    Ok(items
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| Listing {
            id: item["id"].as_str().unwrap_or_default().to_string(),
            downloads: item["downloads"].as_u64().unwrap_or(0),
            likes: item["likes"].as_u64().unwrap_or(0),
            detail: hf_detail(item),
        })
        .collect())
}

fn hf_detail(item: &Value) -> String {
    let license = license_from_tags(item).unwrap_or_default();
    let task = item["pipeline_tag"].as_str().unwrap_or_default();
    [task, &license]
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Search Kaggle datasets with the `kaggle` tool (needs Kaggle sign-in).
pub fn search_kaggle(query: &str) -> Result<Vec<Listing>> {
    let csv = run(
        "uvx",
        &["kaggle", "datasets", "list", "-s", query, "--csv"],
        Path::new("."),
    )?;
    let mut lines = csv.lines();
    let header: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
    let column = |name: &str| header.iter().position(|field| *field == name);
    let (Some(reference), Some(title)) = (column("ref"), column("title")) else {
        return Err(Error::Config(
            "unexpected output from kaggle datasets list".to_string(),
        ));
    };
    let downloads = column("downloadCount");
    let size = column("totalBytes").or(column("size"));
    Ok(lines
        .filter_map(|line| {
            let fields = split_csv_line(line);
            Some(Listing {
                id: fields.get(reference)?.clone(),
                downloads: downloads
                    .and_then(|i| fields.get(i)?.parse().ok())
                    .unwrap_or(0),
                likes: 0,
                detail: [
                    fields.get(title).cloned(),
                    size.and_then(|i| fields.get(i).cloned()),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
            })
        })
        .collect())
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(line.as_bytes());
    reader
        .records()
        .next()
        .and_then(std::result::Result::ok)
        .map(|record| record.iter().map(str::to_string).collect())
        .unwrap_or_default()
}

//! `rlab data pull|search|list` and `rlab model pull|search`.

use std::path::Path;

use rlab_core::data::sources::{self, SourceRef};
use rlab_core::types::Asset;

pub fn pull(root: &Path, source: &str, asset: Asset) -> Result<String, String> {
    let source = SourceRef::parse(source).map_err(|err| err.to_string())?;
    let pulled = sources::pull(root, &source, asset).map_err(|err| err.to_string())?;
    Ok(format!(
        "Pulled {} into {} (revision {}, licence {}). Recorded in research/data.toml.",
        pulled.source,
        pulled.path,
        pulled.revision.as_deref().unwrap_or("unknown"),
        pulled
            .license
            .as_deref()
            .unwrap_or("unknown: check before use")
    ))
}

pub fn search(query: &str, asset: Asset, kaggle: bool) -> Result<String, String> {
    let listings = if kaggle {
        sources::search_kaggle(query)
    } else {
        sources::search_hf(query, asset)
    }
    .map_err(|err| err.to_string())?;
    let prefix = if kaggle { "kaggle" } else { "hf" };
    let lines: Vec<String> = listings
        .iter()
        .map(|item| {
            format!(
                "{prefix}:{}  ({} downloads)  {}",
                item.id, item.downloads, item.detail
            )
        })
        .collect();
    Ok(if lines.is_empty() {
        "No results.".to_string()
    } else {
        lines.join("\n")
    })
}

pub fn list(root: &Path) -> Result<String, String> {
    let pulled = sources::registered(root).map_err(|err| err.to_string())?;
    let lines: Vec<String> = pulled
        .iter()
        .map(|item| {
            format!(
                "{:?} {} <- {} @ {} ({})",
                item.asset,
                item.path,
                item.source,
                item.revision.as_deref().unwrap_or("?"),
                item.license.as_deref().unwrap_or("licence unknown")
            )
        })
        .collect();
    Ok(if lines.is_empty() {
        "Nothing pulled yet.".to_string()
    } else {
        lines.join("\n")
    })
}

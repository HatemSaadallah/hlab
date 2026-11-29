//! The hubs Assay pulls from. Each [`HubClient`] searches its catalogue and downloads
//! with its own official tool, returning where the files came from.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Listing, hf_kind, http_json, license_from_tags, run, search_hf, search_kaggle};
use crate::error::{Error, Result};
use crate::types::{Asset, Hub};

/// Exactly what was downloaded: the revision (when the hub has one) and the licence.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Provenance {
    pub revision: Option<String>,
    pub license: Option<String>,
}

pub trait HubClient {
    /// The prefix in source references, e.g. `hf` in `hf:owner/name`.
    fn prefix(&self) -> &'static str;

    fn search(&self, query: &str, asset: Asset) -> Result<Vec<Listing>>;

    /// Download `repo` into `dest`.
    fn download(&self, root: &Path, repo: &str, asset: Asset, dest: &Path) -> Result<Provenance>;
}

/// The Hugging Face Hub, through `hf` from `huggingface_hub`.
pub struct HuggingFace;

/// Kaggle datasets, through the `kaggle` tool.
pub struct Kaggle;

pub fn client_for(hub: Hub) -> Box<dyn HubClient> {
    match hub {
        Hub::HuggingFace => Box::new(HuggingFace),
        Hub::Kaggle => Box::new(Kaggle),
    }
}

impl HubClient for HuggingFace {
    fn prefix(&self) -> &'static str {
        "hf"
    }

    fn search(&self, query: &str, asset: Asset) -> Result<Vec<Listing>> {
        search_hf(query, asset)
    }

    fn download(&self, root: &Path, repo: &str, asset: Asset, dest: &Path) -> Result<Provenance> {
        let repo_type = match asset {
            Asset::Dataset => "dataset",
            Asset::Model => "model",
        };
        let dest = dest.display().to_string();
        let args = [
            "--from",
            "huggingface_hub",
            "hf",
            "download",
            repo,
            "--repo-type",
            repo_type,
            "--local-dir",
            &dest,
        ];
        run("uvx", &args, root)?;
        let info: Value = http_json(&format!(
            "https://huggingface.co/api/{}/{repo}",
            hf_kind(asset)
        ))?;
        Ok(Provenance {
            revision: info["sha"].as_str().map(str::to_string),
            license: license_from_tags(&info),
        })
    }
}

impl HubClient for Kaggle {
    fn prefix(&self) -> &'static str {
        "kaggle"
    }

    fn search(&self, query: &str, asset: Asset) -> Result<Vec<Listing>> {
        if asset == Asset::Model {
            return Err(Error::Config(
                "Kaggle search here covers datasets; use Hugging Face for models".to_string(),
            ));
        }
        search_kaggle(query)
    }

    fn download(&self, root: &Path, repo: &str, asset: Asset, dest: &Path) -> Result<Provenance> {
        if asset == Asset::Model {
            return Err(Error::Config(
                "Kaggle pulls are datasets; use hf: for models".to_string(),
            ));
        }
        let dest = dest.display().to_string();
        run(
            "uvx",
            &[
                "kaggle", "datasets", "download", "-d", repo, "-p", &dest, "--unzip",
            ],
            root,
        )?;
        Ok(Provenance {
            revision: None,
            license: kaggle_license(root, repo),
        })
    }
}

/// The licence named in Kaggle's metadata for a dataset, if it can be fetched.
fn kaggle_license(root: &Path, repo: &str) -> Option<String> {
    let dir: PathBuf = crate::project::layout::kaggle_metadata_dir(root);
    std::fs::create_dir_all(&dir).ok()?;
    run(
        "uvx",
        &[
            "kaggle",
            "datasets",
            "metadata",
            repo,
            "-p",
            &dir.display().to_string(),
        ],
        root,
    )
    .ok()?;
    let text = std::fs::read_to_string(dir.join("dataset-metadata.json")).ok()?;
    let metadata: Value = serde_json::from_str(&text).ok()?;
    metadata["licenses"][0]["name"].as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_hub_has_its_reference_prefix() {
        assert_eq!(client_for(Hub::HuggingFace).prefix(), "hf");
        assert_eq!(client_for(Hub::Kaggle).prefix(), "kaggle");
    }

    #[test]
    fn kaggle_refuses_models() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Kaggle.download(dir.path(), "a/b", Asset::Model, dir.path());
        assert!(outcome.is_err());
    }
}

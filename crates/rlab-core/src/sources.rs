//! Datasets and models from Hugging Face and Kaggle: search, download, and a
//! provenance record (`research/data.toml`) of exactly what was pulled.
//!
//! Downloads use the official tools through `uvx` (`hf` from `huggingface_hub`, and
//! `kaggle`), so their own sign-in (`hf auth login`, `~/.kaggle`) applies and rlab
//! never handles the tokens.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hub {
    HuggingFace,
    Kaggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Asset {
    Dataset,
    Model,
}

/// `hf:<owner>/<name>` or `kaggle:<owner>/<name>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRef {
    pub hub: Hub,
    pub repo: String,
}

impl SourceRef {
    pub fn parse(text: &str) -> Result<SourceRef> {
        let (prefix, repo) = text.split_once(':').ok_or_else(|| {
            Error::Config(format!(
                "expected hf:<owner>/<name> or kaggle:<owner>/<name>, got `{text}`"
            ))
        })?;
        let hub = match prefix {
            "hf" | "huggingface" => Hub::HuggingFace,
            "kaggle" => Hub::Kaggle,
            other => {
                return Err(Error::Config(format!(
                    "unknown hub `{other}`: use hf or kaggle"
                )));
            }
        };
        if repo.split('/').filter(|part| !part.is_empty()).count() != 2 {
            return Err(Error::Config(format!("`{repo}` must be <owner>/<name>")));
        }
        Ok(SourceRef {
            hub,
            repo: repo.to_string(),
        })
    }

    /// Local folder name: the repository name, lower case.
    pub fn local_name(&self) -> String {
        self.repo
            .rsplit('/')
            .next()
            .unwrap_or(&self.repo)
            .to_lowercase()
    }
}

/// One search hit.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    pub id: String,
    pub downloads: u64,
    pub likes: u64,
    pub detail: String,
}

/// What was pulled, kept in `research/data.toml` and committed with the project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pulled {
    pub name: String,
    pub source: String,
    pub asset: Asset,
    pub path: String,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    pub pulled_at_ms: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    #[serde(default)]
    pulled: Vec<Pulled>,
}

pub fn registry_path(root: &Path) -> PathBuf {
    root.join("research/data.toml")
}

pub fn registered(root: &Path) -> Result<Vec<Pulled>> {
    let path = registry_path(root);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let registry: Registry =
                toml::from_str(&text).map_err(|err| Error::from(err).in_file(&path))?;
            Ok(registry.pulled)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(Error::Io { path, source }),
    }
}

fn register(root: &Path, entry: Pulled) -> Result<()> {
    let mut pulled = registered(root)?;
    pulled.retain(|known| known.path != entry.path);
    pulled.push(entry);
    let text = toml::to_string_pretty(&Registry { pulled })
        .map_err(|err| Error::Config(err.to_string()))?;
    let path = registry_path(root);
    std::fs::write(&path, text).map_err(|source| Error::Io { path, source })
}

fn run(program: &str, args: &[&str], dir: &Path) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Io {
            path: PathBuf::from(program),
            source,
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(4).collect();
        return Err(Error::Config(format!(
            "{program} {} failed: {}",
            args.first().unwrap_or(&""),
            tail.join(" | ")
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn http_json(url: &str) -> Result<Value> {
    let body = run("curl", &["-sfL", "--max-time", "20", url], Path::new("."))?;
    serde_json::from_str(&body)
        .map_err(|err| Error::Config(format!("unexpected answer from {url}: {err}")))
}

fn hf_kind(asset: Asset) -> &'static str {
    match asset {
        Asset::Dataset => "datasets",
        Asset::Model => "models",
    }
}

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

fn license_from_tags(item: &Value) -> Option<String> {
    item["tags"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find_map(|tag| tag.strip_prefix("license:"))
        .map(str::to_string)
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

/// Download into `data/<name>` (datasets) or `models/<name>` (models) and record it.
pub fn pull(root: &Path, source: &SourceRef, asset: Asset) -> Result<Pulled> {
    let folder = match asset {
        Asset::Dataset => "data",
        Asset::Model => "models",
    };
    let relative = format!("{folder}/{}", source.local_name());
    let dest = root.join(&relative);
    std::fs::create_dir_all(&dest).map_err(|source| Error::Io {
        path: dest.clone(),
        source,
    })?;
    let dest_text = dest.display().to_string();
    let (revision, license) = match source.hub {
        Hub::HuggingFace => {
            let repo_type = match asset {
                Asset::Dataset => "dataset",
                Asset::Model => "model",
            };
            let args = [
                "--from",
                "huggingface_hub",
                "hf",
                "download",
                &source.repo,
                "--repo-type",
                repo_type,
                "--local-dir",
                &dest_text,
            ];
            run("uvx", &args, root)?;
            let info = http_json(&format!(
                "https://huggingface.co/api/{}/{}",
                hf_kind(asset),
                source.repo
            ))?;
            (
                info["sha"].as_str().map(str::to_string),
                license_from_tags(&info),
            )
        }
        Hub::Kaggle => {
            if asset == Asset::Model {
                return Err(Error::Config(
                    "Kaggle pulls are datasets; use hf: for models".to_string(),
                ));
            }
            run(
                "uvx",
                &[
                    "kaggle",
                    "datasets",
                    "download",
                    "-d",
                    &source.repo,
                    "-p",
                    &dest_text,
                    "--unzip",
                ],
                root,
            )?;
            (None, kaggle_license(root, &source.repo))
        }
    };
    let prefix = match source.hub {
        Hub::HuggingFace => "hf",
        Hub::Kaggle => "kaggle",
    };
    let entry = Pulled {
        name: source.local_name(),
        source: format!("{prefix}:{}", source.repo),
        asset,
        path: relative,
        revision,
        license,
        pulled_at_ms: crate::runs::record::now_ms(),
    };
    register(root, entry.clone())?;
    Ok(entry)
}

/// The licence named in Kaggle's metadata for a dataset, if it can be fetched.
fn kaggle_license(root: &Path, repo: &str) -> Option<String> {
    let dir = tempfile_dir(root)?;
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
    let _ = std::fs::remove_dir_all(&dir);
    let metadata: Value = serde_json::from_str(&text).ok()?;
    metadata["licenses"][0]["name"].as_str().map(str::to_string)
}

fn tempfile_dir(root: &Path) -> Option<PathBuf> {
    let dir = root.join("research/.rlab/kaggle-metadata");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Whether each hub's own sign-in is set up. Neither token is read by rlab.
pub fn hf_signed_in() -> Option<String> {
    let output = run(
        "uvx",
        &["--from", "huggingface_hub", "hf", "auth", "whoami"],
        Path::new("."),
    )
    .ok()?;
    let user = output
        .lines()
        .find(|line| !line.trim().is_empty())?
        .trim()
        .to_string();
    (!user.to_lowercase().contains("not logged in")).then_some(user)
}

pub fn kaggle_configured() -> bool {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    std::env::var_os("KAGGLE_API_TOKEN").is_some()
        || std::env::var_os("KAGGLE_KEY").is_some()
        || home.join(".kaggle/access_token").exists()
        || home.join(".kaggle/kaggle.json").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_references_are_parsed_and_checked() {
        let hf = SourceRef::parse("hf:TinyLlama/TinyLlama-1.1B-Chat-v1.0").unwrap();
        assert_eq!(hf.hub, Hub::HuggingFace);
        assert_eq!(hf.local_name(), "tinyllama-1.1b-chat-v1.0");
        assert_eq!(
            SourceRef::parse("kaggle:owner/name").unwrap().hub,
            Hub::Kaggle
        );
        assert!(SourceRef::parse("pypi:requests").is_err());
        assert!(SourceRef::parse("hf:justname").is_err());
    }

    #[test]
    fn registry_keeps_one_entry_per_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("research")).unwrap();
        let entry = |revision: &str| Pulled {
            name: "imdb".into(),
            source: "hf:stanfordnlp/imdb".into(),
            asset: Asset::Dataset,
            path: "data/imdb".into(),
            revision: Some(revision.into()),
            license: Some("other".into()),
            pulled_at_ms: 1,
        };
        register(dir.path(), entry("a")).unwrap();
        register(dir.path(), entry("b")).unwrap();
        let pulled = registered(dir.path()).unwrap();
        assert_eq!(pulled.len(), 1);
        assert_eq!(pulled[0].revision.as_deref(), Some("b"));
    }

    #[test]
    fn license_comes_from_hub_tags() {
        let item: Value = serde_json::json!({ "tags": ["transformers", "license:apache-2.0"] });
        assert_eq!(license_from_tags(&item).as_deref(), Some("apache-2.0"));
    }
}

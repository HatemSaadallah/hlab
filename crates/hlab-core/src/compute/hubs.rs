//! The researcher's Kaggle and Hugging Face accounts. Kaggle is read through its CLI.
//! Hugging Face is read from its web API with the token its tools saved; the token goes
//! to curl on stdin, never on a command line other processes could read.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct KaggleItem {
    pub reference: String,
    pub title: String,
    /// Last run (notebooks) or update (datasets), as Kaggle prints it.
    pub when: String,
    /// Bytes, for datasets.
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Kaggle {
    pub username: Option<String>,
    pub notebooks: Vec<KaggleItem>,
    pub datasets: Vec<KaggleItem>,
}

fn kaggle(args: &[&str]) -> Result<String> {
    let output = Command::new("kaggle")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(Error::io("kaggle"))?;
    if !output.status.success() {
        return Err(Error::Config(format!(
            "kaggle {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn kaggle_account() -> Result<Kaggle> {
    let config = kaggle(&["config", "view"])?;
    let username = config
        .lines()
        .find_map(|line| line.trim().strip_prefix("- username:"))
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty() && name != "None");
    Ok(Kaggle {
        username,
        notebooks: kaggle_csv(
            &kaggle(&["kernels", "list", "--mine", "--csv", "--page-size", "20"])?,
            "lastRunTime",
            None,
        ),
        datasets: kaggle_csv(
            &kaggle(&["datasets", "list", "--mine", "--csv"])?,
            "lastUpdated",
            Some("size"),
        ),
    })
}

fn kaggle_csv(text: &str, when: &str, size: Option<&str>) -> Vec<KaggleItem> {
    let mut reader = csv::Reader::from_reader(text.as_bytes());
    let Ok(headers) = reader.headers().cloned() else {
        return Vec::new();
    };
    let column = |name: &str| headers.iter().position(|header| header == name);
    let (reference, title, when, size) = (
        column("ref"),
        column("title"),
        column(when),
        size.and_then(column),
    );
    reader
        .records()
        .filter_map(std::result::Result::ok)
        .map(|record| {
            let get = |index: Option<usize>| {
                index
                    .and_then(|i| record.get(i))
                    .unwrap_or_default()
                    .to_string()
            };
            KaggleItem {
                reference: get(reference),
                title: get(title),
                when: get(when).split('.').next().unwrap_or_default().to_string(),
                size: size.and_then(|i| record.get(i)?.parse().ok()),
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct HuggingFace {
    pub username: String,
    pub organizations: Vec<String>,
    pub models: usize,
    pub datasets: usize,
    pub spaces: usize,
    /// The plan, hardware prices and jobs; `Err` says why they could not be read.
    pub compute: std::result::Result<super::hf_jobs::HfCompute, String>,
}

/// Where Hugging Face's own tools keep the token.
pub(super) fn hf_token() -> Option<String> {
    if let Ok(token) = std::env::var("HF_TOKEN") {
        return Some(token);
    }
    let home = std::env::var_os("HF_HOME").map(PathBuf::from).or_else(|| {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache/huggingface"))
    })?;
    let token = std::fs::read_to_string(home.join("token")).ok()?;
    Some(token.trim().to_string()).filter(|token| !token.is_empty())
}

pub(super) fn hf_get(url: &str, token: &str) -> Result<Value> {
    hf_request(url, token, &[])
}

/// POST to the API (no body), e.g. to cancel a job.
pub(super) fn hf_post(url: &str, token: &str) -> Result<Value> {
    hf_request(url, token, &["-X", "POST"])
}

fn hf_request(url: &str, token: &str, extra: &[&str]) -> Result<Value> {
    let mut child = Command::new("curl")
        .args(["-sS", "-f", "--max-time", "20", "-H", "@-"])
        .args(extra)
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(Error::io("curl"))?;
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(format!("Authorization: Bearer {token}\n").as_bytes())
        .map_err(Error::io("curl"))?;
    let output = child.wait_with_output().map_err(Error::io("curl"))?;
    if !output.status.success() {
        return Err(Error::Config(format!(
            "Hugging Face: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    if output.stdout.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&output.stdout).map_err(|source| Error::Json {
        path: url.into(),
        source,
    })
}

/// The signed-in account, or `None` when no token is saved on this computer.
pub fn hugging_face() -> Result<Option<HuggingFace>> {
    let Some(token) = hf_token() else {
        return Ok(None);
    };
    let me = hf_get("https://huggingface.co/api/whoami-v2", &token)?;
    let username = me["name"].as_str().unwrap_or_default().to_string();
    let count = |kind: &str| -> Result<usize> {
        let url = format!("https://huggingface.co/api/{kind}?author={username}&limit=1000");
        Ok(hf_get(&url, &token)?.as_array().map_or(0, Vec::len))
    };
    Ok(Some(HuggingFace {
        organizations: me["orgs"]
            .as_array()
            .map(|orgs| {
                orgs.iter()
                    .filter_map(|org| org["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        models: count("models")?,
        datasets: count("datasets")?,
        spaces: count("spaces")?,
        compute: super::hf_jobs::compute_for(&token, &me).map_err(|err| err.to_string()),
        username,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kaggle_csv_rows_become_items() {
        let text = "ref,title,size,lastUpdated,downloadCount\nme/data,My data,2665136803,2026-11-15 15:12:07.910000,0\n";
        let items = kaggle_csv(text, "lastUpdated", Some("size"));
        assert_eq!(items[0].reference, "me/data");
        assert_eq!(items[0].when, "2026-11-15 15:12:07");
        assert_eq!(items[0].size, Some(2_665_136_803));
    }
}

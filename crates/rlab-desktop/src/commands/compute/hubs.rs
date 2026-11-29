//! This computer, Kaggle and Hugging Face in detail.

use rlab_core::compute::hubs::{HuggingFace, Kaggle, KaggleItem};
use rlab_core::compute::local;
use serde::Serialize;

use super::store::Load;
use super::view::{LOW_DISK_KB, ReadInfo, Tone};

pub const KAGGLE_SETTINGS: &str = "https://www.kaggle.com/settings";

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GpuView {
    pub name: String,
    pub busy_percent: f64,
    pub memory_used_bytes: f64,
    pub memory_total_bytes: f64,
    pub temperature_c: Option<f64>,
    pub power_w: Option<f64>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub used_bytes: f64,
    pub total_bytes: f64,
    pub tone: Tone,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LocalView {
    pub gpus: Vec<GpuView>,
    /// `None` where the system does not say (outside Linux).
    pub memory: Option<Usage>,
    pub disk: Usage,
    pub low_disk: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LocalDetail {
    pub read: ReadInfo,
    pub data: Option<LocalView>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KaggleEntry {
    pub title: String,
    pub url: String,
    /// As Kaggle prints it, e.g. `2026-11-15 15:12:07`.
    pub when: String,
    pub size_bytes: Option<f64>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KaggleView {
    pub username: Option<String>,
    pub notebooks: Vec<KaggleEntry>,
    pub datasets: Vec<KaggleEntry>,
    pub settings_url: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KaggleDetail {
    pub read: ReadInfo,
    pub data: Option<KaggleView>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HuggingFaceAccount {
    pub username: String,
    pub organizations: Vec<String>,
    pub models: u32,
    pub datasets: u32,
    pub spaces: u32,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HuggingFaceDetail {
    pub read: ReadInfo,
    /// `None` once read means no token is saved on this computer.
    pub account: Option<HuggingFaceAccount>,
    /// Plan, rules, hardware and jobs, once the account is read.
    pub compute: Option<super::hf::HfComputeView>,
    /// Why the compute part could not be read, while the account could.
    pub compute_error: Option<String>,
}

/// A figure nvidia-smi did not give (it prints `[N/A]`, read as NaN) is left out.
fn known(value: f32) -> Option<f64> {
    Some(f64::from(value)).filter(|value| value.is_finite())
}

fn usage(used_kb: u64, total_kb: u64, tone: Tone) -> Usage {
    Usage {
        used_bytes: used_kb as f64 * 1024.0,
        total_bytes: total_kb as f64 * 1024.0,
        tone,
    }
}

pub fn local(load: Option<&Load<local::Snapshot>>) -> LocalDetail {
    let (read, snapshot) = ReadInfo::of(load);
    let data = snapshot.map(|snapshot| {
        let low_disk = snapshot.disk_free_kb < LOW_DISK_KB;
        let disk_used = snapshot.disk_total_kb.saturating_sub(snapshot.disk_free_kb);
        let memory_used = snapshot
            .mem_total_kb
            .saturating_sub(snapshot.mem_available_kb);
        let memory = (snapshot.mem_total_kb > 0).then(|| {
            let tone = if snapshot.mem_available_kb * 10 < snapshot.mem_total_kb {
                Tone::Warn
            } else {
                Tone::Good
            };
            usage(memory_used, snapshot.mem_total_kb, tone)
        });
        LocalView {
            gpus: snapshot
                .gpus
                .iter()
                .map(|gpu| GpuView {
                    name: gpu.name.clone(),
                    busy_percent: known(gpu.util_percent).unwrap_or(0.0),
                    memory_used_bytes: known(gpu.mem_used_mib).unwrap_or(0.0) * 1024.0 * 1024.0,
                    memory_total_bytes: known(gpu.mem_total_mib).unwrap_or(0.0) * 1024.0 * 1024.0,
                    temperature_c: known(gpu.temp_c),
                    power_w: known(gpu.power_w),
                })
                .collect(),
            memory,
            disk: usage(
                disk_used,
                snapshot.disk_total_kb,
                if low_disk { Tone::Warn } else { Tone::Good },
            ),
            low_disk,
        }
    });
    LocalDetail { read, data }
}

fn kaggle_entry(item: &KaggleItem, kind: &str) -> KaggleEntry {
    KaggleEntry {
        title: item.title.clone(),
        url: format!("https://www.kaggle.com/{kind}/{}", item.reference),
        when: item.when.clone(),
        size_bytes: item.size.map(|bytes| bytes as f64),
    }
}

pub fn kaggle(load: Option<&Load<Kaggle>>) -> KaggleDetail {
    let (mut read, account) = ReadInfo::of(load);
    if let Some(error) = &read.error {
        read.error = Some(format!(
            "{error}. Is the kaggle CLI installed and signed in?"
        ));
    }
    let data = account.map(|account| KaggleView {
        username: account.username.clone(),
        notebooks: account
            .notebooks
            .iter()
            .map(|item| kaggle_entry(item, "code"))
            .collect(),
        datasets: account
            .datasets
            .iter()
            .map(|item| kaggle_entry(item, "datasets"))
            .collect(),
        settings_url: KAGGLE_SETTINGS.to_string(),
    });
    KaggleDetail { read, data }
}

pub fn hugging_face(load: Option<&Load<Option<HuggingFace>>>) -> HuggingFaceDetail {
    let (read, account) = ReadInfo::of(load);
    let read_account = account.and_then(Option::as_ref);
    let (compute, compute_error) = match read_account.map(|account| &account.compute) {
        Some(Ok(compute)) => {
            let (rules, problem) = super::hf::saved_rules();
            (Some(super::hf::view(compute, rules, problem)), None)
        }
        Some(Err(error)) => (None, Some(error.clone())),
        None => (None, None),
    };
    let account = account
        .and_then(Option::as_ref)
        .map(|account| HuggingFaceAccount {
            username: account.username.clone(),
            organizations: account.organizations.clone(),
            models: account.models as u32,
            datasets: account.datasets as u32,
            spaces: account.spaces as u32,
            url: format!("https://huggingface.co/{}", account.username),
        });
    HuggingFaceDetail {
        read,
        account,
        compute,
        compute_error,
    }
}

#[cfg(test)]
mod tests {
    use rlab_core::runs::gpu::GpuSample;

    use super::*;
    use crate::commands::compute::view::ReadState;

    #[test]
    fn this_computer_shows_gpus_and_warns_on_low_disk() {
        let snapshot = local::Snapshot {
            gpus: vec![GpuSample {
                name: "RTX 4060".into(),
                util_percent: 40.0,
                mem_used_mib: 2048.0,
                mem_total_mib: 8192.0,
                temp_c: 55.0,
                power_w: f32::NAN,
            }],
            mem_total_kb: 16 * 1_048_576,
            mem_available_kb: 8 * 1_048_576,
            disk_total_kb: 500 * 1_048_576,
            disk_free_kb: 4 * 1_048_576,
        };
        let detail = local(Some(&Load::Ready {
            value: snapshot,
            at: 1.0,
        }));
        let view = detail.data.unwrap();
        assert!(view.low_disk);
        assert_eq!(view.disk.tone, Tone::Warn);
        assert_eq!(view.gpus[0].memory_total_bytes, 8.0 * 1024f64.powi(3));
        assert_eq!(
            view.gpus[0].power_w, None,
            "nvidia-smi gave no power figure"
        );
        assert_eq!(view.memory.unwrap().tone, Tone::Good);
    }

    #[test]
    fn a_kaggle_error_says_what_to_check() {
        let load: Load<Kaggle> = Load::Failed {
            error: "kaggle: No such file or directory".into(),
            at: 0.0,
        };
        let detail = kaggle(Some(&load));
        assert_eq!(detail.read.state, ReadState::Failed);
        assert!(
            detail
                .read
                .error
                .unwrap()
                .ends_with("Is the kaggle CLI installed and signed in?")
        );
    }

    #[test]
    fn kaggle_items_link_to_their_pages() {
        let account = Kaggle {
            username: Some("me".into()),
            notebooks: vec![KaggleItem {
                reference: "me/probe".into(),
                title: "Probe".into(),
                when: "2026-11-15 15:12:07".into(),
                size: None,
            }],
            datasets: Vec::new(),
        };
        let view = kaggle(Some(&Load::Ready {
            value: account,
            at: 0.0,
        }))
        .data
        .unwrap();
        assert_eq!(
            view.notebooks[0].url,
            "https://www.kaggle.com/code/me/probe"
        );
    }

    #[test]
    fn no_hugging_face_token_reads_as_signed_out() {
        let detail = hugging_face(Some(&Load::Ready {
            value: None,
            at: 0.0,
        }));
        assert_eq!(detail.read.state, ReadState::Ready);
        assert!(detail.account.is_none());
    }
}

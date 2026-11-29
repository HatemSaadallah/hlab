//! Hugging Face as compute: the account's plan and who pays, the hardware Jobs offers
//! with its prices, and the account's recent jobs with what they cost. Read from the web
//! API with the token Hugging Face's tools saved (see [`super::hubs`]).

use serde_json::Value;

use super::hubs::{hf_get, hf_post, hf_token};
use crate::error::{Error, Result};

/// Who can pay for jobs: the researcher and each organization they belong to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HfPlan {
    pub username: String,
    pub pro: bool,
    pub can_pay: bool,
    /// Billing by prepaid credits rather than a card charged afterwards.
    pub prepaid: bool,
    /// When the billing period ends, as Unix seconds.
    pub period_end: Option<u64>,
    /// Organizations, and whether each can pay for jobs.
    pub organizations: Vec<(String, bool)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HfHardware {
    /// The flavor name jobs ask for, e.g. `a10g-small`.
    pub name: String,
    pub label: String,
    pub cpu: String,
    pub ram: String,
    /// "1× A10G" for a GPU flavor.
    pub accelerator: Option<String>,
    pub usd_per_hour: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HfJob {
    pub id: String,
    /// The job's `name` label, else its command.
    pub name: String,
    pub flavor: String,
    /// SCHEDULING, RUNNING, COMPLETED, CANCELED, ERROR or DELETED.
    pub stage: String,
    pub message: Option<String>,
    pub created: Option<u64>,
    /// How long it ran; unknown for a finished job the API gives no durations for.
    pub running_secs: Option<u64>,
    /// The `rlab_card` label Assay's own jobs carry.
    pub card: Option<String>,
}

impl HfJob {
    pub fn active(&self) -> bool {
        matches!(self.stage.as_str(), "SCHEDULING" | "RUNNING")
    }

    /// What it has cost so far: its running time at its flavor's price.
    pub fn cost_usd(&self, hardware: &[HfHardware]) -> Option<f64> {
        let price = hardware
            .iter()
            .find(|item| item.name == self.flavor)?
            .usd_per_hour;
        Some(price * self.running_secs? as f64 / 3600.0)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HfCompute {
    pub plan: HfPlan,
    pub hardware: Vec<HfHardware>,
    /// Newest first.
    pub jobs: Vec<HfJob>,
}

pub fn plan_from(me: &Value) -> HfPlan {
    HfPlan {
        username: me["name"].as_str().unwrap_or_default().to_string(),
        pro: me["isPro"].as_bool().unwrap_or(false),
        can_pay: me["canPay"].as_bool().unwrap_or(false),
        prepaid: me["billingMode"].as_str() == Some("prepaid"),
        period_end: me["periodEnd"].as_u64(),
        organizations: me["orgs"]
            .as_array()
            .map(|orgs| {
                orgs.iter()
                    .filter_map(|org| {
                        let name = org["name"].as_str()?.to_string();
                        Some((name, org["canPay"].as_bool().unwrap_or(false)))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub fn hardware_from(list: &Value) -> Vec<HfHardware> {
    let mut hardware: Vec<HfHardware> = list
        .as_array()
        .map(|items| items.iter().filter_map(hardware_item).collect())
        .unwrap_or_default();
    hardware.sort_by(|a, b| a.usd_per_hour.total_cmp(&b.usd_per_hour));
    hardware
}

fn hardware_item(item: &Value) -> Option<HfHardware> {
    let per_unit = item["unitCostUSD"].as_f64()?;
    let per_hour = match item["unitLabel"].as_str().unwrap_or("minute") {
        "hour" => per_unit,
        "second" => per_unit * 3600.0,
        _ => per_unit * 60.0,
    };
    let accelerator = item["accelerator"].as_object().map(|accelerator| {
        let field = |key: &str| {
            accelerator
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let model = Some(field("model"))
            .filter(|model| !model.is_empty())
            .unwrap_or("GPU");
        let count = field("quantity").parse::<u32>().unwrap_or(1);
        let memory = field("vram");
        if memory.is_empty() {
            format!("{count}× {model}")
        } else {
            format!("{count}× {model} {memory}")
        }
    });
    Some(HfHardware {
        name: item["name"].as_str()?.to_string(),
        label: item["prettyName"].as_str().unwrap_or_default().to_string(),
        cpu: item["cpu"].as_str().unwrap_or_default().to_string(),
        ram: item["ram"].as_str().unwrap_or_default().to_string(),
        accelerator,
        usd_per_hour: (per_hour * 100.0).round() / 100.0,
    })
}

pub fn jobs_from(list: &Value) -> Vec<HfJob> {
    let mut jobs: Vec<HfJob> = list
        .as_array()
        .map(|items| items.iter().filter_map(job_item).collect())
        .unwrap_or_default();
    jobs.sort_by_key(|job| std::cmp::Reverse(job.created));
    jobs
}

fn job_item(item: &Value) -> Option<HfJob> {
    let labels = &item["labels"];
    let command = item["command"]
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    Some(HfJob {
        id: item["id"].as_str()?.to_string(),
        name: labels["name"]
            .as_str()
            .map(str::to_string)
            .unwrap_or(command),
        flavor: item["flavor"].as_str().unwrap_or_default().to_string(),
        stage: item["status"]["stage"]
            .as_str()
            .unwrap_or("UNKNOWN")
            .to_string(),
        message: item["status"]["message"].as_str().map(str::to_string),
        created: item["createdAt"].as_str().and_then(unix_seconds),
        running_secs: running_secs(item),
        card: labels["rlab_card"].as_str().map(str::to_string),
    })
}

/// The server's running time, or, for a running job it gives none for, the time since
/// it started.
fn running_secs(item: &Value) -> Option<u64> {
    if let Some(secs) = item["durations"]["runningSecs"].as_u64() {
        return Some(secs);
    }
    if item["status"]["stage"].as_str() != Some("RUNNING") {
        return None;
    }
    let started = item["startedAt"].as_str().and_then(unix_seconds)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(now.saturating_sub(started))
}

/// Unix seconds from an RFC 3339 time such as `2026-11-29T18:11:02.123Z`.
fn unix_seconds(text: &str) -> Option<u64> {
    let time = chrono::DateTime::parse_from_rfc3339(text).ok()?;
    u64::try_from(time.timestamp()).ok()
}

fn token() -> Result<String> {
    hf_token().ok_or_else(|| {
        Error::Config(
            "no Hugging Face token on this computer; sign in with `hf auth login`".to_string(),
        )
    })
}

/// The plan (from the account `me` already read), the hardware and the recent jobs.
pub fn compute_for(token: &str, me: &Value) -> Result<HfCompute> {
    let plan = plan_from(me);
    let hardware = hardware_from(&hf_get("https://huggingface.co/api/jobs/hardware", token)?);
    let url = format!("https://huggingface.co/api/jobs/{}", plan.username);
    let jobs = jobs_from(&hf_get(&url, token)?);
    Ok(HfCompute {
        plan,
        hardware,
        jobs,
    })
}

/// The hardware Jobs offers, with prices.
pub fn hardware_list() -> Result<Vec<HfHardware>> {
    let token = token()?;
    Ok(hardware_from(&hf_get(
        "https://huggingface.co/api/jobs/hardware",
        &token,
    )?))
}

/// The signed-in account's name.
pub fn username() -> Result<String> {
    let token = token()?;
    let me = hf_get("https://huggingface.co/api/whoami-v2", &token)?;
    me["name"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| Error::Config("Hugging Face did not say who is signed in".to_string()))
}

/// Cancel one of the account's jobs.
pub fn cancel_hf_job(namespace: &str, job_id: &str) -> Result<()> {
    let token = token()?;
    let safe = |text: &str| {
        text.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if !safe(namespace) || !safe(job_id) {
        return Err(Error::Config(format!(
            "{namespace}/{job_id} is not a job id"
        )));
    }
    let url = format!("https://huggingface.co/api/jobs/{namespace}/{job_id}/cancel");
    hf_post(&url, &token).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_plan_says_who_can_pay_and_how() {
        let me = json!({ "name": "sam", "isPro": true, "canPay": true, "billingMode": "prepaid",
            "periodEnd": 1796083200u64, "orgs": [{ "name": "lab", "canPay": false }] });
        let plan = plan_from(&me);
        assert!(plan.pro && plan.can_pay && plan.prepaid);
        assert_eq!(plan.period_end, Some(1796083200));
        assert_eq!(plan.organizations, [("lab".to_string(), false)]);
    }

    #[test]
    fn hardware_prices_are_per_hour_and_cheapest_first() {
        let list = json!([
            { "name": "a100-large", "prettyName": "Nvidia A100 - large", "cpu": "12 vCPU", "ram": "142 GB",
              "accelerator": { "type": "gpu", "model": "A100", "quantity": "1", "vram": "80 GB" }, "unitCostUSD": 0.041667, "unitLabel": "minute" },
            { "name": "cpu-basic", "prettyName": "CPU Basic", "cpu": "2 vCPU", "ram": "16 GB",
              "unitCostUSD": 0.000167, "unitLabel": "minute" }
        ]);
        let hardware = hardware_from(&list);
        assert_eq!(hardware[0].name, "cpu-basic");
        assert_eq!(hardware[1].usd_per_hour, 2.5);
        assert_eq!(hardware[1].accelerator.as_deref(), Some("1× A100 80 GB"));
        assert_eq!(hardware[0].accelerator, None);
    }

    #[test]
    fn a_jobs_cost_is_its_running_time_at_its_flavors_price() {
        let jobs = jobs_from(&json!([
            { "id": "6b0c", "flavor": "a100-large", "status": { "stage": "CANCELED" },
              "createdAt": "2026-11-29T18:11:02.000Z", "durations": { "runningSecs": 180 },
              "labels": { "name": "r0013-r9", "rlab_card": "r0013" }, "command": ["bash", "run.sh"] },
            { "id": "7c1d", "flavor": "t4-small", "status": { "stage": "RUNNING" },
              "createdAt": "2026-11-29T19:00:00Z", "command": ["python", "train.py"] }
        ]));
        assert_eq!(jobs[0].id, "7c1d", "newest first");
        assert!(jobs[0].active());
        assert_eq!(jobs[0].name, "python train.py");
        assert_eq!(jobs[1].card.as_deref(), Some("r0013"));
        let hardware = vec![HfHardware {
            name: "a100-large".to_string(),
            label: String::new(),
            cpu: String::new(),
            ram: String::new(),
            accelerator: None,
            usd_per_hour: 2.5,
        }];
        assert_eq!(jobs[1].cost_usd(&hardware), Some(0.125));
        assert_eq!(jobs[0].cost_usd(&hardware), None);
    }

    #[test]
    fn a_job_id_that_could_leave_the_url_is_refused_before_anything_is_sent() {
        assert!(cancel_hf_job("sam", "../../api").is_err());
    }
}

//! Hugging Face as compute in the Compute tab: who pays, the spending rules, the
//! hardware with its prices, and the account's jobs with what they cost.

use rlab_core::compute::hf_jobs::{self, HfCompute, HfJob};
use rlab_core::project::settings::{self, HfRules};
use serde::Serialize;

use super::view::Tone;

pub const BILLING_URL: &str = "https://huggingface.co/settings/billing";

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HfPlanView {
    pub pro: bool,
    pub prepaid: bool,
    pub can_pay: bool,
    /// "You", or why jobs cannot be paid for.
    pub bills_to: String,
    /// Organizations that cannot pay for jobs.
    pub orgs_cannot_pay: Vec<String>,
    /// Unix seconds.
    pub period_end: Option<u32>,
    pub billing_url: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HfRulesView {
    pub default_flavor: String,
    pub ask_above_usd: f64,
    pub stop_at_usd: f64,
    /// Why the rules cannot be saved (the personal settings file is damaged).
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HfHardwareView {
    pub name: String,
    pub label: String,
    pub accelerator: Option<String>,
    pub cpu: String,
    pub ram: String,
    pub usd_per_hour: f64,
    pub gpu: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HfJobView {
    pub id: String,
    pub name: String,
    pub flavor: String,
    pub stage_label: String,
    pub tone: Tone,
    pub active: bool,
    /// Unix seconds.
    pub created: Option<u32>,
    pub running_secs: Option<u32>,
    pub cost_usd: Option<f64>,
    /// The card whose run it is, for jobs Assay's agents started.
    pub card_id: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HfComputeView {
    pub namespace: String,
    pub plan: HfPlanView,
    pub rules: HfRulesView,
    /// Cheapest first.
    pub hardware: Vec<HfHardwareView>,
    /// Newest first.
    pub jobs: Vec<HfJobView>,
    /// What the listed jobs cost, where their running time is known.
    pub jobs_cost_usd: f64,
}

fn stage(job: &HfJob) -> (String, Tone) {
    match job.stage.as_str() {
        "SCHEDULING" => ("Starting".to_string(), Tone::Warn),
        "RUNNING" => ("Running".to_string(), Tone::Good),
        "COMPLETED" => ("Completed".to_string(), Tone::Good),
        "CANCELED" => ("Cancelled".to_string(), Tone::Neutral),
        "ERROR" => ("Failed".to_string(), Tone::Bad),
        other => (other.to_lowercase(), Tone::Neutral),
    }
}

fn plan(compute: &HfCompute) -> HfPlanView {
    let plan = &compute.plan;
    let bills_to = if plan.can_pay {
        "You".to_string()
    } else {
        "No one: add a payment method or credits on Hugging Face".to_string()
    };
    HfPlanView {
        pro: plan.pro,
        prepaid: plan.prepaid,
        can_pay: plan.can_pay,
        bills_to,
        orgs_cannot_pay: plan
            .organizations
            .iter()
            .filter(|(_, can_pay)| !can_pay)
            .map(|(name, _)| name.clone())
            .collect(),
        period_end: plan.period_end.and_then(|end| u32::try_from(end).ok()),
        billing_url: BILLING_URL.to_string(),
    }
}

fn seconds(value: Option<u64>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

pub fn view(compute: &HfCompute, rules: HfRules, problem: Option<String>) -> HfComputeView {
    let jobs: Vec<HfJobView> = compute
        .jobs
        .iter()
        .map(|job| {
            let (stage_label, tone) = stage(job);
            HfJobView {
                id: job.id.clone(),
                name: job.name.clone(),
                flavor: job.flavor.clone(),
                stage_label,
                tone,
                active: job.active(),
                created: seconds(job.created),
                running_secs: seconds(job.running_secs),
                cost_usd: job.cost_usd(&compute.hardware),
                card_id: job.card.clone(),
                url: format!(
                    "https://huggingface.co/jobs/{}/{}",
                    compute.plan.username, job.id
                ),
            }
        })
        .collect();
    HfComputeView {
        namespace: compute.plan.username.clone(),
        plan: plan(compute),
        rules: HfRulesView {
            default_flavor: rules.default_flavor,
            ask_above_usd: rules.ask_above_usd,
            stop_at_usd: rules.stop_at_usd,
            problem,
        },
        hardware: compute
            .hardware
            .iter()
            .map(|item| HfHardwareView {
                name: item.name.clone(),
                label: item.label.clone(),
                accelerator: item.accelerator.clone(),
                cpu: item.cpu.clone(),
                ram: item.ram.clone(),
                usd_per_hour: item.usd_per_hour,
                gpu: item.accelerator.is_some(),
            })
            .collect(),
        jobs_cost_usd: jobs.iter().filter_map(|job| job.cost_usd).sum(),
        jobs,
    }
}

/// The saved rules, and why they cannot be saved over, if so.
pub fn saved_rules() -> (HfRules, Option<String>) {
    let Some(path) = settings::prefs_path() else {
        return (HfRules::default(), None);
    };
    match crate::commands::settings::prefs::read_from(&path) {
        Ok(prefs) => (prefs.hugging_face, None),
        Err(problem) => (HfRules::default(), Some(problem)),
    }
}

/// Check and save the spending rules.
pub fn save_rules(rules: HfRules) -> Result<(), String> {
    if rules.default_flavor.trim().is_empty() {
        return Err("Pick the hardware Assay uses when an agent names none.".to_string());
    }
    if !(rules.ask_above_usd > 0.0 && rules.stop_at_usd > 0.0) {
        return Err("The amounts must be more than $0.".to_string());
    }
    if rules.stop_at_usd < rules.ask_above_usd {
        return Err(
            "Stopping a run must come at or above the amount Assay asks about.".to_string(),
        );
    }
    let path =
        settings::prefs_path().ok_or("Assay cannot find your home folder to save settings in.")?;
    let mut prefs = crate::commands::settings::prefs::read_from(&path)?;
    prefs.hugging_face = rules;
    settings::save_prefs_to(&path, &prefs).map_err(|err| err.to_string())
}

/// Cancel one of the account's jobs.
pub fn cancel(namespace: &str, job_id: &str) -> Result<(), String> {
    hf_jobs::cancel_hf_job(namespace, job_id).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use rlab_core::compute::hf_jobs::{HfHardware, HfPlan};

    use super::*;

    fn compute() -> HfCompute {
        HfCompute {
            plan: HfPlan {
                username: "sam".to_string(),
                pro: true,
                can_pay: true,
                prepaid: true,
                period_end: Some(1_796_083_200),
                organizations: vec![("lab".to_string(), false)],
            },
            hardware: vec![HfHardware {
                name: "a10g-small".to_string(),
                label: "Nvidia A10G - small".to_string(),
                cpu: "4 vCPU".to_string(),
                ram: "15 GB".to_string(),
                accelerator: Some("1× A10G 24 GB".to_string()),
                usd_per_hour: 1.0,
            }],
            jobs: vec![HfJob {
                id: "j1".to_string(),
                name: "lpl seed 0".to_string(),
                flavor: "a10g-small".to_string(),
                stage: "RUNNING".to_string(),
                message: None,
                created: Some(1_795_970_000),
                running_secs: Some(1800),
                card: Some("r0013".to_string()),
            }],
        }
    }

    #[test]
    fn the_view_says_who_pays_and_what_jobs_cost() {
        let view = view(&compute(), HfRules::default(), None);
        assert_eq!(view.plan.bills_to, "You");
        assert_eq!(view.plan.orgs_cannot_pay, ["lab"]);
        assert_eq!(view.jobs[0].stage_label, "Running");
        assert_eq!(view.jobs[0].cost_usd, Some(0.5));
        assert_eq!(view.jobs_cost_usd, 0.5);
        assert!(view.hardware[0].gpu);
        assert_eq!(view.jobs[0].url, "https://huggingface.co/jobs/sam/j1");
    }

    #[test]
    fn rules_that_stop_below_where_they_ask_are_refused() {
        let rules = HfRules {
            default_flavor: "a10g-small".to_string(),
            ask_above_usd: 10.0,
            stop_at_usd: 5.0,
        };
        assert!(save_rules(rules).unwrap_err().contains("at or above"));
    }
}

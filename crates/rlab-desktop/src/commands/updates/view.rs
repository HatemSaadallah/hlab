//! What the top-bar badge and Settings → Updates show, built from the update state.

use serde::Serialize;

use super::endpoint::RELEASE_PAGE_URL;
use super::kind::InstallKind;
use super::plan::{self, Decision, Delivery, Trigger};
use super::state::{Phase, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    Installing,
    Installed,
    Manual,
    Failed,
}

/// The one thing the researcher can do about the update now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateAction {
    /// Install (downloading first when needed).
    Install,
    /// Install through the system password prompt.
    InstallWithPassword,
    OpenPage,
    Restart,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateActionView {
    pub action: UpdateAction,
    pub label: String,
    /// Why the action cannot run right now (agents are working).
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReleaseView {
    pub version: String,
    pub notes: Option<String>,
    pub published_at: Option<f64>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateManualView {
    pub command: String,
    pub file: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    pub current_version: String,
    /// This install, in plain words ("Linux AppImage").
    pub install_kind: String,
    /// How updates reach this install, one sentence.
    pub how: String,
    pub check: bool,
    pub install_automatically: bool,
    /// Why the switches cannot be saved: the personal settings file is damaged.
    pub prefs_problem: Option<String>,
    pub phase: UpdatePhase,
    pub checked_at: Option<f64>,
    pub release: Option<UpdateReleaseView>,
    /// Download progress, 0 to 1; `None` when the size is unknown.
    pub progress: Option<f64>,
    /// The top-bar badge; `None` hides it.
    pub badge: Option<UpdateBadgeView>,
    /// Whether "Check now" can run (no check, download or install under way, and no
    /// update already downloaded).
    pub can_check: bool,
    pub action: Option<UpdateActionView>,
    /// Why an automatic install is waiting.
    pub waiting: Option<String>,
    pub manual: Option<UpdateManualView>,
    pub error: Option<String>,
    pub release_page: String,
    pub just_updated: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateBadgeView {
    pub label: String,
    /// The update already happened ("Updated to …"), rather than one waiting.
    pub done: bool,
}

/// Everything besides the state that the view depends on.
#[derive(Debug, Clone)]
pub struct Context {
    pub current_version: String,
    pub kind: InstallKind,
    pub check: bool,
    pub install_automatically: bool,
    pub prefs_problem: Option<String>,
    pub working: u32,
}

pub fn build(state: &State, context: &Context) -> UpdateView {
    let delivery = context.kind.delivery();
    let version = state
        .release
        .as_ref()
        .map(|release| release.version.clone());
    let manual = match &state.phase {
        Phase::Manual {
            file,
            command,
            reason,
        } => Some(UpdateManualView {
            command: command.clone(),
            file: file.display().to_string(),
            reason: reason.clone(),
        }),
        _ => None,
    };
    UpdateView {
        current_version: context.current_version.clone(),
        install_kind: context.kind.label().to_string(),
        how: context.kind.how_it_updates().to_string(),
        check: context.check,
        install_automatically: context.install_automatically,
        prefs_problem: context.prefs_problem.clone(),
        phase: phase(&state.phase),
        checked_at: state.checked_at,
        release: state.release.as_ref().map(|release| UpdateReleaseView {
            version: release.version.clone(),
            notes: release.notes.clone(),
            published_at: release.published_at,
        }),
        progress: progress(&state.phase),
        badge: badge(state, version.as_deref()),
        can_check: state.can_check(),
        action: action(state, context, delivery),
        waiting: waiting(state, context, delivery),
        manual,
        error: match &state.phase {
            Phase::Failed { message } => Some(message.clone()),
            _ => None,
        },
        release_page: RELEASE_PAGE_URL.to_string(),
        just_updated: state.just_updated.clone(),
    }
}

fn phase(phase: &Phase) -> UpdatePhase {
    match phase {
        Phase::Idle => UpdatePhase::Idle,
        Phase::Checking => UpdatePhase::Checking,
        Phase::UpToDate => UpdatePhase::UpToDate,
        Phase::Available => UpdatePhase::Available,
        Phase::Downloading { .. } => UpdatePhase::Downloading,
        Phase::Ready { .. } => UpdatePhase::Ready,
        Phase::Installing => UpdatePhase::Installing,
        Phase::Installed => UpdatePhase::Installed,
        Phase::Manual { .. } => UpdatePhase::Manual,
        Phase::Failed { .. } => UpdatePhase::Failed,
    }
}

fn progress(phase: &Phase) -> Option<f64> {
    let Phase::Downloading { received, total } = phase else {
        return None;
    };
    let total = (*total).filter(|total| *total > 0)?;
    Some((*received as f64 / total as f64).min(1.0))
}

fn badge(state: &State, version: Option<&str>) -> Option<UpdateBadgeView> {
    let waiting = |label: String| UpdateBadgeView { label, done: false };
    match (&state.phase, version) {
        (Phase::Installing, Some(version)) => Some(waiting(format!("Installing {version}…"))),
        (Phase::Installed, Some(_)) => Some(waiting("Restart to update".to_string())),
        (Phase::Checking | Phase::Idle | Phase::UpToDate, _) | (_, None) => {
            state.just_updated.as_ref().map(|version| UpdateBadgeView {
                label: format!("Updated to {version}"),
                done: true,
            })
        }
        (_, Some(version)) => Some(waiting(format!("Update to {version}"))),
    }
}

fn action(state: &State, context: &Context, delivery: Delivery) -> Option<UpdateActionView> {
    let installable = matches!(
        state.phase,
        Phase::Available | Phase::Ready { .. } | Phase::Failed { .. } | Phase::Manual { .. }
    );
    if state.phase == Phase::Installed {
        return Some(UpdateActionView {
            action: UpdateAction::Restart,
            label: "Restart rlab".into(),
            blocked: plan::restart_allowed(context.working).err(),
        });
    }
    if state.release.is_none() || !installable {
        return None;
    }
    let (action, label) = match delivery {
        Delivery::DownloadPage => (UpdateAction::OpenPage, "Open the download page"),
        Delivery::SystemPackage(_) => (
            UpdateAction::InstallWithPassword,
            "Install (asks for your password)",
        ),
        Delivery::Bundle | Delivery::UserTarball => (UpdateAction::Install, "Install now"),
    };
    let clicked = plan::decide(
        delivery,
        context.install_automatically,
        context.working,
        Trigger::Clicked,
    );
    let blocked = match clicked {
        Decision::WaitForAgents { working } => Some(plan::waiting_words(
            delivery,
            context.install_automatically,
            working,
        )),
        _ => None,
    };
    Some(UpdateActionView {
        action,
        label: label.into(),
        blocked,
    })
}

fn waiting(state: &State, context: &Context, delivery: Delivery) -> Option<String> {
    if !matches!(state.phase, Phase::Ready { .. }) {
        return None;
    }
    let background = plan::decide(
        delivery,
        context.install_automatically,
        context.working,
        Trigger::Background,
    );
    match background {
        Decision::WaitForAgents { working } => Some(plan::waiting_words(
            delivery,
            context.install_automatically,
            working,
        )),
        Decision::AskFirst => {
            Some("Downloaded. Installing asks for your password, so it waits for you.".into())
        }
        Decision::LeaveToResearcher => {
            Some("Downloaded. Automatic installs are off, so it waits for you.".into())
        }
        Decision::InstallNow | Decision::OpenPage => None,
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;

//! The Findings tab: what the study has shown so far, from each hypothesis to the runs
//! behind its claims, with the researcher's sign-off and a second analyst's analysis.

mod build;
mod experiment;
pub mod view;

use std::path::{Path, PathBuf};

use rlab_app::workspace::Workspace;
use rlab_core::workflow::{claims_export, signoff};
use tauri::State;

use crate::engine::Engine;
use experiment::CardInfo;
use view::{FindingsSummary, FindingsView};

async fn off_engine<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("Assay could not finish that: {err}"))?
}

fn cards(workspace: &Workspace) -> Vec<CardInfo> {
    workspace
        .project
        .iter()
        .flat_map(|project| &project.cards)
        .map(|card| CardInfo {
            id: card.meta.id.clone(),
            title: card.meta.title.clone(),
            status: card.meta.status,
            analysis: workspace.second_opinions.state(&card.meta.id),
        })
        .collect()
}

fn empty() -> FindingsView {
    FindingsView {
        has_project: false,
        summary: FindingsSummary {
            hypotheses: 0,
            supported: 0,
            refuted: 0,
            open: 0,
            claims: 0,
            holding: 0,
            signed: 0,
            compared: 0,
            agreeing: 0,
            plans_passed: 0,
            plans_failed: 0,
        },
        hypotheses: Vec::new(),
        experiments: Vec::new(),
        sources: Vec::new(),
    }
}

/// Every hypothesis, the experiments testing it and the evidence behind each claim.
#[tauri::command]
#[specta::specta]
pub async fn findings(engine: State<'_, Engine>) -> Result<FindingsView, String> {
    let (root, cards) = engine
        .read(|workspace| {
            let open = workspace.project.is_some();
            (open.then(|| workspace.root.clone()), cards(workspace))
        })
        .await?;
    let Some(root) = root else {
        return Ok(empty());
    };
    off_engine(move || {
        let key = rlab_core::runs::fingerprint::personal_key().map_err(|err| err.to_string())?;
        Ok(build::findings(&root, &cards, &key))
    })
    .await
}

async fn project_root(engine: &Engine) -> Result<PathBuf, String> {
    engine
        .read(|workspace| workspace.project.is_some().then(|| workspace.root.clone()))
        .await?
        .ok_or_else(|| "No project is open".to_string())
}

fn sign(root: &Path, card_id: &str, claim: &str, note: &str) -> Result<(), String> {
    let project = rlab_core::project::Project::load(root).map_err(|err| err.to_string())?;
    let claims = claims_export::collect(root, &project).map_err(|err| err.to_string())?;
    let found = claims
        .iter()
        .find(|found| found.card == card_id && found.claim == claim)
        .ok_or_else(|| format!("{card_id} has no claim {claim} any more"))?;
    let note = note.trim();
    signoff::sign(root, found, (!note.is_empty()).then_some(note)).map_err(|err| err.to_string())
}

/// Sign a claim off as the researcher, with what they checked.
#[tauri::command]
#[specta::specta]
pub async fn findings_sign(
    engine: State<'_, Engine>,
    card_id: String,
    claim: String,
    note: String,
) -> Result<(), String> {
    let root = project_root(&engine).await?;
    off_engine(move || sign(&root, &card_id, &claim, &note)).await?;
    engine.call(|_| ()).await
}

/// Take a sign-off back.
#[tauri::command]
#[specta::specta]
pub async fn findings_withdraw(
    engine: State<'_, Engine>,
    card_id: String,
    claim: String,
) -> Result<(), String> {
    let root = project_root(&engine).await?;
    off_engine(move || signoff::withdraw(&root, &card_id, &claim).map_err(|err| err.to_string()))
        .await?;
    engine.call(|_| ()).await
}

/// Start a second analysis of the card's results in the background.
#[tauri::command]
#[specta::specta]
pub async fn findings_second_opinion(
    engine: State<'_, Engine>,
    card_id: String,
) -> Result<(), String> {
    engine
        .call(move |workspace| workspace.start_second_opinion(&card_id, None))
        .await?
}

/// Write the checked claims as `research/claims.tex` and `research/claims.json`.
#[tauri::command]
#[specta::specta]
pub async fn findings_export_claims(engine: State<'_, Engine>) -> Result<String, String> {
    let root = project_root(&engine).await?;
    off_engine(move || {
        let project = rlab_core::project::Project::load(&root).map_err(|err| err.to_string())?;
        let claims = claims_export::collect(&root, &project).map_err(|err| err.to_string())?;
        let write = |name: &str, text: String| {
            let path = root.join("research").join(name);
            std::fs::write(&path, text).map_err(|err| format!("Could not write {name}: {err}"))
        };
        write("claims.tex", claims_export::tex(&claims))?;
        write("claims.json", claims_export::json(&claims))?;
        let unsigned = claims
            .iter()
            .filter(|claim| claim.holds && !claim.signed)
            .count();
        let mut message = format!(
            "Wrote {} claims to research/claims.tex and research/claims.json.",
            claims.len()
        );
        if unsigned > 0 {
            message.push_str(&format!(
                " {unsigned} are not signed off yet and print marked."
            ));
        }
        Ok(message)
    })
    .await
}

/// Bundle the study for others to check, into `artifacts/`.
#[tauri::command]
#[specta::specta]
pub async fn findings_package(engine: State<'_, Engine>) -> Result<String, String> {
    let root = project_root(&engine).await?;
    off_engine(move || {
        let name = root.file_name().map_or_else(
            || "study".to_string(),
            |name| name.to_string_lossy().to_string(),
        );
        let out = root.join("artifacts").join(format!("{name}-study.tar.gz"));
        std::fs::create_dir_all(root.join("artifacts"))
            .map_err(|err| format!("Could not create artifacts/: {err}"))?;
        rlab_core::project::package::build(&root, &out).map_err(|err| err.to_string())
    })
    .await
}

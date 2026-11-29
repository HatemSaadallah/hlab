//! The Skills tab: which skills (SKILL.md folders) each agent role gets in this project,
//! saved as `[skills]` in `.rlab/rlab.toml`, and installing superpowers when it is not
//! on this computer. Reading the installed skills and running the Claude CLI happen on
//! a blocking task, never on the workspace thread.

pub mod view;

use std::path::Path;
use std::process::{Command, Stdio};

use rlab_core::skills::{self, Catalog, SUPERPOWERS_PLUGIN, SkillHomes};
use tauri::State;

use crate::engine::Engine;
pub use view::{SkillsForm, SkillsView, skills_view};

/// Save the form as the project's choice. A saved choice Assay cannot read is refused
/// and left as it is, like a config file it cannot parse.
pub fn save_skills(root: &Path, homes: &SkillHomes, form: &SkillsForm) -> Result<String, String> {
    if let Err(error) = skills::load_saved(root) {
        return Err(format!(
            "Not saved, so the file is not overwritten: cannot read the skills settings: {error}"
        ));
    }
    let selection = form.to_selection()?;
    let catalog = Catalog::discover(homes, root);
    skills::save(root, &selection, &catalog).map_err(|err| err.to_string())?;
    Ok("Saved. New agent sessions get these skills.".to_string())
}

/// `claude plugin install superpowers@claude-plugins-official`, for the researcher's
/// own Claude Code (user scope). It downloads the plugin, so it can take a while.
pub fn install_superpowers(claude: &Path) -> Result<String, String> {
    let output = Command::new(claude)
        .args(["plugin", "install", SUPERPOWERS_PLUGIN])
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("Cannot run Claude Code to install superpowers: {err}"))?;
    if output.status.success() {
        return Ok("Installed superpowers. Its skills are listed below.".to_string());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let said = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let tail: String = said.trim().chars().take(400).collect();
    Err(format!("Claude Code could not install superpowers: {tail}"))
}

#[tauri::command]
#[specta::specta]
pub async fn settings_save_skills(
    engine: State<'_, Engine>,
    form: SkillsForm,
) -> Result<String, String> {
    let places = super::places(&engine).await?;
    let message = super::blocking(move || {
        let root = places.require_project()?;
        save_skills(root, &places.skill_homes, &form)
    })
    .await?;
    super::announce(&engine).await?;
    Ok(message)
}

#[tauri::command]
#[specta::specta]
pub async fn settings_install_superpowers(engine: State<'_, Engine>) -> Result<String, String> {
    let message = super::blocking(|| install_superpowers(Path::new("claude"))).await?;
    super::announce(&engine).await?;
    Ok(message)
}

#[cfg(test)]
mod tests;

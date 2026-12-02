//! The Settings dialog (§22): agent, core checker, skills, Claude MCP, project, compute
//! targets and appearance, plus the accounts rows (§23) and the appearance file (§24).
//!
//! The dialog loads one [`view::SettingsView`] when it opens and keeps the researcher's
//! edits on the screen; each save writes one file and the screen loads the view again.
//! Files are read and written on a blocking task, never on the workspace thread, and a
//! save announces a change so other screens (the footer, the Compute tab) read again.

pub mod accounts;
pub mod agent;
pub mod appearance;
pub mod checker;
mod choices;
pub mod files;
pub mod mcp;
pub mod prefs;
pub mod skills;
pub mod view;

use std::path::PathBuf;

use crate::engine::Engine;

pub use choices::{CheckerProgram, EffortLevel, PermissionLevel, RunsOn, SettingsChoice};

/// Where the dialog reads and writes: the open project (if the folder is one), the
/// researcher's personal settings files, and the card the MCP preview is for.
#[derive(Debug, Clone, PartialEq)]
pub struct Places {
    pub project: Option<PathBuf>,
    /// `~/.config/hlab/agent.json`.
    pub prefs: Option<PathBuf>,
    /// `~/.config/hlab/targets.toml`.
    pub personal_targets: Option<PathBuf>,
    pub selected_card: Option<String>,
    /// Where Claude Code and AGY keep installed skills.
    pub skill_homes: hlab_core::skills::SkillHomes,
}

impl Places {
    fn personal(project: Option<PathBuf>, selected_card: Option<String>) -> Places {
        Places {
            project,
            prefs: hlab_core::project::settings::prefs_path(),
            personal_targets: hlab_core::runs::targets::targets_path(),
            selected_card,
            skill_homes: hlab_core::skills::SkillHomes::from_env(),
        }
    }

    /// The project root, or the message asking for one.
    pub fn require_project(&self) -> Result<&std::path::Path, String> {
        self.project
            .as_deref()
            .ok_or_else(|| "Open a research project first.".to_string())
    }
}

/// The places for the workspace's current project; a quick read on the engine.
pub async fn places(engine: &Engine) -> Result<Places, String> {
    let (project, card) = engine
        .read(|workspace| {
            let is_project = hlab_app::projects::is_project(&workspace.root);
            let project = is_project.then(|| workspace.root.clone());
            (project, workspace.selection.card.clone())
        })
        .await?;
    Ok(Places::personal(project, card))
}

/// Run file work off the async runtime and the workspace thread.
pub async fn blocking<R: Send + 'static>(
    work: impl FnOnce() -> Result<R, String> + Send + 'static,
) -> Result<R, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("The settings task stopped unexpectedly: {err}"))?
}

/// Tell every screen to read again: the engine announces a change after each job.
pub async fn announce(engine: &Engine) -> Result<(), String> {
    engine.call(|_| ()).await
}

#[cfg(test)]
pub mod testing {
    use std::path::Path;

    use super::Places;

    /// A temp folder holding a project (`project/.hlab/hlab.toml` with `config`) and a
    /// personal settings folder, so tests never touch the real home directory.
    pub struct Fixture {
        pub dir: tempfile::TempDir,
        pub places: Places,
    }

    impl Fixture {
        pub fn new(config: &str) -> Fixture {
            let dir = tempfile::tempdir().unwrap();
            let project = dir.path().join("project");
            std::fs::create_dir_all(project.join(".hlab")).unwrap();
            std::fs::write(project.join(".hlab/hlab.toml"), config).unwrap();
            let personal = dir.path().join("config/hlab");
            let places = Places {
                project: Some(project),
                prefs: Some(personal.join("agent.json")),
                personal_targets: Some(personal.join("targets.toml")),
                selected_card: Some("e0001-data".into()),
                skill_homes: hlab_core::skills::SkillHomes {
                    claude: Some(dir.path().join("home/.claude")),
                    agy: Some(dir.path().join("home/.gemini/config")),
                },
            };
            Fixture { dir, places }
        }

        pub fn root(&self) -> &Path {
            self.places.project.as_deref().unwrap()
        }

        pub fn config(&self) -> String {
            std::fs::read_to_string(self.root().join(".hlab/hlab.toml")).unwrap()
        }
    }
}

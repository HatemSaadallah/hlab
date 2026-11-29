//! The Checker role's skills for the checker programs that can take them.
//!
//! Claude Code gets the role's folder as a session-only plugin, like an agent session,
//! with the installed packs switched off so the checker sees only what was chosen. AGY
//! gets it as an extra workspace folder. `codex exec` has no per-run skill folder (only
//! the app-server does), so a Codex checker runs without skills.

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use super::config::ProjectChecks;
use crate::error::Result;
use crate::skills::{SessionSkills, SkillHomes};
use crate::types::{CheckerBackend, SkillRole};

/// Whether a checker program can be given skills.
pub fn takes_skills(backend: CheckerBackend) -> bool {
    match backend {
        CheckerBackend::Claude | CheckerBackend::Agy => true,
        CheckerBackend::Codex | CheckerBackend::Command => false,
    }
}

/// Prepare the Checker role's folder, only when a selected checker can use it: other
/// programs never touch the installed skills.
pub fn checker_skills(
    root: &Path,
    checks: &ProjectChecks,
    homes: &SkillHomes,
) -> Result<SessionSkills> {
    let needed = checks
        .selected()?
        .iter()
        .any(|(_, config)| takes_skills(config.backend));
    if !needed {
        return Ok(SessionSkills::default());
    }
    crate::skills::prepare(root, SkillRole::Checker, homes)
}

/// `claude -p` flags: the plugin folder, the Skill tool next to the read-only tools,
/// and settings that switch the installed packs off.
pub fn claude_flags(command: &mut Command, skills: &SessionSkills) {
    let mut settings = json!({});
    let plugin = skills.claude_args(&mut settings);
    let tools = if plugin.is_empty() {
        "Read,Grep,Glob"
    } else {
        "Read,Grep,Glob,Skill"
    };
    command.args(["--allowed-tools", tools]).args(plugin);
    if settings != Value::Object(Default::default()) {
        command.args(["--settings", &settings.to_string()]);
    }
}

/// `agy --print` flags: the role's folder as an extra workspace folder.
pub fn agy_flags(command: &mut Command, skills: &SessionSkills) {
    if let Some(dir) = &skills.dir {
        command.arg("--add-dir").arg(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn skills(dir: Option<&str>) -> SessionSkills {
        SessionSkills {
            dir: dir.map(Into::into),
            claude_plugins_off: vec!["superpowers@claude-plugins-official".into()],
            ..SessionSkills::default()
        }
    }

    #[test]
    fn a_claude_checker_without_skills_stays_read_only_and_sees_no_installed_pack() {
        let mut command = Command::new("claude");
        claude_flags(&mut command, &skills(None));
        let args = args(&command);
        assert_eq!(args[..2], ["--allowed-tools", "Read,Grep,Glob"]);
        assert!(!args.contains(&"--plugin-dir".to_string()));
        let at = args.iter().position(|arg| arg == "--settings").unwrap();
        let settings: Value = serde_json::from_str(&args[at + 1]).unwrap();
        assert_eq!(
            settings["enabledPlugins"]["superpowers@claude-plugins-official"],
            false
        );
    }

    #[test]
    fn a_claude_checker_with_skills_may_use_the_skill_tool() {
        let mut command = Command::new("claude");
        claude_flags(&mut command, &skills(Some("/p/.rlab/state/skills/checker")));
        let args = args(&command);
        assert_eq!(args[1], "Read,Grep,Glob,Skill");
        let at = args.iter().position(|arg| arg == "--plugin-dir").unwrap();
        assert_eq!(args[at + 1], "/p/.rlab/state/skills/checker");
    }

    #[test]
    fn an_agy_checker_gets_the_folder_as_an_extra_workspace_folder() {
        let mut command = Command::new("agy");
        agy_flags(&mut command, &skills(None));
        assert!(args(&command).is_empty());
        agy_flags(&mut command, &skills(Some("/p/s")));
        assert_eq!(args(&command), ["--add-dir", "/p/s"]);
    }

    #[test]
    fn only_checkers_that_take_skills_prepare_them() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        let config = "[check]\ncheckers = [\"mine\"]\n\n[checkers.mine]\nbackend = \"command\"\ncommand = [\"./check.sh\"]\n";
        std::fs::write(dir.path().join(".rlab/rlab.toml"), config).unwrap();
        let checks = ProjectChecks::load(dir.path()).unwrap();
        // Homes that would fail to read prove nothing is discovered.
        let homes = SkillHomes {
            claude: Some(dir.path().join("missing")),
            agy: None,
        };
        let skills = checker_skills(dir.path(), &checks, &homes).unwrap();
        assert_eq!(skills, SessionSkills::default());
    }
}

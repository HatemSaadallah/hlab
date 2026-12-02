//! Fake skill homes for tests: a Claude config folder with installed plugins and
//! personal skills, and a project with its own skills, all in one temp dir.

use std::path::{Path, PathBuf};

use super::catalog::SkillHomes;

pub const SUPERPOWERS_SKILLS: [&str; 15] = [
    "brainstorming",
    "diagnosing-superpowers",
    "dispatching-parallel-agents",
    "executing-plans",
    "finishing-a-development-branch",
    "receiving-code-review",
    "requesting-code-review",
    "subagent-driven-development",
    "systematic-debugging",
    "test-driven-development",
    "using-git-worktrees",
    "using-superpowers",
    "verification-before-completion",
    "writing-plans",
    "writing-skills",
];

pub struct Fake {
    pub dir: tempfile::TempDir,
    pub homes: SkillHomes,
}

impl Fake {
    /// Empty homes and a project folder with `.hlab/`.
    pub fn new() -> Fake {
        let dir = tempfile::tempdir().unwrap();
        let homes = SkillHomes {
            claude: Some(dir.path().join("claude")),
            agy: Some(dir.path().join("gemini-config")),
        };
        std::fs::create_dir_all(dir.path().join("project/.hlab")).unwrap();
        Fake { dir, homes }
    }

    /// With superpowers 7.0.2 installed user-wide, as on the researcher's computer.
    pub fn with_superpowers() -> Fake {
        let fake = Fake::new();
        fake.install_plugin(
            "superpowers@claude-plugins-official",
            "7.0.2",
            &SUPERPOWERS_SKILLS,
        );
        fake
    }

    pub fn project(&self) -> PathBuf {
        self.dir.path().join("project")
    }

    pub fn claude(&self) -> PathBuf {
        self.homes.claude.clone().unwrap()
    }

    /// Add a plugin to `installed_plugins.json` with the given skills.
    pub fn install_plugin(&self, key: &str, version: &str, skills: &[&str]) -> PathBuf {
        let name = key.split('@').next().unwrap();
        let path = self
            .claude()
            .join(format!("plugins/cache/market/{name}/{version}"));
        for skill in skills {
            write_skill(&path.join("skills"), skill, &format!("Use for {skill}"));
        }
        let list = self.claude().join("plugins/installed_plugins.json");
        let mut installed: serde_json::Value = std::fs::read_to_string(&list)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| serde_json::json!({ "version": 2, "plugins": {} }));
        installed["plugins"][key] = serde_json::json!([{
            "scope": "user",
            "installPath": path,
            "version": version,
        }]);
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        std::fs::write(&list, installed.to_string()).unwrap();
        path
    }

    pub fn add_personal(&self, name: &str, description: &str) {
        write_skill(&self.claude().join("skills"), name, description);
    }

    pub fn add_project(&self, name: &str, description: &str) {
        write_skill(&self.project().join(".claude/skills"), name, description);
    }
}

pub fn write_skill(dir: &Path, name: &str, description: &str) {
    let folder = dir.join(name);
    std::fs::create_dir_all(folder.join("references")).unwrap();
    std::fs::write(
        folder.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: \"{description}\"\n---\n# {name}\n"),
    )
    .unwrap();
    std::fs::write(folder.join("references/notes.md"), "more").unwrap();
}

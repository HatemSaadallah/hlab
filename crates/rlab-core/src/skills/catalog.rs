//! Finding the skills on this computer: every installed Claude Code plugin that has
//! skills (listed in `~/.claude/plugins/installed_plugins.json`), the researcher's own
//! skills in `~/.claude/skills`, and the project's in `<project>/.claude/skills`.
//!
//! Discovery never fails: a pack Assay cannot read is left out and named in `problems`,
//! so one broken plugin does not hide the rest.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::frontmatter;
use super::id::{PERSONAL_PACK, PROJECT_PACK, SUPERPOWERS_PACK, SkillId};

/// Where the agents keep what the researcher installed. Tests point these at temp dirs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SkillHomes {
    /// Claude Code's config folder (`~/.claude`, or `$CLAUDE_CONFIG_DIR`).
    pub claude: Option<PathBuf>,
    /// Antigravity's user-wide config folder (`~/.gemini/config`).
    pub agy: Option<PathBuf>,
}

impl SkillHomes {
    /// The real folders of the researcher signed in to this computer.
    pub fn from_env() -> SkillHomes {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let claude = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".claude")));
        SkillHomes {
            claude,
            agy: home.map(|home| home.join(".gemini/config")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackSource {
    /// An installed Claude Code plugin, by its `name@marketplace` key.
    Plugin {
        key: String,
    },
    Personal,
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    /// The folder's name, which the skill id uses.
    pub name: String,
    /// The name the front matter declares (agents list the skill under it).
    pub declared_name: String,
    pub description: String,
    pub dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub id: String,
    pub source: PackSource,
    pub version: Option<String>,
    pub skills: Vec<Skill>,
}

impl Pack {
    pub fn skill(&self, name: &str) -> Option<&Skill> {
        self.skills.iter().find(|skill| skill.name == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Catalog {
    /// Superpowers first, then other plugins by name, then personal, then project.
    pub packs: Vec<Pack>,
    /// What could not be read, in the researcher's words.
    pub problems: Vec<String>,
}

impl Catalog {
    pub fn discover(homes: &SkillHomes, project: &Path) -> Catalog {
        let mut catalog = Catalog::default();
        if let Some(claude) = &homes.claude {
            catalog.add_plugins(claude, project);
            let personal = scan_skills(&claude.join("skills"), &mut catalog.problems);
            catalog.push(PERSONAL_PACK, PackSource::Personal, None, personal);
        }
        let own = scan_skills(&project.join(".claude/skills"), &mut catalog.problems);
        catalog.push(PROJECT_PACK, PackSource::Project, None, own);
        catalog
    }

    pub fn pack(&self, id: &str) -> Option<&Pack> {
        self.packs.iter().find(|pack| pack.id == id)
    }

    pub fn find(&self, id: &SkillId) -> Option<(&Pack, &Skill)> {
        let pack = self.pack(&id.pack)?;
        pack.skill(&id.name).map(|skill| (pack, skill))
    }

    fn push(&mut self, id: &str, source: PackSource, version: Option<String>, skills: Vec<Skill>) {
        if skills.is_empty() || self.pack(id).is_some() {
            return;
        }
        self.packs.push(Pack {
            id: id.to_string(),
            source,
            version,
            skills,
        });
    }

    fn add_plugins(&mut self, claude: &Path, project: &Path) {
        let list = claude.join("plugins/installed_plugins.json");
        let installed = match read_installed(&list) {
            Ok(installed) => installed,
            Err(problem) => {
                self.problems.push(problem);
                return;
            }
        };
        let mut plugins: Vec<(String, Install)> = installed
            .plugins
            .into_iter()
            .filter_map(|(key, installs)| pick_install(installs, project).map(|i| (key, i)))
            .collect();
        // Superpowers leads: Assay's defaults come from it.
        plugins.sort_by_key(|(key, _)| (pack_id(key) != SUPERPOWERS_PACK, pack_id(key)));
        for (key, install) in plugins {
            let skills = scan_skills(&install.install_path.join("skills"), &mut self.problems);
            let id = pack_id(&key);
            self.push(&id, PackSource::Plugin { key }, install.version, skills);
        }
    }
}

/// The skills Antigravity loads in every session on this computer
/// (`~/.gemini/config/skills/<name>/SKILL.md`): AGY offers no way to hide them for one
/// session, so its agents see them whatever their role.
pub fn agy_user_skills(homes: &SkillHomes) -> Vec<String> {
    let Some(dir) = homes.agy.as_ref().map(|agy| agy.join("skills")) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join("SKILL.md").is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `superpowers@claude-plugins-official` → `superpowers`.
fn pack_id(key: &str) -> String {
    key.split('@').next().unwrap_or(key).to_string()
}

#[derive(Deserialize, Default)]
struct Installed {
    #[serde(default)]
    plugins: BTreeMap<String, Vec<Install>>,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Install {
    install_path: PathBuf,
    version: Option<String>,
    scope: Option<String>,
    project_path: Option<PathBuf>,
}

fn read_installed(path: &Path) -> Result<Installed, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Installed::default()),
        Err(err) => return Err(format!("Cannot read {}: {err}", path.display())),
    };
    serde_json::from_str(&text).map_err(|err| {
        format!(
            "Cannot read the Claude Code plugin list {}: {err}",
            path.display()
        )
    })
}

/// The install of a plugin to use: this project's own, else the user-wide one, else
/// any other, as long as its files are still there.
fn pick_install(installs: Vec<Install>, project: &Path) -> Option<Install> {
    let rank = |install: &Install| {
        if install.project_path.as_deref() == Some(project) {
            0
        } else if install.scope.as_deref() == Some("user") {
            1
        } else {
            2
        }
    };
    installs
        .into_iter()
        .filter(|install| install.install_path.is_dir())
        .min_by_key(rank)
}

/// Every `<dir>/<name>/SKILL.md`, sorted by name. Folders without one are not skills.
fn scan_skills(dir: &Path, problems: &mut Vec<String>) -> Vec<Skill> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut skills: Vec<Skill> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| read_skill(&entry.path(), problems))
        .collect();
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills
}

fn read_skill(dir: &Path, problems: &mut Vec<String>) -> Option<Skill> {
    let file = dir.join("SKILL.md");
    let text = std::fs::read_to_string(&file).ok()?;
    let name = dir.file_name()?.to_string_lossy().into_owned();
    match frontmatter::parse(&text, &name) {
        Ok(header) => Some(Skill {
            name,
            declared_name: header.name,
            description: header.description,
            dir: dir.to_path_buf(),
        }),
        Err(reason) => {
            problems.push(format!(
                "Skipped the skill in {}: {reason}.",
                file.display()
            ));
            None
        }
    }
}

#[cfg(test)]
pub(super) mod tests;

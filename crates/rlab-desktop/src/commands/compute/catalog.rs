//! Which compute exists: the researcher's targets (personal file overlaid with the
//! project's), where each one is saved, which accounts share a machine, and the keys the
//! screen uses to name an item in the list.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rlab_core::runs::targets::{self, Target};
use rlab_core::types::TargetKind;
use serde::{Deserialize, Serialize};

use super::words::say;

pub const LOCAL_KEY: &str = "local";
pub const KAGGLE_KEY: &str = "kaggle";
pub const HUGGING_FACE_KEY: &str = "hugging-face";
const TARGET_PREFIX: &str = "target:";

/// One entry of the list on the left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Target(String),
    Local,
    Kaggle,
    HuggingFace,
}

impl Item {
    /// How the screen names it: `target:hpc`, `local`, `kaggle`, `hugging-face`.
    pub fn key(&self) -> String {
        match self {
            Item::Target(name) => format!("{TARGET_PREFIX}{name}"),
            Item::Local => LOCAL_KEY.to_string(),
            Item::Kaggle => KAGGLE_KEY.to_string(),
            Item::HuggingFace => HUGGING_FACE_KEY.to_string(),
        }
    }

    pub fn parse(key: &str) -> Option<Item> {
        if let Some(name) = key.strip_prefix(TARGET_PREFIX) {
            return Some(Item::Target(name.to_string()));
        }
        match key {
            LOCAL_KEY => Some(Item::Local),
            KAGGLE_KEY => Some(Item::Kaggle),
            HUGGING_FACE_KEY => Some(Item::HuggingFace),
            _ => None,
        }
    }
}

/// Where a target is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    /// `~/.config/rlab/targets.toml`, for every project on this computer.
    Everywhere,
    /// The project's `research/targets.toml`, committed with it.
    Project,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Scope::Everywhere => "All my projects",
            Scope::Project => "This project only",
        }
    }
}

/// The two files targets live in.
#[derive(Debug, Clone)]
pub struct Files {
    /// `None` when neither XDG_CONFIG_HOME nor HOME is set.
    pub personal: Option<PathBuf>,
    pub project: PathBuf,
}

impl Files {
    pub fn for_project(root: &Path) -> Files {
        Files {
            personal: targets::targets_path(),
            project: targets::project_targets_path(root),
        }
    }

    pub fn path(&self, scope: Scope) -> Result<&Path, String> {
        match scope {
            Scope::Everywhere => self.personal.as_deref().ok_or_else(|| {
                "Neither XDG_CONFIG_HOME nor HOME is set, so there is no personal targets file."
                    .to_string()
            }),
            Scope::Project => Ok(&self.project),
        }
    }
}

/// Every target the project can use, except the built-in `local` (shown as This computer).
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub targets: BTreeMap<String, Target>,
    /// Targets defined in the project's own file; the rest are personal.
    pub in_project: BTreeSet<String>,
    /// Why the files could not be read.
    pub error: Option<String>,
}

impl Catalog {
    /// The personal file overlaid with the project's: the project wins on a name clash. A
    /// file that cannot be read gives no targets and says why; the other file's still show.
    pub fn read(files: &Files) -> Catalog {
        let mut errors = Vec::new();
        let mut all = targets::load(files.personal.as_deref()).unwrap_or_else(|err| {
            errors.push(say(&err));
            BTreeMap::new()
        });
        let project = targets::read_file(&files.project).unwrap_or_else(|err| {
            errors.push(say(&err));
            targets::TargetsFile::default()
        });
        let in_project = project.targets.keys().cloned().collect();
        all.extend(project.targets);
        all.remove(targets::LOCAL);
        Catalog {
            targets: all,
            in_project,
            error: (!errors.is_empty()).then(|| errors.join("\n")),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Target> {
        self.targets.get(name)
    }

    pub fn scope_of(&self, name: &str) -> Scope {
        if self.in_project.contains(name) {
            Scope::Project
        } else {
            Scope::Everywhere
        }
    }

    /// What the list opens on: the first target, else This computer.
    pub fn first_item(&self) -> Item {
        self.targets
            .keys()
            .next()
            .map_or(Item::Local, |name| Item::Target(name.clone()))
    }

    /// Whether `item` still exists (a removed target does not).
    pub fn has(&self, item: &Item) -> bool {
        match item {
            Item::Target(name) => self.targets.contains_key(name),
            _ => true,
        }
    }

    /// Other Slurm accounts on the same machine as `name`, which the detail shows together.
    pub fn same_cluster(&self, name: &str) -> Vec<String> {
        let Some(mine) = self.get(name).and_then(machine_of) else {
            return Vec::new();
        };
        self.targets
            .iter()
            .filter(|(other, target)| {
                other.as_str() != name
                    && target.kind == TargetKind::Slurm
                    && machine_of(target).as_deref() == Some(mine.as_str())
            })
            .map(|(other, _)| other.clone())
            .collect()
    }
}

/// The machine part of an ssh login: `me@hpc.uni.edu` → `hpc.uni.edu`.
pub fn machine(host: &str) -> &str {
    host.rsplit('@').next().unwrap_or(host)
}

fn machine_of(target: &Target) -> Option<String> {
    target.host.as_deref().map(|host| machine(host).to_string())
}

/// "Hatem · hpc" for a labelled target, else its name.
pub fn title(name: &str, target: &Target) -> String {
    match &target.label {
        Some(label) => format!("{label} · {name}"),
        None => name.to_string(),
    }
}

/// "Slurm cluster · hpc.uni.edu · gpu · GlobalProtect VPN".
pub fn subtitle(target: &Target) -> String {
    let mut parts = vec![target.kind.label().to_string()];
    parts.push(
        target
            .host
            .as_deref()
            .map_or("no SSH login".to_string(), |host| machine(host).to_string()),
    );
    if let Some(partition) = &target.partition {
        parts.push(partition.clone());
    }
    if let Some(vpn) = &target.vpn {
        parts.push(format!("{} VPN", vpn.client.label()));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files_in(dir: &Path) -> Files {
        Files {
            personal: Some(dir.join("personal.toml")),
            project: dir.join("research/targets.toml"),
        }
    }

    const PERSONAL: &str = "[targets.hpc]\nlabel = \"Hatem\"\nkind = \"slurm\"\nhost = \"hatem@hpc.uni.edu\"\npartition = \"stud\"\n\n[targets.hpc-lab]\nlabel = \"Lab\"\nkind = \"slurm\"\nhost = \"lab@hpc.uni.edu\"\n\n[targets.box]\nkind = \"ssh\"\nhost = \"me@box\"\n";

    #[test]
    fn the_project_file_overlays_the_personal_one_and_local_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let files = files_in(dir.path());
        std::fs::write(files.personal.as_ref().unwrap(), PERSONAL).unwrap();
        std::fs::create_dir_all(dir.path().join("research")).unwrap();
        std::fs::write(
            &files.project,
            "[targets.box]\nkind = \"ssh\"\nhost = \"shared@box\"\n",
        )
        .unwrap();
        let catalog = Catalog::read(&files);
        assert_eq!(catalog.error, None);
        assert!(!catalog.targets.contains_key("local"));
        assert_eq!(
            catalog.get("box").unwrap().host.as_deref(),
            Some("shared@box")
        );
        assert_eq!(catalog.scope_of("box"), Scope::Project);
        assert_eq!(catalog.scope_of("hpc"), Scope::Everywhere);
    }

    #[test]
    fn accounts_on_the_same_machine_are_siblings() {
        let dir = tempfile::tempdir().unwrap();
        let files = files_in(dir.path());
        std::fs::write(files.personal.as_ref().unwrap(), PERSONAL).unwrap();
        let catalog = Catalog::read(&files);
        assert_eq!(catalog.same_cluster("hpc"), vec!["hpc-lab".to_string()]);
        assert!(catalog.same_cluster("box").is_empty());
    }

    #[test]
    fn a_broken_file_is_reported_in_plain_words() {
        let dir = tempfile::tempdir().unwrap();
        let files = files_in(dir.path());
        std::fs::write(files.personal.as_ref().unwrap(), "[targets.hpc\n").unwrap();
        let catalog = Catalog::read(&files);
        let error = catalog.error.unwrap();
        assert!(error.contains("personal.toml"), "{error}");
        assert!(catalog.targets.is_empty());
    }

    #[test]
    fn a_broken_project_file_keeps_the_personal_targets() {
        let dir = tempfile::tempdir().unwrap();
        let files = files_in(dir.path());
        std::fs::write(files.personal.as_ref().unwrap(), PERSONAL).unwrap();
        std::fs::create_dir_all(dir.path().join("research")).unwrap();
        std::fs::write(&files.project, "[targets.gpu\n").unwrap();
        let catalog = Catalog::read(&files);
        let error = catalog.error.unwrap();
        assert!(error.contains("research/targets.toml"), "{error}");
        assert_eq!(catalog.targets.len(), 3);
        assert!(catalog.in_project.is_empty());
    }

    #[test]
    fn item_keys_round_trip() {
        for item in [
            Item::Target("hpc-lab".into()),
            Item::Local,
            Item::Kaggle,
            Item::HuggingFace,
        ] {
            assert_eq!(Item::parse(&item.key()), Some(item));
        }
        assert_eq!(Item::parse("nonsense"), None);
    }

    #[test]
    fn titles_and_subtitles_name_the_account_and_its_machine() {
        let dir = tempfile::tempdir().unwrap();
        let files = files_in(dir.path());
        std::fs::write(files.personal.as_ref().unwrap(), PERSONAL).unwrap();
        let catalog = Catalog::read(&files);
        let hpc = catalog.get("hpc").unwrap();
        assert_eq!(title("hpc", hpc), "Hatem · hpc");
        assert_eq!(subtitle(hpc), "Slurm cluster · hpc.uni.edu · stud");
        assert_eq!(catalog.first_item(), Item::Target("box".into()));
    }
}

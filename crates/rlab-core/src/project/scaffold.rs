//! Creating projects and cards.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::{Card, CardMeta, Kind, Status};
use crate::project::playbook::Playbook;
use crate::project::rules;
use crate::project::trace::{self, TraceEvent, TraceKind};

const PYPROJECT: &str = include_str!("../../../../assets/template/pyproject.toml");
const CONFIG_PY: &str = include_str!("../../../../assets/template/config.py");
const TRACKING_PY: &str = include_str!("../../../../assets/template/tracking.py");
const TEST_PY: &str = include_str!("../../../../assets/template/test_template.py");
const RLAB_TOML: &str = include_str!("../../../../assets/template/rlab.toml");
const PROGRAM_MD: &str = include_str!("../../../../assets/template/program.md");
const GITIGNORE: &str = ".venv/\n__pycache__/\nartifacts/\ndata/\nmodels/\nresearch/.rlab/\n";

const RESEARCH_DIRS: [&str; 8] = [
    "cards",
    "traces",
    "checks",
    "experiments",
    "datasets",
    "models",
    "papers",
    "checkers",
];

/// A Python package name from a folder name: lower case, `_` for anything else.
pub fn package_name(root: &Path) -> String {
    let folder = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("research");
    let mut name: String = folder
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) || name.is_empty() {
        name.insert_str(0, "r_");
    }
    name
}

/// Set up a research project in `root`. Files that already exist are left alone.
/// Returns the files created.
pub fn init(root: &Path, global_rules: Option<&Path>) -> Result<Vec<PathBuf>> {
    let package = package_name(root);
    let mut created = Vec::new();
    for dir in RESEARCH_DIRS {
        let path = root.join("research").join(dir);
        std::fs::create_dir_all(&path).map_err(|source| Error::Io { path, source })?;
    }
    let files: [(String, String); 8] = [
        (
            "pyproject.toml".into(),
            PYPROJECT.replace("{package}", &package),
        ),
        (format!("src/{package}/__init__.py"), String::new()),
        (format!("src/{package}/config.py"), CONFIG_PY.to_string()),
        (
            format!("src/{package}/tracking.py"),
            TRACKING_PY.to_string(),
        ),
        (
            "tests/test_template.py".into(),
            TEST_PY.replace("{package}", &package),
        ),
        ("research/rlab.toml".into(), RLAB_TOML.to_string()),
        ("research/program.md".into(), PROGRAM_MD.to_string()),
        (".gitignore".into(), GITIGNORE.to_string()),
    ];
    for (relative, text) in files {
        let path = root.join(&relative);
        if write_new(&path, &text)? {
            created.push(path);
        }
    }
    if let Some(global) = global_rules {
        let personal =
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codex/AGENTS.md"));
        rules::ensure_global(global, personal.as_deref())?;
    }
    created.extend(rules::sync(root, global_rules)?);
    // Version control from the start; a folder already inside a repository keeps it.
    let new_repository = crate::git::init_if_needed(root)?;
    crate::git::install_commit_hook(root)?;
    // Commit the fresh setup so the project syncs from the start. Without a git
    // identity the files are left for the researcher to commit.
    if new_repository && crate::git::has_identity(root) {
        crate::git::commit_everything(root, "Set up rlab research project")?;
    }
    Ok(created)
}

/// Write a file only if it does not exist. Returns whether it was written.
fn write_new(path: &Path, text: &str) -> Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    let io_error = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error)?;
    }
    std::fs::write(path, text).map_err(io_error)?;
    Ok(true)
}

pub fn slug(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(5)
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() {
        "card".to_string()
    } else {
        words.join("-")
    }
}

/// Create a card of `kind` on the first step of its playbook.
pub fn new_card(root: &Path, kind: Kind, title: &str, parent: Option<&str>) -> Result<Card> {
    let project = Project::load(root)?;
    let playbook = Playbook::for_project(&project.research_dir(), kind.name())?;
    let first = playbook
        .steps
        .first()
        .ok_or_else(|| Error::Config(format!("playbook {} has no steps", playbook.id)))?;
    let number = next_card_number(&project);
    let id = format!("{}{number:04}-{}", kind.id_prefix(), slug(title));
    let card = Card {
        meta: CardMeta {
            id: id.clone(),
            kind,
            title: title.trim().to_string(),
            playbook: playbook.id.clone(),
            step: first.id.clone(),
            status: Status::Plan,
            gates: Default::default(),
            baseline: None,
            parent: parent.map(str::to_string),
            links: Vec::new(),
            bound_hash: None,
            questions: Vec::new(),
            budget_hours: None,
        },
        body: String::new(),
    };
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{id}.md"));
    write_new(&path, &card.render()?)?;
    trace::append(
        &project.trace_path(&id),
        &TraceEvent::now(&id, &first.id, TraceKind::StepEntered),
    )?;
    Ok(card)
}

/// One more than the highest number in any card id, so ids never repeat.
pub(crate) fn next_card_number(project: &Project) -> u32 {
    project
        .cards
        .iter()
        .filter_map(|card| card.meta.id.get(1..5)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names_are_valid_python_identifiers() {
        assert_eq!(package_name(Path::new("/x/My Project-2")), "my_project_2");
        assert_eq!(package_name(Path::new("/x/2024-study")), "r_2024_study");
    }

    #[test]
    fn slug_keeps_the_first_words() {
        assert_eq!(slug("QLoRA on a 1B model, for SQL!"), "qlora-on-a-1b-model");
        assert_eq!(slug("???"), "card");
    }

    #[test]
    fn init_creates_the_project_and_keeps_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("toy");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(".gitignore"), "mine\n").unwrap();
        let created = init(&root, None).unwrap();
        assert!(root.join("src/toy/config.py").exists());
        assert!(root.join(".claude/skills/project-rules/SKILL.md").exists());
        assert!(!created.contains(&root.join(".gitignore")));
        assert_eq!(
            std::fs::read_to_string(root.join(".gitignore")).unwrap(),
            "mine\n"
        );
    }

    #[test]
    fn new_cards_get_increasing_ids_and_start_on_the_first_step() {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path(), None).unwrap();
        let first = new_card(dir.path(), Kind::Experiment, "LR warmup", None).unwrap();
        let second = new_card(dir.path(), Kind::Finetune, "QLoRA SQL", None).unwrap();
        assert_eq!(first.meta.id, "e0001-lr-warmup");
        assert_eq!(second.meta.id, "t0002-qlora-sql");
        assert_eq!(second.meta.step, "base");
        assert!(
            Project::load(dir.path())
                .unwrap()
                .card("t0002-qlora-sql")
                .is_some()
        );
    }
}

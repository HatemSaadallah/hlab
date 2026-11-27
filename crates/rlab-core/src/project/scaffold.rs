//! Creating projects and cards.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::{Card, CardMeta, Kind, Status};
use crate::project::plan;
#[cfg(test)]
use crate::project::plan::PlanProposal;
use crate::project::plan::{PlanPhase, PlanSubstep, Workflow};
use crate::project::playbook::Playbook;
use crate::project::playbook::{Step, StepKind};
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

/// Create a temporary card whose agent can only draft a flow for review.
pub fn new_planning_card(root: &Path, prompt: &str) -> Result<Card> {
    if prompt.trim().is_empty() {
        return Err(Error::Config(
            "enter a prompt before starting a plan".to_string(),
        ));
    }
    let project = Project::load(root)?;
    ensure_previous_workflow_finished(root, &project)?;
    let kind = Kind::Feature;
    let title = prompt_title(prompt);
    let number = next_card_number(&project);
    let id = format!("{}{number:04}-{}", kind.id_prefix(), slug(&title));
    let playbook = plan::planning_playbook(&id);
    playbook.save_override(&project.research_dir())?;
    let card = Card {
        meta: CardMeta {
            id: id.clone(),
            kind,
            title,
            playbook: playbook.id.clone(),
            step: "planning".to_string(),
            status: Status::Plan,
            gates: Default::default(),
            baseline: None,
            parent: None,
            links: Vec::new(),
            bound_hash: None,
            questions: Vec::new(),
            budget_hours: None,
        },
        body: prompt.trim().to_string(),
    };
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{id}.md"));
    if !write_new(&path, &card.render()?)? {
        Playbook::reset_override(&project.research_dir(), &playbook.id)?;
        return Err(Error::Config(format!("card `{id}` already exists")));
    }
    if let Err(err) = trace::append(
        &project.trace_path(&id),
        &TraceEvent::now(&id, "planning", TraceKind::StepEntered),
    ) {
        let _ = std::fs::remove_file(&path);
        let _ = Playbook::reset_override(&project.research_dir(), &playbook.id);
        return Err(err);
    }
    Ok(card)
}

/// Turn a reviewed workflow into executable substep tasks.
pub fn approve_plan(root: &Path, draft_id: &str) -> Result<Workflow> {
    let project = Project::load(root)?;
    ensure_previous_workflow_finished(root, &project)?;
    let draft = project
        .card(draft_id)
        .ok_or_else(|| Error::UnknownCard(draft_id.to_string()))?
        .clone();
    if !plan::is_planning_card(&draft) {
        return Err(Error::Config(format!(
            "card `{draft_id}` is not awaiting plan approval"
        )));
    }
    let proposal = plan::load_draft(root, draft_id)?
        .ok_or_else(|| Error::Config("the planner has not proposed a flow yet".to_string()))?;
    let workflow_path = plan::workflow_path(root);
    let previous_workflow = match std::fs::read(&workflow_path) {
        Ok(bytes) => Some(bytes),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(source) => {
            return Err(Error::Io {
                path: workflow_path,
                source,
            });
        }
    };
    let workflow_id = format!("workflow-{draft_id}");
    let proposal_backup = proposal.clone();
    let mut next_number = next_card_number_excluding(&project, Some(draft_id));
    let mut cards = std::collections::BTreeMap::new();
    let mut created = Vec::new();
    let result = (|| {
        for phase in &proposal.phases {
            for substep in &phase.substeps {
                let id = next_task_id(&project, &mut next_number, proposal.kind, &substep.title);
                let playbook = task_playbook(&id, phase, substep);
                playbook.save_override(&project.research_dir())?;
                let card = task_card(
                    &draft,
                    &workflow_id,
                    &id,
                    if proposal.kind == Kind::Sweep {
                        Kind::Feature
                    } else {
                        proposal.kind
                    },
                    &playbook,
                    phase,
                    substep,
                )?;
                let path = project
                    .research_dir()
                    .join("cards")
                    .join(format!("{id}.md"));
                if !write_new(&path, &card.render()?)? {
                    Playbook::reset_override(&project.research_dir(), &playbook.id)?;
                    return Err(Error::Config(format!("task `{id}` already exists")));
                }
                if let Err(err) = trace::append(
                    &project.trace_path(&id),
                    &TraceEvent::now(&id, &card.meta.step, TraceKind::StepEntered),
                ) {
                    let _ = std::fs::remove_file(&path);
                    Playbook::reset_override(&project.research_dir(), &playbook.id)?;
                    return Err(err);
                }
                created.push((id.clone(), playbook.id));
                cards.insert(substep.id.clone(), id);
            }
        }

        let workflow = Workflow {
            id: workflow_id.clone(),
            prompt: draft.body.clone(),
            proposal,
            cards,
        };
        plan::save_workflow(root, &workflow)?;
        plan::remove_draft(root, draft_id)?;
        Playbook::reset_override(&project.research_dir(), &draft.meta.playbook)?;
        let draft_path = project
            .research_dir()
            .join("cards")
            .join(format!("{draft_id}.md"));
        std::fs::remove_file(&draft_path).map_err(|source| Error::Io {
            path: draft_path,
            source,
        })?;
        Ok(workflow)
    })();

    if result.is_err() {
        for (id, playbook_id) in created {
            let _ = std::fs::remove_file(
                project
                    .research_dir()
                    .join("cards")
                    .join(format!("{id}.md")),
            );
            let _ = std::fs::remove_file(project.trace_path(&id));
            let _ = Playbook::reset_override(&project.research_dir(), &playbook_id);
        }
        let _ = plan::planning_playbook(draft_id).save_override(&project.research_dir());
        let _ = plan::save_draft(root, draft_id, &proposal_backup);
        match previous_workflow {
            Some(contents) => {
                let _ = std::fs::write(&workflow_path, contents);
            }
            None => {
                let _ = std::fs::remove_file(&workflow_path);
            }
        }
    }
    result
}

fn ensure_previous_workflow_finished(root: &Path, project: &Project) -> Result<()> {
    let Some(workflow) = plan::load_workflow(root)? else {
        return Ok(());
    };
    if workflow.cards.values().all(|card_id| {
        project
            .card(card_id)
            .is_some_and(|card| card.meta.status == Status::Done)
    }) {
        Ok(())
    } else {
        Err(Error::Config(
            "finish the active workflow before creating another one".to_string(),
        ))
    }
}

fn next_task_id(project: &Project, next_number: &mut u32, kind: Kind, title: &str) -> String {
    loop {
        let id = format!("{}{:04}-{}", kind.id_prefix(), *next_number, slug(title));
        *next_number += 1;
        if !project
            .research_dir()
            .join("cards")
            .join(format!("{id}.md"))
            .exists()
            && !project.trace_path(&id).exists()
        {
            return id;
        }
    }
}

fn task_playbook(id: &str, phase: &PlanPhase, substep: &PlanSubstep) -> Playbook {
    let work = Step {
        id: "work".to_string(),
        title: substep.title.clone(),
        kind: substep.kind,
        summary: format!("{} {}", phase.summary, substep.summary)
            .trim()
            .to_string(),
        produces: substep.produces.clone(),
        tools: substep.tools.clone(),
        ask: substep.ask.clone(),
        gate: substep.gate.clone(),
        subagent: substep.subagent.clone(),
    };
    let check = Step {
        id: "check".to_string(),
        title: "Independent check".to_string(),
        kind: StepKind::Check,
        summary: "Verify that this substep is complete and its outputs meet the request."
            .to_string(),
        produces: Vec::new(),
        tools: Vec::new(),
        ask: Vec::new(),
        gate: None,
        subagent: None,
    };
    Playbook {
        id: format!("generated-{id}"),
        title: format!("{} · {}", phase.title, substep.title),
        summary: substep.summary.clone(),
        steps: vec![work, check],
    }
}

fn task_card(
    draft: &Card,
    workflow_id: &str,
    id: &str,
    kind: Kind,
    playbook: &Playbook,
    phase: &PlanPhase,
    substep: &PlanSubstep,
) -> Result<Card> {
    let dependency_context = if substep.depends_on.is_empty() {
        "This substep has no prerequisites and may run concurrently with other ready substeps."
            .to_string()
    } else {
        format!(
            "Wait until these substeps are complete: {}.",
            substep.depends_on.join(", ")
        )
    };
    let body = format!(
        "{}\n\n## Workflow\n{}\n\n## Major step\n{}: {}\n\n## Substep\n{}: {}\n\n## Dependencies\n{}\n",
        draft.body.trim(),
        draft.meta.title,
        phase.title,
        phase.summary,
        substep.title,
        substep.summary,
        dependency_context
    );
    let card = Card {
        meta: CardMeta {
            id: id.to_string(),
            kind,
            title: substep.title.clone(),
            playbook: playbook.id.clone(),
            step: "work".to_string(),
            status: Status::Plan,
            gates: Default::default(),
            baseline: None,
            parent: Some(workflow_id.to_string()),
            links: Vec::new(),
            bound_hash: None,
            questions: Vec::new(),
            budget_hours: None,
        },
        body,
    };
    Ok(card)
}

fn prompt_title(prompt: &str) -> String {
    let first_line = prompt
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("New research plan")
        .trim();
    let mut chars = first_line.chars();
    let mut title: String = chars.by_ref().take(80).collect();
    if chars.next().is_some() {
        title.push_str("...");
    }
    title
}

/// One more than the highest number in any card id, so ids never repeat.
fn next_card_number(project: &Project) -> u32 {
    next_card_number_excluding(project, None)
}

fn next_card_number_excluding(project: &Project, excluded: Option<&str>) -> u32 {
    project
        .cards
        .iter()
        .filter(|card| excluded != Some(card.meta.id.as_str()))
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

    #[test]
    fn prompt_plans_are_private_until_approval_and_keep_the_generated_flow() {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path(), None).unwrap();
        let draft = new_planning_card(dir.path(), "Compare two learning rates").unwrap();
        assert_eq!(
            crate::workflow::complete_step(dir.path(), &draft.meta.id, "planning").unwrap(),
            Err(crate::workflow::Refusal::PlanNotApproved)
        );
        let proposal = PlanProposal {
            title: "Learning-rate comparison".to_string(),
            kind: Kind::Experiment,
            summary: "A controlled comparison.".to_string(),
            phases: vec![
                PlanPhase {
                    id: "prepare".into(),
                    title: "Prepare".into(),
                    summary: String::new(),
                    substeps: vec![
                        test_substep("data", "Prepare data", vec![]),
                        test_substep("config", "Configure experiment", vec![]),
                    ],
                },
                PlanPhase {
                    id: "evaluate".into(),
                    title: "Evaluate".into(),
                    summary: "Compare the runs.".into(),
                    substeps: vec![test_substep(
                        "compare",
                        "Compare results",
                        vec!["data".into(), "config".into()],
                    )],
                },
            ],
        };
        plan::save_draft(dir.path(), &draft.meta.id, &proposal).unwrap();

        let approved = approve_plan(dir.path(), &draft.meta.id).unwrap();
        let project = Project::load(dir.path()).unwrap();

        assert_eq!(project.cards.len(), 3);
        assert_eq!(approved.proposal, proposal);
        assert_eq!(approved.prompt, "Compare two learning rates");
        assert_eq!(approved.cards.len(), 3);
        assert_eq!(
            project
                .card(&approved.cards["compare"])
                .unwrap()
                .meta
                .parent,
            Some(approved.id.clone())
        );
        assert_eq!(
            project
                .playbook(project.card(&approved.cards["compare"]).unwrap())
                .unwrap()
                .steps[0]
                .kind,
            StepKind::Work
        );
        assert_eq!(
            plan::load_workflow(dir.path()).unwrap(),
            Some(approved.clone())
        );

        for id in approved.cards.values() {
            let path = dir.path().join(format!("research/cards/{id}.md"));
            let mut card = Card::load(&path).unwrap();
            card.meta.status = Status::Done;
            std::fs::write(path, card.render().unwrap()).unwrap();
        }
        assert!(
            ensure_previous_workflow_finished(dir.path(), &Project::load(dir.path()).unwrap())
                .is_ok()
        );
        assert!(
            plan::load_draft(dir.path(), &draft.meta.id)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn another_workflow_cannot_start_while_the_current_one_is_unfinished() {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path(), None).unwrap();
        let draft = new_planning_card(dir.path(), "Feature proposal").unwrap();
        let proposal = PlanProposal {
            title: "Feature proposal".to_string(),
            kind: Kind::Feature,
            summary: String::new(),
            phases: vec![PlanPhase {
                id: "build".into(),
                title: "Build".into(),
                summary: String::new(),
                substeps: vec![test_substep("implement", "Implement", vec![])],
            }],
        };
        plan::save_draft(dir.path(), &draft.meta.id, &proposal).unwrap();

        let approved = approve_plan(dir.path(), &draft.meta.id).unwrap();
        assert_eq!(approved.cards.len(), 1);

        assert!(
            new_planning_card(dir.path(), "Another workflow").is_err(),
            "an unfinished workflow must remain the only active one"
        );
    }

    fn test_substep(id: &str, title: &str, depends_on: Vec<String>) -> PlanSubstep {
        PlanSubstep {
            id: id.into(),
            title: title.into(),
            kind: StepKind::Work,
            summary: String::new(),
            depends_on,
            produces: Vec::new(),
            tools: Vec::new(),
            ask: Vec::new(),
            gate: None,
            subagent: None,
        }
    }
}

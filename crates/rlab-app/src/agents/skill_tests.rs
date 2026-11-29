//! Each agent starts with its role's skills, from fake installed skills in a temp dir.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use rlab_core::project::Project;
use rlab_core::skills::SkillHomes;

use super::live::AgentBinaries;
use super::{AgentCommand, AgentContext, Agents, LEAD_ID};
use crate::Waker;

fn write_skill(dir: &Path, name: &str) {
    std::fs::create_dir_all(dir.join(name)).unwrap();
    let text = format!("---\nname: {name}\ndescription: Use for {name}\n---\n");
    std::fs::write(dir.join(name).join("SKILL.md"), text).unwrap();
}

/// A project with one substep card, and a Claude home with superpowers installed.
fn setup(root: &Path) -> Agents {
    for folder in [".rlab/cards", ".rlab/generated", "research", "bin"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    std::fs::write(root.join(".rlab/rlab.toml"), "[agents]\nmax_sessions = 2\n").unwrap();
    let playbook = "id = \"e1\"\ntitle = \"e1\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n";
    std::fs::write(root.join(".rlab/generated/e1.toml"), playbook).unwrap();
    let card = "---\nid: e1\nkind: experiment\ntitle: e1\nplaybook: e1\nstep: work\nstatus: implement\n---\n";
    std::fs::write(root.join(".rlab/cards/e1.md"), card).unwrap();

    let claude = root.join("home/.claude");
    let install = claude.join("plugins/cache/m/superpowers/7.0.2");
    for name in [
        "test-driven-development",
        "systematic-debugging",
        "using-superpowers",
    ] {
        write_skill(&install.join("skills"), name);
    }
    let list = serde_json::json!({ "plugins": { "superpowers@claude-plugins-official": [
        { "scope": "user", "installPath": install, "version": "7.0.2" }
    ]}});
    std::fs::write(
        claude.join("plugins/installed_plugins.json"),
        list.to_string(),
    )
    .unwrap();

    let agent = root.join("bin/agent");
    std::fs::write(&agent, "#!/bin/sh\ncat > /dev/null\n").unwrap();
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();
    Agents {
        binaries: AgentBinaries {
            claude: agent.clone(),
            codex: agent.clone(),
            agy: agent,
            skill_homes: SkillHomes {
                claude: Some(claude),
                agy: None,
            },
        },
        ..Agents::default()
    }
}

fn start(agents: &mut Agents, root: &Path, card: &str) {
    let project = Project::load(root).unwrap();
    let waker: Waker = Arc::new(|| {});
    let ctx = AgentContext {
        root,
        project: Some(&project),
        waker: &waker,
    };
    assert_eq!(agents.apply(&ctx, card, AgentCommand::Start), None);
}

fn skill_folders(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join(".agents/skills"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_substep_agent_and_the_lead_each_start_with_their_roles_skills() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut agents = setup(root);

    start(&mut agents, root, "e1");
    start(&mut agents, root, LEAD_ID);

    let substep = &agents.live["e1"].config;
    let folder = substep.skills.dir.clone().unwrap();
    assert_eq!(folder, root.join(".rlab/state/skills/substeps"));
    // Defaults: superpowers' using-superpowers stays off.
    assert_eq!(
        skill_folders(&folder),
        ["systematic-debugging", "test-driven-development"]
    );
    let args = substep.args();
    let at = args.iter().position(|arg| arg == "--plugin-dir").unwrap();
    assert_eq!(args[at + 1], folder.display().to_string());

    let lead = agents.live[LEAD_ID].config.skills.dir.clone().unwrap();
    assert_eq!(lead, root.join(".rlab/state/skills/lead"));
    assert_eq!(skill_folders(&lead), ["systematic-debugging"]);
}

#[test]
fn an_unreadable_skills_choice_stops_the_start_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut agents = setup(root);
    let config = "[agents]\nmax_sessions = 2\n\n[skills]\nsubsteps = [\"no-pack\"]\n";
    std::fs::write(root.join(".rlab/rlab.toml"), config).unwrap();
    let project = Project::load(root).unwrap();
    let waker: Waker = Arc::new(|| {});
    let ctx = AgentContext {
        root,
        project: Some(&project),
        waker: &waker,
    };
    let error = agents.apply(&ctx, "e1", AgentCommand::Start).unwrap();
    assert!(
        error.contains("Cannot give the agent its skills"),
        "{error}"
    );
}

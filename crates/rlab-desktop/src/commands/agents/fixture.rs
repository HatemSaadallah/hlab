//! A temp project whose agents are a stand-in program that accepts messages and never
//! answers, so view models are built from real sessions without a real agent.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use rlab_app::agents::live::AgentBinaries;
use rlab_app::workspace::Workspace;
use rlab_core::agent::PermissionRequest;
use rlab_core::agent::session::ASK_USER_TOOL;
use serde_json::json;

pub struct Fixture {
    _dir: tempfile::TempDir,
    pub workspace: Workspace,
}

impl Fixture {
    /// Cards as (id, status); each has a one-step playbook and the title "Title of <id>".
    pub fn new(cards: &[(&str, &str)]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in [".rlab/cards", ".rlab/generated", "research", "bin"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join(".rlab/rlab.toml"), "[agents]\nmax_sessions = 4\n").unwrap();
        for (id, status) in cards {
            write_card(root, id, status);
        }
        let agent = root.join("bin/agent");
        // The shell keeps stdout open while `cat` swallows every message.
        fs::write(&agent, "#!/bin/sh\ncat > /dev/null\n").unwrap();
        fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
        let mut workspace = Workspace::open(root, Arc::new(|| {}));
        workspace.agents.binaries = AgentBinaries {
            claude: agent.clone(),
            codex: agent.clone(),
            agy: agent,
            skill_homes: Default::default(),
        };
        Fixture {
            _dir: dir,
            workspace,
        }
    }
}

fn write_card(root: &Path, id: &str, status: &str) {
    let playbook = format!(
        "id = \"{id}\"\ntitle = \"{id}\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n"
    );
    fs::write(root.join(format!(".rlab/generated/{id}.toml")), playbook).unwrap();
    let card = format!(
        "---\nid: {id}\nkind: experiment\ntitle: Title of {id}\nplaybook: {id}\nstep: work\nstatus: {status}\n---\n"
    );
    fs::write(root.join(format!(".rlab/cards/{id}.md")), card).unwrap();
}

/// An `ask_user` request with two options, the first recommended.
pub fn ask(request_id: &str, question: &str) -> PermissionRequest {
    PermissionRequest {
        request_id: request_id.to_string(),
        tool_name: ASK_USER_TOOL.to_string(),
        display_name: "Ask".to_string(),
        input: json!({
            "question": question,
            "options": [
                { "label": "Stratified (Recommended)", "description": "Keeps classes balanced" },
                { "label": "Random" }
            ]
        }),
    }
}

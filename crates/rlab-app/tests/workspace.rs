use std::fs;
use std::sync::Arc;

use rlab_app::workspace::Workspace;

#[test]
fn reload_selects_a_remaining_card_when_the_selection_is_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let cards = folder.path().join("research/cards");
    fs::create_dir_all(&cards).unwrap();
    for id in ["first", "second"] {
        let fixture = format!(
            "---\nid: {id}\nkind: experiment\ntitle: Example\nplaybook: experiment\nstep: prereg\nstatus: implement\n---\n"
        );
        fs::write(cards.join(format!("{id}.md")), fixture).unwrap();
    }
    let mut workspace = Workspace::open(folder.path(), Arc::new(|| {}));
    workspace.select_card("second");
    assert_eq!(workspace.view.as_ref().unwrap().card_id, "second");
    fs::remove_file(cards.join("second.md")).unwrap();
    workspace.reload();
    assert_eq!(workspace.view.as_ref().unwrap().card_id, "first");
    assert_eq!(workspace.selection.card.as_deref(), Some("first"));
    assert!(!workspace.progress.contains_key("second"));
    assert!(workspace.error.is_none());
}

#[test]
fn resumable_agents_includes_interrupted_and_ready_substeps_without_duplicates() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::create_dir_all(root.join("research/cards")).unwrap();
    fs::create_dir_all(root.join("research/generated")).unwrap();
    let manifest = serde_json::json!({
        "id": "workflow-1",
        "prompt": "Test",
        "cards": { "a": "e0001-a", "b": "e0002-b", "c": "e0003-c" },
        "proposal": {
            "title": "Test",
            "kind": "experiment",
            "summary": "",
            "phases": [{
                "id": "main",
                "title": "Main",
                "summary": "",
                "substeps": [
                    { "id": "a", "title": "A", "kind": "work", "depends_on": [] },
                    { "id": "b", "title": "B", "kind": "work", "depends_on": [] },
                    { "id": "c", "title": "C", "kind": "work", "depends_on": ["a"] }
                ]
            }]
        }
    });
    fs::write(
        root.join("research/workflow.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    for (id, status) in [("e0001-a", "implement"), ("e0002-b", "done"), ("e0003-c", "implement")] {
        fs::write(
            root.join(format!("research/generated/{id}.toml")),
            format!(
                "id = \"{id}\"\ntitle = \"{id}\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n[[steps]]\nid = \"check\"\ntitle = \"Check\"\nkind = \"check\"\nsummary = \"\"\n"
            ),
        )
        .unwrap();
        fs::write(
            root.join(format!("research/cards/{id}.md")),
            format!(
                "---\nid: {id}\nkind: experiment\ntitle: {id}\nplaybook: {id}\nstep: work\nstatus: {status}\n---\n"
            ),
        )
        .unwrap();
    }
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.interrupted.pending = vec!["e0001-a".to_string(), "lead".to_string()];

    let resumable = workspace.resumable_agents();
    assert_eq!(resumable, vec!["e0001-a".to_string(), "lead".to_string()]);
    assert!(!resumable.contains(&"e0002-b".to_string()));
    assert!(!resumable.contains(&"e0003-c".to_string()));
}

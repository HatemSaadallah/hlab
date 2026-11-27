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

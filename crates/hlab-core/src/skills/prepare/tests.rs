use super::*;
use crate::skills::testing::Fake;

fn ids(list: &[&str]) -> BTreeSet<SkillId> {
    list.iter().map(|text| text.parse().unwrap()).collect()
}

#[test]
fn the_roles_folder_is_a_claude_plugin_with_copies_of_the_chosen_skills() {
    let fake = Fake::with_superpowers();
    fake.add_project("project-rules", "Rules");
    let root = fake.project();

    let skills = prepare(&root, SkillRole::Planner, &fake.homes).unwrap();

    let dir = root.join(".hlab/state/skills/planner");
    assert_eq!(skills.dir.as_deref(), Some(dir.as_path()));
    assert_eq!(
        skills.names,
        ["project-rules", "brainstorming", "writing-plans"]
    );
    let plugin: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(".claude-plugin/plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(plugin["name"], "hlab");
    assert_eq!(plugin["skills"][0], "./.agents/skills/");
    let copied = dir.join(".agents/skills/brainstorming");
    assert!(copied.join("SKILL.md").is_file());
    assert!(copied.join("references/notes.md").is_file());
    assert!(!copied.is_symlink());
    assert_eq!(skills.skills_root(), Some(dir.join(".agents/skills")));
    assert!(!dir.join(".agents/skills/using-superpowers").exists());
    assert_eq!(
        skills.claude_plugins_off,
        ["superpowers@claude-plugins-official"]
    );
    assert_eq!(skills.claude_skills_hidden, ["project-rules"]);
}

#[test]
fn a_role_with_no_skills_gets_no_folder_and_an_old_one_is_removed() {
    let fake = Fake::with_superpowers();
    let root = fake.project();
    let catalog = Catalog::discover(&fake.homes, &root);
    let chosen = ids(&["superpowers/brainstorming"]);
    prepare_from(&root, SkillRole::Checker, &catalog, &chosen).unwrap();
    assert!(role_dir(&root, SkillRole::Checker).is_dir());

    let skills = prepare(&root, SkillRole::Checker, &fake.homes).unwrap();

    assert_eq!(skills.dir, None);
    assert!(skills.names.is_empty());
    assert!(!role_dir(&root, SkillRole::Checker).exists());
    // Claude still switches the installed packs off, so the checker sees none of them.
    assert_eq!(skills.claude_plugins_off.len(), 1);
}

#[test]
fn skills_that_are_not_installed_are_reported_and_not_given() {
    let fake = Fake::new();
    let root = fake.project();
    let catalog = Catalog::discover(&fake.homes, &root);
    let chosen = ids(&["superpowers/brainstorming"]);
    let skills = prepare_from(&root, SkillRole::Lead, &catalog, &chosen).unwrap();
    assert_eq!(
        skills.missing,
        [SkillId::new("superpowers", "brainstorming")]
    );
    assert_eq!(skills.dir, None);
}

#[test]
fn an_unchanged_folder_is_kept_and_a_changed_skill_is_copied_again() {
    let fake = Fake::with_superpowers();
    let root = fake.project();
    let catalog = Catalog::discover(&fake.homes, &root);
    let chosen = ids(&["superpowers/brainstorming"]);
    prepare_from(&root, SkillRole::Lead, &catalog, &chosen).unwrap();
    let copied = role_dir(&root, SkillRole::Lead).join(".agents/skills/brainstorming/SKILL.md");
    let marker = role_dir(&root, SkillRole::Lead).join("marker");
    std::fs::write(&marker, "kept").unwrap();

    prepare_from(&root, SkillRole::Lead, &catalog, &chosen).unwrap();
    assert!(marker.exists(), "an unchanged folder is not rebuilt");

    let (_, skill) = catalog
        .find(&SkillId::new("superpowers", "brainstorming"))
        .unwrap();
    std::fs::write(
        skill.dir.join("SKILL.md"),
        "---\nname: brainstorming\n---\nnew text, longer",
    )
    .unwrap();
    prepare_from(&root, SkillRole::Lead, &catalog, &chosen).unwrap();
    assert!(!marker.exists());
    assert!(
        std::fs::read_to_string(copied)
            .unwrap()
            .contains("new text")
    );
}

#[test]
fn an_unreadable_skills_table_stops_the_preparation() {
    let fake = Fake::with_superpowers();
    let root = fake.project();
    std::fs::write(
        root.join(".hlab/hlab.toml"),
        "[skills]\nlead = [\"nope\"]\n",
    )
    .unwrap();
    assert!(prepare(&root, SkillRole::Lead, &fake.homes).is_err());
}

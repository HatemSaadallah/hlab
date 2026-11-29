use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::view::RoleId;
use super::*;
use crate::commands::settings::testing::Fixture;

const SUPERPOWERS: [&str; 6] = [
    "brainstorming",
    "systematic-debugging",
    "test-driven-development",
    "using-superpowers",
    "verification-before-completion",
    "writing-plans",
];

fn write_skill(dir: &Path, name: &str) {
    std::fs::create_dir_all(dir.join(name)).unwrap();
    let text = format!("---\nname: {name}\ndescription: \"Use for {name}\"\n---\n");
    std::fs::write(dir.join(name).join("SKILL.md"), text).unwrap();
}

/// Superpowers installed in the fixture's fake Claude home.
fn install_superpowers_in(fixture: &Fixture, version: &str) {
    let claude = fixture.places.skill_homes.claude.clone().unwrap();
    let install = claude.join(format!("plugins/cache/m/superpowers/{version}"));
    for name in SUPERPOWERS {
        write_skill(&install.join("skills"), name);
    }
    let list = serde_json::json!({ "plugins": { "superpowers@claude-plugins-official": [
        { "scope": "user", "installPath": install, "version": version }
    ]}});
    std::fs::write(
        claude.join("plugins/installed_plugins.json"),
        list.to_string(),
    )
    .unwrap();
}

fn view(fixture: &Fixture) -> SkillsView {
    skills_view(fixture.root(), &fixture.places.skill_homes)
}

#[test]
fn installed_packs_are_listed_with_the_defaults_and_why_some_stay_off() {
    let fixture = Fixture::new("");
    install_superpowers_in(&fixture, "7.0.2");
    write_skill(&fixture.root().join(".claude/skills"), "project-rules");

    let view = view(&fixture);

    assert!(view.using_defaults);
    assert!(view.superpowers_installed);
    assert_eq!(view.locked, None);
    let titles: Vec<&str> = view.packs.iter().map(|pack| pack.title.as_str()).collect();
    assert_eq!(titles, ["Superpowers", "This project"]);
    let superpowers = &view.packs[0];
    assert_eq!(superpowers.version.as_deref(), Some("7.0.2"));
    let bootstrap = superpowers
        .skills
        .iter()
        .find(|row| row.name == "using-superpowers")
        .unwrap();
    assert!(
        bootstrap
            .why_off
            .as_deref()
            .unwrap()
            .contains("Assay's own flow")
    );
    assert_eq!(
        view.form.planner,
        [
            "project/project-rules",
            "superpowers/brainstorming",
            "superpowers/writing-plans"
        ]
    );
    assert!(view.form.checker.is_empty());
    let roles: Vec<RoleId> = view.roles.iter().map(|role| role.id).collect();
    assert_eq!(
        roles,
        [
            RoleId::Lead,
            RoleId::Planner,
            RoleId::Substeps,
            RoleId::Checker
        ]
    );
}

#[test]
fn without_superpowers_the_tab_offers_it_as_not_installed() {
    let fixture = Fixture::new("");
    let view = view(&fixture);
    assert!(!view.superpowers_installed);
    assert_eq!(view.packs[0].id, "superpowers");
    assert!(!view.packs[0].installed);
    assert!(view.form.substeps.is_empty());
}

#[test]
fn saving_records_the_choice_and_the_pack_version() {
    let fixture = Fixture::new("[agents]\nmodel = \"opus\"\n");
    install_superpowers_in(&fixture, "7.0.2");
    let form = SkillsForm {
        lead: vec!["superpowers/brainstorming".into()],
        ..SkillsForm::default()
    };

    let message = save_skills(fixture.root(), &fixture.places.skill_homes, &form).unwrap();

    assert_eq!(message, "Saved. New agent sessions get these skills.");
    assert!(fixture.config().contains("model = \"opus\""));
    assert!(fixture.config().contains("superpowers = \"7.0.2\""));
    let view = view(&fixture);
    assert!(!view.using_defaults);
    assert_eq!(view.form, form);
}

#[test]
fn a_chosen_skill_that_is_gone_stays_listed_as_not_installed() {
    let fixture = Fixture::new(
        "[skills]\nlead = [\"superpowers/brainstorming\"]\n\n[skills.packs]\nsuperpowers = \"6.0.0\"\n",
    );
    let view = view(&fixture);
    let superpowers = &view.packs[0];
    assert!(!superpowers.installed);
    assert_eq!(superpowers.saved_version.as_deref(), Some("6.0.0"));
    assert_eq!(superpowers.skills[0].id, "superpowers/brainstorming");
    assert!(!superpowers.skills[0].installed);
    assert_eq!(view.form.lead, ["superpowers/brainstorming"]);
}

#[test]
fn a_newer_installed_pack_shows_the_version_the_choice_was_saved_with() {
    let fixture = Fixture::new("[skills]\nlead = []\n\n[skills.packs]\nsuperpowers = \"7.0.2\"\n");
    install_superpowers_in(&fixture, "7.1.0");
    let view = view(&fixture);
    assert_eq!(view.packs[0].version.as_deref(), Some("7.1.0"));
    assert_eq!(view.packs[0].saved_version.as_deref(), Some("7.0.2"));
}

#[test]
fn an_unreadable_choice_locks_the_tab_and_is_not_saved_over() {
    let original = "[skills]\nlead = [\"no-pack-here\"]\n";
    let fixture = Fixture::new(original);
    let view = view(&fixture);
    assert!(
        view.locked
            .unwrap()
            .starts_with("Cannot read the skills settings")
    );
    let error = save_skills(
        fixture.root(),
        &fixture.places.skill_homes,
        &SkillsForm::default(),
    )
    .unwrap_err();
    assert!(error.starts_with("Not saved"), "{error}");
    assert_eq!(fixture.config(), original);
}

#[test]
fn a_bad_id_in_the_form_is_refused() {
    let fixture = Fixture::new("");
    let form = SkillsForm {
        checker: vec!["brainstorming".into()],
        ..SkillsForm::default()
    };
    let error = save_skills(fixture.root(), &fixture.places.skill_homes, &form).unwrap_err();
    assert!(error.contains("brainstorming"));
    assert_eq!(fixture.config(), "");
}

#[test]
fn agy_and_the_codex_checker_say_what_they_cannot_honour() {
    let fixture = Fixture::new("");
    let agy = fixture
        .places
        .skill_homes
        .agy
        .clone()
        .unwrap()
        .join("skills");
    write_skill(&agy, "brainstorming");
    let view = view(&fixture);
    let agy_note = view
        .backends
        .iter()
        .find(|note| note.backend == "AGY")
        .unwrap();
    assert!(agy_note.limited);
    assert!(agy_note.text.contains(
        "loads the skill installed for all of Antigravity on this computer (brainstorming)"
    ));
    // The default checker is Codex, which runs without skills.
    let codex = view
        .backends
        .iter()
        .find(|note| note.backend == "Codex checker")
        .unwrap();
    assert!(codex.limited);
    let claude = view
        .backends
        .iter()
        .find(|note| note.backend == "Claude Code")
        .unwrap();
    assert!(!claude.limited);

    for name in [
        "writing-plans",
        "systematic-debugging",
        "test-driven-development",
        "using-superpowers",
    ] {
        write_skill(&agy, name);
    }
    let view = super::skills_view(fixture.root(), &fixture.places.skill_homes);
    let agy_note = view
        .backends
        .iter()
        .find(|note| note.backend == "AGY")
        .unwrap();
    assert!(agy_note.text.contains(
        "the 5 skills installed for all of Antigravity on this computer (brainstorming, systematic-debugging, test-driven-development and 2 more)"
    ));
}

fn fake_claude(dir: &Path, script: &str) -> std::path::PathBuf {
    let source = dir.join("claude.txt");
    std::fs::write(&source, format!("#!/bin/sh\n{script}\n")).unwrap();
    // `cp` writes the program in its own process: a write handle held by this process
    // could leak into another test thread's fork and make running it fail with "Text
    // file busy".
    let path = dir.join("claude");
    let copied = std::process::Command::new("cp")
        .arg(&source)
        .arg(&path)
        .status()
        .unwrap();
    assert!(copied.success());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn installing_superpowers_runs_the_claude_plugin_install_command() {
    let dir = tempfile::tempdir().unwrap();
    let args = dir.path().join("args");
    let claude = fake_claude(dir.path(), &format!("echo \"$@\" > {}", args.display()));
    let message = install_superpowers(&claude).unwrap();
    assert!(message.starts_with("Installed superpowers"));
    let sent = std::fs::read_to_string(args).unwrap();
    assert_eq!(
        sent.trim(),
        "plugin install superpowers@claude-plugins-official"
    );
}

#[test]
fn a_failed_install_says_what_claude_said() {
    let dir = tempfile::tempdir().unwrap();
    let claude = fake_claude(dir.path(), "echo 'marketplace not found' >&2\nexit 1");
    let error = install_superpowers(&claude).unwrap_err();
    assert_eq!(
        error,
        "Claude Code could not install superpowers: marketplace not found"
    );
}

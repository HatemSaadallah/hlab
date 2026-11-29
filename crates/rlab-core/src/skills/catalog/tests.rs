use super::*;
use crate::skills::testing::{Fake, write_skill};

#[test]
fn installed_plugins_personal_and_project_skills_are_found_in_order() {
    let fake = Fake::with_superpowers();
    fake.install_plugin("agy-delegate@agy-delegate", "1.6.3", &["agy-search"]);
    fake.add_personal("dataviz", "Charts that read well");
    fake.add_project("project-rules", "Coding rules for this project");

    let catalog = Catalog::discover(&fake.homes, &fake.project());

    let ids: Vec<&str> = catalog.packs.iter().map(|pack| pack.id.as_str()).collect();
    assert_eq!(ids, ["superpowers", "agy-delegate", "personal", "project"]);
    let superpowers = catalog.pack("superpowers").unwrap();
    assert_eq!(superpowers.version.as_deref(), Some("7.0.2"));
    assert_eq!(superpowers.skills.len(), 15);
    assert_eq!(
        superpowers.source,
        PackSource::Plugin {
            key: "superpowers@claude-plugins-official".into()
        }
    );
    let (_, rules) = catalog
        .find(&SkillId::new("project", "project-rules"))
        .unwrap();
    assert_eq!(rules.description, "Coding rules for this project");
    assert!(catalog.problems.is_empty());
}

#[test]
fn skills_antigravity_loads_everywhere_are_listed_by_name() {
    let fake = Fake::new();
    let agy = fake.homes.agy.clone().unwrap().join("skills");
    write_skill(&agy, "brainstorming", "Ideas");
    std::fs::create_dir_all(agy.join("not-a-skill")).unwrap();
    assert_eq!(agy_user_skills(&fake.homes), ["brainstorming"]);
    assert!(agy_user_skills(&SkillHomes::default()).is_empty());
}

#[test]
fn folders_without_a_skill_file_are_not_skills() {
    let fake = Fake::new();
    std::fs::create_dir_all(fake.claude().join("skills/synced/some-bucket")).unwrap();
    fake.add_personal("dataviz", "Charts");
    let catalog = Catalog::discover(&fake.homes, &fake.project());
    let personal = catalog.pack("personal").unwrap();
    assert_eq!(personal.skills.len(), 1);
    assert_eq!(personal.skills[0].name, "dataviz");
}

#[test]
fn a_plugin_whose_files_are_gone_is_not_installed() {
    let fake = Fake::with_superpowers();
    let path = fake.claude().join("plugins/cache/market/superpowers");
    std::fs::remove_dir_all(path).unwrap();
    let catalog = Catalog::discover(&fake.homes, &fake.project());
    assert!(catalog.pack("superpowers").is_none());
}

#[test]
fn a_broken_skill_or_plugin_list_is_a_problem_not_a_failure() {
    let fake = Fake::new();
    let skills = fake.project().join(".claude/skills");
    write_skill(&skills, "good", "Fine");
    std::fs::create_dir_all(skills.join("broken")).unwrap();
    std::fs::write(skills.join("broken/SKILL.md"), "no front matter").unwrap();
    std::fs::create_dir_all(fake.claude().join("plugins")).unwrap();
    std::fs::write(fake.claude().join("plugins/installed_plugins.json"), "{").unwrap();

    let catalog = Catalog::discover(&fake.homes, &fake.project());

    assert_eq!(catalog.pack("project").unwrap().skills.len(), 1);
    assert_eq!(catalog.problems.len(), 2);
    assert!(catalog.problems.iter().any(|p| p.contains("plugin list")));
    assert!(catalog.problems.iter().any(|p| p.contains("broken")));
}

#[test]
fn this_projects_own_install_of_a_plugin_is_preferred() {
    let fake = Fake::new();
    let user_path = fake.install_plugin("superpowers@m", "7.0.2", &["brainstorming"]);
    let own_path = fake.claude().join("plugins/cache/market/superpowers/7.1.0");
    write_skill(&own_path.join("skills"), "brainstorming", "newer");
    let list = fake.claude().join("plugins/installed_plugins.json");
    let installed = serde_json::json!({ "plugins": { "superpowers@m": [
        { "scope": "user", "installPath": user_path, "version": "7.0.2" },
        { "scope": "project", "installPath": own_path, "version": "7.1.0", "projectPath": fake.project() },
    ]}});
    std::fs::write(&list, installed.to_string()).unwrap();

    let catalog = Catalog::discover(&fake.homes, &fake.project());
    assert_eq!(
        catalog.pack("superpowers").unwrap().version.as_deref(),
        Some("7.1.0")
    );
}

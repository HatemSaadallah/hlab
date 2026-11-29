use super::*;
use crate::skills::testing::Fake;

fn ids(list: &[&str]) -> BTreeSet<SkillId> {
    list.iter().map(|text| text.parse().unwrap()).collect()
}

fn config(fake: &Fake) -> String {
    std::fs::read_to_string(fake.project().join(".rlab/rlab.toml")).unwrap()
}

#[test]
fn a_project_without_a_skills_table_uses_the_defaults() {
    let fake = Fake::with_superpowers();
    let catalog = Catalog::discover(&fake.homes, &fake.project());
    assert_eq!(load_saved(&fake.project()).unwrap(), None);
    assert_eq!(
        load(&fake.project(), &catalog).unwrap(),
        default_selection(&catalog)
    );
}

#[test]
fn a_saved_choice_round_trips_with_pack_versions_and_keeps_other_settings() {
    let fake = Fake::with_superpowers();
    let path = fake.project().join(".rlab/rlab.toml");
    std::fs::write(&path, "# notes\n[agents]\nmodel = \"opus\" # keep\n").unwrap();
    let catalog = Catalog::discover(&fake.homes, &fake.project());
    let mut selection = Selection::default();
    selection.set(SkillRole::Lead, ids(&["superpowers/brainstorming"]));
    selection.set(SkillRole::Checker, BTreeSet::new());

    save(&fake.project(), &selection, &catalog).unwrap();

    let text = config(&fake);
    assert!(text.contains("# notes"));
    assert!(text.contains("model = \"opus\" # keep"));
    assert!(text.contains("lead = [\n    \"superpowers/brainstorming\",\n]"));
    assert!(text.contains("checker = []"));
    assert!(text.contains("[skills.packs]\nsuperpowers = \"7.0.2\""));
    let saved = load_saved(&fake.project()).unwrap().unwrap();
    assert_eq!(saved.packs["superpowers"], "7.0.2");
    let loaded = load(&fake.project(), &catalog).unwrap();
    assert_eq!(
        loaded.role(SkillRole::Lead),
        &ids(&["superpowers/brainstorming"])
    );
    assert!(loaded.role(SkillRole::Planner).is_empty());
    assert!(loaded.role(SkillRole::Checker).is_empty());
}

#[test]
fn a_role_the_table_leaves_out_gets_its_default() {
    let fake = Fake::with_superpowers();
    let path = fake.project().join(".rlab/rlab.toml");
    std::fs::write(&path, "[skills]\nlead = []\n").unwrap();
    let catalog = Catalog::discover(&fake.homes, &fake.project());
    let loaded = load(&fake.project(), &catalog).unwrap();
    assert!(loaded.role(SkillRole::Lead).is_empty());
    assert_eq!(
        loaded.role(SkillRole::Planner),
        &ids(&["superpowers/brainstorming", "superpowers/writing-plans"])
    );
}

#[test]
fn a_bad_id_or_unknown_key_is_an_error_not_a_guess() {
    let fake = Fake::new();
    let path = fake.project().join(".rlab/rlab.toml");
    std::fs::write(&path, "[skills]\nlead = [\"brainstorming\"]\n").unwrap();
    let error = load_saved(&fake.project()).unwrap_err().to_string();
    assert!(error.contains("[skills] lead"), "{error}");
    std::fs::write(&path, "[skills]\nlaed = []\n").unwrap();
    assert!(load_saved(&fake.project()).is_err());
}

#[test]
fn saving_over_an_unreadable_config_is_refused_and_leaves_it_alone() {
    let fake = Fake::new();
    let path = fake.project().join(".rlab/rlab.toml");
    std::fs::write(&path, "[agents\n").unwrap();
    let catalog = Catalog::discover(&fake.homes, &fake.project());
    assert!(save(&fake.project(), &Selection::default(), &catalog).is_err());
    assert_eq!(config(&fake), "[agents\n");
}

use super::super::testing::{drafted_plan, project};
use super::*;

#[test]
fn a_planner_without_a_draft_is_still_planning() {
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = project(dir.path());
    let planner = plan::start_planning(dir.path(), "Reproduce LPL").unwrap();
    workspace.reload();
    let review = review_of(&workspace, &planner.meta.id).unwrap();
    assert!(review.plan.is_none());
    assert!(!review.planner_running);
}

#[test]
fn the_review_reads_each_substep_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = project(dir.path());
    let planner = drafted_plan(&mut workspace);
    let plan = review_of(&workspace, &planner).unwrap().plan.unwrap();
    assert_eq!(plan.title, "Reproduce LPL");
    assert_eq!(plan.substep_count, 2);
    assert_eq!(plan.ready_count, 1);
    assert_eq!(plan.major_steps[0].label, "Setup (whole step)");
    let data = &plan.major_steps[0].substeps[0];
    assert_eq!(
        data.starts,
        "Starts right away, alongside other ready substeps"
    );
    let train = &plan.major_steps[1].substeps[0];
    assert_eq!(train.kind, "Run");
    assert_eq!(train.starts, "After Prepare CIFAR-10");
    assert_eq!(train.gate.as_deref(), Some("Gate G2: Run produced"));
    assert_eq!(train.estimate.as_deref(), Some("about 1 h 35 min"));
    assert_eq!(train.produces, ["results/baseline.json"]);
}

#[test]
fn the_graph_places_a_dependent_substep_to_the_right() {
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = project(dir.path());
    let planner = drafted_plan(&mut workspace);
    let graph = review_of(&workspace, &planner).unwrap().plan.unwrap().graph;
    assert_eq!(graph.columns, 2);
    let column = |id: &str| {
        graph
            .nodes
            .iter()
            .find(|n| n.substep_id == id)
            .unwrap()
            .column
    };
    assert!(column("train") > column("data"));
    assert_eq!(graph.edges.len(), 1);
    let edge = &graph.edges[0];
    assert_eq!(graph.nodes[edge.from as usize].substep_id, "data");
    assert_eq!(graph.nodes[edge.to as usize].substep_id, "train");
}

#[test]
fn a_question_the_planner_repeats_is_listed_once() {
    let mut step = super::super::testing::substep("probe", "Probe the layers", &[]);
    step.ask = ["Which layers?", "Which layers? ", "How many seeds?"]
        .map(str::to_string)
        .to_vec();
    let proposal = super::super::testing::proposal();
    let planned = planned_substep(&proposal, &step);
    assert_eq!(planned.asks, ["Which layers?", "How many seeds?"]);
}

#[test]
fn durations_read_in_hours_and_minutes() {
    assert_eq!(duration(45), "45 min");
    assert_eq!(duration(120), "2 h");
    assert_eq!(duration(95), "1 h 35 min");
}

#[test]
fn a_running_planner_gets_the_note_and_a_stopped_one_starts_with_it() {
    let running = message_command(true, "note".to_string());
    assert!(matches!(running, AgentCommand::Send(text) if text == "note"));
    let stopped = message_command(false, "note".to_string());
    assert!(matches!(stopped, AgentCommand::StartWith(text) if text == "note"));
}

#[test]
fn an_empty_note_is_refused_before_anything_is_sent() {
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = project(dir.path());
    let planner = drafted_plan(&mut workspace);
    let steps = [SelectedStep {
        level: StepLevel::Substep,
        id: "data".to_string(),
    }];
    let refused = send_note(&mut workspace, &planner, &steps, "   ");
    assert_eq!(refused, Err("Write a note before sending it.".to_string()));
    let refused = send_note(&mut workspace, &planner, &[], "Use the HPC");
    assert_eq!(
        refused,
        Err("Select the steps the note is about.".to_string())
    );
}

#[test]
fn a_note_on_a_discarded_plan_says_the_plan_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = project(dir.path());
    let planner = drafted_plan(&mut workspace);
    plan::discard_planner(dir.path(), &planner).unwrap();
    let steps = [SelectedStep {
        level: StepLevel::Major,
        id: "setup".to_string(),
    }];
    let refused = send_note(&mut workspace, &planner, &steps, "Use the HPC");
    assert_eq!(
        refused,
        Err("This plan is no longer waiting for review.".to_string())
    );
}

#[test]
fn discarding_a_plan_frees_the_project_for_another() {
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = project(dir.path());
    let planner = drafted_plan(&mut workspace);
    workspace.discard_plan(&planner);
    assert_eq!(workspace.error, None);
    assert!(review_of(&workspace, &planner).unwrap().plan.is_none());
    assert_eq!(super::super::plan_blocked(&workspace), None);
}

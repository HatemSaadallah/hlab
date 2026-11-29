use std::collections::BTreeMap;

use super::*;

fn row(step: f64, values: &[(&str, f64)]) -> Row {
    Row {
        step,
        values: values
            .iter()
            .map(|(name, value)| (name.to_string(), *value))
            .collect::<BTreeMap<_, _>>(),
    }
}

/// Shaped like a real smoke run: per-layer finals once, per-layer losses per epoch.
fn run_rows() -> Vec<Row> {
    vec![
        row(
            0.0,
            &[("epoch", 0.0), ("seed", 0.0), ("monitor_seconds", 45.47)],
        ),
        row(
            40.0,
            &[
                ("epoch", 1.0),
                ("lr", 0.0),
                ("epoch_seconds", 11.2668),
                ("train/loss_l1", 3.5597),
                ("train/loss_l2", 5.4770),
            ],
        ),
        row(
            80.0,
            &[
                ("epoch", 2.0),
                ("lr", 0.000111),
                ("epoch_seconds", 11.0),
                ("train/loss_l1", 3.31),
                ("train/loss_l2", 5.2),
            ],
        ),
        row(
            120.0,
            &[
                ("final/dead_frac_l1", 0.0),
                ("final/dead_frac_l2", 0.033203125),
                ("final/probe_acc_l1", 0.23100000619888306),
                ("final/probe_acc_l2", 0.225),
                ("final/sweep_note_l1", 3.0),
            ],
        ),
    ]
}

#[test]
fn numbers_get_three_to_four_significant_digits() {
    assert_eq!(format_number(0.2510000169277191), "0.251");
    assert_eq!(format_number(2.331564242864444), "2.332");
    assert_eq!(format_number(11.266828539985), "11.27");
    assert_eq!(format_number(2187.88623046875), "2188");
    assert_eq!(format_number(0.009765625), "0.009766");
    assert_eq!(format_number(625.0), "625");
    assert_eq!(format_number(0.0), "0");
    assert_eq!(format_number(3.768610837869346e-5), "3.77e-5");
    assert_eq!(format_number(f64::NAN), "—");
}

#[test]
fn layer_suffixes_are_recognised_and_other_names_are_not() {
    assert_eq!(
        split_layer("final/dead_frac_l8"),
        Some(("final/dead_frac", "l8"))
    );
    assert_eq!(split_layer("gpu_peak_mib"), None);
    assert_eq!(split_layer("epoch_seconds"), None);
    assert_eq!(split_layer("top_5"), None);
}

#[test]
fn per_layer_metrics_become_one_row_with_a_column_per_layer() {
    let groups = groups(&run_rows());
    let finals = groups.iter().find(|group| group.id == "final").unwrap();
    assert_eq!(finals.title, "Final values");
    let table = &finals.layered[0];
    assert_eq!(table.columns, vec!["l1", "l2"]);
    let names: Vec<&str> = table.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, vec!["dead_frac", "probe_acc"]);
    let dead = table.rows[0].cells[1].as_ref().unwrap();
    assert_eq!(dead.text, "0.0332");
    assert_eq!(dead.hint, None);
}

#[test]
fn a_single_layer_name_stays_a_plain_metric() {
    let groups = groups(&run_rows());
    let finals = groups.iter().find(|group| group.id == "final").unwrap();
    assert_eq!(finals.scalars[0].name, "sweep_note_l1");
}

#[test]
fn single_samples_hide_min_max_and_progress_keys_are_left_out() {
    let groups = groups(&run_rows());
    let overall = groups.last().unwrap();
    assert_eq!(overall.title, "Overall");
    let names: Vec<&str> = overall
        .scalars
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, vec!["epoch_seconds", "lr", "monitor_seconds"]);
    let monitor = &overall.scalars[2];
    assert_eq!((monitor.min.as_deref(), monitor.samples), (None, 1));
    let seconds = &overall.scalars[0];
    assert_eq!(seconds.min.as_deref(), Some("11"));
    assert_eq!(seconds.max.as_deref(), Some("11.27"));
}

#[test]
fn groups_come_final_first_and_overall_last() {
    let ids: Vec<String> = groups(&run_rows()).into_iter().map(|g| g.id).collect();
    assert_eq!(ids, vec!["final", "train", ""]);
}

#[test]
fn series_logged_more_than_once_are_charted_by_step() {
    let charts = charts(&run_rows());
    let titles: Vec<&str> = charts.iter().map(|chart| chart.title.as_str()).collect();
    assert_eq!(titles, vec!["loss", "epoch_seconds", "lr"]);
    let loss = &charts[0];
    assert_eq!(loss.x, vec![40.0, 80.0]);
    assert_eq!(loss.x_label, "step");
    assert_eq!(loss.lines[1].label, "l2");
    assert_eq!(loss.lines[1].values, vec![Some(5.4770), Some(5.2)]);
}

#[test]
fn steps_that_restart_are_charted_by_sample() {
    let rows = vec![
        row(0.0, &[("loss", 2.0)]),
        row(40.0, &[("loss", 1.0)]),
        row(0.0, &[("loss", 2.5)]),
    ];
    let chart = &charts(&rows)[0];
    assert_eq!(chart.x_label, "sample");
    assert_eq!(chart.x, vec![1.0, 2.0, 3.0]);
}

#[test]
fn the_last_epoch_is_read_from_the_rows() {
    assert_eq!(last_epoch(&run_rows()), Some(2.0));
}

#[test]
fn chartable_agrees_with_the_charts() {
    assert!(chartable(&run_rows()));
    let once = vec![
        row(0.0, &[("loss", 2.0), ("epoch", 1.0)]),
        row(1.0, &[("epoch", 2.0)]),
    ];
    assert!(!chartable(&once));
    assert!(charts(&once).is_empty());
}

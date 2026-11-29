//! When the remaining substeps finish if they run in dependency order with a limited
//! number of agents at once: a list-scheduling simulation over minutes from now.

use std::collections::{HashMap, HashSet};

pub struct Item {
    pub id: String,
    pub depends_on: Vec<String>,
    /// Minutes of work left; `None` when nothing is known about it (it then takes no
    /// time in the simulation and the ETA says how many such substeps there are).
    pub minutes_left: Option<f64>,
    pub done: bool,
    /// Already has an agent: it holds a slot from now, whatever the limit.
    pub started: bool,
}

/// Minutes from now until every item is finished.
pub fn finish_minutes(items: &[Item], slots: usize) -> f64 {
    finish_times(items, slots)
        .values()
        .copied()
        .fold(0.0, f64::max)
}

/// Minutes from now until each unfinished item is finished (done items are left out).
/// Items whose prerequisites never finish (outside the workflow) are left out too.
pub fn finish_times(items: &[Item], slots: usize) -> HashMap<String, f64> {
    let slots = slots.max(1);
    let mut finished: HashMap<&str, f64> = items
        .iter()
        .filter(|item| item.done)
        .map(|item| (item.id.as_str(), 0.0))
        .collect();
    let mut active: Vec<(f64, &str)> = items
        .iter()
        .filter(|item| item.started && !item.done)
        .map(|item| (item.minutes_left.unwrap_or(0.0), item.id.as_str()))
        .collect();
    let mut pending: Vec<&Item> = items
        .iter()
        .filter(|item| !item.done && !item.started)
        .collect();
    let mut now = 0.0_f64;
    loop {
        start_ready(&mut pending, &mut active, &finished, now, slots);
        let Some(next) = earliest(&active) else {
            break;
        };
        let (end, id) = active.swap_remove(next);
        now = now.max(end);
        finished.insert(id, end);
    }
    let done: HashSet<&str> = items
        .iter()
        .filter(|item| item.done)
        .map(|item| item.id.as_str())
        .collect();
    finished
        .into_iter()
        .filter(|(id, _)| !done.contains(id))
        .map(|(id, end)| (id.to_string(), end))
        .collect()
}

/// Start waiting items whose prerequisites have finished, longest first, while slots last.
fn start_ready<'a>(
    pending: &mut Vec<&'a Item>,
    active: &mut Vec<(f64, &'a str)>,
    finished: &HashMap<&str, f64>,
    now: f64,
    slots: usize,
) {
    let finished_ids: HashSet<&str> = finished.keys().copied().collect();
    pending.sort_by(|a, b| {
        let (a, b) = (a.minutes_left.unwrap_or(0.0), b.minutes_left.unwrap_or(0.0));
        b.total_cmp(&a)
    });
    let mut index = 0;
    while index < pending.len() && active.len() < slots {
        let item = pending[index];
        let ready = item
            .depends_on
            .iter()
            .all(|dependency| finished_ids.contains(dependency.as_str()));
        if ready {
            active.push((now + item.minutes_left.unwrap_or(0.0), item.id.as_str()));
            pending.remove(index);
        } else {
            index += 1;
        }
    }
}

fn earliest(active: &[(f64, &str)]) -> Option<usize> {
    active
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))
        .map(|(index, _)| index)
}

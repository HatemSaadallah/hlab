//! Which reads to start: what showing an item needs and was never read, and what Refresh
//! reads again.

use std::path::Path;

use super::catalog::{Catalog, Item};
use super::store::{ReadJob, Reads};

/// What to start reading when `selected` is shown: its own read and those of the accounts
/// on the same cluster when they were never read, every VPN not checked yet, and this
/// computer (cheap, and the list shows its free disk).
pub fn missing(reads: &Reads, catalog: &Catalog, selected: &Item, root: &Path) -> Vec<ReadJob> {
    let mut jobs = Vec::new();
    if let Item::Target(name) = selected {
        let names = std::iter::once(name.clone()).chain(catalog.same_cluster(name));
        for name in names {
            let Some(target) = catalog.get(&name) else {
                continue;
            };
            if reads.target(&name, target).is_none() {
                jobs.push(ReadJob::Target {
                    name,
                    target: Box::new(target.clone()),
                });
            }
        }
    }
    for (name, target) in &catalog.targets {
        let queued = jobs
            .iter()
            .any(|job| matches!(job, ReadJob::Target { name: other, .. } if other == name));
        if let Some(vpn) = &target.vpn
            && !queued
            && reads.vpn(name, vpn).is_none()
        {
            jobs.push(ReadJob::Vpn {
                name: name.clone(),
                target: Box::new(target.clone()),
                vpn: vpn.clone(),
            });
        }
    }
    let hub_missing = match selected {
        Item::Kaggle => reads.kaggle.is_none().then_some(ReadJob::Kaggle),
        Item::HuggingFace => reads.hugging_face.is_none().then_some(ReadJob::HuggingFace),
        Item::Local | Item::Target(_) => None,
    };
    jobs.extend(hub_missing);
    if reads.local.is_none() {
        jobs.push(ReadJob::Local {
            root: root.to_path_buf(),
        });
    }
    jobs
}

/// What to start reading for the item the tab shows now, which may not be the one last
/// picked: a removed target leaves the first item shown, an edited one is stale, and another
/// project starts from nothing. Nothing before the tab has opened.
pub fn due(reads: &Reads, catalog: &Catalog, root: &Path) -> Vec<ReadJob> {
    if !reads.opened {
        return Vec::new();
    }
    let shown = super::view::selected(catalog, reads);
    missing(reads, catalog, &shown, root)
}

/// What Refresh reads again for `item`.
pub fn refresh(catalog: &Catalog, item: &Item, root: &Path) -> Vec<ReadJob> {
    match item {
        Item::Target(name) => catalog
            .get(name)
            .map(|target| ReadJob::Target {
                name: name.clone(),
                target: Box::new(target.clone()),
            })
            .into_iter()
            .collect(),
        Item::Local => vec![ReadJob::Local {
            root: root.to_path_buf(),
        }],
        Item::Kaggle => vec![ReadJob::Kaggle],
        Item::HuggingFace => vec![ReadJob::HuggingFace],
    }
}

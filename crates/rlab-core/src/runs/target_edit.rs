//! Adding, changing and removing compute targets in `~/.config/rlab/targets.toml`,
//! keeping the researcher's comments and every other target as written.

use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, value};

use super::targets::{LOCAL, Target};
use crate::error::{Error, Result};

fn read(path: &Path) -> Result<DocumentMut> {
    let text = crate::util::fs::read_optional(path)?.unwrap_or_default();
    text.parse::<DocumentMut>()
        .map_err(|err| Error::Config(format!("{}: {err}", path.display())))
}

/// Names a target may have: they become TOML keys, ssh never sees them.
fn check_name(name: &str) -> Result<()> {
    let fine = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !fine || name == LOCAL {
        return Err(Error::Config(format!(
            "`{name}` cannot be a target name: use letters, digits, - or _, and not `{LOCAL}`"
        )));
    }
    Ok(())
}

/// Write `target` under `name`, replacing a target of that name.
pub fn save(path: &Path, name: &str, target: &Target) -> Result<()> {
    check_name(name)?;
    let mut document = read(path)?;
    let targets = document
        .entry("targets")
        .or_insert(Item::Table(Table::new()));
    let targets = targets
        .as_table_mut()
        .ok_or_else(|| Error::Config(format!("{}: `targets` is not a table", path.display())))?;
    targets.set_implicit(true);
    let mut table = Table::new();
    let texts = [
        ("label", &target.label),
        ("host", &target.host),
        ("workdir", &target.workdir),
        ("env_setup", &target.env_setup),
        ("partition", &target.partition),
        ("account", &target.account),
        ("qos", &target.qos),
        ("gres", &target.gres),
        ("time", &target.time),
        ("mem", &target.mem),
    ];
    table["kind"] = value(target.kind.name());
    for (key, field) in texts {
        if let Some(field) = field
            .as_deref()
            .map(str::trim)
            .filter(|field| !field.is_empty())
        {
            table[key] = value(field);
        }
    }
    if let Some(cpus) = target.cpus {
        table["cpus"] = value(i64::from(cpus));
    }
    if let Some(vpn) = &target.vpn {
        table["vpn"] = Item::Table(vpn_table(vpn));
    }
    targets.insert(name, Item::Table(table));
    crate::util::fs::write_atomic(path, document.to_string())
}

/// `[targets.<name>.vpn]`.
fn vpn_table(vpn: &super::vpn::Vpn) -> Table {
    let mut table = Table::new();
    table["client"] = value(vpn.client.name());
    let texts = [
        ("portal", &vpn.portal),
        ("connection", &vpn.connection),
        ("interface", &vpn.interface),
    ];
    for (key, field) in texts {
        if let Some(field) = field
            .as_deref()
            .map(str::trim)
            .filter(|field| !field.is_empty())
        {
            table[key] = value(field);
        }
    }
    table
}

/// Remove the target `name`. Runs that used it keep their records.
pub fn remove(path: &Path, name: &str) -> Result<()> {
    let mut document = read(path)?;
    let removed = document
        .get_mut("targets")
        .and_then(Item::as_table_mut)
        .and_then(|entries| entries.remove(name));
    if removed.is_none() {
        return Err(Error::Config(format!(
            "{} has no target `{name}`",
            path.display()
        )));
    }
    crate::util::fs::write_atomic(path, document.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TargetKind;

    #[test]
    fn targets_are_added_and_removed_keeping_comments() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.toml");
        std::fs::write(
            &path,
            "[targets.keep]\n# the old box\nkind = \"ssh\"\nhost = \"me@old\"\n\n[targets.hpc]\nkind = \"slurm\"\nhost = \"me@hpc\"\n",
        )
        .unwrap();
        let lab = Target {
            label: Some("Lab box".into()),
            kind: TargetKind::Ssh,
            host: Some("me@lab".into()),
            workdir: Some("/scratch/me".into()),
            vpn: Some(super::super::vpn::Vpn {
                client: super::super::vpn::VpnClient::GlobalProtect,
                portal: Some("vpn.example.edu".into()),
                ..Default::default()
            }),
            ..Target::default()
        };
        save(&path, "lab", &lab).unwrap();
        let all = super::super::targets::load(Some(&path)).unwrap();
        assert_eq!(all["lab"], lab);
        assert!(all.contains_key("hpc"));
        remove(&path, "hpc").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# the old box"), "{text}");
        assert!(!text.contains("me@hpc"));
        assert!(remove(&path, "hpc").is_err());
    }

    #[test]
    fn local_and_odd_names_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.toml");
        assert!(save(&path, "local", &Target::default()).is_err());
        assert!(save(&path, "a b", &Target::default()).is_err());
    }
}

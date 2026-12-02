//! Adding, editing and removing a target: the form's fields, checking them, and saving to
//! the file its scope names (moving it when the scope or the name changed).

use hlab_core::runs::target_edit;
use hlab_core::runs::targets::{self, LOCAL, Target};
use hlab_core::runs::vpn::{Vpn, VpnClient};
use hlab_core::types::TargetKind;
use serde::{Deserialize, Serialize};

use super::catalog::{Catalog, Files, Item, Scope};
use super::words::say;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum FormKind {
    Slurm,
    Ssh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum VpnChoice {
    None,
    GlobalProtect,
    NetworkManager,
    Interface,
}

impl From<Option<VpnClient>> for VpnChoice {
    fn from(client: Option<VpnClient>) -> Self {
        match client {
            None => VpnChoice::None,
            Some(VpnClient::GlobalProtect) => VpnChoice::GlobalProtect,
            Some(VpnClient::NetworkManager) => VpnChoice::NetworkManager,
            Some(VpnClient::Interface) => VpnChoice::Interface,
        }
    }
}

impl VpnChoice {
    fn client(self) -> Option<VpnClient> {
        match self {
            VpnChoice::None => None,
            VpnChoice::GlobalProtect => Some(VpnClient::GlobalProtect),
            VpnChoice::NetworkManager => Some(VpnClient::NetworkManager),
            VpnChoice::Interface => Some(VpnClient::Interface),
        }
    }
}

/// Every field as the researcher typed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TargetForm {
    /// The name of the target being edited; `None` for a new one.
    pub editing: Option<String>,
    pub kind: FormKind,
    pub name: String,
    pub label: String,
    pub host: String,
    pub workdir: String,
    pub env_setup: String,
    pub partition: String,
    pub qos: String,
    pub gres: String,
    pub time: String,
    pub mem: String,
    pub cpus: String,
    pub vpn: VpnChoice,
    pub vpn_portal: String,
    pub vpn_connection: String,
    pub vpn_interface: String,
    pub scope: Scope,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub message: String,
    /// The list key to select.
    pub key: String,
}

fn text(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

/// The form for `editing`, or an empty one for a new Slurm cluster saved for all projects.
pub fn form_for(catalog: &Catalog, editing: Option<&str>) -> Result<TargetForm, String> {
    let existing = match editing {
        Some(name) => catalog.get(name).cloned().ok_or_else(|| gone(name))?,
        None => Target {
            kind: TargetKind::Slurm,
            ..Target::default()
        },
    };
    let vpn = existing.vpn.clone().unwrap_or_default();
    Ok(TargetForm {
        editing: editing.map(str::to_string),
        kind: match existing.kind {
            // A Hugging Face entry has nothing an SSH form would lose.
            TargetKind::Ssh | TargetKind::Local | TargetKind::Hf => FormKind::Ssh,
            TargetKind::Slurm => FormKind::Slurm,
        },
        name: editing.unwrap_or_default().to_string(),
        label: text(&existing.label),
        host: text(&existing.host),
        workdir: text(&existing.workdir),
        env_setup: text(&existing.env_setup),
        partition: text(&existing.partition),
        qos: text(&existing.qos),
        gres: text(&existing.gres),
        time: text(&existing.time),
        mem: text(&existing.mem),
        cpus: existing
            .cpus
            .map(|cpus| cpus.to_string())
            .unwrap_or_default(),
        vpn: existing.vpn.as_ref().map(|vpn| vpn.client).into(),
        vpn_portal: text(&vpn.portal),
        vpn_connection: text(&vpn.connection),
        vpn_interface: text(&vpn.interface),
        scope: editing.map_or(Scope::Everywhere, |name| catalog.scope_of(name)),
    })
}

fn gone(name: &str) -> String {
    format!("{name} is no longer in your targets files.")
}

fn filled(value: &str) -> Option<String> {
    Some(value.trim().to_string()).filter(|value| !value.is_empty())
}

fn check_name(form: &TargetForm, catalog: &Catalog) -> Result<String, String> {
    let name = form.name.trim().to_string();
    if name.is_empty() {
        return Err("Give the target a short name, e.g. hpc.".into());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("A name can only use letters, digits, - and _.".into());
    }
    if name == LOCAL {
        return Err("“local” is This computer's name; choose another.".into());
    }
    let renamed = form.editing.as_deref() != Some(name.as_str());
    if renamed && catalog.get(&name).is_some() {
        return Err(format!("There is already a target named {name}."));
    }
    Ok(name)
}

fn vpn_of(form: &TargetForm) -> Result<Option<Vpn>, String> {
    let Some(client) = form.vpn.client() else {
        return Ok(None);
    };
    let vpn = Vpn {
        client,
        portal: filled(&form.vpn_portal).filter(|_| client == VpnClient::GlobalProtect),
        connection: filled(&form.vpn_connection).filter(|_| client == VpnClient::NetworkManager),
        interface: filled(&form.vpn_interface),
    };
    let missing = match client {
        VpnClient::GlobalProtect if vpn.portal.is_none() => {
            Some("Enter the GlobalProtect portal, e.g. vpn.university.edu.")
        }
        VpnClient::NetworkManager if vpn.connection.is_none() => {
            Some("Enter the NetworkManager connection's name.")
        }
        VpnClient::Interface if vpn.interface.is_none() => {
            Some("Enter the tunnel interface, e.g. tun0.")
        }
        _ => None,
    };
    match missing {
        Some(message) => Err(message.to_string()),
        None => Ok(Some(vpn)),
    }
}

/// The target the form describes. Settings the form does not show (the Slurm account)
/// are kept from the target being edited.
pub fn target_of(form: &TargetForm, existing: Option<&Target>) -> Result<Target, String> {
    let host = filled(&form.host).ok_or("Enter the SSH login, e.g. you@cluster.university.edu.")?;
    let slurm = form.kind == FormKind::Slurm;
    let slurm_only = |value: &str| filled(value).filter(|_| slurm);
    let cpus = match slurm_only(&form.cpus).map(|cpus| cpus.parse::<u32>()) {
        Some(Err(_)) => return Err("CPUs must be a whole number.".into()),
        Some(Ok(cpus)) => Some(cpus),
        None => None,
    };
    let kept = existing.cloned().unwrap_or_default();
    let target = Target {
        label: filled(&form.label),
        kind: if slurm {
            TargetKind::Slurm
        } else {
            TargetKind::Ssh
        },
        host: Some(host),
        workdir: filled(&form.workdir),
        env_setup: filled(&form.env_setup),
        partition: slurm_only(&form.partition),
        account: kept.account.filter(|_| slurm),
        qos: slurm_only(&form.qos),
        vpn: vpn_of(form)?,
        gres: slurm_only(&form.gres),
        time: slurm_only(&form.time),
        mem: slurm_only(&form.mem),
        cpus,
        flavor: kept.flavor,
        image: kept.image,
        max_hours: kept.max_hours,
        approved: false,
    };
    // The checks reading the file applies, so a saved target can always be read back.
    let name = filled(&form.name).unwrap_or_else(|| "new".to_string());
    targets::check(&name, &target).map_err(|err| say(&err))?;
    Ok(target)
}

/// Save the form; a renamed target, or one moved to the other file, leaves its old entry.
pub fn save(files: &Files, catalog: &Catalog, form: &TargetForm) -> Result<Saved, String> {
    let name = check_name(form, catalog)?;
    let existing = match form.editing.as_deref() {
        Some(old) => Some(catalog.get(old).ok_or_else(|| gone(old))?),
        None => None,
    };
    let target = target_of(form, existing)?;
    let path = files.path(form.scope)?;
    let moved_from = form
        .editing
        .as_deref()
        .filter(|old| *old != name || catalog.scope_of(old) != form.scope)
        .map(|old| Ok::<_, String>((files.path(catalog.scope_of(old))?, old)))
        .transpose()?;
    target_edit::save(path, &name, &target).map_err(|err| say(&err))?;
    if let Some((old_path, old)) = moved_from {
        target_edit::remove(old_path, old).map_err(|err| say(&err))?;
    }
    let place = form.scope.label().to_lowercase();
    Ok(Saved {
        message: format!("Saved {name} for {place}."),
        key: Item::Target(name).key(),
    })
}

pub fn remove(files: &Files, catalog: &Catalog, name: &str) -> Result<String, String> {
    if catalog.get(name).is_none() {
        return Err(gone(name));
    }
    let path = files.path(catalog.scope_of(name))?;
    target_edit::remove(path, name).map_err(|err| say(&err))?;
    Ok(format!(
        "Removed {name}. Runs that used it keep their records."
    ))
}

#[cfg(test)]
#[path = "form_tests.rs"]
mod tests;

//! The plan-from-prompt page: what the attached files are, and starting the planner (§10).

use std::path::{Path, PathBuf};

use rlab_app::agents::live::prompt_with_attachments;
use rlab_core::project::plan;
use serde::Serialize;
use tauri::State;

use crate::engine::Engine;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum AttachmentKind {
    Image,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub path: String,
    /// The file's name, for the chip.
    pub name: String,
    pub kind: AttachmentKind,
}

/// The attachments to show after the researcher picked more files: `paths` in order,
/// each once.
#[tauri::command]
#[specta::specta]
pub async fn describe_attachments(paths: Vec<String>) -> Result<Vec<Attachment>, String> {
    Ok(attachments(&paths))
}

/// Ask the planner for a workflow. Nothing runs until the researcher approves it. The
/// planner's card is written off the workspace thread (it takes the project lock); if
/// its agent then cannot start, the plan review says so and offers to start it again.
#[tauri::command]
#[specta::specta]
pub async fn create_plan(
    engine: State<'_, Engine>,
    prompt: String,
    attachments: Vec<String>,
) -> Result<(), String> {
    let prompt = planner_prompt(&prompt, &attachments)?;
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    let project = root.clone();
    let planner = super::off_engine(move || {
        plan::start_planning(&project, &prompt).map_err(|err| super::sentence(&err))
    })
    .await?;
    engine
        .call(move |workspace| {
            if workspace.root == root {
                workspace.planning_started(&planner.meta.id);
            }
        })
        .await
}

/// The planner's first message: the researcher's words and the attached files' paths.
fn planner_prompt(text: &str, attachments: &[String]) -> Result<String, String> {
    if text.trim().is_empty() && attachments.is_empty() {
        return Err("Enter a prompt for the plan.".to_string());
    }
    let paths: Vec<PathBuf> = attachments.iter().map(PathBuf::from).collect();
    Ok(prompt_with_attachments(text, &paths))
}

fn attachments(paths: &[String]) -> Vec<Attachment> {
    let mut seen: Vec<Attachment> = Vec::new();
    for path in paths {
        if seen.iter().any(|known| &known.path == path) {
            continue;
        }
        let file = Path::new(path);
        seen.push(Attachment {
            path: path.clone(),
            name: file
                .file_name()
                .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned()),
            kind: if is_image(file) {
                AttachmentKind::Image
            } else {
                AttachmentKind::File
            },
        });
    }
    seen
}

/// Agents read these as pictures rather than text.
fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "avif" | "bmp" | "gif" | "jpeg" | "jpg" | "png" | "svg" | "tif" | "tiff" | "webp"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_prompt_without_files_is_refused() {
        assert_eq!(
            planner_prompt("  \n ", &[]),
            Err("Enter a prompt for the plan.".to_string())
        );
    }

    #[test]
    fn files_alone_are_enough_to_plan_from() {
        let prompt = planner_prompt("", &["/data/paper.pdf".to_string()]).unwrap();
        assert!(prompt.contains("- /data/paper.pdf"), "{prompt}");
    }

    #[test]
    fn the_prompt_keeps_the_researchers_words_and_lists_the_files() {
        let files = ["/data/fig 1.png".to_string()];
        let prompt = planner_prompt("  Reproduce LPL  ", &files).unwrap();
        assert!(prompt.starts_with("Reproduce LPL\n\nAttached local files:\n- /data/fig 1.png"));
    }

    #[test]
    fn attachments_are_listed_once_in_the_order_picked() {
        let picked = ["/a/notes.md", "/b/plot.PNG", "/a/notes.md"].map(str::to_string);
        let listed = attachments(&picked);
        let names: Vec<&str> = listed
            .iter()
            .map(|attachment| attachment.name.as_str())
            .collect();
        assert_eq!(names, ["notes.md", "plot.PNG"]);
        assert_eq!(listed[0].kind, AttachmentKind::File);
        assert_eq!(listed[1].kind, AttachmentKind::Image);
    }

    #[test]
    fn images_are_told_apart_by_extension_in_any_case() {
        assert!(is_image(Path::new("scan.TIFF")));
        assert!(is_image(Path::new("/x/diagram.svg")));
        assert!(!is_image(Path::new("paper.pdf")));
        assert!(!is_image(Path::new("Makefile")));
    }
}

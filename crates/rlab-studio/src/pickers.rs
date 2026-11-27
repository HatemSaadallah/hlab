//! File and folder pickers. They use the desktop's own dialog through GPUI, which
//! answers asynchronously, so the window keeps drawing and never looks frozen while a
//! dialog is open.

use std::path::PathBuf;

use gpui_kit::*;

use crate::Studio;

/// What the researcher is picking.
#[derive(Clone, Copy)]
pub enum Pick {
    Files,
    Folder,
}

impl Pick {
    fn options(self, accept_label: &str) -> PathPromptOptions {
        PathPromptOptions {
            files: matches!(self, Pick::Files),
            directories: matches!(self, Pick::Folder),
            multiple: matches!(self, Pick::Files),
            prompt: Some(SharedString::from(accept_label.to_string())),
        }
    }
}

/// Open the picker, whose confirm button reads `accept_label`, and call `chosen` with
/// the selection. Cancelling does nothing; a
/// failing picker is shown as the workspace error.
pub fn pick(
    window: &Window,
    cx: &mut Context<Studio>,
    kind: Pick,
    accept_label: &str,
    chosen: impl FnOnce(&mut Studio, Vec<PathBuf>, &mut Window, &mut Context<Studio>) + 'static,
) {
    let receiver = cx.prompt_for_paths(kind.options(accept_label));
    let window = window.window_handle();
    cx.spawn(async move |studio, cx| {
        // The sender is dropped when the dialog is dismissed without a choice.
        let Ok(result) = receiver.await else {
            return;
        };
        let _ = window.update(cx, |_, window, cx| {
            let _ = studio.update(cx, |studio, cx| {
                match result {
                    Ok(Some(paths)) if !paths.is_empty() => chosen(studio, paths, window, cx),
                    Ok(_) => {}
                    Err(err) => {
                        studio.workspace.error = Some(format!("The file picker failed: {err}"));
                    }
                }
                cx.notify();
            });
        });
    })
    .detach();
}

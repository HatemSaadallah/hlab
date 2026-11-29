//! Pasting an image from the system clipboard into a message: it is saved as a PNG in the
//! project and attached like a picked file. Images go to `.rlab/state/pasted/`, inside
//! the project so agents can read them, and not committed (screenshots are not research
//! records).

use std::path::{Path, PathBuf};

use tauri::{AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use super::{ChatAttachment, attachment};
use crate::engine::Engine;

fn pasted_dir(root: &Path) -> PathBuf {
    rlab_core::project::layout::state_dir(root).join("pasted")
}

/// `pasted-<unix ms>.png`: sorts by time and does not collide between pastes.
fn file_name(unix_ms: u128) -> String {
    format!("pasted-{unix_ms}.png")
}

/// Encode RGBA pixels (8 bits per channel) as a PNG file at `path`.
fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|err| err.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|err| err.to_string())?;
    writer
        .write_image_data(rgba)
        .map_err(|err| err.to_string())?;
    writer.finish().map_err(|err| err.to_string())
}

/// Save the clipboard's image into the project and return it as an attachment; `None`
/// when the clipboard holds no image (text, or nothing).
#[tauri::command]
#[specta::specta]
pub async fn paste_clipboard_image(
    app: AppHandle,
    engine: State<'_, Engine>,
) -> Result<Option<ChatAttachment>, String> {
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    tauri::async_runtime::spawn_blocking(move || {
        // The clipboard library reports "holds no image" as an error, and that is the
        // common case (text was copied); there is nothing to attach then.
        let Ok(image) = app.clipboard().read_image() else {
            return Ok(None);
        };
        let dir = pasted_dir(&root);
        std::fs::create_dir_all(&dir)
            .map_err(|err| format!("Cannot save the pasted image: {err}"))?;
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis());
        let path = dir.join(file_name(unix_ms));
        write_png(&path, image.rgba(), image.width(), image.height())
            .map_err(|err| format!("Cannot save the pasted image: {err}"))?;
        Ok(Some(attachment(path.display().to_string())))
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_are_saved_as_a_png_that_reads_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file_name(1_795_900_000_000));
        let rgba: Vec<u8> = (0..2 * 3)
            .flat_map(|i| [i as u8 * 40, 0, 255, 255])
            .collect();
        write_png(&path, &rgba, 2, 3).unwrap();
        let decoder =
            png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.height), (2, 3));
        assert_eq!(&pixels[..info.buffer_size()], rgba.as_slice());
    }

    #[test]
    fn pasted_images_stay_in_the_projects_uncommitted_state() {
        let root = Path::new("/projects/lpl");
        let dir = pasted_dir(root);
        assert!(dir.starts_with(rlab_core::project::layout::state_dir(root)));
        assert_eq!(file_name(12), "pasted-12.png");
    }
}

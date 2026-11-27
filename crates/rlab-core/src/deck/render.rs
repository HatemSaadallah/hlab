//! Rendering a deck: PPTX through python-pptx, PDF through LibreOffice, and a
//! self-contained HTML page.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{Brief, Format, Slide, deck_dir, load_brief, parse_slides, problems};
use crate::error::{Error, Result};

const RENDER_PPTX: &str = include_str!("../../../../assets/deck/render_pptx.py");

/// Render the deck in every format of the brief. Returns the files written, or the
/// problems that must be fixed first.
pub fn render(
    root: &Path,
    card_id: &str,
) -> Result<std::result::Result<Vec<PathBuf>, Vec<String>>> {
    let dir = deck_dir(root, card_id);
    let Some(brief) = load_brief(root, card_id)? else {
        return Ok(Err(vec![
            "research/decks/<card>/brief.toml is missing".to_string(),
        ]));
    };
    let source = dir.join("slides.md");
    let text = std::fs::read_to_string(&source).map_err(|io| Error::Io {
        path: source.clone(),
        source: io,
    })?;
    let slides = parse_slides(&text);
    let problems = problems(&slides, &brief, &dir);
    if !problems.is_empty() {
        return Ok(Err(problems));
    }
    let mut written = Vec::new();
    let pptx = dir.join("deck.pptx");
    let wants = |format: Format| brief.formats.contains(&format);
    if wants(Format::Pptx) || wants(Format::Pdf) {
        render_pptx(&dir, &slides, &brief, &pptx)?;
        if wants(Format::Pptx) {
            written.push(pptx.clone());
        }
    }
    if wants(Format::Pdf) {
        written.push(pdf_from_pptx(&dir, &pptx)?);
    }
    if wants(Format::Html) {
        let html = dir.join("deck.html");
        std::fs::write(&html, render_html(&slides, &brief)).map_err(|source| Error::Io {
            path: html.clone(),
            source,
        })?;
        written.push(html);
    }
    Ok(Ok(written))
}

fn render_pptx(dir: &Path, slides: &[Slide], brief: &Brief, out: &Path) -> Result<()> {
    let payload = serde_json::json!({
        "theme": brief.theme,
        "accent": brief.accent,
        "base": dir,
        "slides": slides,
    });
    let work = dir.join(".render");
    std::fs::create_dir_all(&work).map_err(|source| Error::Io {
        path: work.clone(),
        source,
    })?;
    let json = work.join("slides.json");
    let script = work.join("render_pptx.py");
    std::fs::write(&json, payload.to_string()).map_err(|source| Error::Io {
        path: json.clone(),
        source,
    })?;
    std::fs::write(&script, RENDER_PPTX).map_err(|source| Error::Io {
        path: script.clone(),
        source,
    })?;
    let output = Command::new("uv")
        .args([
            "run",
            "--no-project",
            "--with",
            "python-pptx",
            "python",
            "-I",
        ])
        .arg(&script)
        .arg(&json)
        .arg(out)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Io {
            path: "uv".into(),
            source,
        })?;
    if !output.status.success() {
        return Err(Error::Config(format!(
            "building the PPTX failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

fn pdf_from_pptx(dir: &Path, pptx: &Path) -> Result<PathBuf> {
    let output = Command::new("soffice")
        .args(["--headless", "--convert-to", "pdf", "--outdir"])
        .arg(dir)
        .arg(pptx)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Io {
            path: "soffice (LibreOffice)".into(),
            source,
        })?;
    let pdf = dir.join("deck.pdf");
    if !output.status.success() || !pdf.exists() {
        return Err(Error::Config(format!(
            "PDF conversion failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(pdf)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// One self-contained HTML file; arrow keys move between slides.
pub fn render_html(slides: &[Slide], brief: &Brief) -> String {
    let (background, text, muted) = if brief.theme == "light" {
        ("#ffffff", "#16171c", "#5c606b")
    } else {
        ("#14151a", "#ecedf1", "#9ea2ad")
    };
    let mut sections = String::new();
    for slide in slides {
        let bullets: String = slide
            .bullets
            .iter()
            .map(|bullet| format!("<li>{}</li>", escape(bullet)))
            .collect();
        let paragraphs: String = slide
            .paragraphs
            .iter()
            .map(|text| format!("<p>{}</p>", escape(text)))
            .collect();
        let images: String = slide
            .images
            .iter()
            .map(|image| format!("<img src=\"{}\">", escape(image)))
            .collect();
        let notes = if slide.notes.is_empty() {
            String::new()
        } else {
            format!("<aside>{}</aside>", escape(&slide.notes))
        };
        sections.push_str(&format!(
            "<section><h1>{}</h1><ul>{bullets}</ul>{paragraphs}{images}{notes}</section>\n",
            escape(&slide.title)
        ));
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title><style>\
body{{margin:0;background:{background};color:{text};font-family:Inter,system-ui,sans-serif}}\
section{{display:none;box-sizing:border-box;width:100vw;height:100vh;padding:6vh 7vw}}\
section.on{{display:block}}h1{{color:{accent};font-size:5vh;margin:0 0 4vh}}\
li,p{{font-size:3vh;line-height:1.5}}img{{max-height:50vh;max-width:45vw;float:right}}\
aside{{display:none}}body.notes aside{{display:block;color:{muted};font-size:2.2vh;border-top:1px solid {muted};margin-top:4vh;padding-top:2vh}}\
</style></head><body>{sections}<script>\
let s=[...document.querySelectorAll('section')],i=0;const show=()=>s.forEach((e,k)=>e.classList.toggle('on',k===i));\
document.onkeydown=e=>{{if(['ArrowRight',' ','PageDown'].includes(e.key))i=Math.min(i+1,s.length-1);\
if(['ArrowLeft','PageUp'].includes(e.key))i=Math.max(i-1,0);if(e.key==='n')document.body.classList.toggle('notes');show()}};show();\
</script></body></html>",
        title = escape(slides.first().map_or("Deck", |slide| slide.title.as_str())),
        accent = brief.accent,
    )
}

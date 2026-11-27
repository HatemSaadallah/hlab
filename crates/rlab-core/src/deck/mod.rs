//! Presentations: a deck card's brief (`research/decks/<id>/brief.toml`), the slide
//! source the agent writes (`slides.md`), and rendering to PPTX, PDF and HTML.
//!
//! `slides.md` format: slides separated by a line `---`; `# Title` starts a slide;
//! `- ` lines are bullets; `![caption](path)` adds a figure; everything after a line
//! `Notes:` is speaker notes; other lines are paragraphs.

use std::path::{Path, PathBuf};

mod render;

pub use render::{render, render_html};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// More than this many bullets, or words on a slide, is too dense to present.
const MAX_BULLETS: usize = 7;
const MAX_WORDS: usize = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Pptx,
    Pdf,
    Html,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Pptx, Format::Pdf, Format::Html];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Pptx => "pptx",
            Format::Pdf => "pdf",
            Format::Html => "html",
        }
    }
}

/// What the researcher wants from the deck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Brief {
    #[serde(default)]
    pub audience: String,
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub minutes: Option<u32>,
    #[serde(default)]
    pub slides: Option<u32>,
    #[serde(default = "default_formats")]
    pub formats: Vec<Format>,
    /// `dark` or `light`.
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default)]
    pub speaker_notes: bool,
    /// Cards whose results the deck presents.
    #[serde(default)]
    pub include: Vec<String>,
    /// Anything the deck must or must not contain, in the researcher's words.
    #[serde(default)]
    pub requirements: String,
}

fn default_formats() -> Vec<Format> {
    vec![Format::Pptx, Format::Pdf]
}

fn default_theme() -> String {
    "dark".to_string()
}

fn default_accent() -> String {
    "#8B7CF6".to_string()
}

impl Default for Brief {
    fn default() -> Self {
        Brief {
            audience: String::new(),
            purpose: String::new(),
            minutes: Some(10),
            slides: None,
            formats: default_formats(),
            theme: default_theme(),
            accent: default_accent(),
            speaker_notes: true,
            include: Vec::new(),
            requirements: String::new(),
        }
    }
}

pub fn deck_dir(root: &Path, card_id: &str) -> PathBuf {
    root.join("research/decks").join(card_id)
}

pub fn load_brief(root: &Path, card_id: &str) -> Result<Option<Brief>> {
    let path = deck_dir(root, card_id).join("brief.toml");
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text)
            .map(Some)
            .map_err(|err| Error::from(err).in_file(&path)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Io { path, source }),
    }
}

pub fn save_brief(root: &Path, card_id: &str, brief: &Brief) -> Result<()> {
    let dir = deck_dir(root, card_id);
    std::fs::create_dir_all(&dir).map_err(|source| Error::Io {
        path: dir.clone(),
        source,
    })?;
    let text = toml::to_string_pretty(brief).map_err(|err| Error::Config(err.to_string()))?;
    let path = dir.join("brief.toml");
    std::fs::write(&path, text).map_err(|source| Error::Io { path, source })
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Slide {
    pub title: String,
    pub bullets: Vec<String>,
    pub paragraphs: Vec<String>,
    pub images: Vec<String>,
    pub notes: String,
}

pub fn parse_slides(text: &str) -> Vec<Slide> {
    text.split("\n---\n")
        .map(parse_slide)
        .filter(|slide| {
            !slide.title.is_empty() || !slide.bullets.is_empty() || !slide.paragraphs.is_empty()
        })
        .collect()
}

fn parse_slide(block: &str) -> Slide {
    let mut slide = Slide::default();
    let mut in_notes = false;
    for line in block.lines().map(str::trim) {
        if in_notes {
            slide.notes.push_str(line);
            slide.notes.push('\n');
        } else if line.eq_ignore_ascii_case("notes:") || line.eq_ignore_ascii_case("note:") {
            in_notes = true;
        } else if let Some(title) = line.strip_prefix("# ").or_else(|| line.strip_prefix("## ")) {
            slide.title = title.trim().to_string();
        } else if let Some(bullet) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            slide.bullets.push(bullet.trim().to_string());
        } else if let Some(image) = image_path(line) {
            slide.images.push(image);
        } else if !line.is_empty() {
            slide.paragraphs.push(line.to_string());
        }
    }
    slide.notes = slide.notes.trim().to_string();
    slide
}

fn image_path(line: &str) -> Option<String> {
    let rest = line.strip_prefix("![")?;
    let (_, after) = rest.split_once("](")?;
    after.strip_suffix(')').map(str::to_string)
}

/// Problems a presenter would notice: missing titles, crowded slides, missing images,
/// missing notes when the brief asks for them, and a slide count far from the brief.
pub fn problems(slides: &[Slide], brief: &Brief, base: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    if slides.is_empty() {
        problems.push("slides.md has no slides".to_string());
    }
    for (index, slide) in slides.iter().enumerate() {
        let number = index + 1;
        let words: usize = slide
            .bullets
            .iter()
            .chain(&slide.paragraphs)
            .map(|text| text.split_whitespace().count())
            .sum();
        if slide.title.is_empty() {
            problems.push(format!("slide {number} has no title"));
        }
        if slide.bullets.len() > MAX_BULLETS || words > MAX_WORDS {
            problems.push(format!(
                "slide {number} is too dense ({} bullets, {words} words)",
                slide.bullets.len()
            ));
        }
        for image in &slide.images {
            if !base.join(image).exists() {
                problems.push(format!(
                    "slide {number} shows {image}, which does not exist"
                ));
            }
        }
        if brief.speaker_notes && slide.notes.is_empty() {
            problems.push(format!(
                "slide {number} has no speaker notes, and the brief asks for them"
            ));
        }
    }
    if let Some(target) = brief.slides {
        let target = target as usize;
        let tolerance = (target / 5).max(2);
        if slides.len().abs_diff(target) > tolerance {
            problems.push(format!(
                "{} slides, but the brief asks for about {target}",
                slides.len()
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLIDES: &str = "# Warmup helps\n- Loss spikes fell 40%\n- Same final accuracy\nNotes:\nMention the seeds.\n---\n# Method\nThree seeds per arm.\n![curves](fig.png)\nNotes:\nShow the curves.\n";

    #[test]
    fn slides_are_parsed_with_bullets_images_and_notes() {
        let slides = parse_slides(SLIDES);
        assert_eq!(slides.len(), 2);
        assert_eq!(slides[0].bullets.len(), 2);
        assert_eq!(slides[0].notes, "Mention the seeds.");
        assert_eq!(slides[1].images, vec!["fig.png"]);
        assert_eq!(slides[1].paragraphs, vec!["Three seeds per arm."]);
    }

    #[test]
    fn missing_image_and_crowded_slide_are_problems() {
        let dir = tempfile::tempdir().unwrap();
        let mut slides = parse_slides(SLIDES);
        slides[0].bullets = (0..9).map(|n| format!("point {n}")).collect();
        let found = problems(&slides, &Brief::default(), dir.path());
        assert!(found.iter().any(|p| p.contains("slide 1 is too dense")));
        assert!(found.iter().any(|p| p.contains("fig.png")));
    }

    #[test]
    fn html_deck_contains_every_slide_and_escapes_text() {
        let mut slides = parse_slides(SLIDES);
        slides[0].title = "A < B".into();
        let html = render_html(&slides, &Brief::default());
        assert_eq!(html.matches("<section>").count(), 2);
        assert!(html.contains("A &lt; B"));
    }

    #[test]
    fn brief_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let brief = Brief {
            audience: "lab meeting".into(),
            slides: Some(8),
            ..Brief::default()
        };
        save_brief(dir.path(), "k0001", &brief).unwrap();
        assert_eq!(load_brief(dir.path(), "k0001").unwrap(), Some(brief));
    }
}

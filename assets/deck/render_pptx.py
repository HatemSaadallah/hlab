"""Build a PPTX deck from rlab's slide JSON with python-pptx.

Usage: render_pptx.py SLIDES_JSON OUT_PPTX
"""

import json
import sys
from dataclasses import dataclass, field
from pathlib import Path

from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.slide import Slide
from pptx.util import Emu, Inches, Pt

WIDTH = Inches(13.333)
HEIGHT = Inches(7.5)
MARGIN = Inches(0.7)


@dataclass
class Theme:
    background: RGBColor
    text: RGBColor
    muted: RGBColor
    accent: RGBColor


@dataclass
class SlideSpec:
    title: str
    bullets: list[str] = field(default_factory=list)
    paragraphs: list[str] = field(default_factory=list)
    images: list[str] = field(default_factory=list)
    notes: str = ""


def rgb(hex_color: str) -> RGBColor:
    return RGBColor.from_string(hex_color.lstrip("#").upper())


def make_theme(name: str, accent: str) -> Theme:
    if name == "light":
        return Theme(rgb("#FFFFFF"), rgb("#16171C"), rgb("#5C606B"), rgb(accent))
    return Theme(rgb("#14151A"), rgb("#ECEDF1"), rgb("#9EA2AD"), rgb(accent))


def fill_background(slide: Slide, theme: Theme) -> None:
    background = slide.background.fill
    background.solid()
    background.fore_color.rgb = theme.background


def add_text(
    slide: Slide, box: tuple[Emu, Emu, Emu, Emu], lines: list[str], size: int, color: RGBColor
) -> None:
    left, top, width, height = box
    frame = slide.shapes.add_textbox(left, top, width, height).text_frame
    frame.word_wrap = True
    for index, line in enumerate(lines):
        paragraph = frame.paragraphs[0] if index == 0 else frame.add_paragraph()
        paragraph.text = line
        paragraph.font.size = Pt(size)
        paragraph.font.color.rgb = color
        paragraph.space_after = Pt(size * 0.6)


def add_slide(deck: Presentation, spec: SlideSpec, theme: Theme, base: Path) -> None:
    slide = deck.slides.add_slide(deck.slide_layouts[6])
    fill_background(slide, theme)
    title_box = (MARGIN, Inches(0.5), WIDTH - 2 * MARGIN, Inches(1.1))
    add_text(slide, title_box, [spec.title], 34, theme.accent)
    has_image = bool(spec.images)
    text_width = (WIDTH - 2 * MARGIN) * (0.5 if has_image else 1.0)
    body = [f"•  {bullet}" for bullet in spec.bullets] + spec.paragraphs
    body_box = (MARGIN, Inches(1.8), text_width, HEIGHT - Inches(2.4))
    add_text(slide, body_box, body, 20, theme.text)
    if has_image:
        image = base / spec.images[0]
        if image.exists():
            slide.shapes.add_picture(
                str(image),
                MARGIN + text_width + Inches(0.3),
                Inches(1.8),
                width=text_width - Inches(0.3),
            )
    if spec.notes:
        slide.notes_slide.notes_text_frame.text = spec.notes


def main() -> None:
    source = Path(sys.argv[1])
    output = Path(sys.argv[2])
    payload = json.loads(source.read_text())
    theme = make_theme(payload["theme"], payload["accent"])
    deck = Presentation()
    deck.slide_width = WIDTH
    deck.slide_height = HEIGHT
    base = Path(payload["base"])
    for raw in payload["slides"]:
        add_slide(deck, SlideSpec(**raw), theme, base)
    deck.save(str(output))


if __name__ == "__main__":
    main()

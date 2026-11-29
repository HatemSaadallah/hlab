# Assay studio design system

The studio is a dark, dense developer tool, closer to Linear, Zed or GitHub's dark theme
than to a consumer app. These rules follow common dark-theme guidance (Material's dark
theme, GitLab's dark-mode playbook, WCAG contrast):

- **No pure black.** Surfaces are dark greys, so shadows and elevation stay visible.
- **Elevation through lightness.** Higher surfaces are lighter, not just shadowed.
- **Desaturated colour.** Status colours are softened so they don't vibrate on dark grey.
- **Semantic tokens.** Code uses names like `TEXT_SECONDARY` or `SUCCESS`, never raw colours.
- **Contrast.** Primary text is at least 4.5:1 on every surface, and secondary text is close to it.

## Tokens

| Token | Value | Use |
|---|---|---|
| `BG_BASE` | `#0E0F12` | Canvas, text inputs |
| `BG_PANEL` | `#131418` | Side panels, top bar |
| `BG_SURFACE` | `#191A1F` | Cards, nodes |
| `BG_RAISED` | `#21222A` | Hover, buttons |
| `BG_OVERLAY` | `#1C1D24` | Windows and popups (with shadow) |
| `BORDER` / `BORDER_STRONG` | `#272830` / `#353742` | 1 px separators, hovered borders |
| `TEXT_PRIMARY` / `SECONDARY` / `MUTED` | `#E8E9ED` / `#A3A6B0` / `#6F7380` | Text hierarchy |
| `ACCENT` | `#8B7CF6` | Selection, focus, primary actions |
| `SUCCESS` / `INFO` / `WARNING` / `DANGER` / `STALE` | `#3FB27F` / `#4C9EFF` / `#E3A23B` / `#F0565C` / `#B07CF0` | Step and card states |

Tinted backgrounds for pills and badges use the status colour at about 15% opacity.

## Type

Inter for the interface and Hack for code, ids and paths. The scale is 11 (caption,
upper case with letter spacing), 12 (small), 13 (body), 15 (titles) and 20 (headings).
Emphasis uses Inter Medium or SemiBold, never a bigger size.

## Space and shape

- A 4 px grid. Panels have 12–16 px padding and rows have 8 px gaps.
- Corner radius is 6 px for controls, 8 px for cards and 12 px for windows.
- Shadows are only used on floating things: windows, popups and canvas nodes.

## Icons

[Phosphor](https://phosphoricons.com) Regular (MIT), as a font, so icons follow the
text colour. Each card kind and step kind has one icon. Emoji are not used.

## Motion

- The step that is running pulses slowly.
- The edge into it shows a dot moving along it.
- Nothing else moves.

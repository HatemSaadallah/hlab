//! Turning researcher-written text into ids and labels.

/// The first five words, lowercase and joined with `-`, for ids such as `e0007-lr-warmup`.
pub fn slug(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(5)
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() {
        "card".to_string()
    } else {
        words.join("-")
    }
}

/// The first non-empty line, cut to `max` characters with an ellipsis.
pub fn first_line_title(text: &str, max: usize, fallback: &str) -> String {
    let first_line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(fallback)
        .trim();
    let mut chars = first_line.chars();
    let mut title: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        title.push('…');
    }
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_keeps_the_first_words() {
        assert_eq!(slug("QLoRA on a 1B model, for SQL!"), "qlora-on-a-1b-model");
        assert_eq!(slug("???"), "card");
    }

    #[test]
    fn long_first_lines_are_shortened() {
        assert_eq!(
            first_line_title(&"x".repeat(200), 80, "").chars().count(),
            81
        );
    }

    #[test]
    fn blank_text_uses_the_fallback() {
        assert_eq!(first_line_title("\n  \n", 80, "New plan"), "New plan");
    }
}

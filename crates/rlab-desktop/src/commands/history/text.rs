//! Turning raw trace text into what the researcher reads: shorter paths, no markdown
//! marks, no tool-protocol names, and lines that fit.

use std::path::Path;

/// Where a file lives, said as briefly as is still clear: relative to the card's own
/// folder when it is in there, else to the project, else to the home folder.
pub fn short_path(path: &str, root: &Path, card_id: &str, home: Option<&Path>) -> String {
    let in_project = Path::new(path)
        .strip_prefix(root)
        .map_or_else(|_| path.to_string(), |rest| rest.display().to_string());
    let card_folder = format!("research/experiments/{card_id}/");
    if let Some(rest) = in_project.strip_prefix(&card_folder) {
        return rest.to_string();
    }
    if let Some(rest) = home.and_then(|home| Path::new(&in_project).strip_prefix(home).ok()) {
        return format!("~/{}", rest.display());
    }
    in_project
}

/// The last part of a path, for one-file titles.
pub fn file_name(path: &str) -> &str {
    path.rsplit('/')
        .find(|part| !part.is_empty())
        .unwrap_or(path)
}

/// Cut `text` to `max` characters at a word boundary when there is one nearby.
pub fn truncate(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    let at_word = cut
        .rfind(' ')
        .filter(|space| *space > cut.len() * 3 / 4)
        .map_or(cut.as_str(), |space| &cut[..space]);
    format!("{}…", at_word.trim_end_matches([' ', ',', ';', ':', '.']))
}

/// Markdown read as plain text: no bold marks, code ticks, headings or link targets.
/// Single `_` and `*` stay, since names like `dead_frac_l1` use them.
pub fn plain(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let line = line.trim_start();
            let line = line.trim_start_matches('#').trim_start();
            let line = line.strip_prefix("> ").unwrap_or(line);
            let line = line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .unwrap_or(line);
            links_as_text(&line.replace("**", "").replace("__", "").replace('`', ""))
        })
        .filter(|line| !line.is_empty())
        .collect();
    lines.join(" ")
}

/// `[text](target)` becomes `text`.
fn links_as_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find("](") else {
            break;
        };
        let Some(end) = after[close + 2..].find(')') else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push_str(&after[..close]);
        rest = &after[close + 2 + end + 1..];
    }
    out.push_str(rest);
    out
}

/// `mcp__rlab__record_decision` becomes `record decision`: the protocol prefix means
/// nothing to the researcher.
pub fn without_tool_prefixes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("mcp__") {
        out.push_str(&rest[..start]);
        let name = &rest[start + "mcp__".len()..];
        let end = name
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(name.len());
        out.push_str(&tool_words(&name[..end]));
        rest = &name[end..];
    }
    out.push_str(rest);
    out
}

/// The words of a tool name without its server: `rlab__update_eta` → `update eta`.
pub fn tool_words(name: &str) -> String {
    let tool = name.rsplit("__").next().unwrap_or(name);
    tool.replace(['_', '-'], " ").trim().to_string()
}

/// A step's name inside a sentence: "the work step" for one-word titles, the quoted
/// title otherwise.
pub fn step_phrase(title: &str) -> String {
    if title.split_whitespace().count() == 1 {
        format!("the {} step", title.to_lowercase())
    } else {
        format!("“{title}”")
    }
}

/// Minutes as the researcher reads them: "40 min", "1 h 30 min", "2 h".
pub fn minutes(total: u32) -> String {
    match (total / 60, total % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// "1 file", "33 files".
pub fn count(number: usize, one: &str, many: &str) -> String {
    if number == 1 {
        format!("1 {one}")
    } else {
        format!("{number} {many}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str = "r0010-smoke";

    #[test]
    fn paths_in_the_card_folder_are_relative_to_it() {
        let root = Path::new("/data/project");
        let path = "research/experiments/r0010-smoke/runs/r5/log.txt";
        assert_eq!(short_path(path, root, CARD, None), "runs/r5/log.txt");
        let absolute = "/data/project/research/experiments/r0010-smoke/run.sh";
        assert_eq!(short_path(absolute, root, CARD, None), "run.sh");
    }

    #[test]
    fn other_paths_are_relative_to_the_project_or_home() {
        let root = Path::new("/data/project");
        let home = Path::new("/home/someone");
        assert_eq!(
            short_path("src/lpl/run.py", root, CARD, Some(home)),
            "src/lpl/run.py"
        );
        assert_eq!(
            short_path(
                "/home/someone/.config/rlab/targets.toml",
                root,
                CARD,
                Some(home)
            ),
            "~/.config/rlab/targets.toml"
        );
        assert_eq!(
            short_path("/etc/hosts", root, CARD, Some(home)),
            "/etc/hosts"
        );
    }

    #[test]
    fn markdown_marks_are_removed_but_snake_case_survives() {
        assert_eq!(
            plain("I fixed the epoch count at **E = 625** in `budget.md`"),
            "I fixed the epoch count at E = 625 in budget.md"
        );
        assert_eq!(
            plain("## Result\n- see [the plan](plan.md)"),
            "Result see the plan"
        );
        assert_eq!(plain("dead_frac_l1 rose"), "dead_frac_l1 rose");
    }

    #[test]
    fn truncation_prefers_a_word_boundary() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(
            truncate("Waiting for the studio to report that r4 has finished", 30),
            "Waiting for the studio to…"
        );
    }

    #[test]
    fn tool_protocol_names_become_words() {
        assert_eq!(
            without_tool_prefixes("select:mcp__rlab__update_eta,mcp__rlab__ask_user"),
            "select:update eta,ask user"
        );
        assert_eq!(tool_words("github__create_issue"), "create issue");
    }

    #[test]
    fn step_names_read_inside_a_sentence() {
        assert_eq!(step_phrase("Work"), "the work step");
        assert_eq!(step_phrase("Run the smoke test"), "“Run the smoke test”");
    }

    #[test]
    fn minutes_and_counts_read_naturally() {
        assert_eq!(minutes(0), "0 min");
        assert_eq!(minutes(40), "40 min");
        assert_eq!(minutes(90), "1 h 30 min");
        assert_eq!(minutes(120), "2 h");
        assert_eq!(count(1, "file", "files"), "1 file");
        assert_eq!(count(33, "file", "files"), "33 files");
    }
}

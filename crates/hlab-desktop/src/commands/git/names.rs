//! Names for a new GitHub repository: the one offered (the project folder's) and GitHub's
//! rules for what a name may hold.

use std::path::Path;

/// The project folder's name as a GitHub repository name: letters, digits, `.`, `-`
/// and `_`, with anything else turned into `-`.
pub fn suggested_repo_name(root: &Path) -> String {
    let folder = hlab_app::projects::folder_name(root);
    let name: String = folder
        .chars()
        .map(|c| if allowed_in_repo_name(c) { c } else { '-' })
        .collect();
    name.trim_matches('-').to_string()
}

fn allowed_in_repo_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// Why GitHub would refuse `name` for a new repository, or `None` when it is fine.
pub fn repo_name_problem(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Give the repository a name.".to_string());
    }
    if name.len() > 100 {
        return Some("Repository names are at most 100 characters.".to_string());
    }
    if name == "." || name == ".." {
        return Some("That name is reserved on GitHub.".to_string());
    }
    if let Some(bad) = name.chars().find(|c| !allowed_in_repo_name(*c)) {
        let shown = if bad == ' ' {
            "spaces".to_string()
        } else {
            format!("“{bad}”")
        };
        return Some(format!(
            "Use letters, digits, “-”, “_” or “.” only; {shown} cannot be in a repository name."
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_names_follow_githubs_rules() {
        assert_eq!(repo_name_problem("lpl-convnet"), None);
        assert!(repo_name_problem("  ").unwrap().contains("name"));
        assert!(repo_name_problem("my project").unwrap().contains("spaces"));
        assert!(repo_name_problem("a/b").unwrap().contains("“/”"));
        assert!(repo_name_problem(&"x".repeat(101)).is_some());
    }

    #[test]
    fn the_suggested_name_is_the_folder_made_safe_for_github() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("My Project (v2)");
        std::fs::create_dir(&root).unwrap();
        let name = suggested_repo_name(&root);
        assert_eq!(name, "My-Project--v2");
        assert_eq!(repo_name_problem(&name), None);
    }
}

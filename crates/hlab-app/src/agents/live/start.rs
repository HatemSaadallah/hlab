//! What a new session starts with: which agent it is for, and the first notices its
//! chat shows.

use hlab_core::skills::SessionSkills;
use hlab_core::types::{PermissionMode, SkillRole};

use super::ChatItem;

/// What kind of agent a session is for.
pub(super) struct Start<'a> {
    pub agent_id: &'a str,
    pub role: SkillRole,
    pub permission_mode: PermissionMode,
    pub system_prompt: String,
}

/// The chat's first lines: how the session started, and chosen skills it lacks.
pub(super) fn start_notices(started: String, skills: &SessionSkills) -> Vec<ChatItem> {
    let mut notices = vec![ChatItem::Notice {
        text: started,
        error: false,
    }];
    if !skills.missing.is_empty() {
        let names: Vec<String> = skills.missing.iter().map(|id| id.name.clone()).collect();
        notices.push(ChatItem::Notice {
            text: format!(
                "Skills chosen for this agent are not installed, so it works without them: {}.",
                names.join(", ")
            ),
            error: true,
        });
    }
    notices
}

#[cfg(test)]
mod tests {
    use hlab_core::skills::SkillId;

    use super::*;

    #[test]
    fn chosen_skills_that_are_not_installed_are_named_in_the_chat() {
        let skills = SessionSkills {
            missing: vec![SkillId::new("superpowers", "brainstorming")],
            ..SessionSkills::default()
        };
        let chat = start_notices("Started.".into(), &skills);
        assert!(matches!(
            &chat[1],
            ChatItem::Notice { text, error: true } if text.ends_with("without them: brainstorming.")
        ));
        assert_eq!(
            start_notices("Started.".into(), &SessionSkills::default()).len(),
            1
        );
    }
}

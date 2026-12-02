//! Which kind of agent a set of skills is for: the lead, the planner, the agents doing
//! substep work, or the independent checker.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillRole {
    Lead,
    Planner,
    Substeps,
    Checker,
}

impl SkillRole {
    pub const ALL: [SkillRole; 4] = [
        SkillRole::Lead,
        SkillRole::Planner,
        SkillRole::Substeps,
        SkillRole::Checker,
    ];

    /// The key under `[skills]` in `.hlab/hlab.toml`, and the role's folder name.
    pub fn as_str(self) -> &'static str {
        match self {
            SkillRole::Lead => "lead",
            SkillRole::Planner => "planner",
            SkillRole::Substeps => "substeps",
            SkillRole::Checker => "checker",
        }
    }

    /// The role as the researcher knows it.
    pub fn label(self) -> &'static str {
        match self {
            SkillRole::Lead => "Lead",
            SkillRole::Planner => "Planner",
            SkillRole::Substeps => "Substep agents",
            SkillRole::Checker => "Checker",
        }
    }
}

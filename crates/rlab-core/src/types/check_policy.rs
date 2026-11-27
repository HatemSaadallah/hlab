//! How the verdicts of several checkers combine.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CheckPolicy {
    #[default]
    All,
    Any,
    Majority,
}

impl CheckPolicy {
    pub fn passes(self, passed: usize, total: usize) -> bool {
        match self {
            CheckPolicy::All => passed == total && total > 0,
            CheckPolicy::Any => passed > 0,
            CheckPolicy::Majority => passed * 2 > total,
        }
    }
}

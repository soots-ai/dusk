//! What starting a procedure takes from a pack: what is asked and what the procedure is made of,
//! with every text in each language of the pack.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A text in each language that has it, by the code of the language.
pub(crate) type Words = BTreeMap<String, String>;

#[derive(Debug, Default)]
pub(crate) struct Outline {
    /// The version of the pack that the rest was read from.
    pub version: String,
    /// How many procedures from the pack can be active at once. None: as many as wanted.
    pub max_active: Option<i64>,
    /// The questions of `intake.toml`, in its order.
    pub questions: Vec<Question>,
    pub plan: Plan,
}

/// The phases and the work packages, in the order of the file.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(crate) struct Plan {
    pub phases: Vec<Phase>,
    pub work_packages: Vec<WorkPackage>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Phase {
    pub id: String,
    pub title: Words,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct WorkPackage {
    pub id: String,
    pub phase: Option<String>,
    pub title: Words,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Question {
    pub id: String,
    /// `yes_no`, `text` or `choice`.
    #[serde(skip)]
    pub answer: String,
    pub text: Words,
    pub help: Words,
    /// A short name for a list of answers.
    pub label: Words,
    pub options: Vec<Choice>,
}

/// One answer of a choice.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Choice {
    pub id: String,
    pub text: Words,
}

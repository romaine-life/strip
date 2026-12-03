//! Guidance checks (AGT-25) and find-the-problem reviews (AGT-38) (check.go).

use gojson::go_struct;

use crate::gostr;
use crate::strip::{Model, Store};
use crate::{Error, omit};

go_struct! {
    /// A guidance check (AGT-25): Nelson asked from the Supervisor tab for a fresh agent to
    /// go through his guidance on the agent's last question. Only the latest is kept.
    pub struct Check as "strip.Check" {
        pub id: String = "id" as "string",
        /// PROBLEM_CHECK for a find-the-problem review (AGT-38); empty is a proposed
        /// architecture review.
        #[serde(skip_serializing_if = "String::is_empty")]
        pub kind: String = "kind" as "string",
        pub started: i64 = "started" as "int64",
        #[serde(skip_serializing_if = "omit::i64")]
        pub pid: i64 = "pid" as "int",
        #[serde(skip_serializing_if = "omit::bool")]
        pub running: bool = "running" as "bool",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub step: String = "step" as "string",
        #[serde(skip_serializing_if = "omit::i64")]
        pub steps: i64 = "steps" as "int",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub checker: String = "checker" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub dir: String = "dir" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub answer: String = "answer" as "string",
        #[serde(skip_serializing_if = "omit::bool")]
        pub delivered: bool = "delivered" as "bool",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub error: String = "error" as "string",
        #[serde(skip_serializing_if = "omit::bool")]
        pub stopped: bool = "stopped" as "bool",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub choice: String = "choice" as "string",
    }
}

/// What the checker is told: the guidance is the app's, released with it.
pub const CHECK_GUIDANCE: &str = include_str!("../../check.md");

/// What the find-the-problem checker is told.
pub const PROBLEM_GUIDANCE: &str = include_str!("../../problem.md");

/// A find-the-problem review's Kind (AGT-38).
pub const PROBLEM_CHECK: &str = "problem";

/// Fills the guidance in with the question and where it was asked.
pub fn check_prompt(reply: &str, transcript: &str, repo: &str, ticket: &str) -> String {
    fill_check(CHECK_GUIDANCE, reply, transcript, repo, ticket)
}

/// Fills the find-the-problem guidance in as check_prompt does.
pub fn problem_prompt(reply: &str, transcript: &str, repo: &str, ticket: &str) -> String {
    fill_check(PROBLEM_GUIDANCE, reply, transcript, repo, ticket)
}

impl Check {
    /// The checker's prompt for its kind.
    pub fn prompt(&self, reply: &str, transcript: &str, repo: &str, ticket: &str) -> String {
        if self.kind == PROBLEM_CHECK {
            return problem_prompt(reply, transcript, repo, ticket);
        }
        check_prompt(reply, transcript, repo, ticket)
    }

    /// How the tab, the history and the work package name its kind.
    pub fn name(&self) -> &'static str {
        if self.kind == PROBLEM_CHECK {
            return "Find the problem review";
        }
        "Proposed architecture review"
    }
}

fn fill_check(guidance: &str, reply: &str, transcript: &str, repo: &str, ticket: &str) -> String {
    let ticket = if ticket.is_empty() { "none" } else { ticket };
    gostr::replace_each(
        guidance,
        &[
            ("{reply}", reply),
            ("{transcript}", transcript),
            ("{repo}", repo),
            ("{ticket}", ticket),
        ],
    )
}

/// The part of a find-the-problem answer written to the agent: what follows its "## For the
/// agent" heading, or nothing when the checker found nothing wrong.
pub fn for_agent(answer: &str) -> String {
    let lines: Vec<&str> = answer.split('\n').collect();
    for (i, line) in lines.iter().enumerate() {
        if gostr::equal_fold(line.trim(), "## For the agent") {
            return lines[i + 1..].join("\n").trim().to_string();
        }
    }
    String::new()
}

/// Refuses a second check while one runs.
pub const ERR_CHECK_RUNNING: &str = "a check is already running: stop it first";

impl Store {
    /// Records a new check as running, replacing a finished one.
    pub fn start_check(&self, c: &Check) -> Result<(), Error> {
        self.update(|m| {
            if m.check.as_ref().is_some_and(|c| c.running) {
                return Err(Error(ERR_CHECK_RUNNING.into()));
            }
            let mut c = c.clone();
            c.running = true;
            m.check = Some(c);
            Ok(())
        })
    }

    /// Changes check id, if it is still the conversation's latest, and says whether it was.
    pub fn change_check(
        &self,
        id: &str,
        mut change: impl FnMut(&mut Check, &mut Model),
    ) -> Result<bool, Error> {
        let mut found = false;
        self.update(|m| {
            if m.check.as_ref().is_none_or(|c| c.id != id) {
                return Ok(());
            }
            found = true;
            let mut c = m.check.take().unwrap_or_default();
            change(&mut c, m);
            if m.check.is_none() {
                m.check = Some(c);
            }
            Ok(())
        })?;
        Ok(found)
    }
}

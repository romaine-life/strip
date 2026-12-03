//! Proposed architecture reviews (AGT-56) (review.go).

use gojson::go_struct;

use crate::gostr;
use crate::strip::{Model, Store};
use crate::{Error, omit};

go_struct! {
    /// A proposed architecture review (AGT-56): the agent hands its proposal to `tmux-strip
    /// review`, which runs a fresh, read-only reviewer over Nelson's guidance and gives the
    /// agent the answer.
    pub struct Review as "strip.Review" {
        pub id: String = "id" as "string",
        /// When the agent asked; Ended when the reviewer answered, failed or was stopped,
        /// zero while it runs.
        pub started: i64 = "started" as "int64",
        #[serde(skip_serializing_if = "omit::i64")]
        pub ended: i64 = "ended" as "int64",
        /// The `tmux-strip review` waiting on the reviewer, while it runs; Reviewer is the
        /// reviewer's claude, for Stop.
        #[serde(skip_serializing_if = "omit::i64")]
        pub pid: i64 = "pid" as "int",
        #[serde(skip_serializing_if = "omit::i64")]
        pub reviewer: i64 = "reviewer" as "int",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub step: String = "step" as "string",
        #[serde(skip_serializing_if = "omit::i64")]
        pub steps: i64 = "steps" as "int",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub dir: String = "dir" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub repo: String = "repo" as "string",
        pub proposal: String = "proposal" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub answer: String = "answer" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub error: String = "error" as "string",
        #[serde(skip_serializing_if = "omit::bool")]
        pub stopped: bool = "stopped" as "bool",
    }
}

impl Review {
    /// The reviewer hasn't finished: no answer, failure or stop is recorded, and the
    /// `tmux-strip review` waiting on it is still there to record one.
    pub fn running(&self) -> bool {
        self.ended == 0 && crate::alive(self.pid)
    }

    /// The review never finished: whatever ran `tmux-strip review` ended it first.
    pub fn abandoned(&self) -> bool {
        self.ended == 0 && !crate::alive(self.pid)
    }

    /// The answer's first line, which the guidance makes its verdict.
    pub fn verdict(&self) -> String {
        let answer = self.answer.trim();
        let line = answer.split_once('\n').map_or(answer, |(l, _)| l);
        line.trim().trim_matches(['*', '#']).trim().to_string()
    }
}

/// What the reviewer is told, released with the app.
pub const REVIEW_GUIDANCE: &str = include_str!("../../review.md");

/// Fills the guidance in with the proposal and where it was made.
pub fn review_prompt(proposal: &str, transcript: &str, repo: &str, ticket: &str) -> String {
    let ticket = if ticket.is_empty() { "none" } else { ticket };
    let transcript = if transcript.is_empty() {
        "none"
    } else {
        transcript
    };
    gostr::replace_each(
        REVIEW_GUIDANCE,
        &[
            ("{proposal}", proposal),
            ("{transcript}", transcript),
            ("{repo}", repo),
            ("{ticket}", ticket),
        ],
    )
}

/// The strip's range for the reviews part, which opens their view.
pub const REVIEWS_RANGE: &str = "reviews";

/// The reviews part's icon: a compass.
pub(crate) const REVIEW_ICON: &str = "\u{1F9ED}";

/// The part's colour while a reviewer runs.
const REVIEW_RUNNING: &str = "#FFCC66";

impl Model {
    /// The strip's reviews part: its icon and how many reviews the agent asked for, amber
    /// while one runs, nothing before the first.
    pub fn review_line(&self) -> String {
        if self.reviews.is_empty() {
            return String::new();
        }
        let colour = if self.reviews.iter().any(Review::running) {
            REVIEW_RUNNING
        } else {
            "default"
        };
        format!(
            "#[range=user|{REVIEWS_RANGE},fg={colour}]{REVIEW_ICON} {}#[norange,fg=default]",
            self.reviews.len()
        )
    }

    /// Review id, if the conversation has it.
    pub fn find_review(&self, id: &str) -> Option<Review> {
        self.reviews.iter().find(|r| r.id == id).cloned()
    }
}

impl Store {
    /// Records a review as running.
    pub fn start_review(&self, r: &Review) -> Result<(), Error> {
        self.update(|m| {
            let mut r = r.clone();
            r.ended = 0;
            m.reviews.push(r);
            Ok(())
        })
    }

    /// Changes review id and says whether the conversation has it.
    pub fn change_review(
        &self,
        id: &str,
        mut change: impl FnMut(&mut Review, &mut Model),
    ) -> Result<bool, Error> {
        let mut found = false;
        self.update(|m| {
            if let Some(i) = m.reviews.iter().position(|r| r.id == id) {
                found = true;
                let mut r = std::mem::take(&mut m.state.reviews[i]);
                change(&mut r, m);
                if i < m.reviews.len() {
                    m.state.reviews[i] = r;
                }
            }
            Ok(())
        })?;
        Ok(found)
    }
}

//! The strip as an at-claude window draws it (window.go).

use std::collections::BTreeMap;

use gojson::go_struct;

use crate::strip::{Model, Parts, clean, ticket_url};

go_struct! {
    /// The strip as an at-claude window draws it (`at-claude strip`, AGT-49): the window's
    /// last row, which at-claude fits to its width. Who, PR, Ticket and More are plain text;
    /// Plan, FollowUps, Reviews, Usage and CI are in tmux's style syntax, each click
    /// target a range=user|<name>. PRURL and TicketURL are what the row's copy buttons copy,
    /// empty for none. The JSON is at-claude's host.Strip.
    pub struct WindowStrip as "strip.WindowStrip" {
        #[serde(skip_serializing_if = "String::is_empty")]
        pub who: String = "who" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub plan: String = "plan" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub pr: String = "pr" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub pr_colour: String = "pr_colour" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub ticket: String = "ticket" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub more: String = "more" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub follow_ups: String = "followups" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub reviews: String = "reviews" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub usage: String = "usage" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub ci: String = "ci" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub pr_url: String = "pr_url" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub ticket_url: String = "ticket_url" as "string",
        /// Each part's tooltip, by the name of its range (ATC-271): plain text, lines split
        /// by \n, which at-claude shows above the strip while the mouse is over the part.
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub tips: BTreeMap<String, String> = "tips" as "map[string]string",
    }
}

impl Model {
    /// The links the strip's copy buttons copy: the PR it names and its work package, empty
    /// for none.
    pub fn links(&self) -> (String, String) {
        let pr = self.in_hand().map(|p| p.url).unwrap_or_default();
        let ticket = self.focus_ticket().map(ticket_url).unwrap_or_default();
        (pr, ticket)
    }
}

impl Parts {
    /// The parts as an at-claude window takes them, with the links its copy buttons copy.
    /// The plain parts are cleaned of control characters, since they hold names and titles
    /// from outside (a PR's, a person's) that the window draws as they are; so are the tips,
    /// line by line.
    pub fn for_window(&self, pr_url: &str, ticket_url: &str) -> WindowStrip {
        WindowStrip {
            who: clean(&self.who),
            plan: self.plan.clone(),
            pr: clean(&self.pr),
            pr_colour: self.pr_colour.clone(),
            ticket: clean(&self.ticket),
            more: clean(&self.more),
            follow_ups: self.follow_ups.clone(),
            reviews: self.reviews.clone(),
            usage: self.usage.clone(),
            ci: self.ci.clone(),
            pr_url: pr_url.to_string(),
            ticket_url: ticket_url.to_string(),
            tips: clean_tips(&self.tips),
        }
    }
}

/// The tips with each line cleaned of control characters.
fn clean_tips(tips: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    tips.iter()
        .map(|(name, tip)| {
            let lines: Vec<String> = tip.split('\n').map(clean).collect();
            (name.clone(), lines.join("\n"))
        })
        .collect()
}

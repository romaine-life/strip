//! What tmux's conversation footer shows, built from the records strip-owner holds, in Rust
//! as the Go package `strip` (`forgejo.romaine.life/romaine-life/strip`) beside it in this
//! repository is (ATT-101): each Claude window's bottom strip, its card and links panel, its
//! PRs' CI and delivery, follow-ups, reviews, usage and limits, and the work-package calls
//! behind them. Drawing never waits on a network request. The state's JSON is the Go's,
//! read and written through gojson, so Go and Rust tools share a conversation's records.
//!
//! - The model and the strip: [`build`], [`Model`] and its parts ([`Model::parts`],
//!   [`Parts::options`], [`Parts::for_window`]), the plan, follow-up, review, usage
//!   and CI lines, and [`legend`].
//! - The store: [`Store`], whose changes go to strip-owner through strip-protocol's call
//!   and start again when another tool saved first.
//! - Work packages: [`show_work_package`], [`set_work_package`], [`comment_work_package`],
//!   [`create_work_package`], [`relate_work_packages`], ... over the home OpenProject.
//! - [`haiku`]: a one-shot question to a small model through the Claude Code running the
//!   caller's hook (the Go's `strip/haiku`).

mod alive;
mod card;
mod check;
mod ci;
mod clock;
mod followup;
mod gostr;
pub mod haiku;
mod icons;
mod plan;
mod review;
mod session;
mod strip;
mod ticket;
mod tips;
mod usage;
mod window;
mod workpackage;
mod workpackage_more;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod compare;

pub use alive::{alive, running, set_alive};
pub use card::{Card, CardLine, CardRead, card_key, read_card};
pub use check::{
    CHECK_GUIDANCE, Check, ERR_CHECK_RUNNING, PROBLEM_CHECK, PROBLEM_GUIDANCE, check_prompt,
    for_agent, problem_prompt,
};
pub use ci::{
    CI_RANGE, CIGroup, LONG_WAIT, ci_line, ci_queued, ci_running, ci_waiting, groups, platform,
    span,
};
pub use clock::now;
pub use followup::{
    FollowUp, FollowUpRead, FollowUpRequest, drop_follow_up, file_follow_up, follow_up_name,
    follow_up_questions, follow_up_range, follow_up_url, hear_closed, parse_follow_up_range,
    read_follow_up,
};
pub use icons::{LegendEntry, LegendSection, delivery_label, legend, state_icon, state_named};
pub use plan::{Plan, Slot, mark, parse_plan, parse_slot_range, plan_text, slot_range};
pub use review::{REVIEW_GUIDANCE, REVIEWS_RANGE, Review, review_prompt};
pub use session::{
    SESSION_PROJECT_ENV, SESSION_WORK_PACKAGE_ENV, open_session_ticket, session_project,
    session_work_package,
};
pub use strip::{
    Entry, Focus, Model, Parts, State, Store, Ticket, TicketInfo, build, pr_name, state_colour,
    ticket_name, ticket_url,
};
pub use strip_protocol::Error;
pub use ticket::{
    LinearReader, OpenProjectFake, linear_tickets, read_ticket, set_open_project,
    set_read_linear_ticket,
};
pub use tips::{
    PR_RANGE, TICKET_RANGE, TIP_LINES, TIP_WIDTH, WHO_RANGE, balance_tip, ci_tip, pr_tip_lines,
    state_words, tip, usage_tip,
};
pub use usage::{
    Account, BALANCE_RANGE, Balance, Limits, MessageSpend, Report, USAGE_RANGE, Usage, Window,
    balance_line, parse_limits, usage_line,
};
pub use window::WindowStrip;
pub use workpackage::{
    Comment, Relation, WorkPackageChange, WorkPackageView, check_work_package_id,
    comment_work_package, set_work_package, show_work_package, work_package_status,
};
pub use workpackage_more::{
    FoundWorkPackage, NewProject, NewWorkPackage, OpenWorkPackage, ProjectChange, ProjectRow,
    ProjectView, Search, create_project, create_project_from, create_work_package, edit_comment,
    find_work_packages, list_projects, open_work, relate_work_packages, rename_project,
    set_project, show_project, unrelate_work_packages,
};

/// Go's omitempty, as serde's skip_serializing_if takes it.
pub(crate) mod omit {
    pub fn i64(v: &i64) -> bool {
        *v == 0
    }
    pub fn f64(v: &f64) -> bool {
        *v == 0.0
    }
    pub fn bool(v: &bool) -> bool {
        !*v
    }
    pub fn raw(v: &gojson::RawMessage) -> bool {
        v.0.is_none()
    }
    pub fn empty_list<T>(v: &Option<Vec<T>>) -> bool {
        v.as_ref().is_none_or(Vec::is_empty)
    }
}

/// Go's wording of an operating system error: its message, without Rust's "(os error N)".
pub(crate) fn os_text(e: &std::io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error ") {
        Some(i) if s.ends_with(')') => s[..i].to_string(),
        _ => s,
    }
}

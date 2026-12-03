//! The conversation's state as the strip keeps it, the model built from the records, the
//! store that changes it, and the strip's parts (strip.go).

use std::collections::{BTreeMap, HashSet};

use gojson::go_struct;
use strip_protocol::{
    Bytes, CILoad, Conversation, ConversationRef, Note, SaveRequest, gostr as pgostr,
};

use crate::agents::Agent;
use crate::card::Card;
use crate::check::Check;
use crate::followup::FollowUp;
use crate::icons::{OFFLINE_ICON, PR_ICON, TICKET_ICON, WHO_ICON, delivery_label, state_icon};
use crate::plan::Plan;
use crate::review::Review;
use crate::usage::{Balance, Limits, Usage};
use crate::{Error, gostr, omit};

go_struct! {
    /// Who and what the conversation is for.
    pub struct Focus as "strip.Focus" {
        #[serde(skip_serializing_if = "String::is_empty")]
        pub person: String = "person" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub team: String = "team" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub ticket: String = "ticket" as "string",
    }
}

go_struct! {
    /// A work package's details as OpenProject gave them: the Go's anonymous Info.
    pub struct TicketInfo as "struct { Status string \"json:\\\"status\\\"\"; Priority string \"json:\\\"priority,omitempty\\\"\"; Project string \"json:\\\"project,omitempty\\\"\"; Assignee string \"json:\\\"assignee\\\"\"; Description string \"json:\\\"description\\\"\" }" {
        pub status: String = "status" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub priority: String = "priority" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub project: String = "project" as "string",
        pub assignee: String = "assignee" as "string",
        pub description: String = "description" as "string",
    }
}

go_struct! {
    /// A work package the conversation named or set.
    pub struct Ticket as "strip.Ticket" {
        pub id: String = "id" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub key: String = "key" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub title: String = "title" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub url: String = "url" as "string",
        pub seen: i64 = "seen" as "int64",
        #[serde(skip_serializing_if = "omit::bool")]
        pub is_cleared: bool = "isCleared" as "bool",
        /// Go's omitempty leaves a struct in, so it is always written.
        pub info: TicketInfo = "info" as "struct { Status string \"json:\\\"status\\\"\"; Priority string \"json:\\\"priority,omitempty\\\"\"; Project string \"json:\\\"project,omitempty\\\"\"; Assignee string \"json:\\\"assignee\\\"\"; Description string \"json:\\\"description\\\"\" }",
    }
}

go_struct! {
    /// One line of the conversation's history.
    pub struct Entry as "strip.Entry" {
        pub at: i64 = "at" as "int64",
        pub text: String = "text" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub url: String = "url" as "string",
    }
}

impl Eq for Entry {}
impl std::hash::Hash for Entry {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (self.at, &self.text, &self.url).hash(h)
    }
}

go_struct! {
    /// What the strip keeps of a conversation: the records' State, kept whole.
    pub struct State as "strip.State" {
        pub focus: Focus = "focus" as "strip.Focus",
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub tickets: Vec<Ticket> = "tickets" as "[]strip.Ticket",
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub history: Vec<Entry> = "history" as "[]strip.Entry",
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub cleared: BTreeMap<String, i64> = "cleared" as "map[string]int64",
        #[serde(skip_serializing_if = "omit::i64")]
        pub transcript_read: i64 = "transcriptRead" as "int64",
        /// Go's omitzero: left out while every field is its zero.
        #[serde(skip_serializing_if = "Card::is_zero")]
        pub card: Card = "card" as "strip.Card",
        #[serde(skip_serializing_if = "Option::is_none")]
        pub plan: Option<Plan> = "plan" as "*strip.Plan",
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub follow_ups: Vec<FollowUp> = "followUps" as "[]strip.FollowUp",
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub agents: Vec<Agent> = "agents" as "[]strip.Agent",
        #[serde(skip_serializing_if = "Option::is_none")]
        pub usage: Option<Usage> = "usage" as "*strip.Usage",
        /// The conversation's own work package, by key, when work-item-management set
        /// closed it since the person's last message (ATC-106).
        #[serde(skip_serializing_if = "String::is_empty")]
        pub closed: String = "closed" as "string",
        #[serde(skip_serializing_if = "Option::is_none")]
        pub check: Option<Check> = "check" as "*strip.Check",
        /// The proposed architecture reviews the agent ran (AGT-56), oldest first.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub reviews: Vec<Review> = "reviews" as "[]strip.Review",
    }
}

/// A conversation as the strip draws it: its state, its PRs, and what strip-owner reads for
/// every conversation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub state: State,
    /// The PRs the strip lists: those not dismissed since they last changed.
    pub prs: Vec<Note>,
    /// Every PR of the conversation, dismissed included.
    pub(crate) all: Vec<Note>,
    /// PRs outside the conversation its side panel shows: one opened from merge-queue's
    /// line, and those ahead of the shown PR in it (beyond).
    pub others: Vec<Note>,
    /// The account's usage windows, from strip-owner's newest reading (ATC-96).
    pub limits: Option<Limits>,
    /// Forgejo's CI load, from strip-owner's newest reading (AGT-43).
    pub ci: Option<CILoad>,
    /// The API key's prepaid credit, from strip-owner's newest reading (SES-397).
    pub balance: Option<Balance>,
}

impl std::ops::Deref for Model {
    type Target = State;
    fn deref(&self) -> &State {
        &self.state
    }
}

impl std::ops::DerefMut for Model {
    fn deref_mut(&mut self) -> &mut State {
        &mut self.state
    }
}

/// Where a conversation's records are: Home is the caller's state folder; Session and
/// Agent name the conversation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Store {
    pub home: String,
    pub session: String,
    pub agent: String,
}

/// `^[a-zA-Z0-9_-]{1,128}$`
fn session_ok(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Store {
    pub fn new(
        home: impl Into<String>,
        session: impl Into<String>,
        agent: impl Into<String>,
    ) -> Store {
        Store {
            home: home.into(),
            session: session.into(),
            agent: agent.into(),
        }
    }

    /// The conversation's key in the records.
    pub fn id(&self) -> Result<String, Error> {
        if !session_ok(&self.session) || (self.agent != "claude" && self.agent != "codex") {
            return Err(Error(
                "a Claude or Codex conversation id is required".into(),
            ));
        }
        Ok(format!("{}-{}", self.agent, self.session))
    }

    fn read(&self) -> Result<Conversation, Error> {
        let id = self.id()?;
        let mut c = Conversation::default();
        strip_protocol::call(
            "conversation",
            &ConversationRef {
                id,
                session: self.session.clone(),
            },
            &mut c,
        )?;
        Ok(c)
    }

    /// The conversation as the owner holds it; with no conversation or no answer, an empty
    /// one.
    pub fn load(&self) -> Model {
        match self.read() {
            Ok(c) => build(&c),
            Err(_) => build(&Conversation::default()),
        }
    }

    /// Changes the conversation against what it holds now, starting again if someone else
    /// saved first, so two tools can't undo each other.
    pub(crate) fn update(
        &self,
        mut change: impl FnMut(&mut Model) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let id = self.id()?;
        for _ in 0..50 {
            let c = self.read()?;
            let mut m = build(&c);
            change(&mut m)?;
            let state = gojson::marshal(&m.state).map_err(|e| Error(e.to_string()))?;
            let mut saved = false;
            strip_protocol::call(
                "save",
                &SaveRequest {
                    id: id.clone(),
                    version: c.version,
                    state: Bytes::new(state),
                },
                &mut saved,
            )?;
            if saved {
                return Ok(());
            }
        }
        Err(Error(format!("conversation {id} kept changing")))
    }

    /// Caches a details request's ticket data against the current state, not the
    /// pre-request snapshot: the request may finish after the agent changed focus.
    pub fn cache_ticket(&self, ticket: &Ticket) -> Result<(), Error> {
        self.update(|m| {
            for current in m.tickets.iter_mut() {
                if current.id == ticket.id {
                    current.key = ticket.key.clone();
                    current.title = ticket.title.clone();
                    current.info = ticket.info.clone();
                }
            }
            Ok(())
        })
    }

    /// Sets the focus's person, team or ticket, and with ticket, files it.
    pub fn set(
        &self,
        fields: &BTreeMap<String, String>,
        ticket: Option<&Ticket>,
    ) -> Result<(), Error> {
        self.update(|m| {
            let before = m.focus.clone();
            for (key, value) in fields {
                match key.as_str() {
                    "person" => m.focus.person = value.clone(),
                    "team" => m.focus.team = value.clone(),
                    "ticket" => m.focus.ticket = value.clone(),
                    _ => {}
                }
            }
            if let Some(ticket) = ticket {
                m.focus.ticket = ticket.id.clone();
                let asked = fields.get("ticket").cloned().unwrap_or_default();
                m.state.put_ticket(&asked, ticket.clone());
            }
            if before != m.focus {
                let text = format!(
                    "Focus: {} · {} · {}",
                    m.focus.team, m.focus.person, m.focus.ticket
                );
                m.history.insert(
                    0,
                    Entry {
                        at: crate::clock::now().timestamp().as_second(),
                        text,
                        url: String::new(),
                    },
                );
            }
            m.history.truncate(300);
            Ok(())
        })
    }

    /// Dismisses a ticket (by its number, key or URL) or a PR (by its URL).
    pub fn clear(&self, part: &str, url: &str) -> Result<(), Error> {
        self.update(|m| {
            let now = crate::clock::now().timestamp().as_second();
            if part == "ticket" {
                let focus = m.focus.ticket.clone();
                let mut unfocus = false;
                for t in m.state.tickets.iter_mut() {
                    if t.id == url || t.key == url || ticket_url(t) == url {
                        t.is_cleared = true;
                        if focus == t.id || focus == t.key {
                            unfocus = true;
                        }
                    }
                }
                if unfocus {
                    m.focus.ticket = String::new();
                }
            } else {
                m.cleared.insert(url.to_string(), now);
            }
            m.history.insert(
                0,
                Entry {
                    at: now,
                    text: format!("Cleared {url}"),
                    url: String::new(),
                },
            );
            Ok(())
        })
    }
}

/// The model of a conversation as the records hold it.
pub fn build(c: &Conversation) -> Model {
    let mut m = Model {
        state: State {
            focus: Focus {
                person: "nelson".into(),
                ..Focus::default()
            },
            ..State::default()
        },
        ..Model::default()
    };
    if let Some(raw) = &c.state.0
        && let Ok(saved) = gojson::unmarshal::<State>(raw)
    {
        m.state = saved;
    }
    let prs = c.prs.clone().unwrap_or_default();
    for n in &prs {
        if m.cleared.get(&n.url).copied().unwrap_or(0) < n.updated {
            m.prs.push(n.clone());
        }
    }
    m.all = prs;
    for n in c.history.iter().flatten() {
        m.state.history.push(Entry {
            at: n.updated,
            text: format!("{} · {} · {}", pr_name(n), n.state, n.detail),
            url: n.url.clone(),
        });
    }
    gostr::sort_stable(&mut m.state.history, |a, b| a.at > b.at);
    let mut seen = HashSet::new();
    m.state.history.retain(|e| seen.insert(e.clone()));
    m.state.history.truncate(300);
    m
}

/// How far beyond follows merge-queue's links, should they ever loop.
const LINE_LIMIT: usize = 50;

impl Model {
    /// The PR at url among the conversation's and others.
    pub fn find(&self, url: &str) -> Option<Note> {
        self.prs
            .iter()
            .chain(self.others.iter())
            .find(|n| n.url == url)
            .cloned()
    }

    /// What the side panel's view of the PR at link needs from outside the conversation,
    /// looked up in the records: that PR, if the conversation doesn't hold it, and each PR
    /// ahead of it in merge-queue's line. missing are those with no read of their checks
    /// yet, the first one the records lack ending the line there.
    pub fn beyond(
        &self,
        link: &str,
        mut lookup: impl FnMut(&str) -> Option<Note>,
    ) -> (Vec<Note>, Vec<String>) {
        let (mut others, mut missing) = (Vec::new(), Vec::new());
        let mut seen = HashSet::new();
        let mut url = link.to_string();
        while !url.is_empty() && !seen.contains(&url) && seen.len() < LINE_LIMIT {
            seen.insert(url.clone());
            let mut found = self.prs.iter().rev().find(|p| p.url == url).cloned();
            if found.is_none()
                && let Some(n) = lookup(&url)
            {
                others.push(n.clone());
                found = Some(n);
            }
            if found.as_ref().is_none_or(|n| n.head.is_empty()) {
                missing.push(url.clone());
            }
            let Some(n) = found else { break };
            url = n.ahead;
        }
        (others, missing)
    }

    /// Says what the strip shows; offline marks a PR whose state may be behind, because the
    /// owner can't hear Forgejo.
    pub fn parts(&self, offline: bool) -> Parts {
        self.parts_at(offline, &crate::clock::now())
    }

    pub(crate) fn parts_at(&self, offline: bool, now: &jiff::Zoned) -> Parts {
        let mut who = if self.focus.person.is_empty() {
            "nelson".to_string()
        } else {
            self.focus.person.clone()
        };
        if !self.focus.team.is_empty() {
            who = format!("{} · {who}", self.focus.team);
        }
        let who = format!("{WHO_ICON} {who}");
        let (mut pr_label, mut pr_colour) = (format!("{PR_ICON} —"), "#8A9199".to_string());
        if self.plan.is_some() {
            // A plan with nothing opened yet says so with its glyphs alone.
            pr_label = String::new();
        }
        let in_hand = self.in_hand();
        if let Some(p) = &in_hand {
            pr_label = format!("{PR_ICON} {} {}", pr_name(p), state_icon(&p.state));
            pr_colour = state_colour(&p.state).to_string();
            if !p.delivery.is_empty() {
                pr_label = format!("{PR_ICON} {} {}", pr_name(p), delivery_label(p));
                pr_colour = state_colour("delivering").to_string();
            }
            if offline && !p.host.is_empty() && !p.done() {
                pr_label = format!("{pr_label} {OFFLINE_ICON}");
            }
        }
        let mut ticket_label = "—".to_string();
        for t in &self.tickets {
            if !t.is_cleared && (t.id == self.focus.ticket || t.key == self.focus.ticket) {
                ticket_label = ticket_name(t);
                break;
            }
        }
        if ticket_label == "—" && !self.focus.ticket.is_empty() {
            ticket_label = self.focus.ticket.clone();
        }
        let ticket_label = format!("{TICKET_ICON} {ticket_label}");
        let extra =
            self.prs.len() as i64 + self.tickets.iter().filter(|t| !t.is_cleared).count() as i64;
        let more = if extra > 2 {
            format!("+{} ›", extra - 2)
        } else {
            "›".to_string()
        };
        Parts {
            who,
            plan: self.plan_line(),
            pr: pr_label,
            pr_colour,
            ticket: ticket_label,
            more,
            follow_ups: self.follow_up_line(),
            reviews: self.review_line(),
            agents: self.agent_line(),
            usage: crate::usage::usage_line(
                self.usage.as_ref(),
                self.limits.as_ref(),
                self.balance.as_ref(),
                now,
            ),
            ci: crate::ci::ci_line(self.ci.as_ref(), now, offline),
            has_pr: in_hand.is_some(),
            has_focus: !self.focus.ticket.is_empty(),
        }
    }
}

impl State {
    /// Files got in place of the row it was asked for by and any row already holding its
    /// number or project-based ID, so one named both ways is listed once.
    pub(crate) fn put_ticket(&mut self, asked: &str, got: Ticket) {
        let mut kept = Vec::with_capacity(self.tickets.len() + 1);
        let mut found = false;
        for t in self.tickets.drain(..) {
            if t.id != asked && t.id != got.id && (got.key.is_empty() || t.key != got.key) {
                kept.push(t);
            } else if !found {
                kept.push(got.clone());
                found = true;
            }
        }
        if !found {
            kept.push(got.clone());
        }
        self.tickets = kept;
        if self.focus.ticket == asked {
            self.focus.ticket = got.id;
        }
    }
}

/// A ticket as the strip names it: its project-based ID, else its number.
pub fn ticket_name(t: &Ticket) -> String {
    if !t.key.is_empty() {
        return t.key.clone();
    }
    if t.id.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return format!("#{}", t.id);
    }
    t.id.clone()
}

/// A ticket's page.
pub fn ticket_url(t: &Ticket) -> String {
    if !t.url.is_empty() {
        return t.url.clone();
    }
    if t.key.is_empty() {
        return format!("{}/work_packages/{}", authclient::OPENPROJECT_URL, t.id);
    }
    format!("{}/wp/{}", authclient::OPENPROJECT_URL, t.key)
}

/// A PR as the strip names it: its repo's last element and its number.
pub fn pr_name(p: &Note) -> String {
    format!("{} {}", gostr::file_base(&p.repo), p.ref_())
}

/// Each control character a space.
pub(crate) fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// A PR state's colour on the strip and the panel.
pub fn state_colour(state: &str) -> &'static str {
    match state {
        "CI failed" => "#F07178",
        "APPROVED" => "#AAD94C",
        "changes req." | "conflict" => "#D2A6FF",
        "merged" | "closed" | "draft" => "#8A9199",
        _ => "#FFB454",
    }
}

/// What a conversation's strip says. tmux's footer format fits it to the pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub who: String,
    pub plan: String,
    pub pr: String,
    pub pr_colour: String,
    pub ticket: String,
    pub more: String,
    pub follow_ups: String,
    pub reviews: String,
    pub agents: String,
    pub usage: String,
    pub ci: String,
    pub has_pr: bool,
    pub has_focus: bool,
}

impl Parts {
    /// The pane options tmux's footer format reads, for a Claude with no at-claude window
    /// around it. Values keep # escaped, since the format expands them, except the plan,
    /// follow-up, agent, usage and CI lines', which are style, fixed words and glyphs.
    pub fn options(&self) -> Vec<(&'static str, String)> {
        let flag = |on: bool| if on { "1".to_string() } else { String::new() };
        vec![
            ("@strip-who", escaped(&self.who)),
            ("@strip-plan", self.plan.clone()),
            ("@strip-pr", escaped(&self.pr)),
            ("@strip-pr-colour", self.pr_colour.clone()),
            ("@strip-ticket", escaped(&self.ticket)),
            ("@strip-more", escaped(&self.more)),
            ("@strip-pr-url", flag(self.has_pr)),
            ("@strip-focus-ticket", flag(self.has_focus)),
            ("@strip-followups", self.follow_ups.clone()),
            ("@strip-reviews", self.reviews.clone()),
            ("@strip-agents", self.agents.clone()),
            ("@strip-usage", self.usage.clone()),
            ("@strip-ci", self.ci.clone()),
        ]
    }
}

fn escaped(s: &str) -> String {
    clean(s).replace('#', "##")
}

/// Go's `path.Base`, re-exported for the modules that name a repo by it.
pub(crate) fn path_base(p: &str) -> String {
    pgostr::path_base(p)
}

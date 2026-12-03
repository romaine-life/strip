//! The plan: the PRs a conversation means to open, as signed off (plan.go).

use gojson::go_struct;
use strip_protocol::{
    CHECK_FAILED, Note, STAGE_APPLY, STAGE_CLUSTER, STAGE_DOWNSTREAM, STAGE_INSTALL,
};

use crate::strip::{Entry, Model, Store};
use crate::{Error, gostr};

go_struct! {
    /// The PRs a conversation means to open, as signed off: steps one after another, each
    /// step's PRs side by side, each named by its repo. Before is the PRs already finished
    /// when the plan began, which belong to earlier work and fill nothing.
    pub struct Plan as "strip.Plan" {
        /// None is Go's nil, written as null.
        pub steps: Option<Vec<Vec<String>>> = "steps" as "[][]string",
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub before: Vec<String> = "before" as "[]string",
    }
}

impl Plan {
    /// The plan's steps, none for nil.
    pub fn steps(&self) -> &[Vec<String>] {
        self.steps.as_deref().unwrap_or_default()
    }
}

/// One PR of the plan: its repo, and the PR once opened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slot {
    pub repo: String,
    pub pr: Option<Note>,
}

/// `^[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)?$`
pub(crate) fn repo_ok(s: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    };
    match s.split_once('/') {
        Some((a, b)) => part(a) && part(b),
        None => part(s),
    }
}

/// Reads `tmux-strip plan`'s arguments: one per step, a step's repos joined by +.
pub fn parse_plan(args: &[String]) -> Result<Vec<Vec<String>>, Error> {
    let mut steps = Vec::new();
    for arg in args {
        let mut step = Vec::new();
        for repo in arg.split('+') {
            if !repo_ok(repo) {
                return Err(Error(format!(
                    "{} is not a repo name, in {}",
                    gostr::quote(repo),
                    gostr::quote(arg)
                )));
            }
            step.push(repo.to_string());
        }
        steps.push(step);
    }
    Ok(steps)
}

/// A plan as its history entry says it.
pub fn plan_text(steps: &[Vec<String>]) -> String {
    steps
        .iter()
        .map(|step| {
            if step.len() > 1 {
                format!("({})", step.join(" + "))
            } else {
                step[0].clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" → ")
}

fn same_repo(full: &str, name: &str) -> bool {
    full == name || crate::strip::path_base(full) == name
}

/// Orders PRs by when they were opened; a record no full read has filled in yet goes by its
/// number within its repo.
fn opened_before(a: &Note, b: &Note) -> bool {
    if a.opened != 0 && b.opened != 0 && a.opened != b.opened {
        return a.opened < b.opened;
    }
    a.number < b.number
}

impl Model {
    /// The plan with each PR in its place. With no plan, every PR the strip lists is a step
    /// of its own, in the order they were opened.
    pub fn slots(&self) -> Vec<Vec<Slot>> {
        let mut candidates: Vec<Note> = match &self.plan {
            None => self.prs.clone(),
            Some(plan) => self
                .all
                .iter()
                .filter(|n| !plan.before.contains(&n.key()))
                .cloned()
                .collect(),
        };
        gostr::sort_stable(&mut candidates, opened_before);
        let mut used = vec![false; candidates.len()];
        let mut steps = Vec::new();
        if let Some(plan) = &self.plan {
            for step in plan.steps() {
                let mut row = Vec::new();
                for repo in step {
                    let mut s = Slot {
                        repo: repo.clone(),
                        pr: None,
                    };
                    if let Some(i) = (0..candidates.len())
                        .find(|&i| !used[i] && same_repo(&candidates[i].repo, repo))
                    {
                        used[i] = true;
                        s.pr = Some(candidates[i].clone());
                    }
                    row.push(s);
                }
                steps.push(row);
            }
        }
        for (i, c) in candidates.iter().enumerate() {
            if !used[i] && self.cleared.get(&c.url).copied().unwrap_or(0) < c.updated {
                steps.push(vec![Slot {
                    repo: c.repo.clone(),
                    pr: Some(c.clone()),
                }]);
            }
        }
        steps
    }

    /// The plan's nth slot, counting along the line, as the strip's click on it names it;
    /// none when the plan has no such slot.
    pub fn slot(&self, n: i64) -> Option<Slot> {
        if n < 0 {
            return None;
        }
        let mut n = n as usize;
        for step in self.slots() {
            if n < step.len() {
                return Some(step[n].clone());
            }
            n -= step.len();
        }
        None
    }

    /// The PR the strip names: with a plan, its newest-touched PR, none while nothing in it
    /// is opened; with none, the conversation's newest.
    pub fn in_hand(&self) -> Option<Note> {
        if self.plan.is_none() {
            return self.prs.first().cloned();
        }
        let mut newest: Option<Note> = None;
        for step in self.slots() {
            for s in step {
                if let Some(pr) = s.pr
                    && newest.as_ref().is_none_or(|n| pr.updated > n.updated)
                {
                    newest = Some(pr);
                }
            }
        }
        newest
    }

    /// Every slot holds a PR that has nothing more to do.
    fn finished(&self) -> bool {
        self.slots().iter().flatten().all(|s| {
            s.pr.as_ref()
                .is_some_and(|p| p.done() && p.delivery.is_empty() && !p.releasing())
        })
    }

    /// The plan as the strip draws it, in tmux's style syntax: ─ between steps, a step's PRs
    /// side by side in brackets, ◌ for one not opened yet, and the PR the strip names
    /// underlined. Each glyph is a range of its own, so a click on it opens that slot.
    pub fn plan_line(&self) -> String {
        let steps = self.slots();
        if steps.is_empty() {
            return String::new();
        }
        let in_hand = self.in_hand().map(|p| p.key()).unwrap_or_default();
        let mut n = 0;
        let mut b = String::new();
        let link = |b: &mut String, s: &str| b.push_str(&format!("#[fg={PLAN_LINK}]{s}"));
        for (i, step) in steps.iter().enumerate() {
            if i > 0 {
                link(&mut b, "─");
            }
            if step.len() > 1 {
                link(&mut b, "(");
            }
            for (j, s) in step.iter().enumerate() {
                if j > 0 {
                    b.push(' ');
                }
                let (mut glyph, colour) = match &s.pr {
                    Some(pr) => {
                        let (g, c) = mark(pr);
                        (g.to_string(), c)
                    }
                    None => ("◌".to_string(), PLAN_PLANNED),
                };
                b.push_str(&format!("#[range=user|{},fg={colour}]", slot_range(n)));
                if s.pr.as_ref().is_some_and(|p| p.key() == in_hand) {
                    glyph = format!("#[underscore]{glyph}#[nounderscore]");
                }
                b.push_str(&glyph);
                b.push_str("#[range=user|pr]");
                n += 1;
            }
            if step.len() > 1 {
                link(&mut b, ")");
            }
        }
        b.push_str("#[fg=default]");
        b
    }
}

/// The tmux range a click on the nth slot reports.
pub fn slot_range(n: i64) -> String {
    format!("slot{n}")
}

/// Go's `fmt.Sscanf(s, "%d", &n)` for what a range name holds after its word: an optional
/// sign and the decimal digits that follow, in an int's range; what comes after them is
/// left.
pub(crate) fn scan_int(s: &str) -> Option<i64> {
    let digits_from = usize::from(s.starts_with(['+', '-']));
    let end = s[digits_from..]
        .bytes()
        .position(|b| !b.is_ascii_digit() && b != b'_')
        .map_or(s.len(), |i| i + digits_from);
    let text: String = s[..end].chars().filter(|c| *c != '_').collect();
    text.parse::<i64>().ok()
}

/// The slot a click names, none for any other part of the strip.
pub fn parse_slot_range(part: &str) -> Option<i64> {
    let n = scan_int(part.strip_prefix("slot")?)?;
    (n >= 0 && slot_range(n) == part).then_some(n)
}

// The plan line's colours: a PR's stage is its glyph, and colour says only that it needs
// someone.
pub(crate) const PLAN_LINK: &str = "#8A9199";
pub(crate) const PLAN_PLANNED: &str = "#5C6773";
pub(crate) const PLAN_FAILED: &str = "#F07178";
pub(crate) const PLAN_ATTENTION: &str = "#D2A6FF";

/// A PR's glyph on the plan line and its colour: it fills as the PR goes from opened to
/// delivered, and turns to × or ! when it needs someone.
pub fn mark(n: &Note) -> (&'static str, &'static str) {
    if n.state == "closed" {
        return ("×", PLAN_LINK);
    }
    if n.state == "CI failed"
        || n.state == "merged" && n.release == CHECK_FAILED && n.delivery.is_empty() && !n.delivered
    {
        return ("×", PLAN_FAILED);
    }
    if !n.problem.is_empty() || n.state == "conflict" || n.state == "changes req." {
        return ("!", PLAN_ATTENTION);
    }
    let reaching = [STAGE_DOWNSTREAM, STAGE_CLUSTER, STAGE_APPLY, STAGE_INSTALL];
    if n.state == "merged" && reaching.contains(&n.delivery_stage.as_str()) {
        return ("◕", "default");
    }
    if n.state == "merged" && (!n.delivery.is_empty() || n.releasing()) {
        return ("◑", "default");
    }
    if n.state == "merged" {
        return ("●", "default");
    }
    if n.state == "awaiting" || n.state == "APPROVED" {
        return ("◔", "default");
    }
    ("○", "default")
}

impl Store {
    /// Replaces the conversation's plan; no steps clears it. A plan that replaces one still
    /// under way keeps its PRs, since it is the same work grown or reordered.
    pub fn set_plan(&self, steps: &[Vec<String>]) -> Result<(), Error> {
        self.update(|m| {
            let mut text = "Plan cleared".to_string();
            if steps.is_empty() {
                m.plan = None;
            } else if m.plan.is_some() && !m.finished() {
                if let Some(plan) = m.state.plan.as_mut() {
                    plan.steps = Some(steps.to_vec());
                }
                text = format!("Plan: {}", plan_text(steps));
            } else {
                let before = m.all.iter().filter(|n| n.done()).map(Note::key).collect();
                m.plan = Some(Plan {
                    steps: Some(steps.to_vec()),
                    before,
                });
                text = format!("Plan: {}", plan_text(steps));
            }
            m.history.insert(
                0,
                Entry {
                    at: crate::clock::now().timestamp().as_second(),
                    text,
                    url: String::new(),
                },
            );
            m.history.truncate(300);
            Ok(())
        })
    }
}

//! The strip's tooltips (ATC-271, tips.go and each part's tip beside its composer in the
//! Go): at-claude shows a part's tip above the strip while the mouse is over it, and a
//! click keeps it there. A tip is plain text, its lines split by \n, saying what the part
//! is and its detail; it never says what a click does, which at-claude adds itself.

use std::collections::BTreeMap;

use gotime::Time;
use strip_protocol::{
    CHECK_FAILED, CHECK_PASSED, CHECK_RUNNING, CHECK_SKIPPED, CHECK_WAITING, CHECK_WARNING, CILoad,
    Check, Note, took,
};

use crate::ci::{CI_RANGE, ci_line, groups, span};
use crate::followup::{follow_up_name, follow_up_range};
use crate::plan::slot_range;
use crate::review::REVIEWS_RANGE;
use crate::strip::{Model, Ticket, clean, path_base, pr_name, ticket_name};
use crate::usage::{
    Account, BALANCE_RANGE, Balance, Limits, USAGE_RANGE, Usage, Window, cents, compact_tokens,
    reset_time,
};
use crate::{clock, gostr};

/// At most this many lines in a tip.
pub const TIP_LINES: usize = 6;
/// At most this many characters in a tip's line.
pub const TIP_WIDTH: usize = 60;

/// The range at-claude draws the who part in, whose tip Parts carries under it.
pub const WHO_RANGE: &str = "who";
/// The PR part's range, the plan line's too.
pub const PR_RANGE: &str = "pr";
/// The work package part's range.
pub const TICKET_RANGE: &str = "ticket";

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// A tooltip made of lines: each cleaned of control characters, since titles and names come
/// from outside, with its spaces run together and cut to TIP_WIDTH, empty lines left out,
/// and nothing past TIP_LINES.
pub fn tip<S: AsRef<str>>(lines: &[S]) -> String {
    let mut kept: Vec<String> = Vec::new();
    for l in lines {
        let l = clean(l.as_ref())
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if l.is_empty() {
            continue;
        }
        if kept.len() == TIP_LINES {
            break;
        }
        kept.push(cut_to(&l, TIP_WIDTH));
    }
    kept.join("\n")
}

/// s in at most n characters, ending in … when it was longer.
fn cut_to(s: &str, n: usize) -> String {
    if chars(s) <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n - 1).collect();
    out.push('…');
    out
}

/// s as at most `most` lines of TIP_WIDTH, broken between words, the last cut when s
/// doesn't fit.
fn wrapped(s: &str, most: usize) -> Vec<String> {
    let cleaned = clean(s);
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let mut lines = Vec::new();
    let mut line = String::new();
    for (i, w) in words.iter().enumerate() {
        if line.is_empty() {
            line = w.to_string();
        } else if chars(&line) + 1 + chars(w) <= TIP_WIDTH {
            line = format!("{line} {w}");
        } else if lines.len() + 1 == most {
            lines.push(cut_to(
                &format!("{line} {}", words[i..].join(" ")),
                TIP_WIDTH,
            ));
            return lines;
        } else {
            lines.push(std::mem::replace(&mut line, w.to_string()));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// n of a thing: "1 call", "3 calls".
fn plural(n: i64, thing: &str) -> String {
    if n == 1 {
        return format!("1 {thing}");
    }
    format!("{n} {thing}s")
}

const DAY: i64 = 24 * 3_600_000_000_000;

/// A moment as a tip says it, in local time: the time alone within a day of now, else the
/// weekday too; on the hour, the hour alone (3pm).
fn clock_at(at: &Time, now: &gotime::Time) -> String {
    let shown = at.in_zone(now.zone().clone());
    let clock = gostr::to_lower(&shown.format("3:04PM")).replacen(":00", "", 1);
    let d = at.sub(&now.clone()).0;
    if d < DAY && d > -DAY {
        return clock;
    }
    format!("{} {clock}", shown.format("Mon"))
}

impl Model {
    /// The tooltip of each part the strip draws, by its range's name: who, the PR in hand,
    /// the work package, each plan slot and follow-up, and the reviews, usage, balance and
    /// CI parts when the strip draws them.
    pub fn tips(&self, offline: bool, now: &gotime::Time) -> BTreeMap<String, String> {
        let mut tips = BTreeMap::new();
        tips.insert(WHO_RANGE.to_string(), self.who_tip());
        tips.insert(PR_RANGE.to_string(), self.pr_tip(offline));
        tips.insert(TICKET_RANGE.to_string(), self.ticket_tip());
        self.slot_tips(&mut tips, offline);
        self.follow_up_tips(&mut tips, now);
        if !self.reviews.is_empty() {
            tips.insert(REVIEWS_RANGE.to_string(), self.review_tip());
        }
        let usage = usage_tip(self.usage.as_ref(), self.limits.as_ref(), now);
        if !usage.is_empty() {
            tips.insert(USAGE_RANGE.to_string(), usage);
        }
        if self.usage.as_ref().is_some_and(|u| u.api_key) {
            tips.insert(
                BALANCE_RANGE.to_string(),
                balance_tip(self.balance.as_ref()),
            );
        }
        if !ci_line(self.ci.as_ref(), now, offline).is_empty() {
            tips.insert(CI_RANGE.to_string(), ci_tip(self.ci.as_ref(), now, offline));
        }
        tips
    }

    /// The work package the strip names, when the conversation has read it.
    pub(crate) fn focus_ticket(&self) -> Option<&Ticket> {
        self.tickets
            .iter()
            .find(|t| !t.is_cleared && (t.id == self.focus.ticket || t.key == self.focus.ticket))
    }

    /// Who the conversation is for, and its theme.
    fn who_tip(&self) -> String {
        let who = if self.focus.person.is_empty() {
            "nelson"
        } else {
            &self.focus.person
        };
        let theme = if self.focus.team.is_empty() {
            String::new()
        } else {
            format!("Theme: {}", self.focus.team)
        };
        tip(&[format!("The conversation is for {who}"), theme])
    }

    /// The work package the strip names: its ID, status, title and project.
    fn ticket_tip(&self) -> String {
        let Some(t) = self.focus_ticket() else {
            if !self.focus.ticket.is_empty() {
                return tip(&[format!("Work package {}", self.focus.ticket)]);
            }
            return tip(&["No work package"]);
        };
        let mut head = format!("Work package {}", ticket_name(t));
        if !t.info.status.is_empty() {
            head = format!("{head} · {}", t.info.status);
        }
        let mut lines = vec![head];
        lines.extend(wrapped(&t.title, 3));
        if !t.info.project.is_empty() {
            lines.push(format!("Project: {}", t.info.project));
        }
        tip(&lines)
    }

    /// The PR in hand's tip, or that there is none.
    fn pr_tip(&self, offline: bool) -> String {
        match self.in_hand() {
            Some(p) => tip(&pr_tip_lines(&p, offline)),
            None => tip(&["No PR in hand"]),
        }
    }

    /// Each plan slot's tip, under its range: where it is in the plan, then its PR's tip,
    /// or that it is planned and not opened yet. With no plan, each PR the strip lists is a
    /// slot of its own.
    fn slot_tips(&self, tips: &mut BTreeMap<String, String>, offline: bool) {
        let steps = self.slots();
        let mut n = 0;
        for (i, step) in steps.iter().enumerate() {
            let place = if self.plan.is_some() {
                "Plan step"
            } else {
                "PR"
            };
            let place = format!("{place} {} of {}", i + 1, steps.len());
            for s in step {
                let text = match &s.pr {
                    None => tip(&[
                        format!("{place} · {}", s.repo),
                        "Planned, not opened yet".into(),
                    ]),
                    Some(pr) => {
                        let mut lines = vec![place.clone()];
                        lines.extend(pr_tip_lines(pr, offline));
                        tip(&lines)
                    }
                };
                tips.insert(slot_range(n), text);
                n += 1;
            }
        }
    }

    /// Each follow-up's tip, under its range: its work package and status, its title,
    /// whether a session was started for it, and its repo.
    fn follow_up_tips(&self, tips: &mut BTreeMap<String, String>, now: &gotime::Time) {
        for (i, f) in self.follow_ups.iter().enumerate() {
            let status = if !f.status.is_empty() {
                f.status.as_str()
            } else if f.closed {
                "closed"
            } else {
                "open"
            };
            let mut lines = vec![format!("Follow-up {} · {status}", follow_up_name(f))];
            lines.extend(wrapped(&f.title, 3));
            if f.closed {
            } else if f.spawned != 0 && !f.name.is_empty() {
                lines.push(format!(
                    "Session {} started {}",
                    f.name,
                    clock_at(&clock::unix(f.spawned), now)
                ));
            } else if f.spawned != 0 {
                lines.push(format!(
                    "Session started {}",
                    clock_at(&clock::unix(f.spawned), now)
                ));
            } else {
                lines.push("Waiting for a session".into());
            }
            if !f.repo.is_empty() {
                lines.push(format!("Repo: {}", f.repo));
            }
            tips.insert(follow_up_range(i as i64), tip(&lines));
        }
    }

    /// The reviews part's tip: how many architecture reviews the agent asked for, where the
    /// latest stands or what it said, and what it was asked.
    fn review_tip(&self) -> String {
        let latest = &self.reviews[self.reviews.len() - 1];
        let state = if latest.running() {
            if latest.step.is_empty() {
                "Latest is running".to_string()
            } else {
                format!("Latest is running: {}", latest.step)
            }
        } else if latest.ended == 0 {
            "Latest never finished".to_string()
        } else if latest.stopped {
            "Latest was stopped".to_string()
        } else if !latest.error.is_empty() {
            format!("Latest failed: {}", latest.error)
        } else {
            format!("Latest: {}", latest.verdict())
        };
        let proposal = latest.proposal.trim();
        let proposal = proposal.split_once('\n').map_or(proposal, |(l, _)| l);
        let mut lines = vec![
            format!(
                "{} asked for",
                plural(self.reviews.len() as i64, "architecture review")
            ),
            state,
        ];
        lines.extend(wrapped(&format!("On: {proposal}"), 2));
        tip(&lines)
    }
}

/// What a PR's tip says of it: its name and state, its title, what stops it, its delivery,
/// its checks and its place in merge-queue's line. offline marks a state that may be
/// behind, as the PR part does.
pub fn pr_tip_lines(n: &Note, offline: bool) -> Vec<String> {
    let mut head = format!("{} · {}", pr_name(n), state_words(n));
    if offline && !n.host.is_empty() && !n.done() {
        head = format!("{head} · may be behind");
    }
    let mut lines = vec![head];
    lines.extend(wrapped(&n.title, 2));
    if !n.problem.is_empty() {
        lines.push(format!("Problem: {}", n.problem));
    }
    if !n.delivery.is_empty() {
        lines.push(delivery_words(n));
    }
    lines.extend(check_words(&n.checks));
    if !n.queue.is_empty() {
        lines.push(format!("Merge queue: {}", n.queue));
    }
    lines
}

/// A PR's state as a tip says it.
pub fn state_words(n: &Note) -> String {
    let merged = n.state == "merged";
    if merged && n.delivered {
        return "merged and delivered".into();
    }
    if merged && n.release == CHECK_FAILED && n.delivery.is_empty() {
        return "merged, release failed".into();
    }
    if merged && (!n.delivery.is_empty() || n.releasing()) {
        return "merged, delivering".into();
    }
    match n.state.as_str() {
        "awaiting" => "awaiting review".into(),
        "APPROVED" => "approved".into(),
        "changes req." => "changes requested".into(),
        "conflict" => "conflicts with its base".into(),
        "closed" => "closed without merging".into(),
        _ => n.state.clone(),
    }
}

/// What a merged PR's delivery waits for, how late it is and how long it usually takes.
fn delivery_words(n: &Note) -> String {
    let mut text = "Delivering".to_string();
    if n.delivery != "delivering" {
        text = format!("{text}: {}", n.delivery);
    }
    if n.delivery_late > 0 {
        text = format!("{text} · late, past {}", took(n.delivery_late));
    }
    if n.delivery_usual > 0 {
        text = format!("{text} · usually {}", took(n.delivery_usual));
    }
    text
}

/// The checks' states in the order a tip counts them.
const CHECK_STATES: [&str; 6] = [
    CHECK_FAILED,
    CHECK_WARNING,
    CHECK_RUNNING,
    CHECK_WAITING,
    CHECK_PASSED,
    CHECK_SKIPPED,
];

/// A PR's checks as its tip says them: how many are in each state, then the failed ones by
/// name, or with none failed the running ones.
fn check_words(checks: &[Check]) -> Vec<String> {
    if checks.is_empty() {
        return Vec::new();
    }
    let mut counts = Vec::new();
    for state in CHECK_STATES {
        let n = checks.iter().filter(|c| c.state == state).count();
        if n > 0 {
            counts.push(format!("{n} {state}"));
        }
    }
    let names = |state: &str| -> Vec<&str> {
        checks
            .iter()
            .filter(|c| c.state == state)
            .map(|c| c.name.as_str())
            .collect()
    };
    let mut lines = vec![format!("CI: {}", counts.join(", "))];
    let (failed, running) = (names(CHECK_FAILED), names(CHECK_RUNNING));
    if !failed.is_empty() {
        lines.push(format!("Failed: {}", failed.join(", ")));
    } else if !running.is_empty() {
        lines.push(format!("Running: {}", running.join(", ")));
    }
    lines
}

/// The usage part's tip: the context claude holds and how often it compacted, what the
/// conversation and its latest message cost, each of the account's windows with how much is
/// used and when it starts again, and who claude is signed in as.
pub fn usage_tip(u: Option<&Usage>, l: Option<&Limits>, now: &gotime::Time) -> String {
    let mut lines = Vec::new();
    if let Some(u) = u
        && u.context_window > 0
    {
        let mut context = format!(
            "Context: {} of {} tokens",
            compact_tokens(u.context_tokens),
            compact_tokens(u.context_window)
        );
        if u.compactions > 0 {
            context = format!("{context}, compacted {}", plural(u.compactions, "time"));
        }
        lines.push(context);
        lines.push(format!(
            "The conversation has cost ${}",
            gostr::fixed(u.total_usd(), 2)
        ));
        if let Some(m) = &u.message
            && m.calls > 0
        {
            lines.push(format!(
                "Latest message: {} at {} each, +{} carrying",
                plural(m.calls, "call"),
                cents(m.per_call_usd),
                cents(m.carrying_usd)
            ));
        }
    }
    if let Some(l) = l {
        if l.five_hour.is_none() {
            lines.push("5-hour limit: none on this account".into());
        }
        let instant = now.clone();
        let windows: [(&str, Option<&Window>); 2] = [
            ("5-hour limit", l.five_hour.as_ref()),
            ("Weekly limit", l.seven_day.as_ref()),
        ];
        for (name, w) in windows {
            let Some(w) = w else { continue };
            let mut text = format!("{name}: {}% used", gostr::int(w.utilization + 0.5));
            if w.resets_at.is_zero() {
            } else if !w.resets_at.after(&instant) {
                text = format!(
                    "{name}: started again {}, not read since",
                    clock_at(&w.resets_at, now)
                );
            } else {
                text = format!("{text}, resets {}", reset_time(&w.resets_at, now));
            }
            lines.push(text);
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    if let Some(a) = u.and_then(|u| u.account.as_ref()) {
        lines.push(account_words(a));
    }
    tip(&lines)
}

/// Who a claude is signed in as and how it bills.
fn account_words(a: &Account) -> String {
    if !a.api_key_source.is_empty() {
        return format!("Billed to the API key, from {}", a.api_key_source);
    }
    if !a.email.is_empty() && !a.subscription_type.is_empty() {
        return format!("Signed in as {} · {}", a.email, a.subscription_type);
    }
    if !a.email.is_empty() {
        return format!("Signed in as {}", a.email);
    }
    String::new()
}

/// The balance part's tip: the API key's prepaid credit, whether it reloads itself, and why
/// the newest read didn't land when it didn't.
pub fn balance_tip(b: Option<&Balance>) -> String {
    let Some(b) = b.filter(|b| b.observed != 0 || b.signed_out) else {
        return tip(&["API key balance: not read yet"]);
    };
    if b.signed_out && b.observed == 0 {
        return tip(&["API key balance: the Console sign-in is gone"]);
    }
    if b.signed_out {
        return tip(&[
            "API key balance: the Console sign-in is gone".to_string(),
            format!("Last read: {}", b.amount()),
        ]);
    }
    let reload = if b.auto_reload {
        "Auto-reload is on"
    } else {
        "Auto-reload is off"
    };
    let failed = if b.failed.is_empty() {
        String::new()
    } else {
        // b.failed is the reader's error, for its log: the person reads that the read failed.
        "The newest read failed".to_string()
    };
    tip(&[
        format!("API key balance: {}", b.amount()),
        reload.to_string(),
        failed,
    ])
}

/// The CI part's tip: how many jobs run and wait, each job by platform, state and repo, as
/// many as fit, merge-queue's line, and when the reading may be behind, why.
pub fn ci_tip(l: Option<&CILoad>, now: &gotime::Time, offline: bool) -> String {
    let Some(l) = l else {
        return String::new();
    };
    if l.failed > 0 && l.observed == 0 {
        // l.error is strip-owner's error, for its log: the person reads that the read failed.
        return tip(&["Forgejo CI: not read yet, the read failed".to_string()]);
    }
    let (running, waiting) = l.count();
    let head = if running + waiting > 0 {
        format!("Forgejo CI: {running} running, {waiting} waiting")
    } else {
        "Forgejo CI: nothing running or waiting".to_string()
    };
    let mut tail = Vec::new();
    if !l.queue.is_empty() {
        let names: Vec<String> = l
            .queue
            .iter()
            .map(|q| format!("{} #{}", path_base(&q.repo), q.number))
            .collect();
        tail.push(format!("Merge queue: {}", names.join(", ")));
    }
    if l.failed > 0 {
        let ago = span(now.clone().sub(&clock::unix(l.observed)));
        tail.push(format!("As of {ago} ago; reading it since failed"));
    } else if offline {
        tail.push("May be behind: strip-owner can't hear Forgejo".to_string());
    }
    let mut jobs = Vec::new();
    for g in groups(l) {
        for j in &g.jobs {
            let mut state = j.status.clone();
            if j.status == "waiting" && j.seen > 0 {
                state = format!("{state} since {}", clock_at(&clock::unix(j.seen), now));
            }
            jobs.push(format!(
                "{} · {state} · {} {}",
                g.platform,
                path_base(&j.repo),
                j.name
            ));
        }
    }
    let room = TIP_LINES - 1 - tail.len();
    if jobs.len() > room {
        let more = jobs.len() - room + 1;
        jobs.truncate(room - 1);
        jobs.push(format!("and {more} more"));
    }
    let mut lines = vec![head];
    lines.extend(jobs);
    lines.extend(tail);
    tip(&lines)
}

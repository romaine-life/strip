//! The crate side by side with the Go package (ATT-101). The Go's compare test
//! (compare_test.go) writes its cases and answers into `CMP_DIR`; `compare` runs each case
//! through the Rust, prints how many it compared by kind and every difference, and fails on
//! any. `compare_serve` and `compare_client` are the Rust halves of the store over
//! strip-owner's socket. With no variable set each returns at once, so `cargo test` passes
//! over them. The README says how to run them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use gojson::{RawMessage, go_struct};
use serde::Serialize;
use strip_protocol::{CILoad, Conversation, Note};

use crate::*;

fn js<T: Serialize + ?Sized>(v: &T) -> String {
    match gojson::marshal(v) {
        Ok(b) => String::from_utf8(b).unwrap(),
        Err(e) => format!("error: {e}"),
    }
}

/// A list as Go writes a nil one: null when empty.
fn jsv<T: Serialize>(v: &[T]) -> String {
    if v.is_empty() {
        return "null".into();
    }
    js(v)
}

fn err_text(e: Option<&Error>) -> String {
    e.map(|e| format!("error: {e}")).unwrap_or_default()
}

fn or_err(r: Result<String, Error>) -> String {
    r.unwrap_or_else(|e| format!("error: {e}"))
}

fn de<T: gojson::Decode + Default + Send>(raw: &RawMessage) -> T {
    gojson::from_raw(raw).unwrap_or_else(|e| panic!("{e}"))
}

fn at_zone(now: i64, ns: i64, zone: Option<i64>) -> gotime::Time {
    let t = gotime::Time::unix(now, ns);
    match zone {
        Some(z) => t.in_zone(gotime::Zone::fixed("", z as i32)),
        None => t.local(),
    }
}

/// A state as the comparison writes it: each history entry stamped from the clock (a second
/// un_now writes as NOW) is put at one second, and the entries that are then the same are
/// kept once, as build keeps identical entries. build keeps two identical entries written a
/// second apart and only one written within a second, so without this a case that writes one
/// twice (set_plan with the same steps) differs by whether a second turned between them, not
/// by what the store did (SES-450). The Go's clockHistory.
fn clock_history(st: &State) -> State {
    let mut st = st.clone();
    let mut seen = std::collections::HashSet::new();
    let history = std::mem::take(&mut st.history);
    for mut e in history {
        if (1_700_000_000..=1_999_999_999).contains(&e.at) {
            e.at = 1_700_000_000;
        }
        if seen.insert(e.clone()) {
            st.history.push(e);
        }
    }
    st
}

/// The Go's NOW for the stamps the store's changes take from the clock.
fn un_now(s: &str) -> String {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?-u:\b)1[7-9][0-9]{8}(?-u:\b)").unwrap());
    RE.replace_all(s, "NOW").into_owned()
}

go_struct! {
    struct Case as "compare.cmpCase" {
        pub op: String = "op" as "string",
        pub in_: RawMessage = "in" as "json.RawMessage",
        pub out: Vec<String> = "out" as "[]string",
    }
}

go_struct! {
    struct BuildIn as "compare.buildIn" {
        pub conv: Conversation = "conv" as "records.Conversation",
        pub offline: bool = "offline" as "bool",
        pub slots: Vec<i64> = "slots" as "[]int",
        pub find: String = "find" as "string",
        pub beyond: String = "beyond" as "string",
        pub recorded: BTreeMap<String, Note> = "recorded" as "map[string]records.Note",
    }
}

#[derive(Serialize)]
struct PartsGo<'a> {
    #[serde(rename = "Who")]
    who: &'a str,
    #[serde(rename = "Plan")]
    plan: &'a str,
    #[serde(rename = "PR")]
    pr: &'a str,
    #[serde(rename = "PRColour")]
    pr_colour: &'a str,
    #[serde(rename = "Ticket")]
    ticket: &'a str,
    #[serde(rename = "More")]
    more: &'a str,
    #[serde(rename = "FollowUps")]
    follow_ups: &'a str,
    #[serde(rename = "Reviews")]
    reviews: &'a str,
    #[serde(rename = "Usage")]
    usage: &'a str,
    #[serde(rename = "CI")]
    ci: &'a str,
    #[serde(rename = "HasPR")]
    has_pr: bool,
    #[serde(rename = "HasFocus")]
    has_focus: bool,
    #[serde(rename = "Tips")]
    tips: &'a BTreeMap<String, String>,
}

fn model_out(m: &Model, b: &BuildIn) -> Vec<String> {
    let p = m.parts(b.offline);
    let parts = PartsGo {
        who: &p.who,
        plan: &p.plan,
        pr: &p.pr,
        pr_colour: &p.pr_colour,
        ticket: &p.ticket,
        more: &p.more,
        follow_ups: &p.follow_ups,
        reviews: &p.reviews,
        usage: &p.usage,
        ci: &p.ci,
        has_pr: p.has_pr,
        has_focus: p.has_focus,
        tips: &p.tips,
    };
    let options: Vec<Vec<String>> = p
        .options()
        .into_iter()
        .map(|(k, v)| vec![k.to_string(), v])
        .collect();
    let names: Vec<String> = m
        .slots()
        .iter()
        .map(|step| {
            step.iter()
                .map(|s| s.pr.as_ref().map_or_else(|| s.repo.clone(), Note::key))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let in_hand = m.in_hand().map(|n| n.key()).unwrap_or_default();
    let slots: Vec<String> = b
        .slots
        .iter()
        .map(|&n| match m.slot(n) {
            Some(s) => format!(
                "true{}{}",
                s.repo,
                s.pr.map(|p| p.key()).unwrap_or_default()
            ),
            None => "false".to_string(),
        })
        .collect();
    let found = m.find(&b.find);
    let found = format!("{}{}", found.is_some(), found.unwrap_or_default().key());
    let (others, missing) = m.beyond(&b.beyond, |url| b.recorded.get(url).cloned());
    let (pr, ticket) = m.links();
    let keys: Vec<String> = m.prs.iter().map(Note::key).collect();
    vec![
        js(&m.state),
        keys.join(","),
        js(&parts),
        js(&options),
        js(&p.for_window(&pr, &ticket)),
        names.join(" | "),
        in_hand,
        slots.join(";"),
        found,
        jsv(&others),
        jsv(&missing),
    ]
}

go_struct! {
    struct UsageIn as "compare.usageIn" {
        pub u: Option<Usage> = "u" as "*strip.Usage",
        pub l: Option<Limits> = "l" as "*strip.Limits",
        pub b: Option<Balance> = "b" as "*strip.Balance",
        pub now: i64 = "now" as "int64",
        pub ns: i64 = "ns" as "int64",
        pub zone: Option<i64> = "zone" as "*int",
    }
}

go_struct! {
    struct CiIn as "compare.ciIn" {
        pub l: Option<CILoad> = "l" as "*records.CILoad",
        pub now: i64 = "now" as "int64",
        pub ns: i64 = "ns" as "int64",
        pub offline: bool = "offline" as "bool",
        pub span: i64 = "span" as "int64",
    }
}

go_struct! {
    struct NextIn as "compare.nextIn" {
        pub held: Option<Usage> = "held" as "*strip.Usage",
        pub reports: Vec<Usage> = "reports" as "[]strip.Usage",
    }
}

go_struct! {
    struct StringsIn as "compare.stringsIn" {
        pub a: String = "A" as "string",
        pub b: String = "B" as "string",
        pub c: String = "C" as "string",
        pub d: String = "D" as "string",
        pub n: i64 = "N" as "int",
        pub env: Vec<String> = "Env" as "[]string",
        pub cents: f64 = "Cents" as "float64",
        pub tokens: i64 = "Tokens" as "int",
        pub balance: Balance = "Balance" as "strip.Balance",
        pub answer: String = "Answer" as "string",
        pub ticket: Ticket = "Ticket" as "strip.Ticket",
        pub p4: String = "P4" as "string",
        pub r2: String = "R2" as "string",
        pub r4: String = "R4" as "string",
    }
}

go_struct! {
    struct FollowUpIn as "strip.FollowUpRequest" {
        pub title: String = "Title" as "string",
        pub description: String = "Description" as "string",
        pub brief: String = "Brief" as "string",
        pub name: String = "Name" as "string",
        pub repo: String = "Repo" as "string",
        pub dir: String = "Dir" as "string",
    }
}

go_struct! {
    struct HearIn as "map[string]interface {}" {
        pub state: String = "state" as "string",
        pub key: String = "key" as "string",
        pub closed: bool = "closed" as "bool",
    }
}

go_struct! {
    struct WpIn as "compare.wpIn" {
        pub fn_: String = "fn" as "string",
        pub args: Vec<String> = "args" as "[]string",
        pub flag: bool = "flag" as "bool",
        pub replies: BTreeMap<String, String> = "replies" as "map[string]string",
    }
}

go_struct! {
    struct CardReadIn as "strip.CardRead" {
        pub lines: Vec<String> = "Lines" as "[]string",
        pub send: String = "Send" as "string",
        pub dropped: i64 = "Dropped" as "int",
    }
}

go_struct! {
    struct StoreOp as "compare.storeOp" {
        pub op: String = "op" as "string",
        pub s: String = "s" as "string",
        pub t: String = "t" as "string",
        pub n: i64 = "n" as "int64",
        pub b: bool = "b" as "bool",
        pub fields: BTreeMap<String, String> = "fields" as "map[string]string",
        pub ticket: Option<Ticket> = "ticket" as "*strip.Ticket",
        pub note: Option<Note> = "note" as "*records.Note",
        pub steps: Vec<Vec<String>> = "steps" as "[][]string",
        pub usage: Option<Usage> = "usage" as "*strip.Usage",
        pub check: Option<Check> = "check" as "*strip.Check",
        pub review: Option<Review> = "review" as "*strip.Review",
        pub follow: Option<FollowUp> = "follow" as "*strip.FollowUp",
        pub read: Option<CardReadIn> = "read" as "*strip.CardRead",
        pub lines: Vec<String> = "lines" as "[]string",
        pub replies: BTreeMap<String, String> = "replies" as "map[string]string",
    }
}

go_struct! {
    struct StoreIn as "struct { Ops []compare.storeOp \"json:\\\"ops\\\"\" }" {
        pub ops: Vec<StoreOp> = "ops" as "[]compare.storeOp",
    }
}

/// The Go's fakeFrom: answers from replies by "METHOD path", a reply starting with ! a failed
/// call, each call kept as its method, path and body.
fn fake_from(replies: BTreeMap<String, String>) -> Arc<Mutex<Vec<String>>> {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let kept = calls.clone();
    set_open_project(Some(Arc::new(
        move |method: &str, path: &str, body: Option<&[u8]>| {
            let payload = String::from_utf8_lossy(body.unwrap_or_default()).into_owned();
            kept.lock()
                .unwrap()
                .push(format!("{method} {path} {payload}"));
            let reply = replies
                .get(&format!("{method} {path}"))
                .cloned()
                .unwrap_or_else(|| "{}".into());
            match reply.strip_prefix('!') {
                Some(e) => Err(Error(e.to_string())),
                None => Ok(reply.into_bytes()),
            }
        },
    )));
    calls
}

#[derive(Serialize)]
struct FoundGo {
    #[serde(rename = "Key")]
    key: String,
    #[serde(rename = "Status")]
    status: String,
    #[serde(rename = "Project")]
    project: String,
    #[serde(rename = "Subject")]
    subject: String,
}

#[derive(Serialize)]
struct RowGo {
    #[serde(rename = "Identifier")]
    identifier: String,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Parent")]
    parent: String,
    #[serde(rename = "ParentIdentifier")]
    parent_identifier: String,
}

#[derive(Serialize)]
struct OpenGo {
    #[serde(rename = "Key")]
    key: String,
    #[serde(rename = "Subject")]
    subject: String,
    #[serde(rename = "Status")]
    status: String,
    #[serde(rename = "Project")]
    project: RowGo,
}

#[derive(Serialize)]
struct ViewGo {
    #[serde(rename = "Identifier")]
    identifier: String,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Parent")]
    parent: String,
    #[serde(rename = "ParentIdentifier")]
    parent_identifier: String,
    #[serde(rename = "Description")]
    description: String,
}

fn row(p: ProjectRow) -> RowGo {
    RowGo {
        identifier: p.identifier,
        name: p.name,
        parent: p.parent,
        parent_identifier: p.parent_identifier,
    }
}

#[derive(Serialize)]
struct ReadGo {
    #[serde(rename = "Key")]
    key: String,
    #[serde(rename = "Title")]
    title: String,
    #[serde(rename = "Status")]
    status: String,
    #[serde(rename = "Brief")]
    brief: String,
    #[serde(rename = "Closed")]
    closed: bool,
}

fn run_wp(w: &WpIn) -> String {
    let a = &w.args;
    let pick = |yes: &'static str, no: &'static str| if w.flag { yes } else { no };
    match w.fn_.as_str() {
        "show" => or_err(show_work_package(&a[0], w.flag).map(|v| v.to_string())),
        "set" => or_err(
            set_work_package(
                &a[0],
                &WorkPackageChange {
                    subject: a[4].clone(),
                    status: a[2].clone(),
                    project: a[3].clone(),
                    description: pick(" d ", "").into(),
                    brief: pick("", " b ").into(),
                },
            )
            .map(|(t, closed)| js(&t) + &closed.to_string()),
        ),
        "status" => {
            or_err(work_package_status(&a[0]).map(|(t, closed)| js(&t) + &closed.to_string()))
        }
        "comment" => err_text(comment_work_package(&a[0], &a[4]).err().as_ref()),
        "create" => or_err(
            create_work_package(&NewWorkPackage {
                project: a[3].clone(),
                subject: a[4].clone(),
                description: a[2].clone(),
                type_: pick("", "bug").into(),
            })
            .map(|t| js(&t)),
        ),
        "relate" => or_err(relate_work_packages(&a[0], &a[1], &a[5]).map(|x| x.to_string())),
        "unrelate" => or_err(unrelate_work_packages(&a[0], &a[1])),
        "find" => or_err(
            find_work_packages(&Search {
                project: a[3].clone(),
                status: a[2].clone(),
                text: a[4].clone(),
                open: w.flag,
            })
            .map(|found| {
                jsv(&found
                    .into_iter()
                    .map(|f| FoundGo {
                        key: f.key,
                        status: f.status,
                        project: f.project,
                        subject: f.subject,
                    })
                    .collect::<Vec<_>>())
            }),
        ),
        "list" => {
            or_err(list_projects().map(|all| jsv(&all.into_iter().map(row).collect::<Vec<_>>())))
        }
        "createProject" => or_err(
            create_project_from(&NewProject {
                name: a[4].clone(),
                identifier: a[5].clone(),
                description: a[2].clone(),
                parent: if w.flag { a[3].clone() } else { String::new() },
            })
            .map(|p| js(&row(p))),
        ),
        "openWork" => or_err(open_work().map(|all| {
            jsv(&all
                .into_iter()
                .map(|w| OpenGo {
                    key: w.key,
                    subject: w.subject,
                    status: w.status,
                    project: row(w.project),
                })
                .collect::<Vec<_>>())
        })),
        "showProject" => or_err(show_project(&a[3]).map(|p| {
            js(&ViewGo {
                identifier: p.identifier,
                name: p.name,
                parent: p.parent,
                parent_identifier: p.parent_identifier,
                description: p.description,
            })
        })),
        "setProject" => or_err(
            set_project(
                &a[3],
                &ProjectChange {
                    parent: if w.flag { a[4].clone() } else { String::new() },
                    description: a[2].clone(),
                    top_level: a[5] == "blocks",
                },
            )
            .map(|p| js(&row(p))),
        ),
        "rename" => or_err(rename_project(&a[3], &a[4]).map(|p| js(&row(p)))),
        "edit" => err_text(edit_comment(a[2].len() as i64 - 1, &a[4]).err().as_ref()),
        "readFollowUp" => or_err(read_follow_up(&a[0]).map(|r| {
            js(&ReadGo {
                key: r.key,
                title: r.title,
                status: r.status,
                brief: r.brief,
                closed: r.closed,
            })
        })),
        "dropFollowUp" => err_text(drop_follow_up(&a[0]).err().as_ref()),
        "fileFollowUp" => {
            let r = FollowUpRequest {
                title: a[4].clone(),
                description: "d".into(),
                brief: " b ".into(),
                name: "a-b".into(),
                repo: pick("", "agent-tools").into(),
                dir: a[6].clone(),
            };
            let parent = if w.flag { a[0].as_str() } else { "" };
            match file_follow_up(&r, parent) {
                Ok(f) => js(&f),
                Err((f, e)) => js(&f) + &err_text(Some(&e)),
            }
        }
        "session" => {
            if w.flag {
                // SAFETY: the comparison holds LOCK.
                unsafe { std::env::set_var(SESSION_PROJECT_ENV, &a[3]) };
            }
            let res = open_session_ticket("s1", &a[6], &format!("{}\n{}", a[4], a[2]));
            // SAFETY: the comparison holds LOCK.
            unsafe { std::env::remove_var(SESSION_PROJECT_ENV) };
            or_err(res.map(|(t, p)| js(&t) + &p))
        }
        "readTicket" => or_err(read_ticket("", &a[0]).map(|t| js(&t))),
        other => panic!("no wp {other}"),
    }
}

fn run_store_ops(s: &Store, ops: &[StoreOp], note: &dyn Fn(Note)) -> Vec<String> {
    let mut out = Vec::new();
    for op in ops {
        let mut res = String::new();
        let mut err: Option<Error> = None;
        match op.op.as_str() {
            "note" => note(op.note.clone().unwrap()),
            "set" => err = s.set(&op.fields, op.ticket.as_ref()).err(),
            "clear" => err = s.clear(&op.s, &op.t).err(),
            "cache" => err = s.cache_ticket(op.ticket.as_ref().unwrap()).err(),
            "startCard" => match s.start_card() {
                Ok(n) => res = n.to_string(),
                Err(e) => {
                    res = "0".into();
                    err = Some(e);
                }
            },
            "finishCard" => {
                let r = op.read.as_ref().unwrap();
                let read = CardRead {
                    lines: r.lines.clone(),
                    send: r.send.clone(),
                    dropped: r.dropped,
                };
                let failed = (!op.s.is_empty()).then(|| Error(op.s.clone()));
                err = s.finish_card(op.n, &read, failed.as_ref()).err();
            }
            "cardWorking" => err = s.card_working().err(),
            "askLine" => match s.ask_line(op.n, op.b) {
                Ok(t) => res = t,
                Err(e) => err = Some(e),
            },
            "cardSent" => err = s.card_sent().err(),
            "startCheck" => err = s.start_check(op.check.as_ref().unwrap()).err(),
            "changeCheck" => match s.change_check(&op.s, |c, m| {
                c.running = false;
                c.answer = op.t.clone();
                m.closed = op.t.clone();
            }) {
                Ok(f) => res = f.to_string(),
                Err(e) => {
                    res = "false".into();
                    err = Some(e);
                }
            },
            "startReview" => err = s.start_review(op.review.as_ref().unwrap()).err(),
            "changeReview" => match s.change_review(&op.s, |r, _| {
                r.ended = op.n;
                r.answer = op.t.clone();
            }) {
                Ok(f) => res = f.to_string(),
                Err(e) => {
                    res = "false".into();
                    err = Some(e);
                }
            },
            "addFollowUp" => err = s.add_follow_up(op.follow.as_ref().unwrap()).err(),
            "changeFollowUp" => match s.change_follow_up(&op.s, |f, _| {
                f.spawned = op.n;
                f.window = op.t.clone();
            }) {
                Ok(f) => res = f.to_string(),
                Err(e) => {
                    res = "false".into();
                    err = Some(e);
                }
            },
            "setPlan" => err = s.set_plan(&op.steps).err(),
            "setUsage" => err = s.set_usage(op.usage.as_ref().unwrap()).err(),
            "noteStatus" => err = s.note_status(op.ticket.as_ref().unwrap(), op.b).err(),
            "clearClosed" => err = s.clear_closed().err(),
            "transcript" => {
                let calls = fake_from(op.replies.clone());
                let file = std::path::Path::new(&std::env::var("CMP_DIR").unwrap()).join("t.jsonl");
                let mut text = String::new();
                for l in &op.lines {
                    let line = serde_json::json!({"type": "user", "message": {"content": l}});
                    text += &js(&line);
                    text.push('\n');
                }
                std::fs::write(&file, text).unwrap();
                let changed = s.note_transcript("", &file.to_string_lossy());
                set_open_project(None);
                let calls = calls.lock().unwrap().join(";");
                match changed {
                    Ok(c) => res = format!("{c}{calls}"),
                    Err(e) => {
                        res = format!("false{calls}");
                        err = Some(e);
                    }
                }
            }
            other => panic!("no store op {other}"),
        }
        let m = s.load();
        let keys: Vec<String> = m.prs.iter().map(Note::key).collect();
        out.push(un_now(&format!(
            "{res} | {} | {} | {}",
            err_text(err.as_ref()),
            js(&clock_history(&m.state)),
            keys.join(",")
        )));
    }
    out
}

fn parse_plan_out(args: &[String]) -> String {
    match parse_plan(args) {
        Ok(steps) => jsv(&steps),
        Err(_) => "null".into(),
    }
}

fn range_out(n: Option<i64>) -> String {
    match n {
        Some(n) => format!("{n} true"),
        None => "0 false".into(),
    }
}

/// Runs one case through the Rust, giving its answers as the Go's are written.
fn run(c: &Case, dir: &str) -> Vec<String> {
    match c.op.as_str() {
        "build" => {
            let b: BuildIn = de(&c.in_);
            model_out(&build(&b.conv), &b)
        }
        "usage" => {
            let u: UsageIn = de(&c.in_);
            let now = at_zone(u.now, u.ns, u.zone);
            let due =
                u.l.as_ref()
                    .map(|l| l.due(&now).to_string())
                    .unwrap_or_default();
            vec![
                usage_line(u.u.as_ref(), u.l.as_ref(), u.b.as_ref(), &now),
                due,
                usage_tip(u.u.as_ref(), u.l.as_ref(), &now),
                balance_tip(u.b.as_ref()),
            ]
        }
        "limits" => {
            let text: String = de(&c.in_);
            vec![match parse_limits(text.as_bytes()) {
                Ok(l) => js(&l),
                Err(e) => format!("error: {e}"),
            }]
        }
        "report" => {
            let text: String = de(&c.in_);
            let mut r = Report::default();
            let out = match gojson::unmarshal_into(text.as_bytes(), &mut r) {
                Ok(()) => js(&r),
                Err(e) => format!("error: {e}"),
            };
            vec![out, r.has_limits().to_string()]
        }
        "ci" => {
            let i: CiIn = de(&c.in_);
            let now = at_zone(i.now, i.ns, None);
            let groups: Vec<String> =
                i.l.as_ref()
                    .map(|l| {
                        crate::groups(l)
                            .into_iter()
                            .map(|g| {
                                let ids: Vec<String> = g
                                    .jobs
                                    .iter()
                                    .map(|j| format!("{}{}", j.id, j.status))
                                    .collect();
                                format!(
                                    "{}:{}:{}:{}",
                                    g.platform,
                                    g.running,
                                    g.waiting,
                                    ids.join(",")
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            vec![
                ci_line(i.l.as_ref(), &now, i.offline),
                groups.join(" "),
                span(gotime::Duration(i.span)),
                ci_tip(i.l.as_ref(), &now, i.offline),
            ]
        }
        "next" => {
            let n: NextIn = de(&c.in_);
            let mut held = n.held;
            let mut out = Vec::new();
            for r in n.reports {
                let u = crate::usage::next(held.as_ref(), r);
                out.extend([js(&u), format!("{}", u.total_usd())]);
                held = Some(u);
            }
            out
        }
        "strings" => {
            let i: StringsIn = de(&c.in_);
            let picked = crate::card::picked_lines(&i.answer, &format!("{} {}", i.b, i.c));
            let (lines, dropped, perr) = match picked {
                Ok((l, d)) => (l, d, None),
                Err(e) => (Vec::new(), 0, Some(e)),
            };
            vec![
                ticket_name(&i.ticket),
                ticket_url(&i.ticket),
                for_agent(&i.a),
                Review {
                    answer: i.a.clone(),
                    ..Review::default()
                }
                .verdict(),
                check_prompt(&i.a, &i.b, &i.c, &i.d),
                problem_prompt(&i.b, &i.a, &i.d, &i.p4),
                review_prompt(&i.a, &i.r2, &i.c, &i.r4),
                card_key(i.n),
                jsv(&lines),
                dropped.to_string(),
                err_text(perr.as_ref()),
                jsv(&haiku::child_env(&i.env)),
                crate::usage::cents(i.cents),
                crate::usage::compact_tokens(i.tokens),
                i.balance.amount(),
                balance_line(Some(&i.balance)),
                crate::gostr::equal_fold(&i.b, &i.c).to_string(),
                parse_plan_out(&[i.b.clone(), i.c.clone()]),
                range_out(parse_slot_range(&i.b)),
                range_out(parse_follow_up_range(&i.c)),
                crate::strip::clean(&i.a),
                crate::strip::clean(&i.a).replace('#', "##"),
            ]
        }
        "ranges" => {
            let s: String = de(&c.in_);
            vec![
                range_out(parse_slot_range(&s)),
                range_out(parse_follow_up_range(&s)),
            ]
        }
        "plan" => {
            let args: Vec<String> = de(&c.in_);
            match parse_plan(&args) {
                Ok(steps) => {
                    let text = if steps.is_empty() {
                        String::new()
                    } else {
                        plan_text(&steps)
                    };
                    vec![jsv(&steps), String::new(), text]
                }
                Err(e) => vec!["null".into(), format!("error: {e}"), String::new()],
            }
        }
        "note" => {
            let n: Note = de(&c.in_);
            let (g, col) = mark(&n);
            vec![
                g.into(),
                col.into(),
                delivery_label(&n),
                state_icon(&n.state),
                state_named(&n.state),
                state_colour(&n.state).into(),
                pr_name(&n),
            ]
        }
        "followup" => {
            let r: FollowUpIn = de(&c.in_);
            let req = FollowUpRequest {
                title: r.title,
                description: r.description,
                brief: r.brief,
                name: r.name,
                repo: r.repo,
                dir: r.dir,
            };
            vec![err_text(req.check().err().as_ref())]
        }
        "hearClosed" => {
            let h: HearIn = de(&c.in_);
            let (next, changed) = hear_closed(h.state.as_bytes(), &h.key, h.closed);
            vec![
                String::from_utf8_lossy(&next).into_owned(),
                changed.to_string(),
            ]
        }
        "legend" => vec![js(&legend())],
        "refusal" => {
            let body: String = de(&c.in_);
            vec![crate::ticket::refusal("422 Unprocessable Entity", body.as_bytes()).0]
        }
        "wp" => {
            let w: WpIn = de(&c.in_);
            let calls = fake_from(w.replies.clone());
            let res = run_wp(&w);
            set_open_project(None);
            let calls = calls.lock().unwrap().join("\n");
            vec![un_now(&res), calls]
        }
        "store" => {
            let i: StoreIn = de(&c.in_);
            let t = crate::tests::Temp::new();
            let store = Arc::new(strip_store::Store::open(&t.join("state.db")).unwrap());
            let server = strip_store::Server::new(store.clone());
            strip_protocol::use_local(Some(Arc::new(strip_store::ServerLocal(server))));
            let out = run_store_ops(&Store::new(dir, "cmp", "claude"), &i.ops, &|n| {
                store.note(n).unwrap();
            });
            strip_protocol::use_local(None);
            out
        }
        other => panic!("no op {other}"),
    }
}

fn cases(dir: &str) -> Vec<Case> {
    let data = std::fs::read(std::path::Path::new(dir).join("cases.jsonl")).unwrap();
    data.split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| gojson::unmarshal(l).unwrap())
        .collect()
}

/// The Go's text with each plan step written as null where the Rust writes []: a step is a
/// list Go can hold as nil, which only a record written by hand gives it (no tool writes a
/// plan with an empty step), and Go and Rust read either the same way.
fn null_steps(go: &str) -> String {
    let mut out = String::with_capacity(go.len());
    let mut rest = go;
    while let Some(i) = rest.find("\"steps\":[") {
        let start = i + "\"steps\":[".len();
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let (mut depth, mut end, mut in_str, mut esc) = (1, tail.len(), false, false);
        for (j, ch) in tail.char_indices() {
            match ch {
                _ if esc => esc = false,
                '\\' if in_str => esc = true,
                '"' => in_str = !in_str,
                '[' if !in_str => depth += 1,
                ']' if !in_str => {
                    depth -= 1;
                    if depth == 0 {
                        end = j;
                        break;
                    }
                }
                _ => {}
            }
        }
        let inner = &tail[..end];
        let parts: Vec<String> = split_top(inner)
            .into_iter()
            .map(|p| if p == "null" { "[]".to_string() } else { p })
            .collect();
        out.push_str(&parts.join(","));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// The elements of a JSON array's text, split at its top-level commas.
fn split_top(s: &str) -> Vec<String> {
    if s.is_empty() {
        return Vec::new();
    }
    let (mut parts, mut cur, mut depth, mut in_str, mut esc) =
        (Vec::new(), String::new(), 0, false, false);
    for ch in s.chars() {
        match ch {
            _ if esc => esc = false,
            '\\' if in_str => esc = true,
            '"' => in_str = !in_str,
            '[' | '{' if !in_str => depth += 1,
            ']' | '}' if !in_str => depth -= 1,
            ',' if !in_str && depth == 0 => {
                parts.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    parts.push(cur);
    parts
}

/// Prints each kind's count, the differences explained and how, and every other difference,
/// at most a few of each kind in full; gives how many are unexplained.
fn report(results: Vec<(String, Vec<String>, Vec<String>)>) -> usize {
    let mut counts: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    let mut shown: BTreeMap<String, usize> = BTreeMap::new();
    for (op, want, got) in &results {
        let e = counts.entry(op.clone()).or_default();
        e.0 += 1;
        if want == got {
            continue;
        }
        let explained = want.len() == got.len()
            && want
                .iter()
                .zip(got)
                .all(|(w, g)| w == g || null_steps(w) == *g);
        if explained {
            e.2 += 1;
            continue;
        }
        e.1 += 1;
        let n = shown.entry(op.clone()).or_default();
        *n += 1;
        if *n <= 3 {
            for (i, (w, g)) in want.iter().zip(got.iter()).enumerate() {
                if w != g {
                    println!(
                        "DIFF {op} [{i}]
  go:   {w}
  rust: {g}"
                    );
                }
            }
            if want.len() != got.len() {
                println!(
                    "DIFF {op}: {} answers from Go, {} from Rust",
                    want.len(),
                    got.len()
                );
            }
        }
    }
    let (mut differ, mut steps) = (0, 0);
    for (op, (n, d, x)) in &counts {
        println!("{op}: {n} cases, {d} differ, {x} explained (a plan step Go holds as nil)");
        differ += d;
        steps += x;
    }
    println!(
        "{} cases, {differ} differ unexplained, {steps} explained",
        results.len()
    );
    differ
}

/// Two identical entries from the clock a second apart are written as the one entry two
/// written within a second are; an entry not from the clock is left as it is.
#[test]
fn clock_history_is_the_gos() {
    let e = |at: i64, text: &str| Entry {
        at,
        text: text.into(),
        url: String::new(),
    };
    let st = State {
        history: vec![
            e(1_780_000_001, "Plan: a"),
            e(1_780_000_000, "Plan: a"),
            e(2, "Follow-up"),
            e(3, "Follow-up"),
        ],
        ..State::default()
    };
    assert_eq!(
        js(&clock_history(&st).history),
        r#"[{"at":1700000000,"text":"Plan: a"},{"at":2,"text":"Follow-up"},{"at":3,"text":"Follow-up"}]"#
    );
}

#[test]
fn compare() {
    let Ok(dir) = std::env::var("CMP_DIR") else {
        return;
    };
    let _l = crate::tests::lock();
    set_alive(|pid| pid % 2 == 1);
    // SAFETY: the test holds LOCK.
    unsafe { std::env::remove_var("STRIP_TICKETS") };
    unsafe { std::env::remove_var(SESSION_PROJECT_ENV) };
    let mut results = Vec::new();
    let all = cases(&dir);
    for c in &all {
        results.push((c.op.clone(), c.out.clone(), run(c, &dir)));
    }
    // The Go client's answers over a Rust server, when compare_serve and the Go's
    // TestCompareClient have run.
    let client = std::path::Path::new(&dir).join("client-go.jsonl");
    if let Ok(data) = std::fs::read(&client) {
        for line in data.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let v: serde_json::Value = serde_json::from_slice(line).unwrap();
            let i = v["line"].as_u64().unwrap() as usize;
            let got: Vec<String> = v["out"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_string())
                .collect();
            results.push((
                "store Go client, Rust server".into(),
                all[i].out.clone(),
                got,
            ));
        }
    }
    set_alive(crate::running);
    assert_eq!(report(results), 0, "the Rust differs from the Go");
}

/// Serves a scratch store for each store case on strip-owner's socket, each under its own
/// state folder $CMP_SERVE/<line> relative to $CMP_DIR, until the file stop appears in
/// $CMP_SERVE; the Go's TestCompareClient runs the cases against them.
#[test]
fn compare_serve() {
    let Ok(state) = std::env::var("CMP_SERVE") else {
        return;
    };
    let _l = crate::tests::lock();
    let dir = std::env::var("CMP_DIR").unwrap();
    socket_env(&dir);
    let all = cases(".");
    let mut held = Vec::new();
    for (line, c) in all.iter().enumerate() {
        if c.op != "store" {
            continue;
        }
        let home = format!("{state}/{line}");
        std::fs::create_dir_all(format!("{home}/strip-owner")).unwrap();
        // SAFETY: the test holds LOCK, and the servers read the path only here.
        unsafe { std::env::set_var("XDG_STATE_HOME", &home) };
        let store = Arc::new(strip_store::Store::open(&format!("{home}/state.db")).unwrap());
        let l = strip_store::listen().unwrap();
        let server = strip_store::Server::new(store.clone());
        let s = server.clone();
        std::thread::spawn(move || s.serve(&l));
        held.push((store, server));
    }
    std::fs::write(format!("{state}/ready"), "").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(900);
    while std::time::Instant::now() < deadline
        && !std::path::Path::new(&format!("{state}/stop")).exists()
    {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Runs the store cases over strip-owner's socket, to a Go server serving each under
/// $CMP_CLIENT/<line>, and compares each with the Go's own answers.
#[test]
fn compare_client() {
    let Ok(state) = std::env::var("CMP_CLIENT") else {
        return;
    };
    let _l = crate::tests::lock();
    let dir = std::env::var("CMP_DIR").unwrap();
    socket_env(&dir);
    wait_ready(&state);
    set_alive(|pid| pid % 2 == 1);
    let all = cases(".");
    let mut results = Vec::new();
    for (line, c) in all.iter().enumerate() {
        if c.op != "store" {
            continue;
        }
        // SAFETY: the test holds LOCK.
        unsafe { std::env::set_var("XDG_STATE_HOME", format!("{state}/{line}")) };
        let i: StoreIn = de(&c.in_);
        let got = run_store_ops(&Store::new(".", "cmp", "claude"), &i.ops, &|n| {
            let mut saved = false;
            strip_protocol::call("note", &n, &mut saved).unwrap();
        });
        results.push((
            "store Rust client, Go server".to_string(),
            c.out.clone(),
            got,
        ));
    }
    set_alive(crate::running);
    assert_eq!(report(results), 0, "the Rust client differs from the Go");
}

/// Waits for the servers under state to say they are serving, at most two minutes.
fn wait_ready(state: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !std::path::Path::new(&format!("{state}/ready")).exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "no server under {state}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Works in $CMP_DIR, where the state folders' paths are short, and leaves the client no
/// strip-owner to start: no at-update records and an empty PATH, so a missing server fails
/// the call instead of starting one.
fn socket_env(dir: &str) {
    std::env::set_current_dir(dir).unwrap();
    // SAFETY: the callers hold LOCK.
    unsafe {
        std::env::set_var("LOCALAPPDATA", "no-apps");
        std::env::set_var("PATH", "");
        std::env::remove_var("STRIP_TICKETS");
    }
}

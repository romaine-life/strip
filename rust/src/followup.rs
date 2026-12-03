//! Follow-ups: work packages a conversation filed for later (AGT-3) (followup.go).

use std::collections::BTreeMap;

use gojson::{RawMessage, go_struct};
use serde_json::{Value, json};

use crate::session::{project_for, repo_name};
use crate::strip::{Entry, Model, State, Store, Ticket, ticket_name, ticket_url};
use crate::ticket::{WorkPackage, open_project, ticket_ok};
use crate::workpackage::status_href;
use crate::{Error, gostr, omit};

go_struct! {
    /// A work package this conversation filed for later (AGT-3). Its brief lives in
    /// OpenProject's Brief field; the strip keeps only what says where the follow-up stands.
    pub struct FollowUp as "strip.FollowUp" {
        /// OpenProject's number.
        pub id: String = "id" as "string",
        /// Its project-based ID.
        pub key: String = "key" as "string",
        pub title: String = "title" as "string",
        /// What the session spawned for it is called (ATC-190).
        #[serde(skip_serializing_if = "String::is_empty")]
        pub name: String = "name" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub repo: String = "repo" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub dir: String = "dir" as "string",
        pub filed: i64 = "filed" as "int64",
        #[serde(skip_serializing_if = "omit::i64")]
        pub spawned: i64 = "spawned" as "int64",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub window: String = "window" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub session: String = "session" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub status: String = "status" as "string",
        #[serde(skip_serializing_if = "omit::bool")]
        pub closed: bool = "closed" as "bool",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub brief: String = "brief" as "string",
    }
}

// The limits a follow-up's words are held to (HOMECFG-218).
pub(crate) const TITLE_MOST: usize = 120;
pub(crate) const DESCRIPTION_MOST: usize = 1000;
pub(crate) const BRIEF_MOST: usize = 500;
pub(crate) const NAME_MOST: usize = 25;

/// What `tmux-strip followup` asks the filing agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FollowUpRequest {
    pub title: String,
    pub description: String,
    pub brief: String,
    pub name: String,
    /// "" for the repo dir is in.
    pub repo: String,
    pub dir: String,
}

/// What each of the request's words is for, as the tool asks them.
pub fn follow_up_questions() -> Vec<[String; 2]> {
    vec![
        [
            "--title".into(),
            format!(
                "what's wrong or missing, in a few plain words: the work package's subject (one line, at most {TITLE_MOST} characters)"
            ),
        ],
        [
            "--description".into(),
            format!(
                "the symptom as the person would notice it, for the work package's record: what's wrong, not why or how to fix it (at most {DESCRIPTION_MOST} characters)"
            ),
        ],
        [
            "--brief".into(),
            format!(
                "what the session that picks this up reads first: the symptom in two or three plain sentences, written as this conversation speaking and naming the person in the third person, never in their voice (\"Nelson wants…\", not \"I'd like my…\"). No investigation, no proposed fix, no questions for it to settle, no shorthand from this conversation; it works the problem out itself and can look back at this conversation if it needs to (at most {BRIEF_MOST} characters)"
            ),
        ],
        [
            "--name".into(),
            format!(
                "what the session that picks this up is called, in its window and among the other sessions: lowercase words joined by hyphens, at most {NAME_MOST} characters"
            ),
        ],
    ]
}

/// `^[a-z0-9]+(-[a-z0-9]+)*$`, a session's name as at-claude takes it.
fn session_name_ok(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

impl FollowUpRequest {
    /// What the request is missing or holds too much of, as one message.
    pub fn check(&self) -> Result<(), Error> {
        let mut problems = Vec::new();
        for (flag, value, most) in [
            ("--title", &self.title, TITLE_MOST),
            ("--description", &self.description, DESCRIPTION_MOST),
            ("--brief", &self.brief, BRIEF_MOST),
        ] {
            let value = value.trim();
            let n = value.chars().count();
            if value.is_empty() {
                problems.push(format!("{flag} is missing"));
            } else if n > most {
                problems.push(format!("{flag} is {n} characters; at most {most}"));
            }
        }
        if self.title.trim().contains(['\r', '\n']) {
            problems.push("--title is more than one line".into());
        }
        let name = self.name.trim();
        if name.is_empty() {
            problems.push("--name is missing".into());
        } else if name.len() > NAME_MOST || !session_name_ok(name) {
            problems.push(format!(
                "--name {} is not lowercase words joined by hyphens, at most {NAME_MOST} characters",
                gostr::quote(name)
            ));
        }
        if !self.repo.is_empty() && !crate::plan::repo_ok(&self.repo) {
            problems.push(format!(
                "--repo {} is not a repo name",
                gostr::quote(&self.repo)
            ));
        }
        if !problems.is_empty() {
            return Err(Error(problems.join("; ")));
        }
        Ok(())
    }
}

/// The follow-up's work package.
pub fn follow_up_url(f: &FollowUp) -> String {
    ticket_url(&Ticket {
        id: f.id.clone(),
        key: f.key.clone(),
        ..Ticket::default()
    })
}

/// How the strip and panel name it.
pub fn follow_up_name(f: &FollowUp) -> String {
    ticket_name(&Ticket {
        id: f.id.clone(),
        key: f.key.clone(),
        ..Ticket::default()
    })
}

go_struct! {
    struct FieldName as "struct { Name string \"json:\\\"name\\\"\" }" {
        pub name: String = "name" as "string",
    }
}

/// The API's name for the Brief field on work packages of a schema, such as
/// "customField1", looked up, since OpenProject numbers its custom fields in the order they
/// were made.
pub(crate) fn brief_field(schema: &str) -> Result<String, Error> {
    let mut fields: Option<BTreeMap<String, RawMessage>> = None;
    open_project(
        "GET",
        schema.strip_prefix("/api/v3").unwrap_or(schema),
        None,
        Some(&mut fields),
    )?;
    for (name, raw) in fields.iter().flatten() {
        if !name.starts_with("customField") {
            continue;
        }
        if let Ok(field) = gojson::from_raw::<FieldName>(raw)
            && field.name == "Brief"
        {
            return Ok(name.clone());
        }
    }
    Err(Error(format!(
        "OpenProject has no Brief field on {schema} (OPADMIN-26)"
    )))
}

/// OpenProject's Task, the type every session's work package has.
const TASK_TYPE: i64 = 1;

/// Files the follow-up in the project named for its repo, with its brief, and relates it to
/// the work package the conversation is on, if any. A follow-up filed whose relating failed
/// comes back with the error, as the Go's does, since it is filed all the same; one not filed
/// comes back empty.
#[allow(clippy::result_large_err)] // the follow-up rides with the error, as the Go's (f, err)
pub fn file_follow_up(r: &FollowUpRequest, parent: &str) -> Result<FollowUp, (FollowUp, Error)> {
    let none = |e: Error| (FollowUp::default(), e);
    r.check().map_err(none)?;
    let repo = if r.repo.is_empty() {
        repo_name(&r.dir)
    } else {
        r.repo.clone()
    };
    let (project, _) = project_for(&repo).map_err(none)?;
    let field =
        brief_field(&format!("/work_packages/schemas/{project}-{TASK_TYPE}")).map_err(none)?;
    let mut body = serde_json::Map::new();
    body.insert("subject".into(), json!(r.title.trim()));
    body.insert(
        "description".into(),
        json!({"format": "markdown", "raw": r.description.trim()}),
    );
    body.insert(field, json!({"format": "markdown", "raw": r.brief.trim()}));
    body.insert(
        "_links".into(),
        json!({"type": {"href": format!("/api/v3/types/{TASK_TYPE}")}}),
    );
    let mut wp = WorkPackage::default();
    open_project(
        "POST",
        &format!("/projects/{project}/work_packages"),
        Some(&Value::Object(body)),
        Some(&mut wp),
    )
    .map_err(none)?;
    let f = FollowUp {
        id: wp.id.to_string(),
        key: wp.display_id.clone(),
        title: wp.subject.clone(),
        repo,
        dir: r.dir.clone(),
        filed: crate::clock::now().timestamp().as_second(),
        status: wp.links.status.title.clone(),
        brief: r.brief.trim().to_string(),
        name: r.name.trim().to_string(),
        ..FollowUp::default()
    };
    if !parent.is_empty() {
        let mut related = crate::ticket::Nothing::default();
        let body = json!({"type": "relates", "_links": {"to": {"href": format!("/api/v3/work_packages/{}", f.id)}}});
        if let Err(e) = open_project(
            "POST",
            &format!("/work_packages/{parent}/relations"),
            Some(&body),
            Some(&mut related),
        ) {
            let e = Error(format!(
                "filed {}, but relating it to {parent} failed: {e}",
                follow_up_name(&f)
            ));
            return Err((f, e));
        }
    }
    Ok(f)
}

/// A follow-up as OpenProject has it now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FollowUpRead {
    pub key: String,
    pub title: String,
    pub status: String,
    pub brief: String,
    pub closed: bool,
}

go_struct! {
    struct About as "struct { DisplayID string \"json:\\\"displayId\\\"\"; Subject string \"json:\\\"subject\\\"\"; Links struct { Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" } \"json:\\\"_links\\\"\"; Embedded struct { Status struct { Name string \"json:\\\"name\\\"\"; IsClosed bool \"json:\\\"isClosed\\\"\" } \"json:\\\"status\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub display_id: String = "displayId" as "string",
        pub subject: String = "subject" as "string",
        pub links: AboutLinks = "_links" as "struct { Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" }",
        pub embedded: AboutEmbedded = "_embedded" as "struct { Status struct { Name string \"json:\\\"name\\\"\"; IsClosed bool \"json:\\\"isClosed\\\"\" } \"json:\\\"status\\\"\" }",
    }
}

go_struct! {
    struct AboutLinks as "struct { Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" }" {
        pub schema: crate::ticket::Href = "schema" as "struct { Href string \"json:\\\"href\\\"\" }",
    }
}

go_struct! {
    struct AboutEmbedded as "struct { Status struct { Name string \"json:\\\"name\\\"\"; IsClosed bool \"json:\\\"isClosed\\\"\" } \"json:\\\"status\\\"\" }" {
        pub status: AboutStatus = "status" as "struct { Name string \"json:\\\"name\\\"\"; IsClosed bool \"json:\\\"isClosed\\\"\" }",
    }
}

go_struct! {
    struct AboutStatus as "struct { Name string \"json:\\\"name\\\"\"; IsClosed bool \"json:\\\"isClosed\\\"\" }" {
        pub name: String = "name" as "string",
        pub is_closed: bool = "isClosed" as "bool",
    }
}

/// Reads the follow-up's work package, its brief included.
pub fn read_follow_up(id: &str) -> Result<FollowUpRead, Error> {
    if !ticket_ok(id) {
        return Err(Error(format!(
            "invalid work package id {}",
            gostr::quote(id)
        )));
    }
    let mut wp: Option<BTreeMap<String, RawMessage>> = None;
    open_project("GET", &format!("/work_packages/{id}"), None, Some(&mut wp))?;
    let raw = gojson::marshal(&wp).map_err(|e| Error(e.to_string()))?;
    let about: About = gojson::unmarshal(&raw).map_err(|e| Error(e.to_string()))?;
    let mut read = FollowUpRead {
        key: about.display_id,
        title: about.subject,
        status: about.embedded.status.name,
        closed: about.embedded.status.is_closed,
        ..FollowUpRead::default()
    };
    let field = brief_field(&about.links.schema.href)?;
    let mut brief = crate::ticket::RawText::default();
    if let Some(value) = wp.as_ref().and_then(|m| m.get(&field))
        && value.0.as_ref().is_some_and(|v| !v.is_null())
    {
        gojson::from_raw_into(value, &mut brief).map_err(|e| Error(e.to_string()))?;
    }
    read.brief = brief.raw.trim().to_string();
    Ok(read)
}

/// Closes the follow-up as Rejected, saying it was dropped from the strip.
pub fn drop_follow_up(id: &str) -> Result<(), Error> {
    if !ticket_ok(id) {
        return Err(Error(format!(
            "invalid work package id {}",
            gostr::quote(id)
        )));
    }
    let status = status_href("Rejected")?;
    let mut wp = crate::ticket::LockVersion::default();
    open_project("GET", &format!("/work_packages/{id}"), None, Some(&mut wp))?;
    let mut done = crate::ticket::Nothing::default();
    open_project(
        "POST",
        &format!("/work_packages/{id}/activities"),
        Some(&json!({"comment": {"raw": "Dropped from the strip: not wanted."}})),
        Some(&mut done),
    )?;
    open_project(
        "PATCH",
        &format!("/work_packages/{id}"),
        Some(&json!({"lockVersion": wp.lock_version, "_links": {"status": {"href": status}}})),
        Some(&mut done),
    )
}

impl Store {
    /// Puts a follow-up the conversation filed on its strip.
    pub fn add_follow_up(&self, f: &FollowUp) -> Result<(), Error> {
        self.update(|m| {
            m.follow_ups.push(f.clone());
            m.history.insert(
                0,
                Entry {
                    at: f.filed,
                    text: format!("Follow-up {} filed: {}", follow_up_name(f), f.title),
                    url: follow_up_url(f),
                },
            );
            Ok(())
        })
    }

    /// Changes the follow-up with id, and says whether the conversation has it.
    pub fn change_follow_up(
        &self,
        id: &str,
        mut change: impl FnMut(&mut FollowUp, &mut Model),
    ) -> Result<bool, Error> {
        let mut found = false;
        self.update(|m| {
            found = false;
            for i in 0..m.follow_ups.len() {
                if i < m.follow_ups.len() && (m.follow_ups[i].id == id || m.follow_ups[i].key == id)
                {
                    let mut f = std::mem::take(&mut m.state.follow_ups[i]);
                    change(&mut f, m);
                    if i < m.follow_ups.len() {
                        m.state.follow_ups[i] = f;
                    }
                    found = true;
                }
            }
            Ok(())
        })?;
        Ok(found)
    }
}

impl Model {
    /// The conversation's follow-up named by id: its OpenProject id, its project-based key
    /// or its URL.
    pub fn follow_up(&self, id: &str) -> Option<FollowUp> {
        self.follow_ups
            .iter()
            .find(|f| f.id == id || f.key == id || follow_up_url(f) == id)
            .cloned()
    }
}

impl FollowUp {
    /// Records where OpenProject says a follow-up stands, and says whether that changed.
    pub fn learn(&mut self, read: &FollowUpRead) -> bool {
        let before = self.clone();
        if !read.key.is_empty() {
            self.key = read.key.clone();
        }
        if !read.title.is_empty() {
            self.title = read.title.clone();
        }
        self.status = read.status.clone();
        self.closed = read.closed;
        self.brief = read.brief.clone();
        *self != before
    }
}

/// Applies an OpenProject event about the work package key to a conversation's saved state,
/// and returns the state with it and whether anything changed.
pub fn hear_closed(state: &[u8], key: &str, closed: bool) -> (Vec<u8>, bool) {
    if state.is_empty() {
        return (state.to_vec(), false);
    }
    let Ok(mut st) = gojson::unmarshal::<State>(state) else {
        return (state.to_vec(), false);
    };
    let mut changed = false;
    for f in st.follow_ups.iter_mut() {
        if f.key == key && f.closed != closed {
            f.closed = closed;
            // The event says closed or not, not the status's name; the panel reads it.
            f.status = String::new();
            changed = true;
        }
    }
    if !changed {
        return (state.to_vec(), false);
    }
    match gojson::marshal(&st) {
        Ok(next) => (next, true),
        Err(_) => (state.to_vec(), false),
    }
}

// The follow-up glyphs: one waiting for a session, one a session was started for, and one
// closed. Colour says only that one waits for the person.
pub(crate) const FOLLOW_UP_WAITING: &str = "◇";
pub(crate) const FOLLOW_UP_SPAWNED: &str = "◈";
pub(crate) const FOLLOW_UP_CLOSED: &str = "◆";
const FOLLOW_UP_COLOUR: &str = "#FFB454";

/// The tmux range a click on the nth follow-up reports.
pub fn follow_up_range(n: i64) -> String {
    format!("followup{n}")
}

/// The follow-up a click names, none for any other part of the strip.
pub fn parse_follow_up_range(part: &str) -> Option<i64> {
    let n = crate::plan::scan_int(part.strip_prefix("followup")?)?;
    (n >= 0 && follow_up_range(n) == part).then_some(n)
}

impl Model {
    /// The conversation's follow-ups as the strip draws them, in tmux's style syntax, each
    /// glyph a range of its own so a click opens it; "" with none.
    pub fn follow_up_line(&self) -> String {
        if self.follow_ups.is_empty() {
            return String::new();
        }
        let mut b = String::new();
        for (i, f) in self.follow_ups.iter().enumerate() {
            if i > 0 {
                b.push(' ');
            }
            let (glyph, colour) = if f.closed {
                (FOLLOW_UP_CLOSED, crate::plan::PLAN_LINK)
            } else if f.spawned != 0 {
                (FOLLOW_UP_SPAWNED, "default")
            } else {
                (FOLLOW_UP_WAITING, FOLLOW_UP_COLOUR)
            };
            b.push_str(&format!(
                "#[range=user|{},fg={colour}]{glyph}#[norange]",
                follow_up_range(i as i64)
            ));
        }
        b.push_str("#[fg=default]");
        b
    }
}

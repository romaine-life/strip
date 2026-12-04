//! A session's work package, and the work packages its transcript names (session.go).

use std::sync::LazyLock;

use gojson::go_struct;
use regex::Regex;
use serde_json::json;

use crate::strip::{Entry, Model, Store, Ticket, ticket_name, ticket_url};
use crate::ticket::{Href, WorkPackage, linear_tickets, open_project, read_ticket};
use crate::workpackage::{pick_project, projects};
use crate::{Error, gostr};

/// Where a session opened outside any repo files its work package (OPADMIN-12).
const CATCH_ALL: &str = "Sessions";

/// A work package link; a bare #42 is left alone, since PR numbers look the same. Go's `\b`
/// and `\s` are ASCII's.
static LINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    let host = authclient::OPENPROJECT_URL.trim_start_matches("https://");
    Regex::new(&format!(
        r"{}/(?:projects/[^/\t\n\x0C\r ]+/)?(?:work_packages|wp)/([0-9]{{1,7}}|[A-Z][A-Z0-9_]{{0,9}}-[0-9]{{1,7}})(?-u:\b)",
        regex::escape(host)
    ))
    .expect("the work package link pattern")
});

/// A Linear issue link, on a work machine; a bare key is left alone.
static LINEAR_LINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"linear\.app/[a-z0-9-]+/issue/([A-Z][A-Z0-9]{0,9}-[0-9]{1,7})(?-u:\b)")
        .expect("the Linear link pattern")
});

/// The repo a folder is in, by its origin's name (a workspace clone's folder is its
/// branch), else its top folder; "" outside a repo.
pub(crate) fn repo_name(cwd: &str) -> String {
    let git = |args: &[&str]| -> String {
        let out = std::process::Command::new("git")
            .args(["-c", "safe.directory=*", "-C", cwd])
            .args(args)
            .stderr(std::process::Stdio::null())
            .output();
        match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
            _ => String::new(),
        }
    };
    let origin = git(&["remote", "get-url", "origin"]);
    let origin = origin.trim_end_matches('/');
    if !origin.is_empty() {
        let tail = match gostr::last_index_any(origin, "/:\\") {
            Some(i) => &origin[i + 1..],
            None => origin,
        };
        return tail.strip_suffix(".git").unwrap_or(tail).to_string();
    }
    let top = git(&["rev-parse", "--show-toplevel"]);
    if !top.is_empty() {
        return gostr::file_base(&top);
    }
    String::new()
}

go_struct! {
    pub(crate) struct ProjectLinks as "struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" }" {
        pub parent: Href = "parent" as "struct { Href string \"json:\\\"href\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct ProjectElement as "struct { ID int \"json:\\\"id\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub id: i64 = "id" as "int",
        pub name: String = "name" as "string",
        pub links: ProjectLinks = "_links" as "struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct ProjectElements as "struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<ProjectElement> = "elements" as "[]struct { ID int \"json:\\\"id\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct ProjectList as "struct { Embedded struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub embedded: ProjectElements = "_embedded" as "struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct Made as "struct { ID int \"json:\\\"id\\\"\" }" {
        pub id: i64 = "id" as "int",
    }
}

/// The top-level project named for the repo (OPADMIN-12: one flat project per repo), made
/// the first time a session opens in a repo without one.
pub(crate) fn project_for(repo: &str) -> Result<(i64, String), Error> {
    let name = if repo.is_empty() { CATCH_ALL } else { repo };
    let mut all = ProjectList::default();
    open_project("GET", "/projects?pageSize=1000", None, Some(&mut all))?;
    for p in &all.embedded.elements {
        if p.links.parent.href.is_empty() && gostr::equal_fold(&p.name, name) {
            return Ok((p.id, p.name.clone()));
        }
    }
    let about = if repo.is_empty() {
        "Claude sessions opened outside any repo, until a session moves its work package to the project it belongs in (OPADMIN-12).".to_string()
    } else {
        format!(
            "Work in the {repo} repo. Made by a Claude session that opened there with no project for it (OPADMIN-12)."
        )
    };
    let mut made = Made::default();
    open_project(
        "POST",
        "/projects",
        Some(&json!({"name": name, "description": {"raw": about}})),
        Some(&mut made),
    )?;
    Ok((made.id, name.to_string()))
}

/// Names the project, by identifier or name, a session's work package is filed in instead
/// of its repo's: at-claude sets it on a session it opens for a journal, whose work package
/// is the entry, in the journal's project (SES-453).
pub const SESSION_PROJECT_ENV: &str = "AT_CLAUDE_PROJECT";

/// The project SESSION_PROJECT_ENV names, "" when it names none.
pub fn session_project() -> String {
    std::env::var(SESSION_PROJECT_ENV)
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

/// Names, by its project-based ID, the open work package a session was started to go on
/// with: at-claude sets it on a session started from an item in its picker (ATC-277), and the
/// session hook makes that the session's work package in place of filing one from its first
/// message.
pub const SESSION_WORK_PACKAGE_ENV: &str = "AT_CLAUDE_WORK_PACKAGE";

/// The work package SESSION_WORK_PACKAGE_ENV names, "" when it names none.
pub fn session_work_package() -> String {
    std::env::var(SESSION_WORK_PACKAGE_ENV)
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

/// The project a session's work package goes in: the one SESSION_PROJECT_ENV names, at any
/// level and never the repo's in its place, else the repo's (project_for).
fn session_project_for(cwd: &str) -> Result<(i64, String), Error> {
    let named = session_project();
    if named.is_empty() {
        return project_for(&repo_name(cwd));
    }
    let p = pick_project(&projects()?, &named).map_err(|e| {
        Error(format!(
            "{SESSION_PROJECT_ENV} names a project OpenProject doesn't have: {}",
            e.0
        ))
    })?;
    Ok((p.id, p.name))
}

/// Files the work package a session goes towards (HOMECFG-71), from its first message, in
/// the project SESSION_PROJECT_ENV names or else the one named for its repo, and says which
/// project that is.
pub fn open_session_ticket(
    session: &str,
    cwd: &str,
    message: &str,
) -> Result<(Ticket, String), Error> {
    let (project, name) = session_project_for(cwd)?;
    let message = message.trim();
    let first = message.split_once('\n').map_or(message, |(f, _)| f);
    let quoted = format!("> {}", gostr::limit(message, 4000).replace('\n', "\n> "));
    let mut wp = WorkPackage::default();
    open_project(
        "POST",
        &format!("/projects/{project}/work_packages"),
        Some(&json!({
            "subject": gostr::limit(first.trim(), 120),
            "description": {
                "format": "markdown",
                "raw": format!("Opened when a Claude session started, in `{cwd}` (session {session}). Its first message:\n\n{quoted}"),
            },
            "_links": {"type": {"href": "/api/v3/types/1"}},
        })),
        Some(&mut wp),
    )?;
    Ok((wp.ticket(), name))
}

impl Store {
    /// Lists the work packages the transcript has named since the last read, and returns
    /// those OpenProject hasn't described yet.
    fn note_named(&self, path: &str) -> Result<Vec<String>, Error> {
        let mut unknown = Vec::new();
        self.update(|m| {
            unknown.clear();
            let mut named = Vec::new();
            let next = transcript::read(path, m.transcript_read, |text| {
                let links = if linear_tickets() {
                    &*LINEAR_LINK_RE
                } else {
                    &*LINK_RE
                };
                for found in links.captures_iter(text) {
                    named.push(found[1].to_string());
                }
            })
            .map_err(|e| Error(e.to_string()))?;
            let now = crate::clock::now().unix_secs();
            'next: for id in named {
                for t in m.state.tickets.iter_mut() {
                    if t.id == id || t.key == id {
                        t.seen = now;
                        t.is_cleared = false;
                        if t.title.is_empty() {
                            unknown.push(id.clone());
                        }
                        continue 'next;
                    }
                }
                m.tickets.push(Ticket {
                    id: id.clone(),
                    seen: now,
                    ..Ticket::default()
                });
                let url = ticket_url(&Ticket {
                    id: id.clone(),
                    ..Ticket::default()
                });
                m.history.insert(
                    0,
                    Entry {
                        at: now,
                        text: format!("{id} named in the chat"),
                        url,
                    },
                );
                unknown.push(id);
            }
            m.transcript_read = next;
            Ok(())
        })?;
        Ok(unknown)
    }

    /// Keeps the list of work packages in step with the conversation, and says whether it
    /// changed. OpenProject not answering leaves a row as named, a link without a title,
    /// until a later mention.
    pub fn note_transcript(&self, home: &str, path: &str) -> Result<bool, Error> {
        let unknown = self.note_named(path)?;
        for id in &unknown {
            let Ok(t) = read_ticket(home, id) else {
                continue;
            };
            self.learn(id, &t)?;
        }
        Ok(!unknown.is_empty())
    }

    /// Records a status work-item-management set gave t from this conversation. Its own work
    /// package closing marks the conversation closed until the person's next message, and
    /// moving it to an open status takes that back; any other leaves it as it is.
    pub fn note_status(&self, t: &Ticket, closed: bool) -> Result<(), Error> {
        let own = |m: &Model| {
            !m.focus.ticket.is_empty() && (m.focus.ticket == t.id || m.focus.ticket == t.key)
        };
        if !own(&self.load()) {
            return Ok(());
        }
        self.update(|m| {
            if own(m) {
                m.closed = String::new();
                if closed {
                    m.closed = ticket_name(t);
                }
            }
            Ok(())
        })
    }

    /// Takes the closed mark off as the person sends a message.
    pub fn clear_closed(&self) -> Result<(), Error> {
        if self.load().closed.is_empty() {
            return Ok(());
        }
        self.update(|m| {
            m.closed = String::new();
            Ok(())
        })
    }

    /// Records OpenProject's answer for the row listed as asked, leaving a row dismissed
    /// while the request ran dismissed.
    fn learn(&self, asked: &str, got: &Ticket) -> Result<(), Error> {
        self.update(|m| {
            let mut next = got.clone();
            for t in &m.tickets {
                if t.id == asked {
                    next.is_cleared = t.is_cleared;
                }
            }
            m.state.put_ticket(asked, next);
            Ok(())
        })
    }
}

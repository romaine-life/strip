//! Calls to the home OpenProject's API as this machine, and a work package as the strip
//! lists it (ticket.go).

use std::io::Read;
use std::sync::{Arc, RwLock};

use gojson::{Decode, go_struct};
use serde_json::Value;

use crate::strip::Ticket;
use crate::{Error, gostr};

/// `^(?:[0-9]{1,7}|[A-Z][A-Z0-9_]{0,9}-[0-9]{1,7})$`
pub(crate) fn ticket_ok(id: &str) -> bool {
    let digits = |s: &str| (1..=7).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    if digits(id) {
        return true;
    }
    let Some((project, number)) = id.rsplit_once('-') else {
        return false;
    };
    let b = project.as_bytes();
    !b.is_empty()
        && b.len() <= 10
        && b[0].is_ascii_uppercase()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'_')
        && digits(number)
}

/// What answers a call in place of OpenProject: the method, the path under /api/v3, and the
/// body as Go's encoder writes it; it gives the answer's body, as a 2xx answer's.
pub type OpenProjectFake =
    dyn Fn(&str, &str, Option<&[u8]>) -> Result<Vec<u8>, Error> + Send + Sync;

static FAKE: RwLock<Option<Arc<OpenProjectFake>>> = RwLock::new(None);

/// Puts f in OpenProject's place, as the Go's tests replace openProject; None puts
/// OpenProject back.
#[doc(hidden)]
pub fn set_open_project(f: Option<Arc<OpenProjectFake>>) {
    *FAKE.write().unwrap_or_else(|e| e.into_inner()) = f;
}

/// Calls the home OpenProject's API as this machine, filling out from its answer.
pub(crate) fn open_project<O: Decode + Send>(
    method: &str,
    path: &str,
    body: Option<&Value>,
    out: Option<&mut O>,
) -> Result<(), Error> {
    let payload = match body {
        Some(b) => Some(gojson::encode_line(b, true).map_err(|e| Error(e.to_string()))?),
        None => None,
    };
    let fake = FAKE.read().unwrap_or_else(|e| e.into_inner()).clone();
    let answer = match fake {
        Some(f) => f(method, path, payload.as_deref())?,
        None => call(method, path, payload)?,
    };
    let Some(out) = out else {
        return Ok(());
    };
    if answer.is_empty() {
        return Err(Error("EOF".into()));
    }
    gojson::decode_first_into(&answer, None, out).map_err(|e| Error(e.to_string()))
}

/// The call over the network, as the Go's openProject makes it.
fn call(method: &str, path: &str, payload: Option<Vec<u8>>) -> Result<Vec<u8>, Error> {
    let credentials =
        authclient::read_openproject_credentials().map_err(|e| Error(e.to_string()))?;
    let url = format!("{}/api/v3{path}", authclient::OPENPROJECT_URL);
    let mut req = netclient::Request::new(method, &url)
        .header("Authorization", &format!("Bearer {}", credentials.token))
        .header("Content-Type", "application/json");
    if let Some(p) = payload {
        req = req.body(p);
    }
    let mut res = netclient::client()
        .send(req)
        .map_err(|e| Error(e.to_string()))?;
    let mut body = Vec::new();
    if !(200..=299).contains(&res.status()) {
        let _ = res.body().take(1 << 20).read_to_end(&mut body);
        return Err(refusal(res.status_line(), &body));
    }
    res.body()
        .read_to_end(&mut body)
        .map_err(|e| Error(e.to_string()))?;
    Ok(body)
}

go_struct! {
    struct ErrorMessage as "struct { Message string \"json:\\\"message\\\"\" }" {
        pub message: String = "message" as "string",
    }
}

go_struct! {
    struct ErrorList as "struct { Errors []struct { Message string \"json:\\\"message\\\"\" } \"json:\\\"errors\\\"\" }" {
        pub errors: Vec<ErrorMessage> = "errors" as "[]struct { Message string \"json:\\\"message\\\"\" }",
    }
}

go_struct! {
    struct Refusal as "struct { Message string \"json:\\\"message\\\"\"; Embedded struct { Errors []struct { Message string \"json:\\\"message\\\"\" } \"json:\\\"errors\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub message: String = "message" as "string",
        pub embedded: ErrorList = "_embedded" as "struct { Errors []struct { Message string \"json:\\\"message\\\"\" } \"json:\\\"errors\\\"\" }",
    }
}

/// A failed call's error with OpenProject's own reason, which its API v3 error body gives as
/// a message, and for a request breaking several rules as one message per rule. status is
/// the answer's status line ("422 Unprocessable Entity"), body at most its first MiB.
pub(crate) fn refusal(status: &str, body: &[u8]) -> Error {
    let body: Refusal = match gojson::decode_first(&body[..body.len().min(1 << 20)], None) {
        Ok(b) => b,
        Err(_) => return Error(format!("OpenProject: {status}")),
    };
    if body.message.is_empty() {
        return Error(format!("OpenProject: {status}"));
    }
    let mut reasons: Vec<String> = body
        .embedded
        .errors
        .into_iter()
        .filter(|e| !e.message.is_empty())
        .map(|e| e.message)
        .collect();
    if reasons.is_empty() {
        reasons = vec![body.message];
    }
    Error(format!("OpenProject: {status}: {}", reasons.join(" ")))
}

go_struct! {
    /// A link's title, as OpenProject's _links give one.
    pub(crate) struct Title as "struct { Title string \"json:\\\"title\\\"\" }" {
        pub title: String = "title" as "string",
    }
}

go_struct! {
    /// A link's address.
    pub(crate) struct Href as "struct { Href string \"json:\\\"href\\\"\" }" {
        pub href: String = "href" as "string",
    }
}

go_struct! {
    /// A formatted text's raw markdown.
    pub(crate) struct RawText as "struct { Raw string \"json:\\\"raw\\\"\" }" {
        pub raw: String = "raw" as "string",
    }
}

go_struct! {
    /// Go's `struct{}`: any object, kept as nothing.
    pub(crate) struct Nothing as "struct {}" {}
}

go_struct! {
    pub(crate) struct LockVersion as "struct { LockVersion int \"json:\\\"lockVersion\\\"\" }" {
        pub lock_version: i64 = "lockVersion" as "int",
    }
}

go_struct! {
    pub(crate) struct WorkPackageLinks as "struct { Status struct { Title string \"json:\\\"title\\\"\" }; Assignee struct { Title string \"json:\\\"title\\\"\" }; Priority struct { Title string \"json:\\\"title\\\"\" }; Project struct { Title string \"json:\\\"title\\\"\" } }" {
        pub status: Title = "Status" as "struct { Title string \"json:\\\"title\\\"\" }",
        pub assignee: Title = "Assignee" as "struct { Title string \"json:\\\"title\\\"\" }",
        pub priority: Title = "Priority" as "struct { Title string \"json:\\\"title\\\"\" }",
        pub project: Title = "Project" as "struct { Title string \"json:\\\"title\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct IsClosed as "struct { IsClosed bool \"json:\\\"isClosed\\\"\" }" {
        pub is_closed: bool = "isClosed" as "bool",
    }
}

go_struct! {
    pub(crate) struct WorkPackageEmbedded as "struct { Status struct { IsClosed bool \"json:\\\"isClosed\\\"\" } \"json:\\\"status\\\"\" }" {
        pub status: IsClosed = "status" as "struct { IsClosed bool \"json:\\\"isClosed\\\"\" }",
    }
}

go_struct! {
    /// A work package as the strip reads one.
    pub(crate) struct WorkPackage as "strip.workPackage" {
        pub id: i64 = "id" as "int",
        pub display_id: String = "displayId" as "string",
        pub subject: String = "subject" as "string",
        pub description: RawText = "description" as "struct { Raw string \"json:\\\"raw\\\"\" }",
        pub links: WorkPackageLinks = "_links" as "struct { Status struct { Title string \"json:\\\"title\\\"\" }; Assignee struct { Title string \"json:\\\"title\\\"\" }; Priority struct { Title string \"json:\\\"title\\\"\" }; Project struct { Title string \"json:\\\"title\\\"\" } }",
        pub embedded: WorkPackageEmbedded = "_embedded" as "struct { Status struct { IsClosed bool \"json:\\\"isClosed\\\"\" } \"json:\\\"status\\\"\" }",
    }
}

impl WorkPackage {
    pub(crate) fn ticket(&self) -> Ticket {
        let mut t = Ticket {
            id: self.id.to_string(),
            key: self.display_id.clone(),
            title: self.subject.clone(),
            seen: crate::clock::now().timestamp().as_second(),
            ..Ticket::default()
        };
        t.info.status = self.links.status.title.clone();
        t.info.assignee = self.links.assignee.title.clone();
        t.info.priority = self.links.priority.title.clone();
        t.info.project = self.links.project.title.clone();
        t.info.description = self.description.raw.clone();
        t
    }
}

/// This is a work machine (STRIP_TICKETS=linear): its tickets are Linear's, and it never
/// reaches the home OpenProject.
pub fn linear_tickets() -> bool {
    std::env::var("STRIP_TICKETS").is_ok_and(|v| v == "linear")
}

/// Looks a ticket up in Linear; a command sets it from the pr tools, which hold the Linear
/// session.
pub type LinearReader = dyn Fn(&str) -> Result<Ticket, Error> + Send + Sync;

static LINEAR: RwLock<Option<Arc<LinearReader>>> = RwLock::new(None);

/// Sets how a Linear ticket is read, as the Go's ReadLinearTicket is set.
pub fn set_read_linear_ticket(f: Option<Arc<LinearReader>>) {
    *LINEAR.write().unwrap_or_else(|e| e.into_inner()) = f;
}

/// Reads a ticket: Linear's on a work machine, else the home OpenProject's work package.
pub fn read_ticket(_home: &str, id: &str) -> Result<Ticket, Error> {
    if linear_tickets() {
        let reader = LINEAR.read().unwrap_or_else(|e| e.into_inner()).clone();
        return match reader {
            Some(f) => f(id),
            None => Err(Error("no Linear ticket reader".into())),
        };
    }
    if !ticket_ok(id) {
        return Err(Error(format!(
            "invalid work package id {}",
            gostr::quote(id)
        )));
    }
    let mut wp = WorkPackage::default();
    open_project("GET", &format!("/work_packages/{id}"), None, Some(&mut wp))?;
    Ok(wp.ticket())
}

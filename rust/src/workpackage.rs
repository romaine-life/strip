//! The work-item-management command's calls (AGT-12): reading a work package, commenting on
//! it, and changing its subject, status, project or description (workpackage.go).

use std::collections::{BTreeMap, HashMap};

use gojson::{RawMessage, go_struct};
use serde_json::{Value, json};

use crate::followup::brief_field;
use crate::strip::{Ticket, ticket_url};
use crate::ticket::{Href, Nothing, RawText, Title, WorkPackage, open_project, ticket_ok};
use crate::{Error, gostr};

/// A work package as work-item-management show prints it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkPackageView {
    pub key: String,
    pub url: String,
    pub subject: String,
    pub project: String,
    pub type_: String,
    pub status: String,
    pub assignee: String,
    pub description: String,
    pub brief: String,
    /// None is Go's nil: no relations read.
    pub relations: Option<Vec<Relation>>,
    /// None is Go's nil: comments not asked for, or none with text.
    pub comments: Option<Vec<Comment>>,
}

/// One link from this work package to another, named from this side: AGT-9 "blocks" AGT-12
/// shows on AGT-12 as "blocked by AGT-9".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relation {
    pub kind: String,
    pub key: String,
    pub subject: String,
}

go_struct! {
    pub(crate) struct HrefTitle as "struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }" {
        pub href: String = "href" as "string",
        pub title: String = "title" as "string",
    }
}

go_struct! {
    pub(crate) struct FromTo as "struct { From struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }; To struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } }" {
        pub from: HrefTitle = "From" as "struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }",
        pub to: HrefTitle = "To" as "struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct RelationElement as "struct { Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }; To struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } } \"json:\\\"_links\\\"\" }" {
        pub type_: String = "type" as "string",
        pub reverse_type: String = "reverseType" as "string",
        pub links: FromTo = "_links" as "struct { From struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }; To struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } }",
    }
}

go_struct! {
    pub(crate) struct RelationElements as "struct { Elements []struct { Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }; To struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<RelationElement> = "elements" as "[]struct { Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }; To struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } } \"json:\\\"_links\\\"\" }",
    }
}

go_struct! {
    /// A work package's links as show reads them: the Go's relations, with no link IDs.
    pub(crate) struct Relations as "strip.relations" {
        pub embedded: RelationElements = "_embedded" as "struct { Elements []struct { Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }; To struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct DisplayId as "struct { DisplayID string \"json:\\\"displayId\\\"\" }" {
        pub display_id: String = "displayId" as "string",
    }
}

/// Every link work package number has, either way round, with the other side's
/// project-based ID, which the link itself carries only as a number.
fn relations_of(number: i64) -> Result<Vec<Relation>, Error> {
    let mut all = Relations::default();
    open_project(
        "GET",
        &format!("/work_packages/{number}/relations"),
        None,
        Some(&mut all),
    )?;
    let me = format!("/api/v3/work_packages/{number}");
    let mut out = Vec::new();
    for r in &all.embedded.elements {
        let (mut kind, mut other) = (r.type_.clone(), &r.links.to);
        if r.links.to.href == me {
            kind = r.reverse_type.clone();
            other = &r.links.from;
        }
        let kind = kind.replace('_', " ");
        let mut key = other
            .href
            .strip_prefix("/api/v3/work_packages/")
            .unwrap_or(&other.href)
            .to_string();
        let mut wp = DisplayId::default();
        let path = other.href.strip_prefix("/api/v3").unwrap_or(&other.href);
        if open_project("GET", path, None, Some(&mut wp)).is_ok() && !wp.display_id.is_empty() {
            key = wp.display_id;
        }
        out.push(Relation {
            kind,
            key,
            subject: other.title.clone(),
        });
    }
    Ok(out)
}

/// One comment in a work package's history.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    /// What work-item-management comment --edit takes.
    pub number: i64,
    pub at: gotime::Time,
    pub author: String,
    pub text: String,
}

go_struct! {
    pub(crate) struct UserLink as "struct { User struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"user\\\"\" }" {
        pub user: Href = "user" as "struct { Href string \"json:\\\"href\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct Activity as "struct { Comment struct { Raw string \"json:\\\"raw\\\"\" } \"json:\\\"comment\\\"\"; ID int \"json:\\\"id\\\"\"; CreatedAt time.Time \"json:\\\"createdAt\\\"\"; Links struct { User struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"user\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub comment: RawText = "comment" as "struct { Raw string \"json:\\\"raw\\\"\" }",
        pub id: i64 = "id" as "int",
        pub created_at: gotime::Time = "createdAt" as "time.Time",
        pub links: UserLink = "_links" as "struct { User struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"user\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct ActivityElements as "struct { Elements []struct { Comment struct { Raw string \"json:\\\"raw\\\"\" } \"json:\\\"comment\\\"\"; ID int \"json:\\\"id\\\"\"; CreatedAt time.Time \"json:\\\"createdAt\\\"\"; Links struct { User struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"user\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<Activity> = "elements" as "[]struct { Comment struct { Raw string \"json:\\\"raw\\\"\" } \"json:\\\"comment\\\"\"; ID int \"json:\\\"id\\\"\"; CreatedAt time.Time \"json:\\\"createdAt\\\"\"; Links struct { User struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"user\\\"\" } \"json:\\\"_links\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct Activities as "strip.activities" {
        pub embedded: ActivityElements = "_embedded" as "struct { Elements []struct { Comment struct { Raw string \"json:\\\"raw\\\"\" } \"json:\\\"comment\\\"\"; ID int \"json:\\\"id\\\"\"; CreatedAt time.Time \"json:\\\"createdAt\\\"\"; Links struct { User struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"user\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }",
    }
}

/// Says why id isn't a work package's ID.
pub fn check_work_package_id(id: &str) -> Result<(), Error> {
    check_id(id)
}

pub(crate) fn check_id(id: &str) -> Result<(), Error> {
    if !ticket_ok(id) {
        return Err(Error(format!(
            "invalid work package id {}: give its project-based ID, such as AGT-12",
            gostr::quote(id)
        )));
    }
    Ok(())
}

go_struct! {
    pub(crate) struct ViewLinks as "struct { Status struct { Title string \"json:\\\"title\\\"\" }; Assignee struct { Title string \"json:\\\"title\\\"\" }; Project struct { Title string \"json:\\\"title\\\"\" }; Type struct { Title string \"json:\\\"title\\\"\" }; Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" }" {
        pub status: Title = "Status" as "struct { Title string \"json:\\\"title\\\"\" }",
        pub assignee: Title = "Assignee" as "struct { Title string \"json:\\\"title\\\"\" }",
        pub project: Title = "Project" as "struct { Title string \"json:\\\"title\\\"\" }",
        pub type_: Title = "Type" as "struct { Title string \"json:\\\"title\\\"\" }",
        pub schema: Href = "schema" as "struct { Href string \"json:\\\"href\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct ViewPackage as "struct { ID int \"json:\\\"id\\\"\"; DisplayID string \"json:\\\"displayId\\\"\"; Subject string \"json:\\\"subject\\\"\"; Description struct { Raw string \"json:\\\"raw\\\"\" } \"json:\\\"description\\\"\"; Links struct { Status struct { Title string \"json:\\\"title\\\"\" }; Assignee struct { Title string \"json:\\\"title\\\"\" }; Project struct { Title string \"json:\\\"title\\\"\" }; Type struct { Title string \"json:\\\"title\\\"\" }; Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub id: i64 = "id" as "int",
        pub display_id: String = "displayId" as "string",
        pub subject: String = "subject" as "string",
        pub description: RawText = "description" as "struct { Raw string \"json:\\\"raw\\\"\" }",
        pub links: ViewLinks = "_links" as "struct { Status struct { Title string \"json:\\\"title\\\"\" }; Assignee struct { Title string \"json:\\\"title\\\"\" }; Project struct { Title string \"json:\\\"title\\\"\" }; Type struct { Title string \"json:\\\"title\\\"\" }; Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct UserName as "struct { Name string \"json:\\\"name\\\"\" }" {
        pub name: String = "name" as "string",
    }
}

/// Reads a work package, its Brief when it has one, its links to other work packages, and
/// with comments its comment history, oldest first.
pub fn show_work_package(id: &str, comments: bool) -> Result<WorkPackageView, Error> {
    check_id(id)?;
    let mut raw: Option<BTreeMap<String, RawMessage>> = None;
    open_project("GET", &format!("/work_packages/{id}"), None, Some(&mut raw))?;
    let b = gojson::marshal(&raw).map_err(|e| Error(e.to_string()))?;
    let wp: ViewPackage = gojson::unmarshal(&b).map_err(|e| Error(e.to_string()))?;
    let mut v = WorkPackageView {
        key: wp.display_id.clone(),
        subject: wp.subject.clone(),
        project: wp.links.project.title.clone(),
        type_: wp.links.type_.title.clone(),
        status: wp.links.status.title.clone(),
        assignee: wp.links.assignee.title.clone(),
        description: wp.description.raw.trim().to_string(),
        ..WorkPackageView::default()
    };
    v.url = ticket_url(&Ticket {
        id: wp.id.to_string(),
        key: wp.display_id.clone(),
        ..Ticket::default()
    });
    let relations = relations_of(wp.id)?;
    v.relations = (!relations.is_empty()).then_some(relations);
    if let Ok(field) = brief_field(&wp.links.schema.href)
        && let Some(value) = raw.as_ref().and_then(|m| m.get(&field))
        && value.0.as_ref().is_some_and(|j| !j.is_null())
        && let Ok(brief) = gojson::from_raw::<RawText>(value)
    {
        v.brief = brief.raw.trim().to_string();
    }
    if comments {
        let mut history = Activities::default();
        open_project(
            "GET",
            &format!("/work_packages/{id}/activities"),
            None,
            Some(&mut history),
        )?;
        // An activity links its author without naming them.
        let mut names: HashMap<String, String> = HashMap::new();
        let mut list = Vec::new();
        for a in &history.embedded.elements {
            let text = a.comment.raw.trim();
            if text.is_empty() {
                continue;
            }
            let href = &a.links.user.href;
            if !names.contains_key(href) && !href.is_empty() {
                let mut user = UserName::default();
                let path = href.strip_prefix("/api/v3").unwrap_or(href);
                if open_project("GET", path, None, Some(&mut user)).is_ok() {
                    names.insert(href.clone(), user.name);
                }
            }
            let author = names
                .get(href)
                .filter(|n| !n.is_empty())
                .cloned()
                .unwrap_or_else(|| "someone".into());
            list.push(Comment {
                number: a.id,
                at: a.created_at.clone(),
                author,
                text: text.to_string(),
            });
        }
        v.comments = (!list.is_empty()).then_some(list);
    }
    Ok(v)
}

impl std::fmt::Display for WorkPackageView {
    /// The view as work-item-management show prints it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}  {}\n{}\n", self.key, self.subject, self.url)?;
        let assignee = if self.assignee.is_empty() {
            "nobody"
        } else {
            &self.assignee
        };
        writeln!(
            f,
            "Project: {} · Type: {} · Status: {} · Assignee: {assignee}",
            self.project, self.type_, self.status
        )?;
        if !self.description.is_empty() {
            write!(f, "\nDescription:\n{}\n", self.description)?;
        }
        if !self.brief.is_empty() {
            write!(f, "\nBrief:\n{}\n", self.brief)?;
        }
        if let Some(relations) = &self.relations {
            f.write_str("\nRelations:\n")?;
            for r in relations {
                writeln!(f, "{} {}  {}", r.kind, r.key, r.subject)?;
            }
        }
        if let Some(comments) = &self.comments {
            write!(f, "\nComments ({}):\n", comments.len())?;
            for c in comments {
                let at = c.at.local().format("2006-01-02 15:04");
                write!(f, "\n#{}  {at}, {}:\n{}\n", c.number, c.author, c.text)?;
            }
        }
        Ok(())
    }
}

/// Adds a comment, in markdown.
pub fn comment_work_package(id: &str, text: &str) -> Result<(), Error> {
    check_id(id)?;
    let text = text.trim();
    if text.is_empty() {
        return Err(Error("the comment is empty".into()));
    }
    let mut done = Nothing::default();
    open_project(
        "POST",
        &format!("/work_packages/{id}/activities"),
        Some(&json!({"comment": {"format": "markdown", "raw": text}})),
        Some(&mut done),
    )
}

/// What work-item-management set changes; an empty field is left as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkPackageChange {
    pub subject: String,
    pub status: String,
    pub project: String,
    pub description: String,
    pub brief: String,
}

go_struct! {
    pub(crate) struct SchemaLink as "struct { Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" }" {
        pub schema: Href = "schema" as "struct { Href string \"json:\\\"href\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct Current as "struct { LockVersion int \"json:\\\"lockVersion\\\"\"; Links struct { Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub lock_version: i64 = "lockVersion" as "int",
        pub links: SchemaLink = "_links" as "struct { Schema struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"schema\\\"\" }",
    }
}

/// Applies the change, naming the status and project as people do, and gives the work
/// package as it is afterwards, and whether OpenProject counts its status as closed.
pub fn set_work_package(id: &str, c: &WorkPackageChange) -> Result<(Ticket, bool), Error> {
    check_id(id)?;
    if *c == WorkPackageChange::default() {
        return Err(Error(
            "nothing to change: give --subject, --status, --project, --description or --brief"
                .into(),
        ));
    }
    let mut body = serde_json::Map::new();
    let mut links = serde_json::Map::new();
    let subject = c.subject.trim();
    if !subject.is_empty() {
        body.insert("subject".into(), json!(subject));
    }
    if !c.description.is_empty() {
        body.insert(
            "description".into(),
            json!({"format": "markdown", "raw": c.description.trim()}),
        );
    }
    if !c.status.is_empty() {
        links.insert("status".into(), json!({"href": status_href(&c.status)?}));
    }
    if !c.project.is_empty() {
        links.insert("project".into(), json!({"href": project_href(&c.project)?}));
    }
    if !links.is_empty() {
        body.insert("_links".into(), Value::Object(links));
    }
    let mut current = Current::default();
    open_project(
        "GET",
        &format!("/work_packages/{id}"),
        None,
        Some(&mut current),
    )?;
    body.insert("lockVersion".into(), json!(current.lock_version));
    // The Brief field is a custom field whose API name the work package's schema gives.
    let brief = c.brief.trim();
    if !brief.is_empty() {
        let field = brief_field(&current.links.schema.href)?;
        body.insert(field, json!({"format": "markdown", "raw": brief}));
    }
    let mut wp = WorkPackage::default();
    open_project(
        "PATCH",
        &format!("/work_packages/{id}"),
        Some(&Value::Object(body)),
        Some(&mut wp),
    )?;
    Ok((wp.ticket(), wp.embedded.status.is_closed))
}

/// Reads the work package, and whether OpenProject counts its status as closed.
pub fn work_package_status(id: &str) -> Result<(Ticket, bool), Error> {
    check_id(id)?;
    let mut wp = WorkPackage::default();
    open_project("GET", &format!("/work_packages/{id}"), None, Some(&mut wp))?;
    Ok((wp.ticket(), wp.embedded.status.is_closed))
}

go_struct! {
    pub(crate) struct SelfLink as "struct { Self struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"self\\\"\" }" {
        pub self_: Href = "self" as "struct { Href string \"json:\\\"href\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct Named as "struct { Name string \"json:\\\"name\\\"\"; Links struct { Self struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"self\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub name: String = "name" as "string",
        pub links: SelfLink = "_links" as "struct { Self struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"self\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct NamedElements as "struct { Elements []struct { Name string \"json:\\\"name\\\"\"; Links struct { Self struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"self\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<Named> = "elements" as "[]struct { Name string \"json:\\\"name\\\"\"; Links struct { Self struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"self\\\"\" } \"json:\\\"_links\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct NamedList as "struct { Embedded struct { Elements []struct { Name string \"json:\\\"name\\\"\"; Links struct { Self struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"self\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub embedded: NamedElements = "_embedded" as "struct { Elements []struct { Name string \"json:\\\"name\\\"\"; Links struct { Self struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"self\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }",
    }
}

/// The status with this name, in any case.
pub(crate) fn status_href(name: &str) -> Result<String, Error> {
    let mut statuses = NamedList::default();
    open_project("GET", "/statuses", None, Some(&mut statuses))?;
    let mut names = Vec::new();
    for s in &statuses.embedded.elements {
        if gostr::equal_fold(&s.name, name.trim()) {
            return Ok(s.links.self_.href.clone());
        }
        names.push(s.name.clone());
    }
    Err(Error(format!(
        "OpenProject has no status {}; it has {}",
        gostr::quote(name),
        names.join(", ")
    )))
}

go_struct! {
    pub(crate) struct ParentLinks as "struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" }" {
        pub parent: HrefTitle = "parent" as "struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct ProjectEntry as "struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub id: i64 = "id" as "int",
        pub identifier: String = "identifier" as "string",
        pub name: String = "name" as "string",
        pub links: ParentLinks = "_links" as "struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct ProjectEntries as "struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<ProjectEntry> = "elements" as "[]struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }",
    }
}

go_struct! {
    pub(crate) struct ProjectEntryList as "struct { Embedded struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub embedded: ProjectEntries = "_embedded" as "struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }",
    }
}

/// One of OpenProject's projects, with the parent it sits under ("" at the top).
#[derive(Clone, Debug, Default)]
pub(crate) struct Project {
    pub id: i64,
    pub identifier: String,
    pub name: String,
    pub parent_href: String,
    pub parent_title: String,
    pub href: String,
}

/// Every project, in the order OpenProject gives them.
pub(crate) fn projects() -> Result<Vec<Project>, Error> {
    let mut all = ProjectEntryList::default();
    open_project("GET", "/projects?pageSize=1000", None, Some(&mut all))?;
    Ok(all
        .embedded
        .elements
        .into_iter()
        .map(|p| Project {
            href: format!("/api/v3/projects/{}", p.id),
            id: p.id,
            identifier: p.identifier,
            name: p.name,
            parent_href: p.links.parent.href,
            parent_title: p.links.parent.title,
        })
        .collect())
}

/// The project with this identifier (AGT) or name (agent-tools), in any case, an identifier
/// first.
pub(crate) fn pick_project(all: &[Project], name: &str) -> Result<Project, Error> {
    let name = name.trim();
    all.iter()
        .find(|p| gostr::equal_fold(&p.identifier, name))
        .or_else(|| all.iter().find(|p| gostr::equal_fold(&p.name, name)))
        .cloned()
        .ok_or_else(|| {
            Error(format!(
                "OpenProject has no project {} (give its identifier, such as AGT, or its name)",
                gostr::quote(name)
            ))
        })
}

/// The project with this identifier (AGT) or name (agent-tools), in any case.
pub(crate) fn project_href(name: &str) -> Result<String, Error> {
    Ok(pick_project(&projects()?, name)?.href)
}

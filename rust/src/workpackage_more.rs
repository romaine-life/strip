//! The rest of work-item-management (AGT-12): creating and relating work packages, finding
//! them, projects, and editing a comment (workpackage_more.go).

use gojson::go_struct;
use serde_json::json;

use crate::strip::Ticket;
use crate::ticket::{Href, Nothing, RawText, Title, WorkPackage, open_project};
use crate::workpackage::{
    NamedList, ParentLinks, Project, check_id, pick_project, project_href, projects, status_href,
};
use crate::{Error, gostr};

go_struct! {
    struct Number as "struct { ID int \"json:\\\"id\\\"\" }" {
        pub id: i64 = "id" as "int",
    }
}

/// A work package's number, which links between work packages use.
fn work_package_number(id: &str) -> Result<i64, Error> {
    check_id(id)?;
    let mut wp = Number::default();
    open_project("GET", &format!("/work_packages/{id}"), None, Some(&mut wp))?;
    Ok(wp.id)
}

/// The type with this name in the project, in any case.
fn type_href(project: &str, name: &str) -> Result<String, Error> {
    let mut types = NamedList::default();
    let path = format!(
        "{}/types",
        project.strip_prefix("/api/v3").unwrap_or(project)
    );
    open_project("GET", &path, None, Some(&mut types))?;
    let mut names = Vec::new();
    for t in &types.embedded.elements {
        if gostr::equal_fold(&t.name, name.trim()) {
            return Ok(t.links.self_.href.clone());
        }
        names.push(t.name.clone());
    }
    Err(Error(format!(
        "that project has no type {}; it has {}",
        gostr::quote(name),
        names.join(", ")
    )))
}

/// What work-item-management create files; Type defaults to Task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewWorkPackage {
    pub project: String,
    pub subject: String,
    pub description: String,
    pub type_: String,
}

/// Files a work package in a project named as people do.
pub fn create_work_package(n: &NewWorkPackage) -> Result<Ticket, Error> {
    let subject = n.subject.trim();
    if subject.is_empty() || subject.contains(['\r', '\n']) {
        return Err(Error("--subject is missing or more than one line".into()));
    }
    if n.project.trim().is_empty() {
        return Err(Error(
            "--project is missing: give its identifier, such as AGT, or its name".into(),
        ));
    }
    let project = project_href(&n.project)?;
    let kind = if n.type_.is_empty() { "Task" } else { &n.type_ };
    let typ = type_href(&project, kind)?;
    let mut body = serde_json::Map::new();
    body.insert("subject".into(), json!(subject));
    body.insert("_links".into(), json!({"type": {"href": typ}}));
    let d = n.description.trim();
    if !d.is_empty() {
        body.insert(
            "description".into(),
            json!({"format": "markdown", "raw": d}),
        );
    }
    let mut wp = WorkPackage::default();
    let path = format!(
        "{}/work_packages",
        project.strip_prefix("/api/v3").unwrap_or(&project)
    );
    open_project(
        "POST",
        &path,
        Some(&serde_json::Value::Object(body)),
        Some(&mut wp),
    )?;
    Ok(wp.ticket())
}

/// Links from to to; kind is OpenProject's relation type, such as relates, blocks, follows
/// or duplicates. OpenProject keeps one link between two work packages, so a link that
/// already exists is looked for first: the same kind reports already, and another kind is
/// refused, naming it (AGT-63).
pub fn relate_work_packages(from: &str, to: &str, kind: &str) -> Result<bool, Error> {
    let kind = if kind.is_empty() { "relates" } else { kind };
    let a = work_package_number(from)?;
    let b = work_package_number(to)?;
    let (existing, _) = relation_between(a, b)?;
    if existing == kind {
        return Ok(true);
    }
    if !existing.is_empty() {
        return Err(Error(format!(
            "{from} already {existing} {to}, and OpenProject keeps one link between two work packages"
        )));
    }
    let mut done = Nothing::default();
    open_project(
        "POST",
        &format!("/work_packages/{a}/relations"),
        Some(
            &json!({"type": kind, "_links": {"to": {"href": format!("/api/v3/work_packages/{b}")}}}),
        ),
        Some(&mut done),
    )?;
    Ok(false)
}

/// Takes off the link between two work packages, whichever of them made it, and gives its
/// kind as read from a's side (AGT-72). There being no link is an error.
pub fn unrelate_work_packages(from: &str, to: &str) -> Result<String, Error> {
    let a = work_package_number(from)?;
    let b = work_package_number(to)?;
    let (kind, id) = relation_between(a, b)?;
    if kind.is_empty() {
        return Err(Error(format!("{from} and {to} aren't linked")));
    }
    open_project::<Nothing>("DELETE", &format!("/relations/{id}"), None, None)?;
    Ok(kind)
}

go_struct! {
    struct Hrefs as "struct { From struct { Href string \"json:\\\"href\\\"\" }; To struct { Href string \"json:\\\"href\\\"\" } }" {
        pub from: crate::ticket::Href = "From" as "struct { Href string \"json:\\\"href\\\"\" }",
        pub to: crate::ticket::Href = "To" as "struct { Href string \"json:\\\"href\\\"\" }",
    }
}

go_struct! {
    struct Link as "struct { ID int \"json:\\\"id\\\"\"; Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\" }; To struct { Href string \"json:\\\"href\\\"\" } } \"json:\\\"_links\\\"\" }" {
        pub id: i64 = "id" as "int",
        pub type_: String = "type" as "string",
        pub reverse_type: String = "reverseType" as "string",
        pub links: Hrefs = "_links" as "struct { From struct { Href string \"json:\\\"href\\\"\" }; To struct { Href string \"json:\\\"href\\\"\" } }",
    }
}

go_struct! {
    struct Links as "struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\" }; To struct { Href string \"json:\\\"href\\\"\" } } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<Link> = "elements" as "[]struct { ID int \"json:\\\"id\\\"\"; Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\" }; To struct { Href string \"json:\\\"href\\\"\" } } \"json:\\\"_links\\\"\" }",
    }
}

go_struct! {
    /// The links read for relate and unrelate: each with its own ID, only their addresses.
    struct Between as "struct { Embedded struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\" }; To struct { Href string \"json:\\\"href\\\"\" } } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub embedded: Links = "_embedded" as "struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Type string \"json:\\\"type\\\"\"; ReverseType string \"json:\\\"reverseType\\\"\"; Links struct { From struct { Href string \"json:\\\"href\\\"\" }; To struct { Href string \"json:\\\"href\\\"\" } } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }",
    }
}

/// The kind of the link from work package a to b, read from a's side, and the link's own ID,
/// or "" when there is none.
fn relation_between(a: i64, b: i64) -> Result<(String, i64), Error> {
    let mut relations = Between::default();
    open_project(
        "GET",
        &format!("/work_packages/{a}/relations"),
        None,
        Some(&mut relations),
    )?;
    let (me, other) = (
        format!("/api/v3/work_packages/{a}"),
        format!("/api/v3/work_packages/{b}"),
    );
    for r in &relations.embedded.elements {
        if r.links.from.href == me && r.links.to.href == other {
            return Ok((r.type_.clone(), r.id));
        }
        if r.links.from.href == other && r.links.to.href == me {
            return Ok((r.reverse_type.clone(), r.id));
        }
    }
    Ok((String::new(), 0))
}

/// What work-item-management find looks for; an empty field doesn't narrow it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub project: String,
    pub status: String,
    pub text: String,
    pub open: bool,
}

/// One line of work-item-management find.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundWorkPackage {
    pub key: String,
    pub status: String,
    pub project: String,
    pub subject: String,
}

fn filter(name: &str, operator: &str, values: &[&str]) -> serde_json::Value {
    json!({name: {"operator": operator, "values": values}})
}

go_struct! {
    struct FoundElements as "struct { Elements []strip.workPackage \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<WorkPackage> = "elements" as "[]strip.workPackage",
    }
}

/// How many work packages find_work_packages asks OpenProject for at a time.
const FIND_PAGE: usize = 500;

go_struct! {
    /// A page of find_work_packages' answer.
    struct Found as "strip.foundPage" {
        pub total: i64 = "total" as "int",
        pub embedded: FoundElements = "_embedded" as "struct { Elements []strip.workPackage \"json:\\\"elements\\\"\" }",
    }
}

/// Lists the work packages matching s, newest first, every one of them: it reads
/// OpenProject a page at a time until it has them all (WIM-1).
pub fn find_work_packages(s: &Search) -> Result<Vec<FoundWorkPackage>, Error> {
    let mut filters = Vec::new();
    if !s.project.is_empty() {
        let href = project_href(&s.project)?;
        let id = href
            .strip_prefix("/api/v3/projects/")
            .unwrap_or(&href)
            .to_string();
        filters.push(filter("project", "=", &[&id]));
    }
    if !s.status.is_empty() {
        let href = status_href(&s.status)?;
        let id = href
            .strip_prefix("/api/v3/statuses/")
            .unwrap_or(&href)
            .to_string();
        filters.push(filter("status", "=", &[&id]));
    } else if s.open {
        filters.push(filter("status", "o", &[]));
    } else {
        filters.push(filter("status", "*", &[]));
    }
    let t = s.text.trim();
    if !t.is_empty() {
        filters.push(filter("search", "**", &[t]));
    }
    let f = String::from_utf8(gojson::marshal(&filters).unwrap_or_default()).unwrap_or_default();
    let size = FIND_PAGE.to_string();
    let mut out = Vec::new();
    let mut page = 1;
    loop {
        let offset = page.to_string();
        let q = gostr::encode_query(&[
            ("pageSize", &size),
            ("offset", &offset),
            ("filters", &f),
            ("sortBy", r#"[["id","desc"]]"#),
        ]);
        let mut found = Found::default();
        open_project(
            "GET",
            &format!("/work_packages?{q}"),
            None,
            Some(&mut found),
        )?;
        let n = found.embedded.elements.len();
        out.extend(
            found
                .embedded
                .elements
                .into_iter()
                .map(|wp| FoundWorkPackage {
                    key: wp.display_id,
                    status: wp.links.status.title,
                    project: wp.links.project.title,
                    subject: wp.subject,
                }),
        );
        if n < FIND_PAGE || out.len() as i64 >= found.total {
            return Ok(out);
        }
        page += 1;
    }
}

/// An open work package as at-claude's session picker lists it under its project's repo
/// (ATC-277).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenWorkPackage {
    pub key: String,
    pub subject: String,
    pub status: String,
    pub project: ProjectRow,
}

/// How many work packages open_work asks OpenProject for at a time.
const OPEN_WORK_PAGE: usize = 500;

go_struct! {
    pub(crate) struct OpenWorkLinks as "strip.openWorkLinks" {
        pub status: Title = "status" as "struct { Title string \"json:\\\"title\\\"\" }",
        pub project: Href = "project" as "struct { Href string \"json:\\\"href\\\"\" }",
    }
}

go_struct! {
    /// A work package as open_work asks for it.
    pub(crate) struct OpenWork as "strip.openWork" {
        pub display_id: String = "displayId" as "string",
        pub subject: String = "subject" as "string",
        pub links: OpenWorkLinks = "_links" as "strip.openWorkLinks",
    }
}

go_struct! {
    struct OpenWorkElements as "struct { Elements []strip.openWork \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<OpenWork> = "elements" as "[]strip.openWork",
    }
}

go_struct! {
    /// A page of open_work's answer.
    struct OpenWorkFound as "strip.openWorkFound" {
        pub total: i64 = "total" as "int",
        pub embedded: OpenWorkElements = "_embedded" as "struct { Elements []strip.openWork \"json:\\\"elements\\\"\" }",
    }
}

/// Lists every open work package, the one changed last first, each with its project. It asks
/// OpenProject only for the fields it gives, which answers far faster than whole work
/// packages: under a second for nine hundred of them, against fifteen.
pub fn open_work() -> Result<Vec<OpenWorkPackage>, Error> {
    let all = projects()?;
    let f = String::from_utf8(gojson::marshal(&[filter("status", "o", &[])]).unwrap_or_default())
        .unwrap_or_default();
    let size = OPEN_WORK_PAGE.to_string();
    let mut out = Vec::new();
    let mut page = 1;
    loop {
        let offset = page.to_string();
        let q = gostr::encode_query(&[
            ("pageSize", &size),
            ("offset", &offset),
            ("filters", &f),
            ("sortBy", r#"[["updatedAt","desc"]]"#),
            (
                "select",
                "total,elements/displayId,elements/subject,elements/status,elements/project",
            ),
        ]);
        let mut found = OpenWorkFound::default();
        open_project(
            "GET",
            &format!("/work_packages?{q}"),
            None,
            Some(&mut found),
        )?;
        let n = found.embedded.elements.len();
        for wp in found.embedded.elements {
            let mut w = OpenWorkPackage {
                key: wp.display_id,
                subject: wp.subject,
                status: wp.links.status.title,
                ..Default::default()
            };
            for p in &all {
                if p.href == wp.links.project.href {
                    w.project = row(&all, p);
                }
            }
            out.push(w);
        }
        if n < OPEN_WORK_PAGE || out.len() as i64 >= found.total {
            return Ok(out);
        }
        page += 1;
    }
}

/// One line of work-item-management projects: `parent` is the name of the project it sits
/// under and `parent_identifier` that project's identifier, both "" at the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectRow {
    pub identifier: String,
    pub name: String,
    pub parent: String,
    pub parent_identifier: String,
}

/// p as a ProjectRow, its parent's identifier found in all.
fn row(all: &[Project], p: &Project) -> ProjectRow {
    let parent_identifier = if p.parent_href.is_empty() {
        String::new()
    } else {
        all.iter()
            .find(|q| q.href == p.parent_href)
            .map(|q| q.identifier.clone())
            .unwrap_or_default()
    };
    ProjectRow {
        identifier: p.identifier.clone(),
        name: p.name.clone(),
        parent: p.parent_title.clone(),
        parent_identifier,
    }
}

/// Lists every project with its identifier and its parent, by name; two names the same but
/// for case keep the order OpenProject gave them.
pub fn list_projects() -> Result<Vec<ProjectRow>, Error> {
    let all = projects()?;
    let mut out: Vec<ProjectRow> = all.iter().map(|p| row(&all, p)).collect();
    gostr::sort_stable(&mut out, |a, b| {
        gostr::to_lower(&a.name) < gostr::to_lower(&b.name)
    });
    Ok(out)
}

go_struct! {
    struct Identified as "struct { Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\" }" {
        pub identifier: String = "identifier" as "string",
        pub name: String = "name" as "string",
    }
}

/// A project create_project_from makes: an empty identifier lets OpenProject make one from the
/// name, and an empty parent makes it a top-level project. `parent` is a project's
/// identifier or name; `description` is markdown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewProject {
    pub name: String,
    pub identifier: String,
    pub description: String,
    pub parent: String,
}

/// Makes a top-level project; identifier may be empty, for OpenProject to make one from the
/// name.
pub fn create_project(
    name: &str,
    identifier: &str,
    description: &str,
) -> Result<ProjectRow, Error> {
    create_project_from(&NewProject {
        name: name.into(),
        identifier: identifier.into(),
        description: description.into(),
        parent: String::new(),
    })
}

/// Makes a project, under `parent` when one is named.
pub fn create_project_from(n: &NewProject) -> Result<ProjectRow, Error> {
    let name = n.name.trim();
    if name.is_empty() {
        return Err(Error("the project needs a name".into()));
    }
    let mut body = serde_json::Map::new();
    body.insert("name".into(), json!(name));
    let identifier = n.identifier.trim();
    if !identifier.is_empty() {
        body.insert("identifier".into(), json!(identifier));
    }
    let d = n.description.trim();
    if !d.is_empty() {
        body.insert(
            "description".into(),
            json!({"format": "markdown", "raw": d}),
        );
    }
    let mut parent = Project::default();
    if !n.parent.trim().is_empty() {
        parent = pick_project(&projects()?, &n.parent)?;
        body.insert("_links".into(), json!({"parent": {"href": parent.href}}));
    }
    let mut made = Identified::default();
    open_project(
        "POST",
        "/projects",
        Some(&serde_json::Value::Object(body)),
        Some(&mut made),
    )?;
    Ok(ProjectRow {
        identifier: made.identifier,
        name: made.name,
        parent: parent.name,
        parent_identifier: parent.identifier,
    })
}

/// What set_project changes, an empty field left alone: `parent` moves the project under
/// another (its identifier or name), `top_level` moves it out from under its parent, and
/// `description` replaces its description (markdown).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectChange {
    pub parent: String,
    pub description: String,
    pub top_level: bool,
}

/// Moves a project under another or to the top, and changes its description. A session's
/// strip finds its repo's project among the top-level ones by name, so a move to the top is
/// refused when another top-level project has the name.
pub fn set_project(name: &str, c: &ProjectChange) -> Result<ProjectRow, Error> {
    let (parent_name, description) = (c.parent.trim(), c.description.trim());
    if !parent_name.is_empty() && c.top_level {
        return Err(Error("give a parent or top level, not both".into()));
    }
    if parent_name.is_empty() && !c.top_level && description.is_empty() {
        return Err(Error(
            "nothing to change: give a parent, top level or a description".into(),
        ));
    }
    let all = projects()?;
    let mut p = pick_project(&all, name)?;
    let mut body = serde_json::Map::new();
    if !parent_name.is_empty() {
        let parent = pick_project(&all, parent_name)?;
        body.insert("_links".into(), json!({"parent": {"href": parent.href}}));
        (p.parent_href, p.parent_title) = (parent.href, parent.name);
    } else if c.top_level {
        if let Some(q) = all.iter().find(|q| {
            q.id != p.id && q.parent_href.is_empty() && gostr::equal_fold(&q.name, &p.name)
        }) {
            return Err(Error(format!(
                "project {}, at the top level, is already named {}",
                q.identifier,
                gostr::quote(&q.name)
            )));
        }
        body.insert("_links".into(), json!({"parent": {"href": null}}));
        (p.parent_href, p.parent_title) = (String::new(), String::new());
    }
    if !description.is_empty() {
        body.insert(
            "description".into(),
            json!({"format": "markdown", "raw": description}),
        );
    }
    let mut changed = Identified::default();
    let path = p
        .href
        .strip_prefix("/api/v3")
        .unwrap_or(&p.href)
        .to_string();
    open_project(
        "PATCH",
        &path,
        Some(&serde_json::Value::Object(body)),
        Some(&mut changed),
    )?;
    (p.identifier, p.name) = (changed.identifier, changed.name);
    Ok(row(&all, &p))
}

/// Gives a project a new name. A session's strip finds its repo's project by name, so a
/// renamed repo's project is renamed with it (OPADMIN-35); a name another top-level project
/// already has is refused.
pub fn rename_project(project: &str, name: &str) -> Result<ProjectRow, Error> {
    let name = name.trim();
    if name.is_empty() || name.contains(['\r', '\n']) {
        return Err(Error(
            "the new name is missing or more than one line".into(),
        ));
    }
    let href = project_href(project)?;
    let mut all = RenameList::default();
    open_project("GET", "/projects?pageSize=1000", None, Some(&mut all))?;
    for p in &all.embedded.elements {
        if format!("/api/v3/projects/{}", p.id) != href
            && p.links.parent.href.is_empty()
            && gostr::equal_fold(&p.name, name)
        {
            return Err(Error(format!(
                "project {} is already named {}",
                p.identifier,
                gostr::quote(&p.name)
            )));
        }
    }
    let mut renamed = Identified::default();
    let path = href.strip_prefix("/api/v3").unwrap_or(&href).to_string();
    open_project(
        "PATCH",
        &path,
        Some(&json!({"name": name})),
        Some(&mut renamed),
    )?;
    Ok(ProjectRow {
        identifier: renamed.identifier,
        name: renamed.name,
        parent: String::new(),
        parent_identifier: String::new(),
    })
}

go_struct! {
    struct RenameElement as "struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub id: i64 = "id" as "int",
        pub identifier: String = "identifier" as "string",
        pub name: String = "name" as "string",
        pub links: crate::session::ProjectLinks = "_links" as "struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" }",
    }
}

go_struct! {
    struct RenameElements as "struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<RenameElement> = "elements" as "[]struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }",
    }
}

go_struct! {
    struct RenameList as "struct { Embedded struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub embedded: RenameElements = "_embedded" as "struct { Elements []struct { ID int \"json:\\\"id\\\"\"; Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }",
    }
}

/// Replaces a comment's text, by the number work-item-management show --comments gives it.
/// OpenProject takes the new text as a plain string here.
pub fn edit_comment(activity: i64, text: &str) -> Result<(), Error> {
    if activity <= 0 {
        return Err(Error(
            "give the comment's number, from work-item-management show <ID> --comments".into(),
        ));
    }
    let text = text.trim();
    if text.is_empty() {
        return Err(Error("the comment is empty".into()));
    }
    let mut done = Nothing::default();
    open_project(
        "PATCH",
        &format!("/activities/{activity}"),
        Some(&json!({"comment": text})),
        Some(&mut done),
    )
}

/// One project in full, as work-item-management project shows it: `parent` and
/// `parent_identifier` are "" at the top, and `description` is its markdown as written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectView {
    pub identifier: String,
    pub name: String,
    pub parent: String,
    pub parent_identifier: String,
    pub description: String,
}

go_struct! {
    struct ShownProject as "struct { Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Description struct { Raw string \"json:\\\"raw\\\"\" } \"json:\\\"description\\\"\"; Links struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub identifier: String = "identifier" as "string",
        pub name: String = "name" as "string",
        pub description: RawText = "description" as "struct { Raw string \"json:\\\"raw\\\"\" }",
        pub links: ParentLinks = "_links" as "struct { Parent struct { Href string \"json:\\\"href\\\"\"; Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" }",
    }
}

/// Reads a project, by identifier or name, with its parent and description. A session
/// opened for a journal reads what the journal covers from it (SES-453).
pub fn show_project(name: &str) -> Result<ProjectView, Error> {
    let all = projects()?;
    let p = pick_project(&all, name)?;
    let mut got = ShownProject::default();
    let path = p
        .href
        .strip_prefix("/api/v3")
        .unwrap_or(&p.href)
        .to_string();
    open_project("GET", &path, None, Some(&mut got))?;
    let r = row(
        &all,
        &Project {
            identifier: got.identifier,
            name: got.name,
            parent_href: got.links.parent.href,
            parent_title: got.links.parent.title,
            ..Default::default()
        },
    );
    Ok(ProjectView {
        identifier: r.identifier,
        name: r.name,
        parent: r.parent,
        parent_identifier: r.parent_identifier,
        description: got.description.raw,
    })
}

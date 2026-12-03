//! The rest of work-item-management (AGT-12): creating and relating work packages, finding
//! them, projects, and editing a comment (workpackage_more.go).

use gojson::go_struct;
use serde_json::json;

use crate::strip::Ticket;
use crate::ticket::{Nothing, Title, WorkPackage, open_project};
use crate::workpackage::{NamedList, check_id, project_href, status_href};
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

go_struct! {
    struct Found as "struct { Embedded struct { Elements []strip.workPackage \"json:\\\"elements\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub embedded: FoundElements = "_embedded" as "struct { Elements []strip.workPackage \"json:\\\"elements\\\"\" }",
    }
}

/// Lists the work packages matching s, newest first, at most 100.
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
    let q = gostr::encode_query(&[
        ("pageSize", "100"),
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
    Ok(found
        .embedded
        .elements
        .into_iter()
        .map(|wp| FoundWorkPackage {
            key: wp.display_id,
            status: wp.links.status.title,
            project: wp.links.project.title,
            subject: wp.subject,
        })
        .collect())
}

/// One line of work-item-management projects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectRow {
    pub identifier: String,
    pub name: String,
    pub parent: String,
}

go_struct! {
    struct ParentTitle as "struct { Parent struct { Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" }" {
        pub parent: Title = "parent" as "struct { Title string \"json:\\\"title\\\"\" }",
    }
}

go_struct! {
    struct ProjectRowElement as "struct { Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }" {
        pub identifier: String = "identifier" as "string",
        pub name: String = "name" as "string",
        pub links: ParentTitle = "_links" as "struct { Parent struct { Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" }",
    }
}

go_struct! {
    struct ProjectRowElements as "struct { Elements []struct { Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }" {
        pub elements: Vec<ProjectRowElement> = "elements" as "[]struct { Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" }",
    }
}

go_struct! {
    struct ProjectRows as "struct { Embedded struct { Elements []struct { Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" } \"json:\\\"_embedded\\\"\" }" {
        pub embedded: ProjectRowElements = "_embedded" as "struct { Elements []struct { Identifier string \"json:\\\"identifier\\\"\"; Name string \"json:\\\"name\\\"\"; Links struct { Parent struct { Title string \"json:\\\"title\\\"\" } \"json:\\\"parent\\\"\" } \"json:\\\"_links\\\"\" } \"json:\\\"elements\\\"\" }",
    }
}

/// Lists every project with its identifier, by name. Two names the same but for case keep
/// the order OpenProject gave them, where Go's unstable sort may swap them.
pub fn list_projects() -> Result<Vec<ProjectRow>, Error> {
    let mut all = ProjectRows::default();
    open_project("GET", "/projects?pageSize=1000", None, Some(&mut all))?;
    let mut out: Vec<ProjectRow> = all
        .embedded
        .elements
        .into_iter()
        .map(|p| ProjectRow {
            identifier: p.identifier,
            name: p.name,
            parent: p.links.parent.title,
        })
        .collect();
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

/// Makes a top-level project; identifier may be empty, for OpenProject to make one from the
/// name.
pub fn create_project(
    name: &str,
    identifier: &str,
    description: &str,
) -> Result<ProjectRow, Error> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error("the project needs a name".into()));
    }
    let mut body = serde_json::Map::new();
    body.insert("name".into(), json!(name));
    let identifier = identifier.trim();
    if !identifier.is_empty() {
        body.insert("identifier".into(), json!(identifier));
    }
    let d = description.trim();
    if !d.is_empty() {
        body.insert(
            "description".into(),
            json!({"format": "markdown", "raw": d}),
        );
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
        parent: String::new(),
    })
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

//! workpackage_more_test.go.

use super::fake_work_packages;
use super::workpackage_test::STATUS_LIST;
use crate::{
    NewProject, NewWorkPackage, ProjectChange, ProjectRow, ProjectView, Search, create_project,
    create_project_from, create_work_package, edit_comment, find_work_packages, list_projects,
    open_work, relate_work_packages, rename_project, set_project, show_project,
    unrelate_work_packages,
};

const PROJECT_LIST: &str = r#"{"_embedded":{"elements":[
	{"id":3,"identifier":"SES","name":"Sessions","_links":{"parent":{"title":null}}},
	{"id":7,"identifier":"AGT","name":"agent-tools","_links":{"parent":{"title":null}}},
	{"id":9,"identifier":"ANS","name":"ansible","_links":{"parent":{"href":"/api/v3/projects/1","title":"EA"}}}]}}"#;

fn body(c: &super::Call) -> String {
    String::from_utf8(gojson::marshal(&c.body).unwrap()).unwrap()
}

#[test]
fn create_files_in_the_named_project_as_a_task() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /projects?pageSize=1000", PROJECT_LIST),
        (
            "GET /projects/7/types",
            r#"{"_embedded":{"elements":[{"name":"Task","_links":{"self":{"href":"/api/v3/types/1"}}},{"name":"Bug","_links":{"self":{"href":"/api/v3/types/7"}}}]}}"#,
        ),
        (
            "POST /projects/7/work_packages",
            r#"{"id":42,"displayId":"AGT-13","subject":"Tools"}"#,
        ),
    ]);
    let got = create_work_package(&NewWorkPackage {
        project: "agt".into(),
        subject: " Tools ".into(),
        description: "Why.".into(),
        ..NewWorkPackage::default()
    })
    .unwrap();
    assert_eq!(got.key, "AGT-13");
    let b = body(&f.last());
    for want in [
        r#""subject":"Tools""#,
        r#""/api/v3/types/1""#,
        r#""raw":"Why.""#,
    ] {
        assert!(
            b.contains(want),
            "the new work package doesn't hold {want}: {b}"
        );
    }
    let err = create_work_package(&NewWorkPackage {
        project: "AGT".into(),
        subject: "x".into(),
        type_: "Epic".into(),
        ..NewWorkPackage::default()
    })
    .unwrap_err();
    assert!(
        err.0.contains("Task, Bug"),
        "err = {err}, want the types there are"
    );
    for n in [
        NewWorkPackage {
            project: "AGT".into(),
            ..NewWorkPackage::default()
        },
        NewWorkPackage {
            project: "AGT".into(),
            subject: "two\nlines".into(),
            ..NewWorkPackage::default()
        },
        NewWorkPackage {
            subject: "no project".into(),
            ..NewWorkPackage::default()
        },
    ] {
        assert!(create_work_package(&n).is_err(), "{n:?} was filed");
    }
}

#[test]
fn relate_links_the_numbers_of_both() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /work_packages/SES-120", r#"{"id":3348}"#),
        ("GET /work_packages/AGT-12", r#"{"id":3389}"#),
    ]);
    assert!(!relate_work_packages("SES-120", "AGT-12", "").unwrap());
    let c = f.last();
    let b = body(&c);
    assert!(
        c.method == "POST"
            && c.path == "/work_packages/3348/relations"
            && b.contains(r#""type":"relates""#)
            && b.contains("/api/v3/work_packages/3389"),
        "{} {} {b}",
        c.method,
        c.path
    );
}

#[test]
fn relate_a_link_that_exists_is_already_true_or_names_the_other_kind() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /work_packages/AGT-63", r#"{"id":10}"#),
        ("GET /work_packages/AGT-58", r#"{"id":20}"#),
        (
            "GET /work_packages/10/relations",
            r#"{"_embedded":{"elements":[
			{"type":"follows","reverseType":"precedes","_links":{"from":{"href":"/api/v3/work_packages/20"},"to":{"href":"/api/v3/work_packages/10"}}}]}}"#,
        ),
    ]);
    assert!(relate_work_packages("AGT-63", "AGT-58", "precedes").unwrap());
    let err = relate_work_packages("AGT-63", "AGT-58", "relates").unwrap_err();
    assert!(
        err.0.contains("AGT-63 already precedes AGT-58"),
        "err = {err}"
    );
    for c in f.calls() {
        assert!(
            c.method != "POST",
            "posted {} though the link exists",
            c.path
        );
    }
}

/// The link is found from either side and deleted by its own ID; no link is an error.
#[test]
fn unrelate_deletes_the_link_whichever_side_made_it() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /work_packages/ATC-220", r#"{"id":10}"#),
        ("GET /work_packages/ATC-208", r#"{"id":20}"#),
        ("GET /work_packages/AGT-1", r#"{"id":30}"#),
        (
            "GET /work_packages/10/relations",
            r#"{"_embedded":{"elements":[
			{"id":7,"type":"relates","reverseType":"relates","_links":{"from":{"href":"/api/v3/work_packages/10"},"to":{"href":"/api/v3/work_packages/99"}}},
			{"id":8,"type":"duplicated","reverseType":"duplicates","_links":{"from":{"href":"/api/v3/work_packages/20"},"to":{"href":"/api/v3/work_packages/10"}}}]}}"#,
        ),
    ]);
    assert_eq!(
        unrelate_work_packages("ATC-220", "ATC-208").unwrap(),
        "duplicates"
    );
    let c = f.last();
    assert!(
        c.method == "DELETE" && c.path == "/relations/8",
        "{} {}",
        c.method,
        c.path
    );
    f.clear();
    let err = unrelate_work_packages("ATC-220", "AGT-1").unwrap_err();
    assert!(
        err.0.contains("ATC-220 and AGT-1 aren't linked"),
        "err = {err}"
    );
    for c in f.calls() {
        assert!(
            c.method != "DELETE",
            "deleted {} with no link between them",
            c.path
        );
    }
}

/// Go's url.ParseQuery of the find's path: the filters' value.
fn filters_of(path: &str) -> String {
    let query = path.strip_prefix("/work_packages?").unwrap();
    for pair in query.split('&') {
        if let Some(v) = pair.strip_prefix("filters=") {
            let v = v.replace('+', " ");
            let mut out = Vec::new();
            let b = v.as_bytes();
            let mut i = 0;
            while i < b.len() {
                if b[i] == b'%' {
                    out.push(u8::from_str_radix(&v[i + 1..i + 3], 16).unwrap());
                    i += 3;
                } else {
                    out.push(b[i]);
                    i += 1;
                }
            }
            return String::from_utf8(out).unwrap();
        }
    }
    String::new()
}

#[test]
fn find_filters_by_what_it_was_given() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /projects?pageSize=1000", PROJECT_LIST),
        ("GET /statuses", STATUS_LIST),
    ]);
    find_work_packages(&Search {
        project: "AGT".into(),
        status: "closed".into(),
        text: "strip".into(),
        ..Search::default()
    })
    .unwrap();
    let filters = filters_of(&f.last().path);
    for want in [
        r#""project":{"operator":"=","values":["7"]}"#,
        r#""status":{"operator":"=","values":["12"]}"#,
        r#""search":{"operator":"**","values":["strip"]}"#,
    ] {
        assert!(
            filters.contains(want),
            "filters {filters} don't hold {want}"
        );
    }
    find_work_packages(&Search {
        open: true,
        ..Search::default()
    })
    .unwrap();
    assert_eq!(
        filters_of(&f.last().path),
        r#"[{"status":{"operator":"o","values":[]}}]"#,
        "open search"
    );
}

/// A page of open_work's answer: n work packages in agent-tools, from AGT-from, of total in all.
fn open_work_reply(from: usize, n: usize, total: usize) -> String {
    let els: Vec<String> = (from..from + n)
        .map(|i| format!(r#"{{"displayId":"AGT-{i}","subject":"Work {i}","_links":{{"status":{{"title":"New"}},"project":{{"href":"/api/v3/projects/7"}}}}}}"#))
        .collect();
    format!(
        r#"{{"total":{total},"_embedded":{{"elements":[{}]}}}}"#,
        els.join(",")
    )
}

fn open_work_path(page: usize) -> String {
    let page = page.to_string();
    format!(
        "/work_packages?{}",
        crate::gostr::encode_query(&[
            ("pageSize", "500"),
            ("offset", &page),
            ("filters", r#"[{"status":{"operator":"o","values":[]}}]"#),
            ("sortBy", r#"[["updatedAt","desc"]]"#),
            (
                "select",
                "total,elements/displayId,elements/subject,elements/status,elements/project"
            ),
        ])
    )
}

fn find_path(page: usize) -> String {
    let page = page.to_string();
    format!(
        "/work_packages?{}",
        crate::gostr::encode_query(&[
            ("pageSize", "500"),
            ("offset", &page),
            ("filters", r#"[{"status":{"operator":"o","values":[]}}]"#),
            ("sortBy", r#"[["id","desc"]]"#),
        ])
    )
}

#[test]
fn find_reads_every_page() {
    let _l = super::lock();
    let (first, last) = (open_work_reply(0, 500, 502), open_work_reply(500, 2, 502));
    let (p1, p2) = (
        format!("GET {}", find_path(1)),
        format!("GET {}", find_path(2)),
    );
    let f = fake_work_packages(&[(&p1, &first), (&p2, &last)]);
    let got = find_work_packages(&Search {
        open: true,
        ..Search::default()
    })
    .unwrap();
    assert!(
        f.calls().len() == 2 && got.len() == 502 && got[501].key == "AGT-501",
        "{} calls, {} work packages",
        f.calls().len(),
        got.len()
    );
}

#[test]
fn open_work_gives_each_its_project_and_reads_every_page() {
    let _l = super::lock();
    let last = r#"{"total":502,"_embedded":{"elements":[
		{"displayId":"AGT-500","subject":"Work 500","_links":{"status":{"title":"In progress"},"project":{"href":"/api/v3/projects/7"}}},
		{"displayId":"ANS-1","subject":"Playbook","_links":{"status":{"title":"New"},"project":{"href":"/api/v3/projects/9"}}}]}}"#;
    let first = open_work_reply(0, 500, 502);
    let (p1, p2) = (
        format!("GET {}", open_work_path(1)),
        format!("GET {}", open_work_path(2)),
    );
    let f = fake_work_packages(&[
        ("GET /projects?pageSize=1000", PROJECT_LIST),
        (&p1, &first),
        (&p2, last),
    ]);
    let got = open_work().unwrap();
    assert!(
        f.calls().len() == 3 && got.len() == 502,
        "{} calls, {} work packages",
        f.calls().len(),
        got.len()
    );
    let w = &got[0];
    assert!(
        w.key == "AGT-0"
            && w.subject == "Work 0"
            && w.status == "New"
            && w.project.name == "agent-tools"
            && w.project.parent_identifier.is_empty(),
        "first: {w:?}"
    );
    assert_eq!(got[500].status, "In progress", "second page's first");
    let w = &got[501];
    assert!(
        w.project.identifier == "ANS" && w.project.parent == "EA",
        "a child project's: {w:?}"
    );
}

#[test]
fn projects_are_listed_by_name_with_their_parent() {
    let _l = super::lock();
    let _f = fake_work_packages(&[("GET /projects?pageSize=1000", PROJECT_LIST)]);
    let all = list_projects().unwrap();
    assert!(
        all.len() == 3
            && all[0].identifier == "AGT"
            && all[1].parent == "EA"
            && all[2].name == "Sessions",
        "{all:?}"
    );
}

#[test]
fn create_project_and_edit_comment() {
    let _l = super::lock();
    let f = fake_work_packages(&[(
        "POST /projects",
        r#"{"identifier":"NB","name":"nas-backup"}"#,
    )]);
    let p = create_project(" nas-backup ", "NB", "").unwrap();
    assert_eq!(p.identifier, "NB");
    assert_eq!(
        body(&f.calls()[0]),
        r#"{"identifier":"NB","name":"nas-backup"}"#,
        "project body"
    );
    assert!(
        create_project(" ", "", "").is_err(),
        "a project with no name was made"
    );
    edit_comment(6730, "Fixed.").unwrap();
    let c = f.last();
    assert!(
        c.method == "PATCH"
            && c.path == "/activities/6730"
            && body(&c) == r#"{"comment":"Fixed."}"#,
        "{} {} {}",
        c.method,
        c.path,
        body(&c)
    );
    assert!(
        edit_comment(0, "x").is_err(),
        "a comment with no number was edited"
    );
}

#[test]
fn rename_project_refuses_a_name_another_project_has() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /projects?pageSize=1000", PROJECT_LIST),
        (
            "PATCH /projects/7",
            r#"{"identifier":"AGT","name":"agents"}"#,
        ),
    ]);
    let p = rename_project("AGT", " agents ").unwrap();
    assert!(p.name == "agents" && p.identifier == "AGT", "{p:?}");
    let c = f.last();
    assert!(
        c.method == "PATCH" && c.path == "/projects/7" && body(&c) == r#"{"name":"agents"}"#,
        "{} {} {}",
        c.method,
        c.path,
        body(&c)
    );
    // its own name in another case is a rename, not a clash
    rename_project("agent-tools", "Agent-Tools").unwrap();
    let err = rename_project("AGT", "sessions").unwrap_err();
    assert!(err.0.contains("SES"), "took the name of project SES: {err}");
    // ANS has a parent, and the strip only matches top-level projects
    rename_project("AGT", "ansible").unwrap();
    for name in [" ", "two\nlines"] {
        assert!(rename_project("AGT", name).is_err(), "renamed to {name:?}");
    }
    assert!(
        rename_project("NOPE", "x").is_err(),
        "renamed a project that isn't there"
    );
}

/// Journals, each a project under one top-level project (SES-453), and a top-level
/// Agent-Tools that a journal of the same name would clash with at the top.
const JOURNAL_LIST: &str = r#"{"_embedded":{"elements":[
	{"id":20,"identifier":"JOURNALS","name":"Journals","_links":{"parent":{"href":null}}},
	{"id":21,"identifier":"JPP","name":"Pocket","_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}},
	{"id":7,"identifier":"AGT","name":"agent-tools","_links":{"parent":{"href":null}}},
	{"id":22,"identifier":"AGT2","name":"Agent-Tools","_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}}]}}"#;

fn project_row(identifier: &str, name: &str, parent: &str, parent_identifier: &str) -> ProjectRow {
    ProjectRow {
        identifier: identifier.into(),
        name: name.into(),
        parent: parent.into(),
        parent_identifier: parent_identifier.into(),
    }
}

#[test]
fn listed_projects_name_their_parent_and_its_identifier() {
    let _l = super::lock();
    let _f = fake_work_packages(&[("GET /projects?pageSize=1000", JOURNAL_LIST)]);
    assert_eq!(
        list_projects().unwrap(),
        vec![
            project_row("AGT", "agent-tools", "", ""),
            project_row("AGT2", "Agent-Tools", "Journals", "JOURNALS"),
            project_row("JOURNALS", "Journals", "", ""),
            project_row("JPP", "Pocket", "Journals", "JOURNALS"),
        ]
    );
}

#[test]
fn create_project_under_a_parent() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /projects?pageSize=1000", JOURNAL_LIST),
        ("POST /projects", r#"{"identifier":"JTR","name":"Travel"}"#),
    ]);
    let p = create_project_from(&NewProject {
        name: "Travel".into(),
        identifier: "JTR".into(),
        description: " Trips. ".into(),
        parent: "journals".into(),
    })
    .unwrap();
    assert_eq!(p, project_row("JTR", "Travel", "Journals", "JOURNALS"));
    assert_eq!(
        body(&f.last()),
        r#"{"_links":{"parent":{"href":"/api/v3/projects/20"}},"description":{"format":"markdown","raw":"Trips."},"identifier":"JTR","name":"Travel"}"#,
        "project body"
    );
    let err = create_project_from(&NewProject {
        name: "Travel".into(),
        parent: "nowhere".into(),
        ..Default::default()
    })
    .unwrap_err();
    assert!(
        err.0.contains(r#"no project "nowhere""#),
        "made a project under a parent that isn't there: {err}"
    );
    assert_eq!(
        f.last().method,
        "GET",
        "asked OpenProject to make it anyway"
    );
}

#[test]
fn set_project_moves_it_and_changes_its_description() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /projects?pageSize=1000", JOURNAL_LIST),
        (
            "PATCH /projects/7",
            r#"{"identifier":"AGT","name":"agent-tools"}"#,
        ),
        (
            "PATCH /projects/21",
            r#"{"identifier":"JPP","name":"Pocket"}"#,
        ),
        (
            "PATCH /projects/22",
            r#"{"identifier":"AGT2","name":"Agent-Tools"}"#,
        ),
    ]);
    let last = || {
        let c = f.last();
        format!("{} {} {}", c.method, c.path, body(&c))
    };
    let p = set_project(
        "agt",
        &ProjectChange {
            parent: "Journals".into(),
            description: " A journal. ".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(p, project_row("AGT", "agent-tools", "Journals", "JOURNALS"));
    assert_eq!(
        last(),
        r#"PATCH /projects/7 {"_links":{"parent":{"href":"/api/v3/projects/20"}},"description":{"format":"markdown","raw":"A journal."}}"#
    );
    // a description alone leaves the parent where it is, and says it
    let p = set_project(
        "JPP",
        &ProjectChange {
            description: "Pocket notes.".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(p, project_row("JPP", "Pocket", "Journals", "JOURNALS"));
    assert_eq!(
        last(),
        r#"PATCH /projects/21 {"description":{"format":"markdown","raw":"Pocket notes."}}"#
    );
    let top = ProjectChange {
        top_level: true,
        ..Default::default()
    };
    assert_eq!(
        set_project("JPP", &top).unwrap(),
        project_row("JPP", "Pocket", "", "")
    );
    assert_eq!(
        last(),
        r#"PATCH /projects/21 {"_links":{"parent":{"href":null}}}"#
    );
    // at the top it would share agent-tools' name, which the strip finds a repo's project by
    let err = set_project("AGT2", &top).unwrap_err();
    assert!(
        err.0.contains("project AGT,"),
        "moved to the top beside a project of its name: {err}"
    );
    for c in [
        ProjectChange::default(),
        ProjectChange {
            description: " ".into(),
            ..Default::default()
        },
        ProjectChange {
            parent: "AGT".into(),
            top_level: true,
            ..Default::default()
        },
    ] {
        assert!(set_project("JPP", &c).is_err(), "changed it with {c:?}");
    }
    let err = set_project(
        "JPP",
        &ProjectChange {
            parent: "nowhere".into(),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        err.0.contains(r#"no project "nowhere""#),
        "moved it under a project that isn't there: {err}"
    );
    assert!(
        set_project("NOPE", &top).is_err(),
        "changed a project that isn't there"
    );
}

#[test]
fn show_project_gives_its_parent_and_description() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /projects?pageSize=1000", JOURNAL_LIST),
        (
            "GET /projects/21",
            r##"{"identifier":"JPP","name":"Pocket","description":{"format":"markdown","raw":"# Pocket\n\nWhat I carry.\n","html":"<h1>Pocket</h1>"},"_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}}"##,
        ),
        (
            "GET /projects/7",
            r#"{"identifier":"AGT","name":"agent-tools","description":{"raw":null},"_links":{"parent":{"href":null}}}"#,
        ),
    ]);
    assert_eq!(
        show_project("pocket").unwrap(),
        ProjectView {
            identifier: "JPP".into(),
            name: "Pocket".into(),
            parent: "Journals".into(),
            parent_identifier: "JOURNALS".into(),
            description: "# Pocket\n\nWhat I carry.\n".into(),
        }
    );
    let c = f.last();
    assert!(c.method == "GET" && c.path == "/projects/21", "{c:?}");
    assert_eq!(
        show_project("AGT").unwrap(),
        ProjectView {
            identifier: "AGT".into(),
            name: "agent-tools".into(),
            ..Default::default()
        }
    );
    let err = show_project("nowhere").unwrap_err();
    assert!(err.0.contains(r#"no project "nowhere""#), "{err}");
}

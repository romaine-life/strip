//! workpackage_test.go.

use super::fake_work_packages;
use crate::{WorkPackageChange, comment_work_package, set_work_package, show_work_package};

pub(crate) const STATUS_LIST: &str = r#"{"_embedded":{"elements":[
	{"name":"New","_links":{"self":{"href":"/api/v3/statuses/1"}}},
	{"name":"Closed","_links":{"self":{"href":"/api/v3/statuses/12"}}},
	{"name":"Rejected","_links":{"self":{"href":"/api/v3/statuses/14"}}}]}}"#;

#[test]
fn show_gives_the_brief_and_named_comments_only() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        (
            "GET /work_packages/AGT-9",
            r#"{"id":501,"displayId":"AGT-9","subject":"Strip misses a thing",
			"description":{"raw":"The record."},"customField9":{"raw":"The brief."},
			"_links":{"status":{"title":"New"},"project":{"title":"agent-tools"},"type":{"title":"Task"},
				"assignee":{"href":null},"schema":{"href":"/api/v3/work_packages/schemas/7-1"}}}"#,
        ),
        (
            "GET /work_packages/schemas/7-1",
            r#"{"customField9":{"name":"Brief"}}"#,
        ),
        (
            "GET /work_packages/AGT-9/activities",
            r#"{"_embedded":{"elements":[
			{"comment":{"raw":""},"createdAt":"2026-11-12T09:00:00Z","_links":{"user":{"href":"/api/v3/users/40"}}},
			{"comment":{"raw":"First."},"createdAt":"2026-11-12T09:01:00Z","_links":{"user":{"href":"/api/v3/users/40"}}},
			{"comment":{"raw":"Second."},"createdAt":"2026-11-12T09:02:00Z","_links":{"user":{"href":"/api/v3/users/40"}}}]}}"#,
        ),
        ("GET /users/40", r#"{"name":"Machine nelsonpc"}"#),
    ]);
    let v = show_work_package("AGT-9", true).unwrap();
    let text = v.to_string();
    for want in [
        "AGT-9  Strip misses a thing",
        "https://openproject.home.romaine.life/wp/AGT-9",
        "Status: New · Assignee: nobody",
        "Description:\nThe record.",
        "Brief:\nThe brief.",
        "Comments (2):",
        "Machine nelsonpc:\nFirst.",
        "Second.",
    ] {
        assert!(text.contains(want), "show doesn't hold {want:?}:\n{text}");
    }
    let users = f.calls().iter().filter(|c| c.path == "/users/40").count();
    assert_eq!(users, 1, "the author was read {users} times, want once");
    let without = show_work_package("AGT-9", false).unwrap();
    assert!(
        without.comments.is_none() && !without.to_string().contains("Comments"),
        "comments shown unasked: {without}"
    );
}

#[test]
fn show_names_each_link_from_this_side() {
    let _l = super::lock();
    let _f = fake_work_packages(&[
        (
            "GET /work_packages/AGT-9",
            r#"{"id":501,"displayId":"AGT-9","subject":"Strip misses a thing"}"#,
        ),
        (
            "GET /work_packages/501/relations",
            r#"{"_embedded":{"elements":[
			{"type":"blocks","reverseType":"blocked_by","_links":{
				"from":{"href":"/api/v3/work_packages/501","title":"Strip misses a thing"},
				"to":{"href":"/api/v3/work_packages/600","title":"Release the strip"}}},
			{"type":"follows","reverseType":"precedes","_links":{
				"from":{"href":"/api/v3/work_packages/700","title":"Follow-up"},
				"to":{"href":"/api/v3/work_packages/501","title":"Strip misses a thing"}}}]}}"#,
        ),
        ("GET /work_packages/600", r#"{"displayId":"AGT-20"}"#),
        ("GET /work_packages/700", r#"{"displayId":"SES-4"}"#),
    ]);
    let v = show_work_package("AGT-9", false).unwrap();
    let want = "\nRelations:\nblocks AGT-20  Release the strip\nprecedes SES-4  Follow-up\n";
    assert!(
        v.to_string().contains(want),
        "show doesn't hold {want:?}:\n{v}"
    );
}

#[test]
fn set_names_the_status_and_project_and_sends_the_lock_version() {
    let _l = super::lock();
    let f = fake_work_packages(&[
        ("GET /statuses", STATUS_LIST),
        (
            "GET /projects?pageSize=1000",
            r#"{"_embedded":{"elements":[{"id":3,"identifier":"SES","name":"Sessions"},{"id":7,"identifier":"AGT","name":"agent-tools"}]}}"#,
        ),
        ("GET /work_packages/SES-5", r#"{"lockVersion":4}"#),
        (
            "PATCH /work_packages/SES-5",
            r#"{"id":9,"displayId":"AGT-13","subject":"Tools","_links":{"status":{"title":"Closed"},"project":{"title":"agent-tools"}},"_embedded":{"status":{"isClosed":true}}}"#,
        ),
    ]);
    let (got, closed) = set_work_package(
        "SES-5",
        &WorkPackageChange {
            subject: " Tools ".into(),
            status: "closed".into(),
            project: "agent-tools".into(),
            ..WorkPackageChange::default()
        },
    )
    .unwrap();
    assert!(
        got.key == "AGT-13" && got.info.status == "Closed" && closed,
        "{got:?}"
    );
    let patch = f.last();
    let b = patch.body.to_string();
    for want in [
        r#""lockVersion":4"#,
        r#""subject":"Tools""#,
        r#""/api/v3/statuses/12""#,
        r#""/api/v3/projects/7""#,
    ] {
        assert!(b.contains(want), "the change doesn't hold {want}: {b}");
    }
    assert!(
        !b.contains("description"),
        "an unchanged description was sent: {b}"
    );
}

#[test]
fn set_refuses_what_it_cant_name() {
    let _l = super::lock();
    let _f = fake_work_packages(&[
        ("GET /statuses", STATUS_LIST),
        (
            "GET /projects?pageSize=1000",
            r#"{"_embedded":{"elements":[]}}"#,
        ),
    ]);
    let err = set_work_package(
        "AGT-9",
        &WorkPackageChange {
            status: "Done".into(),
            ..WorkPackageChange::default()
        },
    )
    .unwrap_err();
    assert!(
        err.0.contains("New, Closed, Rejected"),
        "err = {err}, want the statuses there are"
    );
    let err = set_work_package(
        "AGT-9",
        &WorkPackageChange {
            project: "nowhere".into(),
            ..WorkPackageChange::default()
        },
    )
    .unwrap_err();
    assert!(err.0.contains("no project"), "err = {err}");
    assert!(
        set_work_package("AGT-9", &WorkPackageChange::default()).is_err(),
        "an empty change was sent"
    );
    assert!(
        set_work_package(
            "agt 9",
            &WorkPackageChange {
                subject: "x".into(),
                ..WorkPackageChange::default()
            }
        )
        .is_err(),
        "a malformed id was sent"
    );
}

#[test]
fn comment_is_markdown_and_never_empty() {
    let _l = super::lock();
    let f = fake_work_packages(&[]);
    assert!(
        comment_work_package("AGT-9", "  \n ").is_err(),
        "an empty comment was sent"
    );
    comment_work_package("AGT-9", "Done.\n").unwrap();
    let c = f.last();
    let b = String::from_utf8(gojson::marshal(&c.body).unwrap()).unwrap();
    assert!(
        c.method == "POST"
            && c.path == "/work_packages/AGT-9/activities"
            && b == r#"{"comment":{"format":"markdown","raw":"Done."}}"#,
        "{} {} {b}",
        c.method,
        c.path
    );
}

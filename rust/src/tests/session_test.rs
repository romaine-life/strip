//! session_test.go.

use std::sync::{Arc, Mutex};

use serde_json::json;

use super::{Fake, Temp, conversation, fake, fields, repo, use_records};
use crate::session::repo_name;
use crate::{SESSION_PROJECT_ENV, Ticket, open_session_ticket};

/// Answers as OpenProject would, with the given top-level projects.
fn fake_open_project(projects: &'static str) -> Fake {
    fake(move |_method, path| {
        if path == "/projects?pageSize=1000" {
            projects.to_string()
        } else if path == "/projects" {
            r#"{"id":77}"#.to_string()
        } else {
            r#"{"id":2718,"displayId":"HOMECFG-199","subject":"Told by OpenProject"}"#.to_string()
        }
    })
}

#[test]
fn session_ticket_goes_in_the_repo_project_not_a_subproject_of_the_name() {
    let _l = super::lock();
    let f = fake_open_project(
        r#"{"_embedded":{"elements":[
		{"id":1,"name":"agent-tools","_links":{"parent":{"href":"/api/v3/projects/9"}}},
		{"id":2,"name":"Agent-Tools","_links":{"parent":{"href":null}}}]}}"#,
    );
    let cwd = repo();
    let message = format!("{}\nsecond line", "x".repeat(130));
    let (ticket, project) =
        open_session_ticket("session-1", &cwd.path(), &format!("  {message}  ")).unwrap();
    assert!(
        ticket.key == "HOMECFG-199" && project == "Agent-Tools",
        "{ticket:?} {project}"
    );
    let last = f.last();
    assert_eq!(last.path, "/projects/2/work_packages");
    assert_eq!(last.body["subject"].as_str().unwrap().chars().count(), 120);
    let raw = last.body["description"]["raw"].as_str().unwrap();
    assert!(
        raw.contains("session session-1") && raw.contains("\n> second line"),
        "{raw}"
    );
}

#[test]
fn session_with_no_project_makes_one() {
    let _l = super::lock();
    let f = fake_open_project(r#"{"_embedded":{"elements":[]}}"#);
    let r = repo();
    open_session_ticket("session-1", &r.path(), "hello").unwrap();
    let calls = f.calls();
    assert!(
        calls.len() == 3
            && calls[1].body["name"] == json!("agent-tools")
            && calls[2].path == "/projects/77/work_packages",
        "{calls:?}"
    );
    let outside = Temp::new();
    assert_eq!(
        repo_name(&outside.path()),
        "",
        "a folder outside any repo got a repo name"
    );
}

fn line(role: &str, text: &str) -> String {
    format!("{}\n", json!({"type": role, "message": {"content": text}}))
}

#[test]
fn named_work_packages_are_listed_once() {
    let _r = use_records();
    let _f = fake_open_project("");
    let (s, _t) = conversation("one", "claude");
    let dir = Temp::new();
    let file = dir.join("t.jsonl");
    std::fs::write(
        &file,
        line("user", "see https://openproject.home.romaine.life/work_packages/2718, #42 and https://openproject.romaine.life/wp/AGT-1")
            + &line("assistant", "that is https://openproject.home.romaine.life/wp/HOMECFG-199"),
    )
    .unwrap();
    assert!(s.note_transcript("", &file).unwrap());
    let m = s.load();
    assert!(
        m.tickets.len() == 1
            && m.tickets[0].id == "2718"
            && m.tickets[0].key == "HOMECFG-199"
            && m.tickets[0].title == "Told by OpenProject",
        "{:?}",
        m.tickets
    );
    assert!(
        !s.note_transcript("", &file).unwrap(),
        "read the same text twice"
    );
    s.clear("ticket", "2718").unwrap();
    let mut text = std::fs::read_to_string(&file).unwrap();
    text += &line(
        "assistant",
        "back to https://openproject.home.romaine.life/wp/HOMECFG-199",
    );
    std::fs::write(&file, text).unwrap();
    s.note_transcript("", &file).unwrap();
    assert!(
        !s.load().tickets[0].is_cleared,
        "naming a cleared work package again did not list it"
    );
}

/// A work machine lists the Linear issues the chat links, and no work package link.
#[test]
fn a_work_machine_lists_linear_issues_named_in_the_chat() {
    let _r = use_records();
    // SAFETY: the test holds LOCK.
    unsafe { std::env::set_var("STRIP_TICKETS", "linear") };
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = asked.clone();
    crate::set_read_linear_ticket(Some(Arc::new(move |id: &str| {
        kept.lock().unwrap().push(id.to_string());
        Ok(Ticket {
            id: id.into(),
            title: "Told by Linear".into(),
            ..Ticket::default()
        })
    })));
    let (s, _t) = conversation("one", "claude");
    let dir = Temp::new();
    let file = dir.join("t.jsonl");
    std::fs::write(
        &file,
        line("user", "see https://linear.app/stellarus/issue/PE-1234/some-title, PE-99 and https://openproject.home.romaine.life/work_packages/2718"),
    )
    .unwrap();
    let changed = s.note_transcript("", &file);
    let m = s.load();
    crate::set_read_linear_ticket(None);
    // SAFETY: the test holds LOCK.
    unsafe { std::env::remove_var("STRIP_TICKETS") };
    assert!(changed.unwrap());
    assert!(
        m.tickets.len() == 1
            && m.tickets[0].id == "PE-1234"
            && m.tickets[0].title == "Told by Linear"
            && asked.lock().unwrap().len() == 1,
        "{:?} asked {:?}",
        m.tickets,
        asked
    );
}

#[test]
fn set_by_project_id_merges_the_row_named_that_way() {
    let _r = use_records();
    let (s, _t) = conversation("one", "claude");
    s.update(|m| {
        m.state = crate::State {
            tickets: vec![
                Ticket {
                    id: "HOMECFG-199".into(),
                    seen: 5,
                    ..Ticket::default()
                },
                Ticket {
                    id: "9".into(),
                    seen: 6,
                    ..Ticket::default()
                },
            ],
            ..crate::State::default()
        };
        Ok(())
    })
    .unwrap();
    let got = Ticket {
        id: "2718".into(),
        key: "HOMECFG-199".into(),
        seen: 7,
        ..Ticket::default()
    };
    s.set(&fields(&[("ticket", "HOMECFG-199")]), Some(&got))
        .unwrap();
    let m = s.load();
    assert!(
        m.tickets.len() == 2
            && m.tickets[0].id == "2718"
            && m.tickets[1].id == "9"
            && m.focus.ticket == "2718",
        "{:?} {:?}",
        m.tickets,
        m.focus
    );
}

/// Only the conversation's own work package closing marks it closed, and the person's next
/// message or the work package reopening takes the mark off.
#[test]
fn own_work_package_closing_marks_the_conversation_until_the_next_message() {
    let _r = use_records();
    let (s, _t) = conversation("one", "claude");
    let own = Ticket {
        id: "77".into(),
        key: "ATC-106".into(),
        ..Ticket::default()
    };
    s.note_status(&own, true).unwrap();
    assert_eq!(
        s.load().closed,
        "",
        "a conversation with no work package was marked"
    );
    s.set(&fields(&[("ticket", &own.id)]), Some(&own)).unwrap();
    s.note_status(
        &Ticket {
            id: "78".into(),
            key: "AGT-26".into(),
            ..Ticket::default()
        },
        true,
    )
    .unwrap();
    assert_eq!(
        s.load().closed,
        "",
        "another work package closing marked it"
    );
    s.note_status(&own, true).unwrap();
    assert_eq!(s.load().closed, "ATC-106", "its own closing");
    s.note_status(&own, false).unwrap();
    assert_eq!(s.load().closed, "", "reopened");
    s.note_status(&own, true).unwrap();
    s.clear_closed().unwrap();
    assert_eq!(s.load().closed, "", "the next message");
}

/// A session at-claude opens for a journal files its entry in the journal's project, a
/// child of Journals, wherever the repo it runs in (SES-453).
#[test]
fn session_project_env_files_in_the_named_project() {
    let _l = super::lock();
    let f = fake_open_project(
        r#"{"_embedded":{"elements":[
		{"id":2,"identifier":"AGT","name":"agent-tools","_links":{"parent":{"href":null}}},
		{"id":20,"identifier":"JOURNALS","name":"Journals","_links":{"parent":{"href":null}}},
		{"id":21,"identifier":"JPP","name":"Pocket","_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}}]}}"#,
    );
    let set = |v: &str| {
        // SAFETY: the test holds LOCK.
        unsafe { std::env::set_var(SESSION_PROJECT_ENV, v) };
    };
    let r = repo();
    for named in ["JPP", " jpp ", "pocket"] {
        set(named);
        let (ticket, project) = open_session_ticket("session-1", &r.path(), "today").unwrap();
        assert!(
            ticket.key == "HOMECFG-199" && project == "Pocket",
            "{named} {ticket:?} {project}"
        );
        assert_eq!(f.last().path, "/projects/21/work_packages", "{named}");
    }
    // a project it doesn't have is an error, never the repo's project instead
    f.clear();
    set("JNOPE");
    let err = open_session_ticket("session-1", &r.path(), "today").unwrap_err();
    assert!(
        err.0.contains(SESSION_PROJECT_ENV) && err.0.contains(r#""JNOPE""#),
        "{err}"
    );
    let calls = f.calls();
    assert!(
        calls.len() == 1 && calls[0].method == "GET",
        "filed or made a project anyway: {calls:?}"
    );
    // set but blank is not set
    set("  ");
    let res = open_session_ticket("session-1", &r.path(), "today");
    // SAFETY: the test holds LOCK.
    unsafe { std::env::remove_var(SESSION_PROJECT_ENV) };
    assert_eq!(res.unwrap().1, "agent-tools");
}

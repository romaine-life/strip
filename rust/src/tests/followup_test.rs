//! followup_test.go.

use serde_json::json;

use super::{fake, repo};
use crate::followup::{BRIEF_MOST, FOLLOW_UP_CLOSED, FOLLOW_UP_SPAWNED, FOLLOW_UP_WAITING};
use crate::{
    FollowUp, FollowUpRequest, Model, State, file_follow_up, follow_up_range, follow_up_url,
    hear_closed, parse_follow_up_range,
};

#[test]
fn a_follow_up_is_refused_with_what_it_lacks_or_holds_too_much_of() {
    let err = FollowUpRequest {
        title: "Two\nlines".into(),
        brief: "b".repeat(BRIEF_MOST + 1),
        name: "Not A Name".into(),
        ..FollowUpRequest::default()
    }
    .check()
    .expect_err("a follow-up with no description was accepted");
    for want in [
        "--description is missing",
        "--brief is 501 characters; at most 500",
        "--title is more than one line",
        "--name \"Not A Name\" is not lowercase words",
    ] {
        assert!(err.0.contains(want), "{err} doesn't say {want}");
    }
    FollowUpRequest {
        title: "t".into(),
        description: "d".into(),
        brief: "b".into(),
        name: "strip-misses-a-thing".into(),
        ..FollowUpRequest::default()
    }
    .check()
    .unwrap();
}

/// The brief goes in the field OpenProject calls Brief, whatever its number, apart from the
/// description, and the follow-up is related to the conversation's work package.
#[test]
fn filing_puts_the_brief_in_its_own_field_and_relates_it() {
    let _l = super::lock();
    let f = fake(|_method, path| {
        match path {
            "/projects?pageSize=1000" => {
                r#"{"_embedded":{"elements":[{"id":7,"name":"agent-tools","_links":{"parent":{"href":null}}}]}}"#
            }
            "/work_packages/schemas/7-1" => {
                r#"{"subject":{"name":"Subject"},"customField3":{"name":"Other"},"customField9":{"name":"Brief"}}"#
            }
            "/projects/7/work_packages" => {
                r#"{"id":501,"displayId":"AGT-9","subject":"Strip misses a thing","_links":{"status":{"title":"New"}}}"#
            }
            _ => "{}",
        }
        .to_string()
    });
    let dir = repo();
    let got = file_follow_up(
        &FollowUpRequest {
            title: "Strip misses a thing".into(),
            description: "The record.".into(),
            brief: "The brief.".into(),
            name: "strip-misses-a-thing".into(),
            dir: dir.path(),
            ..FollowUpRequest::default()
        },
        "3248",
    )
    .unwrap();
    assert!(
        got.id == "501"
            && got.key == "AGT-9"
            && got.repo == "agent-tools"
            && got.brief == "The brief."
            && got.name == "strip-misses-a-thing"
            && got.status == "New",
        "{got:?}"
    );
    let calls = f.calls();
    let post = calls
        .iter()
        .find(|c| c.path == "/projects/7/work_packages")
        .expect("filed nothing");
    let relate = calls
        .iter()
        .find(|c| c.path == "/work_packages/3248/relations")
        .expect("related nothing");
    assert!(
        post.body["customField9"]["raw"] == json!("The brief.")
            && post.body["description"]["raw"] == json!("The record.")
            && post.body.get("customField3").is_none(),
        "{}",
        post.body
    );
    assert!(
        relate.body["type"] == json!("relates")
            && relate.body["_links"]["to"]["href"] == json!("/api/v3/work_packages/501"),
        "{}",
        relate.body
    );
}

#[test]
fn open_project_saying_a_work_package_closed_changes_only_that_follow_up() {
    let state = gojson::marshal(&State {
        follow_ups: vec![
            FollowUp {
                id: "1".into(),
                key: "AGT-1".into(),
                status: "New".into(),
                ..FollowUp::default()
            },
            FollowUp {
                id: "2".into(),
                key: "AGT-2".into(),
                ..FollowUp::default()
            },
        ],
        ..State::default()
    })
    .unwrap();
    let (next, changed) = hear_closed(&state, "AGT-1", true);
    assert!(changed, "no change");
    let st: State = gojson::unmarshal(&next).unwrap();
    assert!(
        st.follow_ups[0].closed && st.follow_ups[0].status.is_empty() && !st.follow_ups[1].closed,
        "{:?}",
        st.follow_ups
    );
    assert!(
        !hear_closed(&next, "AGT-1", true).1,
        "hearing the same again changed it"
    );
    assert!(
        !hear_closed(&next, "OTHER-1", true).1,
        "another work package changed it"
    );
}

#[test]
fn each_follow_up_is_a_glyph_the_strip_can_open() {
    let m = Model {
        state: State {
            follow_ups: vec![
                FollowUp {
                    id: "1".into(),
                    ..FollowUp::default()
                },
                FollowUp {
                    id: "2".into(),
                    spawned: 5,
                    ..FollowUp::default()
                },
                FollowUp {
                    id: "3".into(),
                    spawned: 5,
                    closed: true,
                    ..FollowUp::default()
                },
            ],
            ..State::default()
        },
        ..Model::default()
    };
    let line = m.follow_up_line();
    for (i, glyph) in [FOLLOW_UP_WAITING, FOLLOW_UP_SPAWNED, FOLLOW_UP_CLOSED]
        .into_iter()
        .enumerate()
    {
        assert!(
            line.contains(&format!("range=user|{},", follow_up_range(i as i64)))
                && line.contains(glyph),
            "follow-up {i} isn't {glyph} with its range: {line}"
        );
    }
    assert_eq!(parse_follow_up_range(&follow_up_range(2)), Some(2));
    assert_eq!(
        parse_follow_up_range("slot2"),
        None,
        "a plan slot read as a follow-up"
    );
    assert_eq!(m.parts(false).follow_ups, line);
    assert_eq!(
        Model::default().follow_up_line(),
        "",
        "no follow-ups drew something"
    );
}

/// items lists a follow-up by its URL, so the commands that take one find it by that too.
#[test]
fn a_follow_up_is_found_by_its_url_as_well_as_its_id_and_key() {
    let m = Model {
        state: State {
            follow_ups: vec![FollowUp {
                id: "162".into(),
                key: "ATC-162".into(),
                ..FollowUp::default()
            }],
            ..State::default()
        },
        ..Model::default()
    };
    for name in [
        "162".to_string(),
        "ATC-162".to_string(),
        follow_up_url(&m.follow_ups[0]),
    ] {
        assert_eq!(
            m.follow_up(&name).map(|f| f.id),
            Some("162".to_string()),
            "{name}"
        );
    }
    assert!(
        m.follow_up("https://openproject.home.romaine.life/wp/ATC-163")
            .is_none(),
        "another work package's URL found the follow-up"
    );
}

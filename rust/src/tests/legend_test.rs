//! legend_test.go.

use std::collections::{HashMap, HashSet};

use crate::agents::{AGENT_ICONS, wait_icon};
use crate::ci::*;
use crate::followup::{FOLLOW_UP_CLOSED, FOLLOW_UP_SPAWNED, FOLLOW_UP_WAITING};
use crate::icons::*;
use crate::usage::{COMPACTED_ICON, CONTEXT_ICON, FIVE_HOUR_ICON, WEEK_ICON};
use crate::{Focus, Model, State, legend};

/// The legend lists every icon the strip draws, so none goes undecoded (ATC-152).
#[test]
fn legend_lists_every_icon() {
    let mut listed = HashSet::new();
    let mut meaning: HashMap<String, String> = HashMap::new();
    for section in legend() {
        for e in &section.icons {
            assert!(
                !e.icon.is_empty() && !e.name.is_empty() && !e.meaning.is_empty(),
                "{}: an entry without an icon or meaning: {e:?}",
                section.name
            );
            // One icon, one meaning (ATC-168).
            if let Some(other) = meaning.get(&e.icon) {
                panic!(
                    "{}/{} draws {}, which {other} already means",
                    section.name, e.name, e.icon
                );
            }
            meaning.insert(e.icon.clone(), format!("{}/{}", section.name, e.name));
            listed.insert(e.icon.clone());
        }
    }
    let mut drawn: Vec<&str> = STATE_ICONS.iter().map(|(_, i)| *i).collect();
    drawn.extend(STEPS.iter().map(|s| step_icon(s).unwrap()));
    drawn.extend([wait_icon("shell").unwrap(), wait_icon("monitor").unwrap()]);
    drawn.extend([
        WHO_ICON,
        PR_ICON,
        TICKET_ICON,
        DELIVERING_ICON,
        USUALLY_ICON,
        LATE_ICON,
        OFFLINE_ICON,
        CONTEXT_ICON,
        COMPACTED_ICON,
        FIVE_HOUR_ICON,
        WEEK_ICON,
        FOLLOW_UP_WAITING,
        FOLLOW_UP_SPAWNED,
        FOLLOW_UP_CLOSED,
        CI_ICON,
        CI_RUNNING_ICON,
        CI_WAITING_ICON,
        CI_OLDEST_ICON,
        CI_QUEUED_ICON,
        CI_IDLE_ICON,
        CI_READ_FAIL_ICON,
    ]);
    for icon in drawn {
        assert!(
            listed.contains(icon),
            "the strip draws {icon}, which the legend doesn't list"
        );
    }
    assert_eq!(STATE_ORDER.len(), STATE_ICONS.len());
}

/// Each part of the strip leads with its icon (ATC-152).
#[test]
fn parts_lead_with_icons() {
    let m = Model {
        state: State {
            focus: Focus {
                person: "nelson".into(),
                ticket: "TUI-16".into(),
                ..Focus::default()
            },
            ..State::default()
        },
        ..Model::default()
    };
    let p = m.parts(false);
    assert_eq!(p.who, format!("{WHO_ICON} nelson"));
    assert_eq!(p.pr, format!("{PR_ICON} —"));
    assert_eq!(p.ticket, format!("{TICKET_ICON} TUI-16"));
    assert_eq!(
        Model::default().parts(false).ticket,
        format!("{TICKET_ICON} —")
    );
}

/// Every icon is a color emoji or a plain mark, never a Nerd Font glyph (AGT-50), and none
/// needs a variation selector to show as an emoji.
#[test]
fn icons_are_emoji_not_font_glyphs() {
    let mut all = Vec::new();
    for section in legend() {
        for e in &section.icons {
            all.push(format!("{}/{} {}", section.name, e.name, e.icon));
        }
    }
    for icon in AGENT_ICONS {
        all.push(format!("agent {icon}"));
    }
    for entry in all {
        for r in entry.chars() {
            let u = r as u32;
            assert!(
                !((0xE000..=0xF8FF).contains(&u) || u >= 0xF0000 || u == 0xFE0F),
                "{entry}: U+{u:04X} is a Nerd Font glyph or a variation selector"
            );
        }
    }
}

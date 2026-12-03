//! usage_test.go.

use jiff::tz::{Offset, TimeZone};
use jiff::{Zoned, civil};

use crate::usage::*;
use crate::{
    Balance, Limits, MessageSpend, Report, Usage, Window, balance_line, parse_limits, usage_line,
};

/// What claude's get_usage answered on the subscription (ATC-96), cut to what matters.
const GET_USAGE_LIMITS: &str = r#"{"five_hour":null,"seven_day":{"utilization":100,"resets_at":"2026-11-18T15:59:59.741871+00:00","limit_dollars":null},"seven_day_opus":null,"limits":[{"kind":"weekly_all","percent":100}]}"#;

fn date(y: i16, mo: i8, d: i8, h: i8, tz: TimeZone) -> Zoned {
    civil::date(y, mo, d).at(h, 0, 0, 0).to_zoned(tz).unwrap()
}

fn gotime_at(z: &Zoned) -> gotime::Time {
    let ts = z.timestamp();
    gotime::Time::unix(ts.as_second(), ts.subsec_nanosecond() as i64)
}

fn in_usage_range(text: &str) -> String {
    format!("#[range=user|usage]{text}#[norange]")
}

#[test]
fn usage_line_shows_context_cost_and_the_account() {
    let pacific = TimeZone::fixed(Offset::from_seconds(-8 * 3600).unwrap());
    let now = date(2026, 11, 14, 21, pacific);
    let l = parse_limits(GET_USAGE_LIMITS.as_bytes()).unwrap();
    let mut u = Usage {
        context_tokens: 104935,
        context_window: 1000000,
        cost_usd: 0.9691,
        ..Usage::default()
    };
    let week =
        format!("#[fg=#F07178]{WEEK_ICON} 100%#[fg=default] #[fg=#8A9199]Wed 7:59am#[fg=default]");
    // The subscription had a 5-hour window until Ultra dropped it (SES-251).
    let no_five_hour = format!("#[fg=#8A9199]{FIVE_HOUR_ICON} ∞#[fg=default] · ");
    let want = format!(
        "#[range=user|usage]{CONTEXT_ICON} 105k/1M · $0.97#[norange] │ #[range=user|usage]{no_five_hour}{week}#[norange]"
    );
    assert_eq!(usage_line(Some(&u), Some(&l), None, &now), want);
    u.compactions = 2;
    assert_eq!(
        usage_line(Some(&u), None, None, &now),
        in_usage_range(&format!(
            "{CONTEXT_ICON} 105k/1M · {COMPACTED_ICON} 2 · $0.97"
        ))
    );
    // The latest message's calls and carrying cost follow the conversation's cost (ATC-257).
    u.message = Some(MessageSpend {
        usd: 0.99,
        calls: 16,
        per_call_usd: 0.062,
        carrying_usd: 0.25,
    });
    assert_eq!(
        usage_line(Some(&u), None, None, &now),
        in_usage_range(&format!(
            "{CONTEXT_ICON} 105k/1M · {COMPACTED_ICON} 2 · $0.97 · {CALLS_ICON} 16 × 6.2¢ · {CARRY_ICON} +25¢"
        ))
    );
    for (usd, want) in [
        (0.0, "0.0¢"),
        (0.0004, "<0.1¢"),
        (0.062, "6.2¢"),
        (0.25, "25¢"),
        (1.5, "$1.50"),
    ] {
        assert_eq!(cents(usd), want, "cents({usd})");
    }
    assert_eq!(
        usage_line(None, Some(&l), None, &now),
        in_usage_range(&format!("{no_five_hour}{week}"))
    );
}

/// Every window says when it starts again, however little is used; one near its limit is
/// amber; within a day, its reset is the time alone, and on the hour the hour alone.
#[test]
fn usage_line_colours_and_resets() {
    let now = date(2026, 11, 14, 12, TimeZone::UTC);
    let after =
        |h: i64, m: i64| gotime_at(&now).add(gotime::Duration((h * 60 + m) * 60 * 1_000_000_000));
    let mut l = Limits {
        five_hour: Some(Window {
            utilization: 84.6,
            resets_at: after(2, 0),
        }),
        seven_day: Some(Window {
            utilization: 30.0,
            resets_at: after(72, 0),
        }),
    };
    let want = in_usage_range(&format!(
        "#[fg=#FFB454]{FIVE_HOUR_ICON} 85%#[fg=default] #[fg=#8A9199]2pm#[fg=default] · {WEEK_ICON} 30% #[fg=#8A9199]Tue 12pm#[fg=default]"
    ));
    assert_eq!(usage_line(None, Some(&l), None, &now), want);
    let five = l.five_hour.as_mut().unwrap();
    five.utilization = 12.0;
    five.resets_at = after(1, 30);
    assert_eq!(
        usage_line(None, Some(&l), None, &now),
        in_usage_range(&format!(
            "{FIVE_HOUR_ICON} 12% #[fg=#8A9199]1:30pm#[fg=default] · {WEEK_ICON} 30% #[fg=#8A9199]Tue 12pm#[fg=default]"
        ))
    );
}

/// A window whose reset has passed no longer says how the account stands: it is left out,
/// and the reading is due to be read again.
#[test]
fn a_window_past_its_reset_is_due() {
    let now = date(2026, 11, 19, 0, TimeZone::UTC);
    let l = parse_limits(GET_USAGE_LIMITS.as_bytes()).unwrap();
    assert!(l.due(&now), "a reading past its reset isn't due");
    assert_eq!(
        usage_line(None, Some(&l), None, &now),
        in_usage_range(&format!("#[fg=#8A9199]{FIVE_HOUR_ICON} ∞#[fg=default]"))
    );
    let earlier = date(2026, 11, 14, 0, TimeZone::UTC);
    assert!(!l.due(&earlier), "a current reading is due");
    assert!(
        Limits::default().due(&now),
        "a reading with no window isn't due"
    );
}

#[test]
fn compact_tokens_writes_a_count_short() {
    for (n, want) in [
        (950, "950"),
        (1000, "1k"),
        (104935, "105k"),
        (999_499, "999k"),
        (999_500, "1M"),
        (1_000_000, "1M"),
        (1_500_000, "1.5M"),
    ] {
        assert_eq!(compact_tokens(n), want, "{n}");
    }
}

#[test]
fn report_has_limits() {
    for (raw, want) in [
        ("", false),
        ("null", false),
        (" null ", false),
        (GET_USAGE_LIMITS, true),
    ] {
        let rate_limits = gojson::RawMessage(gojson::Json::parse(raw.as_bytes()).ok());
        assert_eq!(
            Report {
                rate_limits,
                ..Report::default()
            }
            .has_limits(),
            want,
            "{raw:?}"
        );
    }
}

/// Claude counts a resumed session's cost from nothing in its new process, so the strip adds
/// what the conversation's earlier processes cost; a report older than the one held is
/// dropped.
#[test]
fn cost_carries_across_claude_processes() {
    let mut held: Option<Usage> = None;
    for (process, cost_usd, observed) in [
        ("a", 1.0, 1),
        ("a", 2.5, 2),
        ("b", 0.25, 3),
        ("a", 9.0, 2),
        ("b", 0.5, 4),
        ("c", 0.1, 5),
    ] {
        held = Some(next(
            held.as_ref(),
            Usage {
                process: process.into(),
                cost_usd,
                observed,
                ..Usage::default()
            },
        ));
    }
    let held = held.unwrap();
    assert!(
        held.total_usd() == 3.1 && held.cost_usd == 0.1,
        "{held:?}: total {}",
        held.total_usd()
    );
    let u = Usage {
        context_tokens: 1,
        context_window: 1000,
        cost_usd: 0.5,
        prior_usd: 2.5,
        ..Usage::default()
    };
    assert_eq!(
        usage_line(Some(&u), None, None, &crate::now()),
        in_usage_range(&format!("{CONTEXT_ICON} 1/1k · $3.00"))
    );
}

#[test]
fn the_balance_shows_only_on_an_api_key_conversation() {
    let now = crate::now();
    let b = Balance {
        cents: 4321,
        currency: "USD".into(),
        observed: now.timestamp().as_second(),
        ..Balance::default()
    };
    let sub = Usage {
        context_tokens: 1,
        context_window: 1000,
        cost_usd: 0.5,
        ..Usage::default()
    };
    let got = usage_line(Some(&sub), None, Some(&b), &now);
    assert!(
        !got.contains(KEY_ICON),
        "a subscription conversation shows the key: {got}"
    );
    let key = Usage {
        api_key: true,
        ..sub
    };
    let want = in_usage_range(&format!("{CONTEXT_ICON} 1/1k · $0.50"))
        + &format!(" │ #[range=user|balance]{KEY_ICON} $43.21#[norange]");
    assert_eq!(usage_line(Some(&key), None, Some(&b), &now), want);
}

#[test]
fn the_balance_part_says_how_it_stands() {
    let now = crate::now().timestamp().as_second();
    for (b, want) in [
        (None, format!("{KEY_ICON} #[fg=#8A9199]—#[fg=default]")),
        (
            Some(Balance {
                signed_out: true,
                ..Balance::default()
            }),
            format!("{KEY_ICON} #[fg=#FFB454]sign in#[fg=default]"),
        ),
        (
            Some(Balance {
                cents: 0,
                observed: now,
                ..Balance::default()
            }),
            format!("{KEY_ICON} #[fg=#F07178]$0.00#[fg=default]"),
        ),
        (
            Some(Balance {
                cents: 950,
                observed: now,
                ..Balance::default()
            }),
            format!("{KEY_ICON} #[fg=#FFB454]$9.50#[fg=default]"),
        ),
        (
            Some(Balance {
                cents: 950,
                auto_reload: true,
                observed: now,
                ..Balance::default()
            }),
            format!("{KEY_ICON} $9.50"),
        ),
        (
            Some(Balance {
                cents: 123456,
                currency: "EUR".into(),
                observed: now,
                ..Balance::default()
            }),
            format!("{KEY_ICON} 1234.56 EUR"),
        ),
        (
            Some(Balance {
                cents: -5,
                observed: now,
                ..Balance::default()
            }),
            format!("{KEY_ICON} #[fg=#F07178]-$0.05#[fg=default]"),
        ),
    ] {
        assert_eq!(
            balance_line(b.as_ref()),
            format!("#[range=user|balance]{want}#[norange]"),
            "{b:?}"
        );
    }
}

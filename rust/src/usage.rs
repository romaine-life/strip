//! The conversation's usage, the account's limits and the API key's balance (usage.go).

use gojson::{RawMessage, go_struct};
use gotime::Time;

use crate::strip::Store;
use crate::{Error, clock, gostr, omit};

go_struct! {
    /// What the conversation's claude said of itself as its last turn ended (ATC-96).
    pub struct Usage as "strip.Usage" {
        pub context_tokens: i64 = "contextTokens" as "int",
        pub context_window: i64 = "contextWindow" as "int",
        pub compactions: i64 = "compactions" as "int",
        pub cost_usd: f64 = "costUSD" as "float64",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub process: String = "process" as "string",
        #[serde(skip_serializing_if = "omit::f64")]
        pub prior_usd: f64 = "priorUSD" as "float64",
        pub observed: i64 = "observed" as "int64",
        /// The conversation's claude bills to the Anthropic API key (SES-397).
        #[serde(skip_serializing_if = "omit::bool")]
        pub api_key: bool = "apiKey" as "bool",
        /// Who the conversation's claude is signed in as (ATC-252).
        #[serde(skip_serializing_if = "Option::is_none")]
        pub account: Option<Account> = "account" as "*strip.Account",
        /// What the conversation's latest message cost (ATC-257).
        #[serde(skip_serializing_if = "Option::is_none")]
        pub message: Option<MessageSpend> = "message" as "*strip.MessageSpend",
    }
}

go_struct! {
    /// What a message's calls to Claude cost at API prices, as at-claude prices them (ATC-257).
    pub struct MessageSpend as "strip.MessageSpend" {
        pub usd: f64 = "usd" as "float64",
        pub calls: i64 = "calls" as "int",
        pub per_call_usd: f64 = "perCallUSD" as "float64",
        pub carrying_usd: f64 = "carryingUSD" as "float64",
    }
}

go_struct! {
    /// Who a claude is signed in as and how it bills, as its startup handshake names it
    /// (ATC-252).
    pub struct Account as "strip.Account" {
        #[serde(skip_serializing_if = "String::is_empty")]
        pub email: String = "email" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub organization: String = "organization" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub subscription_type: String = "subscriptionType" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub api_key_source: String = "apiKeySource" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub token_source: String = "tokenSource" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub api_provider: String = "apiProvider" as "string",
    }
}

impl Usage {
    /// What the conversation has cost, every claude process of it.
    pub fn total_usd(&self) -> f64 {
        self.prior_usd + self.cost_usd
    }
}

go_struct! {
    /// What at-claude sends as a turn ends, through `tmux-strip usage`. RateLimits is
    /// claude's get_usage rate_limits, present only on the subscription.
    pub struct Report as "strip.Report" {
        pub context_tokens: i64 = "contextTokens" as "int",
        pub context_window: i64 = "contextWindow" as "int",
        pub compactions: i64 = "compactions" as "int",
        pub cost_usd: f64 = "costUSD" as "float64",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub process: String = "process" as "string",
        #[serde(skip_serializing_if = "omit::raw")]
        pub rate_limits: RawMessage = "rateLimits" as "json.RawMessage",
        pub observed_at: Time = "observedAt" as "time.Time",
        #[serde(skip_serializing_if = "omit::bool")]
        pub api_key: bool = "apiKey" as "bool",
        #[serde(skip_serializing_if = "Option::is_none")]
        pub account: Option<Account> = "account" as "*strip.Account",
        #[serde(skip_serializing_if = "Option::is_none")]
        pub message: Option<MessageSpend> = "message" as "*strip.MessageSpend",
    }
}

impl Report {
    /// The report carries the account's limits.
    pub fn has_limits(&self) -> bool {
        match &self.rate_limits.0 {
            None => false,
            Some(v) => !v.is_null(),
        }
    }
}

impl Store {
    /// Keeps u as the conversation's usage, unless what it holds was read later. A report
    /// from another claude process than the one held carries the held cost forward.
    pub fn set_usage(&self, u: &Usage) -> Result<(), Error> {
        self.update(|m| {
            m.usage = Some(next(m.usage.as_ref(), u.clone()));
            Ok(())
        })
    }
}

/// The usage held once u is reported.
pub(crate) fn next(held: Option<&Usage>, mut u: Usage) -> Usage {
    let Some(held) = held else {
        return u;
    };
    if held.observed > u.observed {
        return held.clone();
    }
    u.prior_usd = held.prior_usd;
    if u.process != held.process {
        u.prior_usd += held.cost_usd;
    }
    u
}

go_struct! {
    /// The account's usage windows the strip draws, from claude's get_usage rate_limits.
    pub struct Limits as "strip.Limits" {
        pub five_hour: Option<Window> = "five_hour" as "*strip.Window",
        pub seven_day: Option<Window> = "seven_day" as "*strip.Window",
    }
}

go_struct! {
    /// One usage window: how much of it is used, a percentage, and when it starts again.
    pub struct Window as "strip.Window" {
        pub utilization: f64 = "utilization" as "float64",
        pub resets_at: Time = "resets_at" as "time.Time",
    }
}

/// Reads claude's rate_limits. A reset Go's time.Time refuses stops the read with its error,
/// as Go's decoder stops on it (gotime's decoder stops gojson's).
pub fn parse_limits(raw: &[u8]) -> Result<Limits, Error> {
    gojson::unmarshal(raw).map_err(|e| Error(e.to_string()))
}

impl Limits {
    fn windows(&self) -> [(&'static str, Option<&Window>); 2] {
        [
            (FIVE_HOUR_ICON, self.five_hour.as_ref()),
            (WEEK_ICON, self.seven_day.as_ref()),
        ]
    }

    /// The reading no longer says how the account stands: it has no window, or one has
    /// started again since.
    pub fn due(&self, now: &jiff::Zoned) -> bool {
        let now = clock::instant(now);
        let mut any = false;
        for (_, w) in self.windows() {
            let Some(w) = w else { continue };
            any = true;
            if !w.resets_at.is_zero() && !w.resets_at.after(&now) {
                return true;
            }
        }
        !any
    }
}

go_struct! {
    /// The prepaid credit left on the Anthropic API key's Console organization (SES-397),
    /// from strip-owner's newest reading.
    pub struct Balance as "strip.Balance" {
        pub cents: i64 = "cents" as "int64",
        pub currency: String = "currency" as "string",
        #[serde(skip_serializing_if = "omit::bool")]
        pub auto_reload: bool = "autoReload" as "bool",
        pub observed: i64 = "observed" as "int64",
        #[serde(skip_serializing_if = "omit::bool")]
        pub signed_out: bool = "signedOut" as "bool",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub failed: String = "failed" as "string",
    }
}

/// The strip's range for the usage part, but for the balance, which has its own (ATC-252).
pub const USAGE_RANGE: &str = "usage";

fn in_usage_range(text: &str) -> String {
    format!("#[range=user|{USAGE_RANGE}]{text}#[norange]")
}

/// The strip's range for the balance part, which opens its view.
pub const BALANCE_RANGE: &str = "balance";

/// The API key's balance on the strip (SES-397).
pub(crate) const KEY_ICON: &str = "\u{1F511}";

/// The balance, in cents, the strip draws in amber.
const BALANCE_LOW: i64 = 1000;

impl Balance {
    /// The balance as money: $12.34, or the amount and its currency for another.
    pub fn amount(&self) -> String {
        let mut cents = self.cents;
        let mut sign = "";
        if cents < 0 {
            sign = "-";
            cents = cents.wrapping_neg();
        }
        let text = format!("{sign}{}.{:02}", cents / 100, cents % 100);
        if self.currency.is_empty() || gostr::equal_fold(&self.currency, "USD") {
            if sign.is_empty() {
                return format!("${text}");
            }
            return text.replacen(sign, &format!("{sign}$"), 1);
        }
        format!("{text} {}", gostr::to_upper(&self.currency))
    }
}

/// The balance part: the key, then what is left, red at nothing and amber when low without
/// auto-reload; "sign in" when the Console sign-in is gone, and a dim dash before a first
/// reading.
pub fn balance_line(b: Option<&Balance>) -> String {
    let dash = format!("{KEY_ICON} #[fg={USAGE_DIM}]—#[fg=default]");
    let text = match b {
        None => dash,
        Some(b) if b.signed_out => format!("{KEY_ICON} #[fg={USAGE_LOW}]sign in#[fg=default]"),
        Some(b) if b.observed == 0 => dash,
        Some(b) if b.cents <= 0 => {
            format!("{KEY_ICON} #[fg={USAGE_FULL}]{}#[fg=default]", b.amount())
        }
        Some(b) if b.cents < BALANCE_LOW && !b.auto_reload => {
            format!("{KEY_ICON} #[fg={USAGE_LOW}]{}#[fg=default]", b.amount())
        }
        Some(b) => format!("{KEY_ICON} {}", b.amount()),
    };
    format!("#[range=user|{BALANCE_RANGE}]{text}#[norange]")
}

const USAGE_FULL: &str = "#F07178"; // a window used up
const USAGE_LOW: &str = "#FFB454"; // a window 80% used
const USAGE_DIM: &str = "#8A9199";

// The usage part's icons (AGT-36, AGT-34).
pub(crate) const CONTEXT_ICON: &str = "\u{1F9E0}"; // brain: the context claude holds
pub(crate) const COMPACTED_ICON: &str = "\u{1FA97}"; // accordion: times the context compacted
pub(crate) const CALLS_ICON: &str = "\u{1F4DE}"; // telephone: the latest message's calls
pub(crate) const CARRY_ICON: &str = "\u{1F392}"; // backpack: what carrying the conversation cost
pub(crate) const FIVE_HOUR_ICON: &str = "\u{1F554}"; // five o'clock: the 5-hour limit
pub(crate) const WEEK_ICON: &str = "\u{1F4C5}"; // calendar: the weekly limit

/// The strip's usage part: the conversation's context and cost, the API key's balance when
/// the conversation bills to it (SES-397), then the account's windows, each with how much is
/// used and when it starts again. A window whose reset has passed is left out; a reading
/// with no 5-hour window says so (SES-251). Each group but the balance is in USAGE_RANGE.
pub fn usage_line(
    u: Option<&Usage>,
    l: Option<&Limits>,
    b: Option<&Balance>,
    now: &jiff::Zoned,
) -> String {
    let mut groups = Vec::new();
    if let Some(u) = u
        && u.context_window > 0
    {
        let mut parts = vec![format!(
            "{CONTEXT_ICON} {}/{}",
            compact_tokens(u.context_tokens),
            compact_tokens(u.context_window)
        )];
        if u.compactions > 0 {
            parts.push(format!("{COMPACTED_ICON} {}", u.compactions));
        }
        parts.push(format!("${}", gostr::fixed(u.total_usd(), 2)));
        if let Some(m) = &u.message
            && m.calls > 0
        {
            parts.push(format!(
                "{CALLS_ICON} {} × {}",
                m.calls,
                cents(m.per_call_usd)
            ));
            parts.push(format!("{CARRY_ICON} +{}", cents(m.carrying_usd)));
        }
        groups.push(in_usage_range(&parts.join(" · ")));
    }
    if u.is_some_and(|u| u.api_key) {
        groups.push(balance_line(b));
    }
    if let Some(l) = l {
        let instant = clock::instant(now);
        let mut parts = Vec::new();
        if l.five_hour.is_none() {
            parts.push(format!("#[fg={USAGE_DIM}]{FIVE_HOUR_ICON} ∞#[fg=default]"));
        }
        for (name, w) in l.windows() {
            let Some(w) = w else { continue };
            if !w.resets_at.is_zero() && !w.resets_at.after(&instant) {
                continue;
            }
            let mut text = format!("{name} {}%", gostr::int(w.utilization + 0.5));
            if w.utilization >= 100.0 {
                text = format!("#[fg={USAGE_FULL}]{text}#[fg=default]");
            } else if w.utilization >= 80.0 {
                text = format!("#[fg={USAGE_LOW}]{text}#[fg=default]");
            }
            if !w.resets_at.is_zero() {
                text = format!(
                    "{text} #[fg={USAGE_DIM}]{}#[fg=default]",
                    reset_time(&w.resets_at, now)
                );
            }
            parts.push(text);
        }
        if !parts.is_empty() {
            groups.push(in_usage_range(&parts.join(" · ")));
        }
    }
    groups.join(" │ ")
}

/// A small amount in cents, to a tenth of one under ten, and a dollar or more in dollars,
/// as at-claude's answer stamps write it.
pub(crate) fn cents(usd: f64) -> String {
    let c = usd * 100.0;
    if c >= 100.0 {
        return format!("${}", gostr::fixed(usd, 2));
    }
    if c >= 10.0 {
        return format!("{}¢", gostr::fixed(c, 0));
    }
    if c > 0.0 && c < 0.1 {
        return "<0.1¢".into();
    }
    format!("{}¢", gostr::fixed(c, 1))
}

/// A token count written short: 950, 105k, 1M, 1.5M.
pub(crate) fn compact_tokens(n: i64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    if n < 999_500 {
        return format!("{}k", n.wrapping_add(500) / 1000);
    }
    let text = gostr::fixed(n as f64 / 1e6, 1);
    format!("{}M", text.strip_suffix(".0").unwrap_or(&text))
}

/// When a window starts again, in now's zone: the time alone within a day, else the weekday
/// too; on the hour, the hour alone (8am).
pub(crate) fn reset_time(at: &Time, now: &jiff::Zoned) -> String {
    let shown = clock::shown_in(at, now.time_zone());
    let clock = gostr::to_lower(&shown.format("3:04PM")).replacen(":00", "", 1);
    if at.sub(&clock::instant(now)).0 < 24 * 3_600_000_000_000 {
        return clock;
    }
    format!("{} {clock}", shown.format("Mon"))
}

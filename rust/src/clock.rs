//! Now, and a gotime instant shown in a zone with rules, as Go's `time.Local` shows one.
//! gotime holds an instant and a fixed offset; the PC's zone, with its daylight rules, is
//! strip-protocol's reading of it, as the Go package's `time.Local`.

use jiff::Zoned;

/// Go's `time.Now()`: now in this PC's zone.
pub fn now() -> Zoned {
    jiff::Timestamp::now().to_zoned(strip_protocol::gotime::local())
}

/// now as a gotime instant, for its arithmetic and comparisons.
pub(crate) fn instant(now: &Zoned) -> gotime::Time {
    let ts = now.timestamp();
    gotime::Time::unix(ts.as_second(), ts.subsec_nanosecond() as i64)
}

/// Go's `t.In(zone)`: the same instant, shown with the offset zone's rules give it then.
pub(crate) fn shown_in(t: &gotime::Time, zone: &jiff::tz::TimeZone) -> gotime::Time {
    let offset = jiff::Timestamp::new(t.unix_secs(), t.nanosecond() as i32)
        .map(|ts| zone.to_offset(ts).seconds())
        .unwrap_or(0);
    t.in_zone(gotime::Zone::fixed("", offset))
}

/// Go's `time.Unix(sec, 0)`.
pub(crate) fn unix(sec: i64) -> gotime::Time {
    gotime::Time::unix(sec, 0)
}

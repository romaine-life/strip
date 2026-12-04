//! Now, as Go's `time.Now()` gives it: in this PC's zone, Go's Windows `time.Local`
//! (gotime's `Zone::local`).

/// Go's `time.Now()`: now in this PC's zone.
pub fn now() -> gotime::Time {
    gotime::Time::now().local()
}

/// Go's `time.Unix(sec, 0)`.
pub(crate) fn unix(sec: i64) -> gotime::Time {
    gotime::Time::unix(sec, 0)
}

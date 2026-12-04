//! The Go's tests, carried over, one file to one module. Tests that set what the whole test
//! binary shares (the in-process strip-owner, the OpenProject stand-in, the environment)
//! hold LOCK, as Go's tests run one at a time.

mod card_test;
mod check_test;
mod ci_test;
mod followup_test;
mod haiku_test;
mod legend_test;
mod line_test;
mod plan_test;
mod session_test;
mod strip_test;
mod ticket_refusal_test;
mod tips_test;
mod usage_test;
mod window_test;
mod workpackage_more_test;
mod workpackage_test;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;

use crate::Store;

pub(crate) static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A folder of its own, removed when dropped: Go's t.TempDir.
pub(crate) struct Temp(pub std::path::PathBuf);

impl Temp {
    pub fn new() -> Temp {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("strip-rs{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Temp(p)
    }
    pub fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
    pub fn join(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A test's own owner, in this process: Go's useRecords.
pub(crate) struct Records {
    pub store: Arc<strip_store::Store>,
    _temp: Temp,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for Records {
    fn drop(&mut self) {
        strip_protocol::use_local(None);
    }
}

pub(crate) fn use_records() -> Records {
    let lock = lock();
    let temp = Temp::new();
    let store = Arc::new(strip_store::Store::open(&temp.join("state.db")).unwrap());
    let server = strip_store::Server::new(store.clone());
    strip_protocol::use_local(Some(Arc::new(strip_store::ServerLocal(server))));
    Records {
        store,
        _temp: temp,
        _lock: lock,
    }
}

/// A conversation's store in a folder of its own.
pub(crate) fn conversation(session: &str, agent: &str) -> (Store, Temp) {
    let t = Temp::new();
    (Store::new(t.path(), session, agent), t)
}

/// One call the OpenProject stand-in heard: its method, path and body.
#[derive(Clone, Debug)]
pub(crate) struct Call {
    pub method: String,
    pub path: String,
    pub body: Value,
    #[allow(dead_code)]
    pub raw: Vec<u8>,
}

/// The OpenProject stand-in's calls, and taking it out when the test ends.
pub(crate) struct Fake {
    pub calls: Arc<Mutex<Vec<Call>>>,
}

impl Fake {
    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
    pub fn last(&self) -> Call {
        self.calls().last().cloned().unwrap()
    }
    pub fn clear(&self) {
        self.calls.lock().unwrap().clear();
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        crate::set_open_project(None);
    }
}

/// Answers each call with reply(method, path), keeping the calls. A work machine's
/// STRIP_TICKETS=linear would send the strip to Linear instead, so it is cleared.
pub(crate) fn fake(reply: impl Fn(&str, &str) -> String + Send + Sync + 'static) -> Fake {
    // SAFETY: the tests that set the environment hold LOCK.
    unsafe { std::env::remove_var("STRIP_TICKETS") };
    // SAFETY: as above; a session at-claude opened for a journal sets it.
    unsafe { std::env::remove_var(crate::SESSION_PROJECT_ENV) };
    let calls = Arc::new(Mutex::new(Vec::new()));
    let kept = calls.clone();
    crate::set_open_project(Some(Arc::new(
        move |method: &str, path: &str, body: Option<&[u8]>| {
            let raw = body.unwrap_or_default().to_vec();
            kept.lock().unwrap().push(Call {
                method: method.into(),
                path: path.into(),
                body: serde_json::from_slice(&raw).unwrap_or(Value::Null),
                raw,
            });
            Ok(reply(method, path).into_bytes())
        },
    )));
    Fake { calls }
}

/// Go's fakeWorkPackages: replies by "METHOD path", {} for any other.
pub(crate) fn fake_work_packages(replies: &[(&str, &str)]) -> Fake {
    let replies: BTreeMap<String, String> = replies
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    fake(move |method, path| {
        replies
            .get(&format!("{method} {path}"))
            .cloned()
            .unwrap_or_else(|| "{}".into())
    })
}

/// The fields a test sets, as Go's map literal.
pub(crate) fn fields(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// A repo called agent-tools, in a folder called something else.
pub(crate) fn repo() -> Temp {
    let dir = Temp::new();
    for args in [
        vec!["init", "-q"],
        vec![
            "remote",
            "add",
            "origin",
            "https://example.test/owner/agent-tools.git",
        ],
    ] {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&dir.0)
            .args(&args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    dir
}

/// now at the Unix second s, in this PC's zone.
pub(crate) fn at(s: i64) -> gotime::Time {
    gotime::Time::unix(s, 0).local()
}

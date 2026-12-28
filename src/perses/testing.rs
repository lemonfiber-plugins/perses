//! What the tests share: a configuration directory of their own, Perses at it, and Perses'
//! answers to what it holds.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use lemonfiber_fixtures::http::Fake;
use lemonfiber_ports::http::{Http, Response};
use serde_json::{json, Value};

use super::Perses;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Where Perses answers in the tests.
pub const AT: &str = "http://perses:8080";

/// The administrator's password in the tests.
pub fn a_password() -> String {
    ('a'..='p').collect()
}

/// The token Perses answers a sign-in with in the tests.
pub fn a_token() -> String {
    ('q'..='z').collect()
}

/// What Perses lists once it loaded its modules.
pub fn loaded() -> Value {
    json!([
        { "metadata": { "name": "TimeSeriesChart" } },
        { "metadata": { "name": "Prometheus" } },
    ])
}

/// Perses' configuration directory, of its own and removed when dropped, with the
/// provisioning directories its starting files make.
pub struct Directory(pub PathBuf);

impl Directory {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "perses-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::create_dir_all(path.join("provisioning").join("dashboards"));
        Self(path)
    }

    /// The directory Perses is provisioned from.
    pub fn provisioning(&self) -> PathBuf {
        self.0.join("provisioning")
    }

    /// The directory of it the dashboards are written in.
    pub fn dashboards(&self) -> PathBuf {
        self.provisioning().join("dashboards")
    }

    /// Perses asked through `http`, at this directory.
    pub fn perses(&self, http: Arc<dyn Http>) -> Perses {
        Perses::new(http, AT.to_owned(), &self.0, Arc::new(a_password()))
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every resource each `.json` file at `directory` holds, one or a list of them.
fn resources(directory: &Path) -> Vec<Value> {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "json"))
        .filter_map(|entry| std::fs::read(entry.path()).ok())
        .filter_map(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .flat_map(|read| match read {
            Value::Array(several) => several,
            one => vec![one],
        })
        .collect()
}

/// Perses answering from the files in `directory` as they stand at each ask, and keeping
/// each resource it ever read from them, as it does until it starts again.
pub fn living(directory: &Directory) -> Arc<Fake> {
    let read_from = [directory.provisioning(), directory.dashboards()];
    let kept: Mutex<BTreeMap<String, Value>> = Mutex::default();
    Fake::handing(move |asked| {
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        for one in read_from.iter().flat_map(|from| resources(from)) {
            kept.insert(
                format!(
                    "{}/{}",
                    one.get("kind").unwrap_or(&Value::Null),
                    one.pointer("/metadata/name").unwrap_or(&Value::Null)
                ),
                one,
            );
        }
        let of = |kind: &str| -> Value {
            kept.values()
                .filter(|one| one.get("kind").and_then(Value::as_str) == Some(kind))
                .cloned()
                .collect()
        };
        let body = match asked.url.rsplit('/').next() {
            Some("login") => json!({ "access_token": a_token() }),
            Some("globalsecrets") => of("GlobalSecret"),
            Some("globaldatasources") => of("GlobalDatasource"),
            _ => of("Dashboard"),
        };
        Box::pin(async move {
            Ok(Response {
                status: 200,
                headers: Vec::new(),
                body: body.to_string(),
            })
        })
    })
}

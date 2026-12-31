//! Perses as the metrics renderer. What lemonfiber hands it is written into the directory
//! Perses provisions itself from, a file a dashboard and one for the datasource, which
//! Perses takes up as each is written. Perses keeps what it took up in memory alone, so one
//! it is no longer provisioned with is gone once it starts again. What it holds is read back
//! through its API.

pub mod reading;
pub mod shaping;

#[cfg(test)]
pub(crate) mod testing;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use lemonfiber_adapter_kit::credential::{spelled_as_a_key, Holding};
use lemonfiber_adapter_kit::guarding::{sentence, Part};
use lemonfiber_adapter_kit::presented;
use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_pinned::Https;
use lemonfiber_ports::http::{Http, Method, Request, Response, JSON};
use lemonfiber_ports::service::{Dashboard, Datasource, Failure, Handed, Provisioning, Rendering};
use serde_json::{json, Value};

/// What a failure names Perses as.
pub const SERVICE: &str = "perses";

/// The one account Perses has, which the adapter signs in as.
const ADMINISTRATOR: &str = "admin";

/// The directory beneath Perses' configuration directory it is provisioned from.
const PROVISIONING: &str = "provisioning";

/// The directory of the provisioning the dashboards are written in.
const DASHBOARDS: &str = "dashboards";

/// The file the datasource is written in.
const DATASOURCE: &str = "datasource.json";

/// What a dashboard's file is named after its dashboard.
const DRAWN: &str = ".json";

/// The mode every file is written with: its owner's alone.
const WRITTEN: u32 = 0o600;

/// Where Perses answers whether it and its database are up.
const HEALTH: &str = "/api/v1/health";

/// Where Perses lists the modules it loaded.
const MODULES: &str = "/api/v1/plugins";

/// Where Perses signs an account in.
const SIGN_IN: &str = "/api/auth/providers/native/login";

/// Where Perses lists every dashboard it holds.
const HELD: &str = "/api/v1/dashboards";

/// Where Perses answers each half of the datasource, by the kind of each.
const SOURCES: [&str; 2] = ["/api/v1/globalsecrets", "/api/v1/globaldatasources"];

/// How long Perses is waited for.
const PATIENCE: Duration = Duration::from_secs(10);

/// How long Perses is given to hold what it was provisioned with.
const HELD_WITHIN: Duration = Duration::from_secs(10);

/// How long between the asks whether it does.
const ASKED_EVERY: Duration = Duration::from_millis(500);

/// Perses, as the adapter reaches it.
pub struct Perses {
    http: Arc<dyn Http>,
    at: String,
    shared: Shared,
    password: Arc<dyn Holding>,
}

/// The files of the provisioning that are the adapter's, as they stand.
struct Standing {
    /// Each dashboard's file, by its name.
    dashboards: BTreeMap<String, Vec<u8>>,
    /// The datasource's file, where there is one.
    datasource: Option<Vec<u8>>,
}

impl Perses {
    /// Perses at `at`, asked through `http` as its administrator with `password`, its
    /// configuration directory shared at `shared`.
    #[must_use]
    pub fn new(http: Arc<dyn Http>, at: String, shared: &Path, password: Arc<dyn Holding>) -> Self {
        Self {
            http,
            at,
            shared: Shared::at(shared),
            password,
        }
    }

    /// Whether Perses answers that it and its database are up, and loaded the modules a
    /// dashboard is drawn with: one that could not unpack them answers as healthy, and takes
    /// no dashboard up until it starts again.
    pub async fn answers(&self) -> bool {
        let up = self
            .read(HEALTH, None)
            .await
            .is_ok_and(|said| said.get("database") == Some(&Value::Bool(true)));
        up && self
            .read(MODULES, None)
            .await
            .is_ok_and(|listed| reading::draws(&listed))
    }

    /// Ask Perses `method` at `path` with `headers` and `body`; unavailable where nothing
    /// answered.
    async fn sent(
        &self,
        method: Method,
        path: &str,
        headers: Vec<(String, String)>,
        body: Option<String>,
    ) -> Result<Response, Failure> {
        self.http
            .send(&Request {
                method,
                url: format!("{}{path}", self.at),
                headers,
                body,
                pinned: None,
                deadline: Some(PATIENCE),
            })
            .await
            .map_err(|_| Failure::Unavailable {
                service: SERVICE.to_owned(),
            })
    }

    /// What Perses answers at `path`, asked under `token` where there is one.
    async fn read(&self, path: &'static str, token: Option<&str>) -> Result<Value, Failure> {
        let headers = token
            .map(|token| ("Authorization".to_owned(), format!("Bearer {token}")))
            .into_iter()
            .collect();
        said(
            path,
            &self.sent(Method::Get, path, headers, None).await?,
            &[401, 403],
        )
    }

    /// The token Perses answers its administrator signing in with. Perses refuses a wrong
    /// password as a bad request.
    async fn signed_in(&self) -> Result<String, Failure> {
        let password = self
            .password
            .key()
            .map_err(|_| refused("the password lemonfiber wrote for it could not be read"))?;
        let account = json!({ "login": ADMINISTRATOR, "password": password });
        let answer = self
            .sent(
                Method::Post,
                SIGN_IN,
                vec![("Content-Type".to_owned(), JSON.to_owned())],
                Some(account.to_string()),
            )
            .await?;
        let token = said(SIGN_IN, &answer, &[400, 401, 403])?
            .get("access_token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| refused("it signed its administrator in with no token"))?;
        presented(&token);
        Ok(token)
    }

    /// Every dashboard Perses holds.
    async fn held(&self, token: &str) -> Result<Vec<Dashboard>, Failure> {
        self.read(HELD, Some(token))
            .await
            .map(|listed| reading::dashboards(&listed))
    }

    /// Whether Perses holds both halves of the datasource marked `mark`.
    async fn sourced(&self, token: &str, mark: &str) -> Result<bool, Failure> {
        for kind in SOURCES {
            if !reading::marked(&self.read(kind, Some(token)).await?, mark) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether Perses holds each of `wanted` and the datasource marked `mark`.
    async fn holds(
        &self,
        token: &str,
        wanted: &[Dashboard],
        held: &[Dashboard],
        mark: &str,
    ) -> Result<bool, Failure> {
        Ok(wanted.iter().all(|one| held.contains(one)) && self.sourced(token, mark).await?)
    }

    /// The directory Perses is provisioned from.
    fn provisioning(&self) -> Result<Shared, Unshared> {
        Ok(self.shared.beneath(SharedName::new(PROVISIONING)?))
    }

    /// The directory of it the dashboards are written in.
    fn dashboards_in(&self) -> Result<Shared, Unshared> {
        Ok(self.provisioning()?.beneath(SharedName::new(DASHBOARDS)?))
    }

    /// The files that are the adapter's, as they stand.
    async fn standing(&self) -> Result<Standing, Unshared> {
        let directory = self.dashboards_in()?;
        let mut dashboards = BTreeMap::new();
        for name in directory.names().await? {
            if !name.as_str().ends_with(DRAWN) {
                continue;
            }
            if let Some(bytes) = directory.read(&name).await? {
                dashboards.insert(name.as_str().to_owned(), bytes);
            }
        }
        let datasource = self
            .provisioning()?
            .read(&SharedName::new(DATASOURCE)?)
            .await?;
        Ok(Standing {
            dashboards,
            datasource,
        })
    }

    /// Write each of `dashboards` and the `datasource`, and take away each dashboard's file of
    /// `standing` that is not among them.
    async fn written(
        &self,
        dashboards: BTreeMap<String, Vec<u8>>,
        datasource: Vec<u8>,
        standing: &Standing,
    ) -> Result<(), Unshared> {
        let directory = self.dashboards_in()?;
        for name in standing.dashboards.keys() {
            if !dashboards.contains_key(name) {
                directory.remove(&SharedName::new(name)?).await?;
            }
        }
        for (name, bytes) in dashboards {
            directory
                .write(&SharedName::new(&name)?, bytes, WRITTEN)
                .await?;
        }
        self.provisioning()?
            .write(&SharedName::new(DATASOURCE)?, datasource, WRITTEN)
            .await
    }

    /// Nothing once Perses holds each of `wanted` and the datasource marked `mark`, asked
    /// again until [`HELD_WITHIN`] has passed.
    async fn took_up(&self, token: &str, wanted: &[Dashboard], mark: &str) -> Result<(), Failure> {
        let started = tokio::time::Instant::now();
        loop {
            let held = self.held(token).await?;
            if self.holds(token, wanted, &held, mark).await? {
                return Ok(());
            }
            if started.elapsed() >= HELD_WITHIN {
                return Err(refused_saying(&[
                    Part::Own("it did not take up what it was provisioned with within "),
                    Part::Number(HELD_WITHIN.as_secs()),
                    Part::Own(" seconds"),
                ]));
            }
            tokio::time::sleep(ASKED_EVERY).await;
        }
    }
}

#[async_trait]
impl Rendering for Perses {
    async fn dashboards(&self) -> Result<Vec<Dashboard>, Failure> {
        let token = self.signed_in().await?;
        self.held(&token).await
    }

    async fn provision(&self, provisioning: &Provisioning) -> Result<Handed, Failure> {
        let (source, wanted) = (&provisioning.datasource, &provisioning.dashboards);
        let address = taken(source)?;
        let dashboards = drawn(wanted)?;
        let mark = shaping::mark(source);
        let standing = self
            .standing()
            .await
            .map_err(|why| unshared("what it was provisioned with before", &why))?;
        let presented = standing
            .datasource
            .as_deref()
            .and_then(shaping::certificate_in)
            .filter(|der| lemonfiber_pinned::sha256(der) == source.pin);
        let token = self.signed_in().await?;
        let held = self.held(&token).await?;
        let beyond = held
            .iter()
            .any(|one| wanted.iter().all(|another| another.name != one.name));
        let kept = standing.dashboards == dashboards
            && presented.as_deref().is_some_and(|certificate| {
                shaping::datasource(source, certificate) == standing.datasource
            })
            && self.holds(&token, wanted, &held, &mark).await?;
        let handed = match (beyond, kept) {
            (true, _) => Handed::OnRestart,
            (false, true) => Handed::Unchanged,
            (false, false) => Handed::Changed,
        };
        if provisioning.dry_run || kept {
            return Ok(handed);
        }
        let certificate = match presented {
            Some(certificate) => certificate,
            None => lemonfiber_pinned::presented(&address, &source.pin, PATIENCE)
                .await
                .ok_or_else(|| {
                    refused("the datasource's address does not present the certificate it was told to pin")
                })?,
        };
        let datasource = shaping::datasource(source, &certificate).ok_or_else(|| {
            refused("the certificate it was told to pin names nothing it is presented as")
        })?;
        self.written(dashboards, datasource, &standing)
            .await
            .map_err(|why| unshared("one of its files", &why))?;
        self.took_up(&token, wanted, &mark).await?;
        Ok(handed)
    }
}

/// What Perses answered at `path`, unauthorised where its status is one of `barred`.
fn said(path: &'static str, answer: &Response, barred: &[u16]) -> Result<Value, Failure> {
    if barred.contains(&answer.status) {
        return Err(Failure::Unauthorised {
            service: SERVICE.to_owned(),
        });
    }
    if !answer.is_success() {
        return Err(refused_saying(&[
            Part::Own("it answered "),
            Part::Number(answer.status.into()),
            Part::Own(" at "),
            Part::Own(path),
        ]));
    }
    serde_json::from_str(&answer.body)
        .map_err(|_| refused_saying(&[Part::Own("it answered unreadably at "), Part::Own(path)]))
}

/// The address `source` names, where it is one Perses can be pointed at with a key and a
/// certificate to pin.
fn taken(source: &Datasource) -> Result<Https, Failure> {
    let address = Https::parse(&source.address)
        .ok_or_else(|| disallowed(&[Part::Own("the datasource's address is no https address")]))?;
    if !lemonfiber_pinned::is_pin(&source.pin) {
        return Err(disallowed(&[Part::Own(
            "the digest to pin is no SHA-256 in lower-case hexadecimal",
        )]));
    }
    if !spelled_as_a_key(&source.key) {
        return Err(disallowed(&[Part::Own(
            "the datasource's key is not spelled as a key is",
        )]));
    }
    Ok(address)
}

/// Each of `dashboards` as the file it is written in, by the file's name.
fn drawn(dashboards: &[Dashboard]) -> Result<BTreeMap<String, Vec<u8>>, Failure> {
    let mut files = BTreeMap::new();
    for dashboard in dashboards {
        if !shaping::identifies(&dashboard.name) {
            return Err(disallowed(&[
                Part::Own("Perses holds no dashboard named "),
                Part::Asked(&dashboard.name),
            ]));
        }
        files.insert(
            format!("{}{DRAWN}", dashboard.name),
            shaping::drawn(dashboard),
        );
    }
    if files.len() == dashboards.len() {
        Ok(files)
    } else {
        Err(disallowed(&[Part::Own("two dashboards share a name")]))
    }
}

/// `file` of its provisioning, which could not be written or read.
fn unshared(file: &'static str, why: &Unshared) -> Failure {
    refused_saying(&[
        Part::Own("its provisioning could not be reached: "),
        Part::Unshared(file, why),
    ])
}

/// What Perses cannot be provisioned with, for the sentence `parts` make together.
fn disallowed(parts: &[Part<'_>]) -> Failure {
    Failure::Disallowed {
        service: SERVICE.to_owned(),
        detail: sentence(parts),
    }
}

/// A refusal for `why`, a sentence written into the adapter.
fn refused(why: &'static str) -> Failure {
    refused_saying(&[Part::Own(why)])
}

/// A refusal for the sentence `parts` make together.
fn refused_saying(parts: &[Part<'_>]) -> Failure {
    Failure::Refused {
        service: SERVICE.to_owned(),
        detail: sentence(parts),
    }
}

#[cfg(test)]
mod tests;

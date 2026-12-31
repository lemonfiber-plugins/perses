use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::Arc;

use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_pinned::certificate::{der, pem};
use lemonfiber_pinned::fake::{tls, Served};
use lemonfiber_ports::service::{
    Dashboard, Datasource, Failure, Handed, Panel, Provisioning, Rendering as _,
};
use serde_json::{json, Value};

use super::testing::{a_password, a_token, living, loaded, Directory, AT};
use super::Perses;

/// A certificate made out to nothing.
const NOBODY: &str = include_str!("nobody.pem");

/// The core's query endpoint, presenting a certificate made for one test.
fn the_core() -> Served {
    let Some(served) = tls(axum::Router::new()) else {
        unreachable!("the fake serves");
    };
    served
}

fn a_dashboard(name: &str) -> Dashboard {
    Dashboard {
        name: name.to_owned(),
        title: name.to_owned(),
        panels: vec![Panel {
            title: "up".to_owned(),
            query: "up".to_owned(),
        }],
    }
}

fn handed(core: &Served, names: &[&str], key: &str) -> Provisioning {
    Provisioning {
        dashboards: names.iter().map(|name| a_dashboard(name)).collect(),
        datasource: Datasource {
            address: format!("{}api/metrics/query", core.base.as_url()),
            key: key.to_owned(),
            pin: core.pin.clone(),
        },
        dry_run: false,
    }
}

fn rehearsed(provisioning: &Provisioning) -> Provisioning {
    Provisioning {
        dry_run: true,
        ..provisioning.clone()
    }
}

/// The files at `directory`, in order.
fn files(directory: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    files
}

/// The key Perses is provisioned with.
fn key(directory: &Directory) -> Option<String> {
    let bytes = std::fs::read(directory.provisioning().join("datasource.json")).ok()?;
    serde_json::from_slice::<Value>(&bytes)
        .ok()?
        .pointer("/0/spec/authorization/credentials")?
        .as_str()
        .map(str::to_owned)
}

fn detail(failure: Result<impl std::fmt::Debug, Failure>) -> String {
    match failure {
        Err(Failure::Refused { detail, .. } | Failure::Disallowed { detail, .. }) => detail,
        other => format!("{other:?}"),
    }
}

/// What Perses answers a sign-in with.
fn signed_in() -> Answer {
    Answer::reply(200, json!({ "access_token": a_token() }).to_string())
}

#[tokio::test]
async fn perses_answers_while_its_database_is_up_and_its_modules_are_loaded() {
    let directory = Directory::new("health");
    let healthy = r#"{"database":true}"#;
    for (health, modules, up) in [
        (Answer::reply(200, healthy), loaded().to_string(), true),
        (Answer::reply(200, healthy), "[]".to_owned(), false),
        (Answer::reply(503, healthy), loaded().to_string(), false),
        (
            Answer::reply(200, r#"{"database":false}"#),
            loaded().to_string(),
            false,
        ),
        (Answer::reply(200, "<html>"), loaded().to_string(), false),
        (Answer::unreached("refused"), loaded().to_string(), false),
    ] {
        let fake = Fake::by_path(vec![
            ("/api/v1/health", health),
            ("/api/v1/plugins", Answer::reply(200, modules)),
        ]);
        assert_eq!(directory.perses(fake).answers().await, up);
    }
}

#[tokio::test]
async fn it_is_provisioned_owner_only_and_holds_what_it_was_handed() {
    let directory = Directory::new("provisioned");
    let core = the_core();
    let fake = living(&directory);
    let perses = directory.perses(Arc::clone(&fake) as _);
    let provisioning = handed(&core, &["stack", "unpackerr"], "minted");

    assert_eq!(
        perses.provision(&rehearsed(&provisioning)).await.ok(),
        Some(Handed::Changed)
    );
    assert!(files(&directory.dashboards()).is_empty());
    assert!(files(&directory.provisioning()).is_empty());

    assert_eq!(
        perses.provision(&provisioning).await.ok(),
        Some(Handed::Changed)
    );

    assert_eq!(
        files(&directory.dashboards()),
        ["stack.json", "unpackerr.json"]
    );
    assert_eq!(files(&directory.provisioning()), ["datasource.json"]);
    for file in [
        directory.dashboards().join("stack.json"),
        directory.provisioning().join("datasource.json"),
    ] {
        assert_eq!(
            std::fs::metadata(file)
                .map(|held| held.permissions().mode() & 0o777)
                .ok(),
            Some(0o600)
        );
    }
    assert_eq!(key(&directory).as_deref(), Some("minted"));
    assert_eq!(
        perses.dashboards().await.ok(),
        Some(provisioning.dashboards)
    );

    let (signing_in, asked): (Vec<_>, Vec<_>) = fake
        .requests()
        .into_iter()
        .partition(|one| one.url == format!("{AT}/api/auth/providers/native/login"));
    assert!(!signing_in.is_empty());
    assert!(signing_in.iter().all(|one| one
        .body
        .as_deref()
        .and_then(|body| serde_json::from_str::<Value>(body).ok())
        == Some(json!({ "login": "admin", "password": a_password() }))));
    assert!(!asked.is_empty());
    assert!(asked.iter().all(|one| one.headers
        == [("Authorization".to_owned(), format!("Bearer {}", a_token()))]
        && one.body.is_none()));
}

#[tokio::test]
async fn what_it_already_holds_is_unchanged_and_anything_else_is_changed() {
    let directory = Directory::new("again");
    let core = the_core();
    let perses = directory.perses(living(&directory));
    let provisioning = handed(&core, &["stack"], "minted");
    assert!(std::fs::write(
        directory.dashboards().join("project.yaml"),
        "kind: Project\n"
    )
    .is_ok());
    assert!(perses.provision(&provisioning).await.is_ok());

    for again in [rehearsed(&provisioning), provisioning] {
        assert_eq!(perses.provision(&again).await.ok(), Some(Handed::Unchanged));
    }
    for other in [
        handed(&core, &["stack"], "another"),
        handed(&core, &["stack", "unpackerr"], "minted"),
        handed(&the_core(), &["stack"], "minted"),
    ] {
        assert_eq!(
            perses.provision(&rehearsed(&other)).await.ok(),
            Some(Handed::Changed)
        );
    }
    assert_eq!(
        perses
            .provision(&handed(&core, &["stack"], "another"))
            .await
            .ok(),
        Some(Handed::Changed)
    );
    assert_eq!(key(&directory).as_deref(), Some("another"));
    assert_eq!(
        files(&directory.dashboards()),
        ["project.yaml", "stack.json"]
    );
}

#[tokio::test]
async fn a_dashboard_no_longer_generated_is_taken_away_and_gone_once_perses_starts_again() {
    let directory = Directory::new("gone");
    let core = the_core();
    let perses = directory.perses(living(&directory));
    let fewer = handed(&core, &["stack"], "minted");
    assert!(perses
        .provision(&handed(&core, &["stack", "unpackerr"], "minted"))
        .await
        .is_ok());

    for again in [rehearsed(&fewer), fewer.clone(), fewer.clone()] {
        assert_eq!(perses.provision(&again).await.ok(), Some(Handed::OnRestart));
    }
    assert_eq!(files(&directory.dashboards()), ["stack.json"]);

    let started_again = directory.perses(living(&directory));
    assert_eq!(
        started_again.provision(&fewer).await.ok(),
        Some(Handed::Unchanged)
    );
    assert_eq!(
        started_again.dashboards().await.ok(),
        Some(fewer.dashboards)
    );
}

#[tokio::test]
async fn an_address_presenting_another_certificate_is_refused_and_nothing_written() {
    let directory = Directory::new("unpinned");
    let perses = directory.perses(living(&directory));
    let mut provisioning = handed(&the_core(), &["stack"], "minted");
    provisioning.datasource.pin = "0".repeat(64);

    let said = detail(perses.provision(&provisioning).await);

    assert_eq!(
        said,
        "the datasource's address does not present the certificate it was told to pin"
    );
    assert!(files(&directory.dashboards()).is_empty());
    assert!(files(&directory.provisioning()).is_empty());
}

#[tokio::test]
async fn a_certificate_made_out_to_nothing_is_refused_and_nothing_written() {
    let directory = Directory::new("nameless");
    let nameless = der(NOBODY).unwrap_or_default();
    let mut provisioning = handed(&the_core(), &["stack"], "minted");
    provisioning.datasource.pin = lemonfiber_pinned::sha256(&nameless);
    let file = json!([{ "spec": { "tlsConfig": { "ca": pem(&nameless) } } }]);
    assert!(std::fs::write(
        directory.provisioning().join("datasource.json"),
        file.to_string()
    )
    .is_ok());

    assert_eq!(
        detail(
            directory
                .perses(living(&directory))
                .provision(&provisioning)
                .await
        ),
        "the certificate it was told to pin names nothing it is presented as"
    );
    assert!(files(&directory.dashboards()).is_empty());
}

#[tokio::test]
async fn what_perses_cannot_be_provisioned_with_is_disallowed() {
    let directory = Directory::new("disallowed");
    let core = the_core();
    let perses = directory.perses(Fake::silent());
    let sound = handed(&core, &["stack"], "minted");
    let with = |change: fn(&mut Provisioning)| {
        let mut changed = sound.clone();
        change(&mut changed);
        changed
    };
    for (provisioning, said) in [
        (
            with(|one| "http://core/api".clone_into(&mut one.datasource.address)),
            "the datasource's address is no https address",
        ),
        (
            with(|one| "short".clone_into(&mut one.datasource.pin)),
            "the digest to pin is no SHA-256 in lower-case hexadecimal",
        ),
        (
            with(|one| "a key\n".clone_into(&mut one.datasource.key)),
            "the datasource's key is not spelled as a key is",
        ),
        (
            with(|one| one.dashboards = vec![a_dashboard("../out")]),
            "Perses holds no dashboard named \"../out\"",
        ),
        (
            with(|one| one.dashboards = vec![a_dashboard("stack"), a_dashboard("stack")]),
            "two dashboards share a name",
        ),
    ] {
        let answer = perses.provision(&provisioning).await;
        assert!(matches!(answer, Err(Failure::Disallowed { .. })));
        assert_eq!(detail(answer), said);
    }
}

#[tokio::test]
async fn perses_not_answering_refusing_the_account_or_answering_unreadably_says_which() {
    let directory = Directory::new("refusing");
    let asked = |fake| {
        let perses = directory.perses(fake);
        async move { perses.dashboards().await }
    };
    let at_the_list = |answer| {
        Fake::by_path(vec![
            ("/native/login", signed_in()),
            ("/api/v1/dashboards", answer),
        ])
    };
    assert!(matches!(
        asked(Fake::silent()).await,
        Err(Failure::Unavailable { .. })
    ));
    for fake in [
        Fake::always(Answer::reply(400, "")),
        Fake::always(Answer::reply(401, "")),
        at_the_list(Answer::reply(401, "")),
        at_the_list(Answer::reply(403, "")),
    ] {
        assert!(matches!(
            asked(fake).await,
            Err(Failure::Unauthorised { .. })
        ));
    }
    for (fake, said) in [
        (
            Fake::always(Answer::reply(200, "{}")),
            "it signed its administrator in with no token",
        ),
        (
            at_the_list(Answer::reply(500, "")),
            "it answered 500 at /api/v1/dashboards",
        ),
        (
            at_the_list(Answer::reply(200, "<html>")),
            "it answered unreadably at /api/v1/dashboards",
        ),
    ] {
        assert_eq!(detail(asked(fake).await), said);
    }

    let unkeyed = Perses::new(
        Fake::silent(),
        AT.to_owned(),
        &directory.0,
        Arc::new(lemonfiber_adapter_kit::credential::Upstream::in_directory(
            &directory.0,
            "password",
        )),
    );
    assert_eq!(
        detail(unkeyed.dashboards().await),
        "the password lemonfiber wrote for it could not be read"
    );
}

#[tokio::test]
async fn what_perses_never_takes_up_is_said() {
    let directory = Directory::new("untaken");
    let core = the_core();
    let provisioning = handed(&core, &["stack"], "minted");
    assert!(directory
        .perses(living(&directory))
        .provision(&provisioning)
        .await
        .is_ok());
    let drawn = std::fs::read_to_string(directory.dashboards().join("stack.json"));
    let unsourced = drawn.map(|one| format!("[{one}]")).unwrap_or_default();

    tokio::time::pause();
    for listed in ["[]", unsourced.as_str()] {
        let fake = Fake::by_path(vec![
            ("/native/login", signed_in()),
            ("/api/v1/dashboards", Answer::reply(200, listed)),
            ("/api/v1/", Answer::reply(200, "[]")),
        ]);
        assert_eq!(
            detail(directory.perses(fake).provision(&provisioning).await),
            "it did not take up what it was provisioned with within 10 seconds"
        );
    }
}

#[tokio::test]
async fn a_provisioning_directory_that_is_not_there_or_is_a_link_is_refused_by_name() {
    let directory = Directory::new("unreached");
    let provisioning = handed(&the_core(), &["stack"], "minted");
    let perses = directory.perses(living(&directory));
    assert!(std::fs::remove_dir(directory.dashboards()).is_ok());
    assert_eq!(
        detail(perses.provision(&provisioning).await),
        "its provisioning could not be reached: one of its files could not be reached: its directory is not there"
    );
    assert!(std::os::unix::fs::symlink("/tmp", directory.dashboards()).is_ok());
    assert_eq!(
        detail(perses.provision(&provisioning).await),
        "its provisioning could not be reached: what it was provisioned with before is a link or not a plain file"
    );
}

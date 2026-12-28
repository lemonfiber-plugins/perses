use lemonfiber_pinned::certificate::pem;
use lemonfiber_pinned::fake::tls;
use lemonfiber_ports::service::{Dashboard, Datasource, Panel};
use serde_json::{json, Value};

use super::{certificate_in, datasource, drawn, identifies, mark};

fn read(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or_default()
}

#[test]
fn a_dashboard_is_drawn_a_panel_a_query_two_abreast_from_lemonfiber_s_datasource() {
    let panel = |title: &str, query: &str| Panel {
        title: title.to_owned(),
        query: query.to_owned(),
    };
    let file = read(&drawn(&Dashboard {
        name: "unpackerr".to_owned(),
        title: "Unpackerr".to_owned(),
        panels: vec![
            panel("up", "up"),
            panel("a_total", "rate(a_total[5m])"),
            panel("b", "b"),
        ],
    }));

    assert_eq!(
        file.get("metadata"),
        Some(&json!({ "project": "lemonfiber", "name": "unpackerr" }))
    );
    assert_eq!(
        file.pointer("/spec/display/name"),
        Some(&json!("Unpackerr"))
    );
    let placed: Vec<Value> = file
        .pointer("/spec/layouts/0/spec/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|item| {
            let reference = item
                .pointer("/content/$ref")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let panel = file.pointer(reference.trim_start_matches('#'));
            let query = panel.and_then(|one| one.pointer("/spec/queries/0/spec/plugin/spec"));
            json!([
                item.get("x"),
                item.get("y"),
                panel.and_then(|one| one.pointer("/spec/display/name")),
                query.and_then(|one| one.get("query")),
                query.and_then(|one| one.pointer("/datasource/name")),
            ])
        })
        .collect();
    assert_eq!(
        placed,
        [
            json!([0, 0, "up", "up", "lemonfiber"]),
            json!([12, 0, "a_total", "rate(a_total[5m])", "lemonfiber"]),
            json!([0, 8, "b", "b", "lemonfiber"]),
        ]
    );
}

#[test]
fn only_a_name_perses_keeps_as_it_is_identifies_a_dashboard() {
    let longest = "a".repeat(75);
    for kept in ["stack", "cross-seed", "a_b.2", longest.as_str()] {
        assert!(identifies(kept), "{kept}");
    }
    let longer = "a".repeat(76);
    for other in ["", "a b", "Stack", "a/b", "a..b", longer.as_str()] {
        assert!(!identifies(other), "{other}");
    }
}

#[tokio::test]
async fn the_datasource_trusts_the_one_certificate_with_its_key_kept_in_the_secret() {
    let presented = tls(axum::Router::new())
        .map(|served| served.certificate.to_vec())
        .unwrap_or_default();
    let source = Datasource {
        address: "https://host.docker.internal:8443/api/metrics/query".to_owned(),
        key: "minted".to_owned(),
        pin: lemonfiber_pinned::sha256(&presented),
    };

    let written = datasource(&source, &presented).unwrap_or_default();

    let file = read(&written);
    let marked = json!({ "name": "lemonfiber", "tags": [mark(&source)] });
    for (at, value) in [
        ("/0/kind", json!("GlobalSecret")),
        ("/0/metadata", marked.clone()),
        (
            "/0/spec",
            json!({
                "authorization": { "type": "Bearer", "credentials": "minted" },
                "tlsConfig": { "ca": pem(&presented), "serverName": "127.0.0.1" },
            }),
        ),
        ("/1/kind", json!("GlobalDatasource")),
        ("/1/metadata", marked),
        ("/1/spec/default", json!(true)),
        (
            "/1/spec/plugin/spec/proxy/spec",
            json!({ "url": source.address, "secret": "lemonfiber" }),
        ),
    ] {
        assert_eq!(file.pointer(at), Some(&value), "{at}");
    }
    assert_eq!(certificate_in(&written), Some(presented));
    assert_eq!(datasource(&source, b"no certificate"), None);
}

#[test]
fn a_datasource_with_another_address_key_or_certificate_is_marked_otherwise() {
    let source = |address: &str, key: &str, pin: &str| Datasource {
        address: address.to_owned(),
        key: key.to_owned(),
        pin: pin.to_owned(),
    };
    let one = mark(&source("https://core", "minted", "00"));

    assert_eq!(one.len(), 32);
    assert_eq!(mark(&source("https://core", "minted", "00")), one);
    for other in [
        source("https://other", "minted", "00"),
        source("https://core", "another", "00"),
        source("https://core", "minted", "11"),
    ] {
        assert_ne!(mark(&other), one);
    }
}

#[test]
fn a_file_holding_no_certificate_answers_none() {
    for held in ["kind: GlobalSecret", "[]", r#"[{"spec":{}}]"#] {
        assert_eq!(certificate_in(held.as_bytes()), None);
    }
}

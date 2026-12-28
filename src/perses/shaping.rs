//! What Perses is provisioned with: a dashboard as the file Perses draws it from, and the
//! datasource every panel reads, with the secret it is read with, as the file Perses reads
//! both from.

use lemonfiber_pinned::certificate;
use lemonfiber_ports::service::{Dashboard, Datasource};
use serde_json::{json, Map, Value};

/// The project the dashboards are kept in, which a starting file makes.
pub const PROJECT: &str = "lemonfiber";

/// What the datasource and its secret are each named.
const SOURCE: &str = "lemonfiber";

/// The module Perses speaks Prometheus' HTTP API with.
pub const SPEAKS: &str = "Prometheus";

/// The module Perses draws a series over time with.
pub const DRAWS: &str = "TimeSeriesChart";

/// The datasource's kind.
const KIND: &str = "PrometheusDatasource";

/// How often the core scrapes, below which a panel asks for no finer step.
const SCRAPED_EVERY: &str = "30s";

/// How far back a dashboard is opened.
const SHOWN: &str = "24h";

/// How many columns Perses' grid has.
const COLUMNS: usize = 24;

/// How many of them a panel takes.
const WIDTH: usize = 12;

/// How many rows a panel takes.
const HEIGHT: usize = 8;

/// The longest name Perses takes.
const LONGEST: usize = 75;

/// How many digits of a digest a datasource is marked with.
const MARKED: usize = 32;

/// What the list beside a panel says of each line: its last value.
const LAST: &str = "last-number";

/// What a query names the labels its lines are told apart by after.
const APART: &str = " by (";

/// What a panel is pointed at by, before its key.
pub const PANEL: &str = "#/spec/panels/";

/// Where the datasource's file holds the certificate it trusts.
const CERTIFICATE: &str = "/0/spec/tlsConfig/ca";

/// Whether Perses keeps a dashboard under `name` as it is: Perses takes letters, digits, `_`,
/// `.` and `-`, no two dots together, and writes every letter in lower case.
#[must_use]
pub fn identifies(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST
        && !name.contains("..")
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_.-".contains(&byte)
        })
}

/// What tells the datasource `source` apart from one with another address, key or
/// certificate, which Perses shows where it shows neither the key nor the certificate.
#[must_use]
pub fn mark(source: &Datasource) -> String {
    let whole = format!("{}\n{}\n{}", source.address, source.key, source.pin);
    lemonfiber_pinned::sha256(whole.as_bytes())
        .chars()
        .take(MARKED)
        .collect()
}

/// How Perses is to name each line of `query`: by the values of the labels the query tells them
/// apart by; nothing where it names none.
fn named(query: &str) -> Option<String> {
    let (_, after) = query.split_once(APART)?;
    let (labels, _) = after.split_once(')')?;
    let values: Vec<String> = labels
        .split(',')
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map(|label| format!("{{{{{label}}}}}"))
        .collect();
    (!values.is_empty()).then(|| values.join(", "))
}

/// `dashboard` as Perses draws it: a panel a query, two abreast, each reading the datasource
/// lemonfiber provisions, its lines listed beside it with their last value.
#[must_use]
pub fn drawn(dashboard: &Dashboard) -> Vec<u8> {
    let abreast = COLUMNS / WIDTH;
    let mut panels = Map::new();
    let mut placed = Vec::new();
    for (at, panel) in dashboard.panels.iter().enumerate() {
        let mut query = json!({
            "datasource": { "kind": KIND, "name": SOURCE },
            "query": panel.query,
        });
        if let (Some(query), Some(name)) = (query.as_object_mut(), named(&panel.query)) {
            query.insert("seriesNameFormat".to_owned(), json!(name));
        }
        placed.push(json!({
            "x": at % abreast * WIDTH,
            "y": at / abreast * HEIGHT,
            "width": WIDTH,
            "height": HEIGHT,
            "content": { "$ref": format!("{PANEL}{at}") },
        }));
        panels.insert(
            at.to_string(),
            json!({
                "kind": "Panel",
                "spec": {
                    "display": { "name": panel.title },
                    "plugin": {
                        "kind": DRAWS,
                        "spec": {
                            "legend": { "position": "right", "mode": "table", "values": [LAST] },
                        },
                    },
                    "queries": [{
                        "kind": "TimeSeriesQuery",
                        "spec": {
                            "plugin": { "kind": "PrometheusTimeSeriesQuery", "spec": query },
                        },
                    }],
                },
            }),
        );
    }
    let dashboard = json!({
        "kind": "Dashboard",
        "metadata": { "project": PROJECT, "name": dashboard.name },
        "spec": {
            "display": { "name": dashboard.title },
            "duration": SHOWN,
            "refreshInterval": SCRAPED_EVERY,
            "panels": panels,
            "layouts": [{ "kind": "Grid", "spec": { "items": placed } }],
        },
    });
    serde_json::to_vec_pretty(&dashboard).unwrap_or_default()
}

/// `source` as the file Perses reads it from, trusting `presented` alone, a certificate as
/// DER, under the name it is made out to; nothing where it is made out to none.
#[must_use]
pub fn datasource(source: &Datasource, presented: &[u8]) -> Option<Vec<u8>> {
    let checked_as = certificate::made_out_to(presented)?;
    let metadata = json!({ "name": SOURCE, "tags": [mark(source)] });
    let file = json!([
        {
            "kind": "GlobalSecret",
            "metadata": metadata,
            "spec": {
                "authorization": { "type": "Bearer", "credentials": source.key },
                "tlsConfig": { "ca": certificate::pem(presented), "serverName": checked_as },
            },
        },
        {
            "kind": "GlobalDatasource",
            "metadata": metadata,
            "spec": {
                "default": true,
                "plugin": {
                    "kind": KIND,
                    "spec": {
                        "scrapeInterval": SCRAPED_EVERY,
                        "proxy": {
                            "kind": "HTTPProxy",
                            "spec": { "url": source.address, "secret": SOURCE },
                        },
                    },
                },
            },
        },
    ]);
    serde_json::to_vec_pretty(&file).ok()
}

/// The certificate the datasource's file `written` trusts, as DER; nothing where it holds
/// none.
#[must_use]
pub fn certificate_in(written: &[u8]) -> Option<Vec<u8>> {
    let file: Value = serde_json::from_slice(written).ok()?;
    certificate::der(file.pointer(CERTIFICATE)?.as_str()?)
}

#[cfg(test)]
mod tests;

use lemonfiber_ports::service::{Dashboard, Panel};
use serde_json::{json, Value};

use super::{dashboards, draws, marked};
use crate::perses::shaping::drawn;
use crate::perses::testing::loaded;

fn panel(title: &str, query: &str) -> Panel {
    Panel {
        title: title.to_owned(),
        query: query.to_owned(),
    }
}

#[test]
fn a_dashboard_written_is_read_back_as_it_was_handed() {
    let handed = Dashboard {
        name: "stack".to_owned(),
        title: "Stack \"all\"".to_owned(),
        panels: (0..12)
            .map(|at| panel(&format!("panel {at}"), &format!("up{{job=\"{at}\"}}")))
            .collect(),
    };
    let listed: Value = serde_json::from_slice(&drawn(&handed)).unwrap_or_default();

    assert_eq!(dashboards(&json!([listed])), [handed]);
}

#[test]
fn one_kept_in_another_project_is_named_by_its_title_and_every_query_laid_out_is_read() {
    let query = |text: &str| json!({ "spec": { "plugin": { "spec": { "query": text } } } });
    let placed = |key: &str| json!({ "content": { "$ref": format!("#/spec/panels/{key}") } });
    let listed = json!([{
        "metadata": { "project": "mine", "name": "stack" },
        "spec": {
            "display": { "name": "Stack" },
            "panels": {
                "note": { "spec": { "display": { "name": "a note" } } },
                "both": { "spec": {
                    "display": { "name": "both" },
                    "queries": [query("up"), query("down")],
                }},
                "unplaced": { "spec": { "queries": [query("hidden")] } },
            },
            "layouts": [
                { "spec": { "items": [placed("both"), placed("gone")] } },
                { "spec": { "items": [placed("note")] } },
            ],
        },
    }]);

    assert_eq!(
        dashboards(&listed),
        [Dashboard {
            name: "Stack (mine/stack)".to_owned(),
            title: "Stack".to_owned(),
            panels: vec![
                panel("both", "up"),
                panel("both", "down"),
                panel("a note", "")
            ],
        }]
    );
    assert!(dashboards(&json!({ "message": "no list" })).is_empty());
}

#[test]
fn dashboards_are_drawn_only_with_both_modules_loaded() {
    assert!(draws(&loaded()));
    assert!(!draws(&json!([{ "metadata": { "name": "Prometheus" } }])));
    assert!(!draws(&json!([])));
}

#[test]
fn a_resource_is_marked_only_by_a_tag_that_is_the_mark() {
    let listed = json!([{ "metadata": {} }, { "metadata": { "tags": ["one", "two"] } }]);
    assert!(marked(&listed, "two"));
    assert!(!marked(&listed, "three"));
}

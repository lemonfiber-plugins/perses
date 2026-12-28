//! What Perses holds, read from what its API answers.

use lemonfiber_ports::service::{Dashboard, Panel};
use serde_json::Value;

use super::shaping::{DRAWS, PANEL, PROJECT, SPEAKS};

/// Whether the modules `listed` are ones a dashboard is drawn with.
#[must_use]
pub fn draws(listed: &Value) -> bool {
    [SPEAKS, DRAWS].iter().all(|module| {
        items(Some(listed))
            .iter()
            .any(|one| text(one, "/metadata/name") == *module)
    })
}

/// Whether one of `listed` is marked `mark`.
#[must_use]
pub fn marked(listed: &Value, mark: &str) -> bool {
    items(Some(listed))
        .iter()
        .flat_map(|one| items(one.pointer("/metadata/tags")))
        .any(|tag| tag.as_str() == Some(mark))
}

/// Each dashboard `listed`: one of lemonfiber's project under its name, and any other under
/// its title and where Perses keeps it, so it never takes the name of one lemonfiber made.
#[must_use]
pub fn dashboards(listed: &Value) -> Vec<Dashboard> {
    items(Some(listed))
        .iter()
        .map(|held| {
            let (project, name) = (
                text(held, "/metadata/project"),
                text(held, "/metadata/name"),
            );
            let title = text(held, "/spec/display/name");
            Dashboard {
                name: if project == PROJECT {
                    name
                } else {
                    format!("{title} ({project}/{name})")
                },
                title,
                panels: panels(held),
            }
        })
        .collect()
}

/// Every panel `held` lays out, in the order it lays them out, one for each query a panel
/// draws, and one with no query for a panel drawing none.
fn panels(held: &Value) -> Vec<Panel> {
    let mut read = Vec::new();
    for placed in items(held.pointer("/spec/layouts"))
        .iter()
        .flat_map(|layout| items(layout.pointer("/spec/items")))
    {
        let reference = text(placed, "/content/$ref");
        let key = reference.strip_prefix(PANEL).unwrap_or_default();
        let Some(panel) = held.pointer("/spec/panels").and_then(|all| all.get(key)) else {
            continue;
        };
        let title = text(panel, "/spec/display/name");
        let mut queries: Vec<String> = items(panel.pointer("/spec/queries"))
            .iter()
            .map(|query| text(query, "/spec/plugin/spec/query"))
            .collect();
        if queries.is_empty() {
            queries.push(String::new());
        }
        read.extend(queries.into_iter().map(|query| Panel {
            title: title.clone(),
            query,
        }));
    }
    read
}

/// The items of `list`, or none where it is no list.
fn items(list: Option<&Value>) -> &[Value] {
    list.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// What `held` says at `pointer`, or nothing at all.
fn text(held: &Value, pointer: &str) -> String {
    held.pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests;

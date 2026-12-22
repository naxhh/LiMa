//! The OpenAPI document is committed as `docs/openapi.json`, and the UI and extension API types
//! are generated from that file. This test keeps the snapshot in step with the server, so a server
//! change that is not reflected in the generated types turns CI red (the `contract` job checks the
//! generated files against the snapshot).

use std::{collections::BTreeMap, path::PathBuf};

use serde_json::Value;
use utoipa::OpenApi;

use crate::openapi::ApiDoc;

/// Rebuilds every object with its keys in sorted order, so the output does not depend on how the
/// document was built.
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| (key, sorted(value)))
                .collect::<BTreeMap<_, _>>()
                .into_iter()
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

fn snapshot_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/openapi.json")
}

#[test]
fn snapshot_matches_the_server() {
    let value = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut current = serde_json::to_string_pretty(&sorted(value)).unwrap();
    current.push('\n');

    let path = snapshot_path();
    if std::env::var_os("UPDATE_OPENAPI").is_some_and(|v| !v.is_empty() && v != "0") {
        std::fs::write(&path, &current).unwrap();
        return;
    }

    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == current,
        "docs/openapi.json is out of date with the server's API.\n\
         Regenerate it and the TypeScript types, then commit the result:\n\n    \
         UPDATE_OPENAPI=1 cargo test -p lima-server openapi::snapshot_matches_the_server \
         && (cd ui && pnpm gen:api) && (cd extension && pnpm gen:api)\n"
    );
}

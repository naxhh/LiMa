//! The tools: what each one asks LiMa and how the answer is shortened for a model.

use super::api::Api;
use serde_json::{Value, json};

const NAMES: &[&str] = &[
    "search_projects",
    "get_project",
    "list_tags",
    "list_collections",
    "get_collection",
    "library_stats",
    "list_duplicates",
];

/// Lists never carry more than this many entries; the answer says when something was cut.
const LIST_CAP: usize = 100;

pub fn exists(name: &str) -> bool {
    NAMES.contains(&name)
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
    })
}

pub fn definitions() -> Vec<Value> {
    let sort = json!({ "type": "string", "enum": ["updated", "created", "modified", "name", "size", "files"],
        "description": "Order of the results. Ignored when `query` has words to rank." });
    let order = json!({ "type": "string", "enum": ["asc", "desc"], "description": "Defaults to A-Z for name, newest or biggest first otherwise." });
    let id = |what: &str| json!({ "id": { "type": "string", "description": format!("The {what}'s id, from a search or a list.") } });
    vec![
        tool(
            "search_projects",
            "Search the library's projects (one folder of models, images and files each). `query` is free words, \
matched by prefix, plus filters: #tag or tag:x, in:collection (in:favourites), is:fav, format:stl, file:name, \
has:image or no:image, from:printables (or makerworld, thingiverse, a domain), by:author. A leading - negates a \
filter (-#gift); quotes keep spaces (#\"silk pla\", in:\"living room\"). Without a query it lists projects by \
`sort`. Returns short summaries; use get_project for the files. When `next_cursor` is set, pass it as `cursor` for more.",
            json!({
                "query": { "type": "string" },
                "sort": sort,
                "order": order,
                "limit": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Default 20." },
                "cursor": { "type": "string", "description": "The `next_cursor` of the previous page." },
            }),
            &[],
        ),
        tool(
            "get_project",
            "One project in full: description, source, tags, collections and its file list.",
            id("project"),
            &["id"],
        ),
        tool(
            "list_tags",
            "Tags with the number of projects using each. Use these names in `#tag` searches instead of guessing.",
            json!({
                "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Default 100." },
                "cursor": { "type": "string", "description": "The `next_cursor` of the previous page." },
            }),
            &[],
        ),
        tool(
            "list_collections",
            "The collections you can see: your own and other people's shared ones, with their project counts.",
            json!({}),
            &[],
        ),
        tool(
            "get_collection",
            "One collection with a summary of its projects.",
            {
                let mut p = id("collection");
                p["sort"] = json!({ "type": "string", "description": "`added` (default) or any project sort: updated, created, modified, name, size, files." });
                p["order"] = order;
                p
            },
            &["id"],
        ),
        tool(
            "library_stats",
            "Totals for the library: projects, files and bytes.",
            json!({}),
            &[],
        ),
        tool(
            "list_duplicates",
            "Groups of projects whose model files are the same or mostly the same, and files shared between \
projects, with the space that merging them would free. Needs the member or admin role. Nothing is changed.",
            json!({}),
            &[],
        ),
    ]
}

pub async fn call(api: &Api, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "search_projects" => search_projects(api, args).await,
        "get_project" => get_project(api, args).await,
        "list_tags" => list_tags(api, args).await,
        "list_collections" => list_collections(api).await,
        "get_collection" => get_collection(api, args).await,
        "library_stats" => library_stats(api).await,
        "list_duplicates" => list_duplicates(api).await,
        _ => Err(format!("Unknown tool: {name}")),
    }
}

async fn search_projects(api: &Api, args: &Value) -> Result<Value, String> {
    let limit = limit(args, 20, 50)?;
    let mut query = vec![("limit", limit.to_string())];
    for key in ["query", "sort", "order", "cursor"] {
        if let Some(value) = text(args, key)? {
            query.push((key, value.to_string()));
        }
    }
    let page = api.get("projects", &query).await?;
    Ok(json!({
        "projects": array(&page["items"]).iter().map(|p| project_summary(api, p)).collect::<Vec<_>>(),
        "next_cursor": next_cursor(&page, limit),
    }))
}

async fn get_project(api: &Api, args: &Value) -> Result<Value, String> {
    let id = id(args)?;
    let p = api.get(&format!("projects/{id}"), &[]).await?;
    let (files, total) = cap(array(&p["assets"]), LIST_CAP);
    Ok(json!({
        "id": p["id"],
        "name": p["name"],
        "description": shorten(p["description"].as_str().unwrap_or_default(), 4000),
        "folder": p["folder_path"],
        "source_url": p["source_url"],
        "source_author": p["source_author"],
        "source_license": p["source_license"],
        "created_by": p["created_by"],
        "created_at": p["created_at"],
        "updated_at": p["updated_at"],
        "tags": names(&p["tags"]),
        "collections": array(&p["collections"]).iter().map(|c| json!({ "id": c["id"], "name": c["name"] })).collect::<Vec<_>>(),
        "favourite": p["is_favourite"],
        "files": files.iter().map(|a| json!({ "path": a["file_path"], "kind": a["kind"], "size_bytes": a["size_bytes"] })).collect::<Vec<_>>(),
        "files_total": total,
        "files_cut": total > files.len(),
        "url": api.web_url(&format!("projects/{id}")),
    }))
}

async fn list_tags(api: &Api, args: &Value) -> Result<Value, String> {
    let limit = limit(args, 100, 200)?;
    let mut query = vec![("limit", limit.to_string())];
    if let Some(cursor) = text(args, "cursor")? {
        query.push(("cursor", cursor.to_string()));
    }
    let page = api.get("tags", &query).await?;
    Ok(json!({
        "tags": array(&page["items"]).iter().map(|t| json!({ "id": t["id"], "name": t["name"], "projects": t["project_count"] })).collect::<Vec<_>>(),
        "next_cursor": next_cursor(&page, limit),
    }))
}

async fn list_collections(api: &Api) -> Result<Value, String> {
    let list = api.get("collections", &[]).await?;
    Ok(json!({
        "collections": array(&list["items"]).iter().map(|c| collection_summary(api, c)).collect::<Vec<_>>(),
    }))
}

async fn get_collection(api: &Api, args: &Value) -> Result<Value, String> {
    let id = id(args)?;
    let mut query = Vec::new();
    for key in ["sort", "order"] {
        if let Some(value) = text(args, key)? {
            query.push((key, value.to_string()));
        }
    }
    let c = api.get(&format!("collections/{id}"), &query).await?;
    let (projects, total) = cap(array(&c["projects"]), LIST_CAP);
    Ok(json!({
        "collection": collection_summary(api, &c),
        "projects": projects.iter().map(|p| project_summary(api, p)).collect::<Vec<_>>(),
        "projects_total": total,
        "projects_cut": total > projects.len(),
    }))
}

async fn library_stats(api: &Api) -> Result<Value, String> {
    let s = api.get("stats", &[]).await?;
    Ok(json!({ "projects": s["projects"], "files": s["assets"], "total_bytes": s["total_bytes"] }))
}

async fn list_duplicates(api: &Api) -> Result<Value, String> {
    let d = api.get("duplicates", &[]).await?;
    let (groups, groups_total) = cap(array(&d["project_groups"]), 20);
    let (shared, shared_total) = cap(array(&d["shared_files"]), 20);
    let groups: Vec<Value> = groups
        .iter()
        .map(|g| {
            json!({
                "projects": array(&g["projects"]).iter().map(|p| {
                    // The project fields sit under `item`, with the source next to it.
                    let item = if p["item"].is_object() { &p["item"] } else { p };
                    let mut summary = project_summary(api, item);
                    summary["source_url"] = p["source_url"].clone();
                    summary
                }).collect::<Vec<_>>(),
                "identical": g["identical"],
                "shared_models": g["shared_models"],
                "reclaimable_bytes": g["reclaimable_bytes"],
            })
        })
        .collect();
    let shared: Vec<Value> = shared
        .iter()
        .map(|f| {
            json!({
                "size_bytes": f["size_bytes"],
                "kind": f["kind"],
                "copies": array(&f["copies"]).iter().map(|c| json!({ "project_id": c["project_id"], "project": c["project_name"], "path": c["file_path"] })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({
        "project_groups": groups,
        "project_groups_total": groups_total,
        "shared_files": shared,
        "shared_files_total": shared_total,
        "reclaimable_bytes": d["reclaimable_bytes"],
        "unhashed_files": d["unhashed_files"],
    }))
}

fn project_summary(api: &Api, p: &Value) -> Value {
    json!({
        "id": p["id"],
        "name": p["name"],
        "description": shorten(p["description"].as_str().unwrap_or_default(), 200),
        "tags": names(&p["tags"]),
        "collections": names(&p["collections"]),
        "formats": p["model_formats"],
        "files": p["asset_count"],
        "images": p["image_count"],
        "size_bytes": p["total_bytes"],
        "favourite": p["is_favourite"],
        "created_by": p["created_by"],
        "updated_at": p["updated_at"],
        "url": api.web_url(&format!("projects/{}", p["id"].as_str().unwrap_or_default())),
    })
}

fn collection_summary(api: &Api, c: &Value) -> Value {
    json!({
        "id": c["id"],
        "name": c["name"],
        "description": shorten(c["description"].as_str().unwrap_or_default(), 200),
        "owner": c["owner"],
        "visibility": c["visibility"],
        "projects": c["project_count"],
        "favourites": c["is_favourites"],
        "url": api.web_url(&format!("collections/{}", c["id"].as_str().unwrap_or_default())),
    })
}

/// LiMa sends a cursor with every non-empty page, so only a full page can have a next one.
fn next_cursor(page: &Value, limit: i64) -> Value {
    if array(&page["items"]).len() as i64 >= limit {
        page["next_cursor"].clone()
    } else {
        Value::Null
    }
}

fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// The first `max` entries and how many there were.
fn cap(items: &[Value], max: usize) -> (&[Value], usize) {
    (&items[..items.len().min(max)], items.len())
}

/// The `name` of each entry of a list of `{ id, name, .. }`.
fn names(v: &Value) -> Vec<&Value> {
    array(v).iter().map(|x| &x["name"]).collect()
}

fn shorten(s: &str, max_chars: usize) -> String {
    match s.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}...", &s[..end]),
        None => s.to_string(),
    }
}

/// An optional string argument; a value of another type is an error, so a typo isn't ignored.
fn text<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match &args[key] {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => Ok(Some(s)),
        _ => Err(format!("`{key}` must be a string")),
    }
}

fn limit(args: &Value, default: i64, max: i64) -> Result<i64, String> {
    match &args["limit"] {
        Value::Null => Ok(default),
        v => v
            .as_i64()
            .filter(|n| *n >= 1)
            .map(|n| n.min(max))
            .ok_or_else(|| "`limit` must be a positive whole number".to_string()),
    }
}

/// An id goes into the request path, so only the characters ids are made of are let through.
fn id(args: &Value) -> Result<&str, String> {
    let id = text(args, "id")?.ok_or("`id` is required")?;
    if id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(id)
    } else {
        Err("`id` is not a valid id".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_cannot_reach_other_routes() {
        assert!(id(&json!({ "id": "ead57a09-6fa7-4193-ba00-8f6fc186ab3a" })).is_ok());
        assert!(id(&json!({ "id": "../users" })).is_err());
        assert!(id(&json!({ "id": "a/b" })).is_err());
        assert!(id(&json!({ "id": "a?x=1" })).is_err());
        assert!(id(&json!({})).is_err());
        assert!(id(&json!({ "id": 5 })).is_err());
    }

    #[test]
    fn limits_are_clamped_and_checked() {
        assert_eq!(limit(&json!({}), 20, 50), Ok(20));
        assert_eq!(limit(&json!({ "limit": 500 }), 20, 50), Ok(50));
        assert!(limit(&json!({ "limit": 0 }), 20, 50).is_err());
        assert!(limit(&json!({ "limit": "ten" }), 20, 50).is_err());
    }

    #[test]
    fn shorten_keeps_whole_characters() {
        assert_eq!(shorten("short", 10), "short");
        assert_eq!(shorten("héllo wörld", 4), "héll...");
    }

    #[test]
    fn every_tool_is_defined_once_and_read_only() {
        let defs = definitions();
        let defined: Vec<&str> = defs.iter().map(|d| d["name"].as_str().unwrap()).collect();
        assert_eq!(defined, NAMES);
        assert!(
            defs.iter()
                .all(|d| d["annotations"]["readOnlyHint"] == json!(true))
        );
    }
}

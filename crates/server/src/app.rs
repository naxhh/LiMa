//! The HTTP app: API routes, media, the UI and the OpenAPI docs.

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::{
        Extensions, HeaderMap, HeaderValue, StatusCode, Version,
        header::{
            CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
            REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
        },
    },
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, get_service, head, options, patch, post, put},
};
use tower::ServiceBuilder;
use tower_http::{
    catch_panic::CatchPanicLayer,
    compression::{CompressionLayer, Predicate, predicate::SizeAbove},
    services::{ServeDir, ServeFile},
};
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::auth;
use crate::openapi::ApiDoc;
use crate::routes;
use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    let ui_dir =
        ServeDir::new(&state.paths.ui).fallback(ServeFile::new(state.paths.ui.join("index.html")));
    let library_dir = ServeDir::new(&state.paths.library);
    let thumbs_dir = ServeDir::new(state.paths.thumbnails());

    let state_for_auth = state.clone();

    // Every API route is in exactly one of these three groups, and the group sets the role it
    // needs (viewer < member < admin). Add a new route to the group that fits; the test
    // `roles::every_route_has_a_role` fails for a route that is in none of the role tables.

    // Any signed-in user: browsing, searching, downloading, the user's own favourites and API tokens.
    let everyone = Router::new()
        .route("/health", get(routes::health::health_check))
        .route(
            "/auth/login",
            post(routes::auth::password::login).route_layer(DefaultBodyLimit::max(
                routes::auth::password::LOGIN_BODY_LIMIT,
            )),
        )
        .route("/auth/logout", post(routes::auth::logout))
        .route("/auth/me", get(routes::auth::me))
        .route(
            "/auth/change-password",
            post(routes::auth::password::change_password),
        )
        .route(
            "/tokens",
            get(routes::tokens::list_tokens).post(routes::tokens::create_token),
        )
        .route("/tokens/{token_id}", delete(routes::tokens::revoke_token)) // your own; admins can revoke any
        .route(
            "/preferences",
            patch(routes::preferences::update_preferences),
        )
        .route("/stats", get(routes::stats::library_stats))
        .route("/projects", get(routes::project::list_projects))
        .route("/projects/ids", get(routes::project::list_project_ids))
        .route("/projects/bulk", post(routes::project_bulk::bulk)) // member, except favourite/unfavourite: checked in the handler
        .route(
            "/projects/download",
            post(routes::project_download::download_many),
        )
        .route(
            "/projects/{project_id}",
            get(routes::project_detail::project_detail),
        )
        .route(
            "/projects/{project_id}/favourite",
            put(routes::project_favourite::add_favourite),
        )
        .route(
            "/projects/{project_id}/favourite",
            delete(routes::project_favourite::remove_favourite),
        )
        .route(
            "/projects/{project_id}/download",
            get(routes::project_download::project_download),
        )
        .route(
            "/projects/{project_id}/assets/{asset_id}/zip",
            get(routes::assets::zip::zip_contents),
        )
        .route(
            "/projects/{project_id}/assets/{asset_id}/zip/entry",
            get(routes::assets::zip::zip_entry),
        )
        .route(
            "/projects/{project_id}/assets/{asset_id}/preview",
            get(routes::assets::preview::asset_preview),
        )
        .route("/tags", get(routes::tags::list::list_tags))
        .route(
            "/collections",
            get(routes::collections::list::list_collections),
        )
        .route(
            "/collections/{collection_id}",
            get(routes::collections::detail::collection_detail),
        );

    // Members and admins: changing the library's content. Deleting is here too, but a
    // delete that can't be undone (the trash is off, or `files=keep`) also checks for an admin
    // in the handler.
    let members = Router::new()
        .route("/projects", post(routes::project_create::create_project))
        .route(
            "/projects/{project_id}",
            delete(routes::project_delete::project_delete),
        )
        .route(
            "/projects/{project_id}",
            patch(routes::project_update::project_update),
        )
        .route(
            "/projects/{project_id}/import",
            post(routes::project_import::project_import),
        )
        .route(
            "/projects/{project_id}/assets/{asset_id}",
            delete(routes::assets::delete::asset_delete),
        )
        .route("/tags", post(routes::tags::create::create_tag))
        .route("/tags/{tag_id}", patch(routes::tags::update::update_tag))
        .route(
            "/collections",
            post(routes::collections::create::create_collection),
        )
        .route(
            "/collections/{collection_id}",
            patch(routes::collections::update::update_collection),
        )
        .route(
            "/collections/{collection_id}",
            delete(routes::collections::delete::delete_collection),
        )
        .route(
            "/collections/{collection_id}/projects",
            post(routes::collections::membership::add_project),
        )
        .route(
            "/collections/{collection_id}/projects/{project_id}",
            delete(routes::collections::membership::remove_project),
        )
        .route(
            "/collections/{collection_id}/source",
            get(routes::collection_import::get_collection_source)
                .patch(routes::collection_import::update_collection_source),
        )
        .route(
            "/collections/{collection_id}/source/sync",
            post(routes::collection_import::sync_collection_now),
        )
        .route(
            "/bundles",
            post(routes::bundle_create::create_bundle).route_layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/bundles/new",
            post(routes::bundle_create::create_empty_bundle),
        )
        .route(
            "/bundles/{bundle_id}",
            delete(routes::bundle_delete::bundle_delete),
        )
        .route("/uploads", options(routes::uploads::upload_capabilities))
        .route("/uploads", post(routes::uploads::create_upload))
        .route("/uploads/{upload_id}", head(routes::uploads::upload_status))
        .route(
            "/uploads/{upload_id}",
            patch(routes::uploads::upload_patch).route_layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/uploads/{upload_id}",
            delete(routes::uploads::upload_terminate),
        )
        .route("/imports", post(routes::imports::start_import))
        .route("/imports/preview", post(routes::imports::import_preview))
        .route(
            "/imports/lookup",
            post(routes::import_lookup::import_lookup),
        )
        .route("/imports/{job_id}", get(routes::imports::import_status))
        .route("/imports/{job_id}", delete(routes::imports::discard_import))
        .route(
            "/imports/collections",
            post(routes::collection_import::start_collection_import),
        )
        .route(
            "/imports/collections/preview",
            post(routes::collection_import::collection_preview),
        )
        .route(
            "/imports/collections/{job_id}",
            get(routes::collection_import::collection_job_status),
        )
        // They only set or clear the caller's own browser cookie, which members need to import from MakerWorld.
        .route(
            "/integrations/bambu/status",
            get(routes::bambu::bambu_status),
        )
        .route(
            "/integrations/bambu/login",
            post(routes::bambu::bambu_login),
        )
        .route(
            "/integrations/bambu/login/send-code",
            post(routes::bambu::bambu_send_code),
        )
        .route(
            "/integrations/bambu/login/code",
            post(routes::bambu::bambu_login_code),
        )
        .route(
            "/integrations/bambu/login/tfa",
            post(routes::bambu::bambu_login_tfa),
        )
        .route(
            "/integrations/bambu/token",
            post(routes::bambu::bambu_set_token).delete(routes::integrations::delete_bambu_token),
        )
        .route(
            "/integrations/bambu/save",
            post(routes::integrations::save_bambu_login),
        )
        .route(
            "/integrations/bambu/logout",
            post(routes::bambu::bambu_logout),
        )
        // The tokens the server keeps for the caller. They are the caller's own, so members manage theirs.
        .route(
            "/integrations",
            get(routes::integrations::list_integrations),
        )
        .route(
            "/integrations/thingiverse/token",
            put(routes::integrations::set_thingiverse_token)
                .delete(routes::integrations::delete_thingiverse_token),
        )
        .route(
            "/integrations/printables/token",
            put(routes::integrations::set_printables_token)
                .delete(routes::integrations::delete_printables_token),
        )
        .route("/trash", get(routes::trash::list_trash))
        .route(
            "/trash/{trash_id}/restore",
            post(routes::trash::restore_trash),
        )
        .route("/duplicates", get(routes::duplicates::list_duplicates))
        .route(
            "/duplicates/resolve",
            post(routes::duplicates::resolve_duplicates),
        )
        .route(
            "/duplicates/dismiss",
            post(routes::duplicates::dismiss_duplicates),
        )
        .route(
            "/duplicates/dismissed",
            delete(routes::duplicates::clear_dismissed),
        )
        .route_layer(middleware::from_fn(auth::roles::member));

    // Admins only: operations on the whole library and the server, and user management.
    let admins = Router::new()
        .route(
            "/users",
            get(routes::users::list_users).post(routes::users::create_user),
        )
        .route("/users/{user_id}", patch(routes::users::update_user))
        .route(
            "/users/{user_id}/revoke-sessions",
            post(routes::users::revoke_sessions),
        )
        .route(
            "/users/{user_id}/tokens",
            get(routes::tokens::list_user_tokens),
        )
        .route("/metadata/export", get(routes::metadata::export_metadata))
        .route(
            "/metadata/restore",
            post(routes::metadata::restore_upload)
                .route_layer(DefaultBodyLimit::max(256 * 1024 * 1024)),
        )
        .route("/metadata/backups", get(routes::metadata::list_backups))
        .route("/metadata/backups", post(routes::metadata::create_backup))
        .route(
            "/metadata/backups/{name}",
            get(routes::metadata::download_backup),
        )
        .route(
            "/metadata/backups/{name}/restore",
            post(routes::metadata::restore_backup),
        )
        .route("/tags/delete", post(routes::tags::delete_many::delete_tags))
        .route("/tags/{tag_id}", delete(routes::tags::delete::delete_tag))
        .route("/tags/{tag_id}/merge", post(routes::tags::merge::merge_tag))
        .route("/trash", delete(routes::trash::empty_trash))
        .route(
            "/trash/{trash_id}",
            delete(routes::trash::delete_trash_item),
        )
        .route(
            "/collection-syncs",
            get(routes::collection_syncs::list_collection_syncs),
        )
        .route(
            "/collection-syncs/runs/{run_id}",
            get(routes::collection_syncs::get_collection_sync_run),
        )
        .route("/sync/history", get(routes::collection_syncs::sync_history))
        .route("/sync/run", post(routes::sync::start_sync))
        .route("/sync/status", get(routes::sync::sync_status))
        .route("/sync/runs", get(routes::sync::list_sync_runs))
        .route("/sync/runs/{run_id}", get(routes::sync::get_sync_run))
        .route(
            "/sync/runs/{run_id}/events",
            get(routes::sync::list_sync_events),
        )
        .route(
            "/ignored-folders",
            get(routes::ignored_folders::list_ignored_folders),
        )
        .route(
            "/ignored-folders",
            delete(routes::ignored_folders::unignore_folder),
        )
        .route_layer(middleware::from_fn(auth::roles::admin));

    let api: Router = everyone.merge(members).merge(admins).with_state(state);

    // The API docs show every route, so they are for admins.
    let docs: Router = SwaggerUi::new("/docs")
        .url("/openapi.json", ApiDoc::openapi())
        .into();
    let docs = docs.route_layer(middleware::from_fn(auth::roles::admin));

    Router::new()
        .merge(crate::mcp::router(api.clone()))
        .nest("/api", api)
        .merge(docs)
        .layer(ServiceBuilder::new().layer(CatchPanicLayer::new()))
        .fallback_service(get_service(ui_dir).handle_error(|_| async { StatusCode::NOT_FOUND }))
        .layer(CompressionLayer::new().compress_when(SizeAbove::new(1024).and(is_compressible)))
        // Added after the compression layer, so library files and thumbnails are sent as they are.
        .nest_service(
            "/media/library",
            get_service(library_dir)
                .handle_error(|_| async { StatusCode::NOT_FOUND })
                .layer(middleware::from_fn(restrict_user_files)),
        )
        .nest_service(
            "/media/thumbs",
            get_service(thumbs_dir)
                .handle_error(|_| async { StatusCode::NOT_FOUND })
                .layer(middleware::from_fn(restrict_user_files)),
        )
        .layer(middleware::from_fn_with_state(
            state_for_auth,
            auth::middleware::guard,
        ))
        .layer(middleware::from_fn(cache_rules))
        .layer(middleware::from_fn(security_headers))
}

/// Set on every response. There is no CSP for the SPA itself: it is not needed for the
/// uploaded files (see `restrict_user_files`) and one that breaks the UI is worse than none.
async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

/// Files the browser may show in the page or in a tab. Anything else a member uploads (html,
/// svg, xml, js...) could run script as this site, so it is only ever a download.
const INLINE_TYPES: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];

pub fn is_inline_safe(content_type: &str) -> bool {
    let essence = content_type.split(';').next().unwrap_or("").trim();
    INLINE_TYPES.iter().any(|t| essence.eq_ignore_ascii_case(t))
}

/// Makes a response that carries a member's file harmless: no sniffing, a sandbox with
/// nothing allowed, and a download unless it is a plain image.
pub fn restrict_user_file(headers: &mut HeaderMap) {
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox; default-src 'none'"),
    );
    let inline = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(is_inline_safe);
    if !inline && !headers.contains_key(CONTENT_DISPOSITION) {
        headers.insert(CONTENT_DISPOSITION, HeaderValue::from_static("attachment"));
    }
}

/// `/media/library` and `/media/thumbs` serve member uploads from the app's own origin.
async fn restrict_user_files(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    restrict_user_file(response.headers_mut());
    response
}

/// UI files and API JSON. Downloads stay as they are, so they keep their Content-Length.
fn is_compressible(_: StatusCode, _: Version, headers: &HeaderMap, _: &Extensions) -> bool {
    let text = [
        "text/html",
        "text/css",
        "text/javascript",
        "application/json",
    ];
    !headers.contains_key(CONTENT_DISPOSITION) && text.iter().any(|t| has_type(headers, t))
}

fn has_type(headers: &HeaderMap, mime: &str) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with(mime))
}

/// The SPA shell must be revalidated: a cached `index.html` keeps pointing at the old
/// hashed bundle after a rebuild, so a reload appears to do nothing (notably in Firefox).
///
/// Vite puts a content hash in the names under `/assets`, so those never change. A missing
/// one falls back to `index.html`: that is HTML, or a 304 without a type, and never immutable.
async fn cache_rules(request: Request, next: Next) -> Response {
    let hashed = request.uri().path().starts_with("/assets/");
    let mut response = next.run(request).await;
    let rule = if has_type(response.headers(), "text/html") {
        "no-cache"
    } else if hashed && response.status() == StatusCode::OK {
        "public, max-age=31536000, immutable"
    } else {
        return response;
    };
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static(rule));
    response
}

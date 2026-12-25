# LIMA API Reference

Base URL: `/api`  
All endpoints use JSON unless stated otherwise.  
Every route needs a session cookie or an API token, except the ones under `/api/auth` that say otherwise and `GET /health`. See [Authentication](#authentication).

---
## Conventions

### Identifiers
- All primary identifiers are UUID v4 strings
- Folder paths are stored relative to the library root.

### Standard error format
```json
{
  "error": {
    "code": "string",
    "message": "human readable message",
    "details": {},
    "request_id": "string"
  }
}
```

### Pagination
Cursor-based pagination parameters:
- `limit`: integer
- `cursor`: opaque string

Paginated response envelope:
```json
{
  "items": [],
  "next_cursor": "string or null"
}
```

### Authentication

Auth is always on. Sign in with `POST /auth/login` and send the `lima_session` cookie it sets
(HttpOnly, `SameSite=Lax`, `Secure` when `X-Forwarded-Proto` is `https`) on every request. Sessions
are stored server-side and last 30 days after their last use.

- No session: `401` with code `unauthenticated` (plain `401` for `/media/*`).
- Password change pending: `403` with code `password_change_required` on everything except
  `/auth/me`, `/auth/logout` and `/auth/change-password`.
- Requests other than GET, HEAD and OPTIONS must come from this site: an `Origin` header has to
  match the `Host` (or `X-Forwarded-Host`), else `403` `origin_mismatch`. Without `Origin`
  they are accepted only when they carry no session cookie. Scripts that use the cookie must
  send `Origin: <the server's own origin>`.
- `/media/*` needs a session. `/docs` and `/openapi.json` need an admin session. The web UI
  shell and its assets need none.

**API tokens** are the credential for scripts and the browser extension, which can't sign in with
a password. Create one on the Profile page (or with `POST /tokens`) and send it as
`Authorization: Bearer lima_...`. A token acts as its user with that user's role, read from the
database on every request, so a viewer's token can't import (`403` `insufficient_role`) and a
disabled user's tokens stop working. Details:

- A bearer request is the token's user: a session cookie sent beside it is ignored, and an
  invalid token is a `401` `invalid_token` (it never falls back to the cookie). A token that was
  revoked, has expired or belongs to a disabled user is invalid.
- Bearer requests skip the `Origin` check above. A web page can't add an `Authorization` header
  to a cross-site request (LiMa answers no CORS preflight), and the extension's own origin is
  `chrome-extension://` or `moz-extension://`. Requests with a cookie keep the check.
- Tokens are stored hashed and shown once, when they are created. They can't create, list or
  revoke tokens: `/tokens` needs a browser session (`403` `session_required` for a token).
- The same `password_change_required` rule applies to a token's user.
- `/media/*`, `/mcp`, `/docs` and `/openapi.json` accept tokens too (the last two for an admin's).
- `GET /health` lists the feature `auth_required` (every request but `/health` and `/auth/*`
  needs a credential) and `api_tokens`. A server without `auth_required` has no accounts and
  needs none: that is how a client such as the extension tells an old server from a new one.

The first `admin` password is printed in the server log on first start (or taken from
`LIMA_ADMIN_PASSWORD`); `lima-server reset-password <username>` sets a new one.

### Roles

Users have one role: `viewer` < `member` < `admin`. The role is read from the database on every
request. A request that needs a higher role gets `403` with code `insufficient_role`.

| Role needed | Routes |
|-------------|--------|
| any signed-in user | `GET /health`, `/auth/*`, `/tokens*` (from a session), `PATCH /preferences` (your own), `GET /stats`, `GET /projects`, `/projects/ids`, `/projects/{id}`, project and asset downloads (`GET /projects/{id}/download`, `POST /projects/download`), zip listing and preview, `GET /tags`, `GET /collections`, `GET /collections/{id}`, `PUT`/`DELETE /projects/{id}/favourite`, `/media/*`, `/mcp` (each tool needs the role of the route it reads). `POST /projects/bulk` with `favourite` or `unfavourite` |
| member | Everything that changes content: `POST /projects`, `PATCH`/`DELETE /projects/{id}`, `POST /projects/{id}/import`, `DELETE /projects/{id}/assets/{asset_id}`, `POST /projects/bulk` (other actions), tags `POST` and `PATCH`, collections `POST`/`PATCH`/`DELETE` and their membership routes, `/collections/{id}/source` (`GET`, `PATCH`, `POST .../sync`), `/bundles`, `/uploads`, `/imports*`, `/integrations*` (the caller's own site logins: they set or clear the caller's browser cookie or their own stored tokens), `GET /trash`, `POST /trash/{id}/restore`, `GET /duplicates`, `/duplicates/resolve`, `/duplicates/dismiss`, `DELETE /duplicates/dismissed` |
| admin | `/users*` (including `GET /users/{id}/tokens`), `DELETE /trash`, `DELETE /trash/{id}`, `POST /tags/delete`, `DELETE /tags/{id}`, `POST /tags/{id}/merge`, `/sync/*`, `/collection-syncs*`, `/ignored-folders`, `/metadata/*`, `/docs`, `/openapi.json` |

A delete that can't be undone needs an admin even on a member route: `DELETE /projects/{id}`
and `DELETE /projects/{id}/assets/{asset_id}` when the trash is off (`LIMA_TRASH_DAYS=0`),
`DELETE /projects/{id}?files=keep`, `POST /duplicates/resolve` with `remove: "keep_files"` (or
with the trash off), and the bulk actions `delete` (trash off) and `remove_keep_files`.

Background jobs (`/imports/{job_id}`, `/imports/collections/{job_id}`) belong to the user who
started them. Anyone else, admins excepted, gets `404 job_not_found`. A scheduled sync belongs to
the owner of its collection.

### Auth

| Method | Path | Purpose |
|--------|------|---------|
| POST | `/auth/login` | `{ username, password }`: sets the session cookie, returns the user. Usernames are case-insensitive. `401` `invalid_credentials` (also for a username over 128 characters); `413` for a body over 8 KiB; `429` `too_many_attempts` (with `Retry-After`) after 5 failures from the same username and address |
| POST | `/auth/logout` | Ends the session and clears the cookie (`204`) |
| GET | `/auth/me` | The signed-in user: `{ id, username, email, role, must_change_password, preferences }`, or `401` |
| POST | `/auth/change-password` | `{ current_password, new_password }` (10+ characters): clears `must_change_password` and signs out the user's other sessions (`204`) |
| PATCH | `/preferences` | Your own interface choices: `{ theme?, library_sort?, collection_sort? }`. Fields left out keep their value. Returns all of them, the same object as `preferences` in `/auth/me` and the login response; a field that was never chosen is missing. `theme` is `light` or `dark`; sorts are the UI's names, such as `size-desc` (`400` `invalid_sort`) |

### API tokens

Everyone signed in has their own, from a browser session only (see [Authentication](#authentication)).
At most 25 per user.

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/tokens` | `{ items: [{ id, name, hint, created_at, last_used_at, expires_at, expired }] }`, newest first. `hint` is the token's first characters; the token itself is never returned again. `last_used_at` is updated at most every 10 minutes |
| POST | `/tokens` | `{ name, expires_in_days? }`: a name of 1 to 64 characters (`400` `invalid_token_name`), and 1 to 3650 days (`400` `invalid_expiry`; leave it out for a token that never expires). `201` with `{ token, item }`: the token (`lima_` and 43 characters) is **only in this response**. `409` `too_many_tokens` |
| DELETE | `/tokens/{token_id}` | Revokes it at once (`204`). Your own; admins can revoke any. Someone else's token is `404` `token_not_found` for everyone but admins |
| GET | `/users/{user_id}/tokens` | Admins only: that user's tokens, same shape as `GET /tokens` |

### Users

Admins only (see [Roles](#roles)). Users are never deleted, only disabled.

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/users` | `{ items: [{ id, username, email, role, disabled, must_change_password, created_at, active_sessions, last_seen_at }] }`, admins first |
| POST | `/users` | `{ username, role }`. Usernames are 3 to 32 characters from `a-z 0-9 . _ -` (capitals are lowercased), case-insensitive unique (`400` `invalid_username`, `409` `username_taken`). Answers `201` with `{ user, temporary_password }`: a random password that is **only in this response**, and `must_change_password` is true until the user picks their own |
| PATCH | `/users/{user_id}` | `{ role?, disabled? }`. Disabling signs the user out everywhere. `409` `last_admin` if no active admin would be left; `409` `cannot_change_self` when an admin disables or demotes themselves |
| POST | `/users/{user_id}/revoke-sessions` | Signs the user out everywhere: `{ revoked }`. For your own user it keeps the session making the request |

---

## API Endpoints

The authoritative OpenAPI spec is served at `GET /openapi.json` and browsable at `/docs` (Swagger UI), both outside `/api` and for admins. This file is a summary.

### Health

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/health` | Health check (DB ping). Also `version` and `features`, the optional API features this server has (e.g. `bambu_token_header`, `auth_required`, `api_tokens`), for clients that ship separately |

### Stats

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/stats` | Library totals (projects, files, bytes) |

### Projects

Project list items and details carry a read-only `created_by`: the username of the user who created
the project through the API (create, URL import, collection import; a synced collection acts as the
user who started the run, else the collection's owner). It is `null` for projects found by the scanner
and for projects that existed before it was recorded.

| Method | Path | Purpose |
|--------|------|---------|
| POST | `/projects` | Create project (metadata only) |
| GET | `/projects` | List projects (cursor pagination + search). Each item includes file counts, total size, model formats, tags and `preview_id` (a model whose thumbnail stands in when there's no image). Search matches word prefixes. Filters: `tags` (comma-separated tag ids, all must match), `formats` (comma-separated model extensions, any matches), `no_image=true`. Order: `sort` = `updated` (default) / `created` / `modified` (newest file date) / `name` / `size` / `files`, `order` = `asc` / `desc`; ignored when searching |
| | | **Search language** for `query` (both endpoints): words are matched by prefix; filters `#tag` / `tag:x`, `in:collection` / `collection:x` (`in:favourites`), `is:fav`, `format:stl`, `file:name`, `has:image` / `no:image`, `from:printables` (or makerworld, thingiverse, a domain), `by:author`. A `type:tag` / `type:collection` / `type:project` token picks what the search palette opens (tags and collections are palette-only and ignored here; `project` is the default). A leading `-` negates (`-#gift`, `-in:garage`, `-is:fav`); quotes keep spaces (`#"silk pla"`). With only filters, the `sort` order applies |
| GET | `/projects/ids` | Ids of every project matching `query`/`tags`/`formats`/`no_image` (up to 2,000), for "select all" |
| DELETE | `/projects/{project_id}` | Delete a project: it goes to the trash (`{trash_id}` in the response) unless the trash is off. `?files=keep` only removes it from LiMa: the folder stays on disk and is added to the ignore list |
| GET | `/projects/{project_id}` | Get single project details |
| GET | `/projects/{project_id}/download` | All of the project's files as a streamed zip |
| POST | `/projects/download` | Several projects in one zip, one folder each (form field `ids`, comma-separated, up to 500) |
| POST | `/projects/bulk` | One action on many projects: `{project_ids, action}` with `action` = `add_tags`/`remove_tags` (+`tags`), `add_to_collection`/`remove_from_collection` (+`collection_id`), `favourite`, `unfavourite`, `delete` (to the trash), `remove_keep_files`. Returns `{affected, trash_ids, failed}` |
| PUT | `/projects/{project_id}/favourite` | Add the project to Favourites |
| DELETE | `/projects/{project_id}/favourite` | Remove the project from Favourites |
| PATCH | `/projects/{project_id}` | Update project metadata (name, description, main image) |
| POST | `/projects/{project_id}/import` | Import bundle into project (move files, create assets, set main image). `extract_zips: true` extracts zip files first, keeping their folders (`keep_zips` keeps the archives too); limits 10,000 files and 8 GiB, `../` paths and links rejected |

### Assets

| Method | Path | Purpose |
|--------|------|---------|
| DELETE | `/projects/{project_id}/assets/{asset_id}` | Delete a file: to the trash when it's on (returns `trash_id` to restore it), else from disk |
| GET | `/projects/{project_id}/assets/{asset_id}/zip` | Files inside a zip asset, read in place (nothing is extracted) |
| GET | `/projects/{project_id}/assets/{asset_id}/zip/entry?path=` | Stream one file out of a zip asset (`download=true` for an attachment) |

### Tags

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/tags` | List tags |
| POST | `/tags` | Create tag |
| PATCH | `/tags/{tag_id}` | Rename / recolor tag |
| DELETE | `/tags/{tag_id}` | Delete tag (unlinks it from projects) |

### Collections

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/collections` | The caller's collections and other users' shared ones (admins: every collection), Favourites first, with project count and up to 4 cover images |
| POST | `/collections` | Create collection owned by the caller (`name`, optional `description`, optional `visibility`: `shared` (default) or `private`; names unique ignoring case per owner) |
| GET | `/collections/{collection_id}` | Collection with its projects. `sort` = `added` (default, when added to the collection) or any project sort, plus `order` |
| PATCH | `/collections/{collection_id}` | Update name, description and/or `visibility` |
| DELETE | `/collections/{collection_id}` | Delete collection (projects are kept) |
| POST | `/collections/{collection_id}/projects` | Add project (`{project_id}`; adding twice is a no-op) |
| DELETE | `/collections/{collection_id}/projects/{project_id}` | Remove project from collection |

A collection has an `owner_id` and `owner` (username), a `visibility` (`shared` or `private`) and
`can_edit` (whether the caller is the owner or an admin). Collection names are unique per owner.

- **Visibility.** A user sees their own collections and other users' `shared` ones. Another user's
  private collection answers `404 collection_not_found` and never appears in the list, project
  `collections`, search (`in:` / `collection:` filters) or counts. Admins see every collection,
  with its owner, but not other users' Favourites.
- **Edit rights.** Only the owner and admins can rename, delete, change the visibility or
  projects of a collection (including `add_to_collection` / `remove_from_collection` in bulk) and use its
  `/source` routes: other users get `403 collection_forbidden`. Viewers can't create collections.
- **Favourites.** Every user has their own built-in Favourites collection (`is_favourites`),
  always private. It can't be renamed, deleted or made shared. `is_favourite` on a project, the
  favourite routes, `is:fav` and `in:favourites` always mean the caller's own.
- **Imports.** A collection created by an import is owned by the user who started it, and shared.

### Bundles

| Method | Path | Purpose |
|--------|------|---------|
| POST | `/bundles/new` | Create an empty bundle (`{id}`) for resumable uploads. Deleted if not imported within 24 hours of its last file |
| DELETE | `/bundles/{bundle_id}` | Delete bundle and staged files |

### Resumable uploads (tus)

A [tus 1.0.0](https://tus.io/protocols/resumable-upload) subset (`creation` and `termination`)
for large files: create a bundle, upload each file to `/uploads` (resume with `HEAD` after a
reload), then import the bundle into a project with `POST /projects/{project_id}/import`.
Every response carries `Tus-Resumable: 1.0.0`. The largest upload is
`LIMA_UPLOAD_MAX_BYTES` (default 20 GiB), and unfinished uploads are deleted after 24 hours. So is a bundle
that was not imported within 24 hours of its last file.

An upload that would leave less than `LIMA_MIN_FREE_BYTES` (default 1 GiB) free on the disk is refused
with `507 insufficient_storage` and `details: {needed_bytes, available_bytes}`, when it is created or
at a later `PATCH`. What was stored stays, so it can go on once there is space. Importing a bundle, extracting
its zips, resolving duplicates with an update and starting an URL import answer the same way, and leave the
bundle and the project as they were. An URL import that runs out of space later fails with
`error_code: insufficient_storage`, and a collection import or sync stops there.

| Method | Path | Purpose |
|--------|------|---------|
| OPTIONS | `/uploads` | Capabilities: `Tus-Version`, `Tus-Extension`, `Tus-Max-Size` |
| POST | `/uploads` | Create an upload for one file: `Upload-Length`, and `Upload-Metadata` with `bundle_id`, `filename` and optional `mtime` (ms). Returns 201 + `Location` |
| HEAD | `/uploads/{upload_id}` | `Upload-Offset` and `Upload-Length`: where to resume |
| PATCH | `/uploads/{upload_id}` | Append from `Upload-Offset` (`application/offset+octet-stream`). The last chunk moves the file into the bundle |
| DELETE | `/uploads/{upload_id}` | Cancel the upload and drop its bytes |

### Imports

| Method | Path | Purpose |
|--------|------|---------|
| POST | `/imports/preview` | Read a model page (`{url}`): name, description, tags, images, files. Downloads nothing |
| POST | `/imports` | Create the project now and download the chosen `file_ids` (+ images) in the background. `401 bambu_login_required` when a MakerWorld download has no working Bambu token. The Bambu token is read from the `X-Bambu-Token` header (the browser extension sends it), else from the login cookie, else the one the server keeps for you (see collection imports). The same applies to the other import routes and `/integrations/bambu/status`. Printables files need a signed-in user too (it refuses anonymous downloads): send the `auth.access_token` cookie value in `X-Printables-Token`, else the one the server keeps for you; without either the job fails with `printables_login_required`. Thingiverse needs the Thingiverse app token you keep on the server (`412 thingiverse_token_missing` without one; there is no server-wide token). Collection imports take them the same way (first import and manual sync; scheduled syncs use the collection owner's stored ones) |
| POST | `/imports/lookup` | `{urls}` (max 200) → one entry per link: `kind` (`model`, `collection`, `unsupported`), `source`, `source_id`, and the library's `project` or `collection` for it when it has one. Matches on the model id, so a renamed model or another language prefix still matches. Fetches nothing from the sites |
| GET | `/imports/{job_id}` | Import progress (`downloading`, `importing`, `complete`, `failed`). A failed import removes its project. Jobs live in memory for an hour after they finish |
| GET | `/integrations/bambu/status` | Whether your MakerWorld imports have a working Bambu token: this browser's, else the one kept for you. A token Bambu rejects is dropped |
| POST | `/integrations/bambu/login` | Start a Bambu login (`{account, password}`) → `logged_in`, `code_sent` or `tfa_required` |
| POST | `/integrations/bambu/login/send-code` | Email a login code with no password (`{account}`), for Google/Apple sign-in accounts |
| POST | `/integrations/bambu/login/code` | Finish with the emailed code (`{account, code}`) |
| POST | `/integrations/bambu/login/tfa` | Finish with an authenticator code (`{tfa_key, code}`) |
| POST | `/integrations/bambu/token` | Use a token pasted from makerworld.com's `token` cookie |
| POST | `/integrations/bambu/logout` | Drop the token cookie, and the token the server keeps for you |
| DELETE | `/integrations/bambu/token` | Same as logout |
| POST | `/integrations/bambu/save` | Keep this browser's Bambu login (cookie or `X-Bambu-Token`, checked with Bambu: `400` without one, `401` `bambu_login_required` when Bambu rejects it) on your account, for your imports and your collections' syncs → `IntegrationStatus` |
| GET | `/integrations` | Which site tokens the server keeps for you: `{bambu, thingiverse, printables}`, each `{configured, expires_at, expired, hint}`. `hint` is the token's last 4 characters; the token itself is never returned |
| PUT | `/integrations/thingiverse/token` | `{token}`: a Thingiverse app token, checked with Thingiverse (`400 thingiverse_token_rejected`) |
| PUT | `/integrations/printables/token` | `{token}`: the `auth.access_token` cookie of a logged-in printables.com tab (`400 printables_token_expired` when its expiry has passed) |
| DELETE | `/integrations/{thingiverse\|printables}/token` | Forget that token (`204`) |

Tokens are per user (`integration_tokens` is keyed by user and site) and are used only for that user's imports and for syncs of the collections they own. A token a site refuses is deleted, so `configured` turns false until a new one is added.

### Sync / Maintenance

| Method | Path | Purpose |
|--------|------|---------|
| POST | `/sync/run` | Trigger filesystem sync (`incremental` default, `full` re-hashes everything) |
| GET | `/sync/status` | Current/last sync status |
| GET | `/sync/runs` | List sync runs |
| GET | `/sync/runs/{run_id}` | Get sync run details |
| GET | `/sync/runs/{run_id}/events` | Sync event log |
| GET | `/ignored-folders` | Folders removed from LiMa with their files kept; sync skips them |
| DELETE | `/ignored-folders?folder_path=…` | Un-ignore a folder and sync it right away |

### Trash

Deleted projects move to `<library>/.lima-trash/<id>/` with their metadata kept, and are purged after
`LIMA_TRASH_DAYS` (default 30).

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/trash` | Trashed projects (newest first) and the retention in days. Each item has a read-only `deleted_by`, the username of the user who trashed it (`null` for older items and for files replaced by an update) |
| POST | `/trash/{trash_id}/restore` | Move the folder back, re-index it and reapply tags, collections, description, cover and `created_by`. Each collection membership goes back to its own owner's collection (private ones included); one the snapshot has no owner for goes to the user restoring. A taken folder name comes back as `<name>-restored` |
| DELETE | `/trash/{trash_id}` | Delete one item for good |
| DELETE | `/trash` | Empty the trash |

### Collection imports

Printables (`printables.com/@<user>/collections/<id>`), MakerWorld
(`makerworld.com/<lang>/collections/<id>-<slug>`) and Thingiverse
(`thingiverse.com/<user>/collections/<id>`) collections. Each chosen model becomes a project
(models already in the library, by `source_url`, are linked instead) in a new LiMa collection.
With `keep_in_sync`, models added upstream are imported and models removed upstream are
deleted to the trash (or only taken out of the collection when they were already in the
library); unticked models and projects you delete are never imported again. MakerWorld
stores the Bambu token on the server for background syncs, per user: a collection's syncs
(scheduled or by hand) download with its **owner's** stored token, never an admin's or anyone
else's. The owner's own login (cookie or `X-Bambu-Token`) is used first when they sync by hand
and refreshes the stored one. A scheduled sync of a collection whose owner is disabled is
skipped until they are enabled again; one whose owner has no stored token still runs, and
what needs a download fails with `bambu_login_required`. A stored token Bambu rejects is
deleted, so `has_login` on `/collections/{id}/source` turns false until the owner logs in again. A new collection whose first
import leaves it with no projects (every model failed) is deleted again, and the job says so
with `collection_removed: true`.

| Method | Path | Purpose |
|--------|------|---------|
| POST | `/imports/collections/preview` | `{url}`: the collection and its models |
| POST | `/imports/collections` | `{url, model_ids, keep_in_sync, name?}`: create the collection and start importing |
| GET | `/imports/collections/{job_id}` | Progress of an import or sync |
| GET | `/collections/{collection_id}/source` | Where it came from and its sync state (owner or admin) |
| PATCH | `/collections/{collection_id}/source` | `{keep_in_sync}` (owner or admin) |
| POST | `/collections/{collection_id}/source/sync` | Sync now (owner or admin) |
| GET | `/collection-syncs` | Imported collections, the next to sync first, with when they're due |
| GET | `/collection-syncs/runs/{run_id}` | One collection import or sync (kept after the collection is deleted) |
| GET | `/sync/history` | Library and collection runs together, newest first |

### Duplicates

Found by file hash, nothing is changed until you pick one to keep. Project groups are projects
whose model files are the same, or at least 80% the same. Shared files are the same file in
projects that aren't copies of each other (shown for reference, no action). Files are never
deduplicated on disk.

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/duplicates` | Project groups (suggested keeper first) and shared files, biggest first, with reclaimable bytes |
| POST | `/duplicates/resolve` | `{keep_id, remove_ids, remove: "trash" \| "keep_files"}`: merge the others' tags, collections (every user's) and favourites into the kept project (and description, source and cover where it has none), then trash them or remove them from LiMa |
| POST | `/duplicates/dismiss` | `{key}`: hide a group as "not duplicates" until it changes |
| DELETE | `/duplicates/dismissed` | Show every hidden group again |

### Metadata backup

Backups are JSON (`format: "lima-metadata"`, `version: 2`) keyed by project folder, with file
hashes so renamed folders can be matched. Restores replace names, descriptions, covers and
sources, and add tags, collections and favourites (nothing is removed). Collections, their
memberships and their sources carry the owner's `owner` (a username) and collections a
`visibility`; Favourites are listed per owner. Users and passwords are never in a backup. On
restore, a collection whose owner this server doesn't have goes to the admin doing the restore,
and so does every collection of a version 1 backup (shared). Version 1 files still restore. Ignored folders in the
backup are ignored again, and dropped from the index if a sync had brought them back.
Imported collections come back with their sync settings and what sync knew about each model,
and duplicate groups marked "not duplicates" stay hidden (both are stored by folder, so they
survive a rebuilt database). `created_by` and `deleted_by` are not part of backups.

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/metadata/export` | Download all metadata as JSON |
| POST | `/metadata/restore` | Restore from an uploaded backup (`?dry_run=true` previews) |
| GET | `/metadata/backups` | Stored backups, folder and schedule |
| POST | `/metadata/backups` | Write a backup now |
| GET | `/metadata/backups/{name}` | Download a stored backup |
| POST | `/metadata/backups/{name}/restore` | Restore a stored backup (`?dry_run=true` previews) |

### MCP

Served outside `/api`, for AI assistants (see the [README](../README.md#use-lima-from-an-ai-assistant-mcp)).

| Method | Path | Purpose |
|--------|------|---------|
| POST | `/mcp` | One JSON-RPC 2.0 message of the [Model Context Protocol](https://modelcontextprotocol.io) (streamable HTTP transport). Read-only tools that call the routes above as the token's user. Answers with JSON, or `202` for a notification; there are no sessions and no event stream |

### Files

Served outside `/api`, straight from disk.

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/media/library/{folder}/{file}` | A project file from the library |
| GET | `/media/thumbs/{project_id}/{asset_id}.jpg` | Generated thumbnail: images downscaled; models (3MF/STL/OBJ) use the slicer's embedded picture or a render |

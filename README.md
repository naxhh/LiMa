<img src="docs/brand/logo-accent.svg" alt="" width="96" align="right" />

# LiMa: Library Index for Model Assets

LiMa is a self-hosted library for 3D models and the files around them.

Point it at folders you already have, or upload new models. LiMa indexes them and adds fast
search, tags, collections, previews and imports. Your files stay in normal folders on disk, and
LiMa never renames or changes them. Metadata lives in a separate SQLite database that you can
back up.

It is built for people who want a private, long-lived home for their models without the social
feed of Printables, Thingiverse or MakerWorld.

![The LiMa library page](docs/images/library.png)

## What it does

- **Indexes folders you already have.** Drop a folder into the library and sync it. LiMa builds
  the project list from what is on disk and keeps it up to date.
- **Keeps your files untouched.** The filesystem is the source of truth. Names, tags,
  collections and covers live in the database, not inside your files.
- **Fast browsing and search.** Search by name, tag, collection, format, source and more.
  Filter the library and sort it by newest, name, size or file count.
- **Tags, collections and favourites.** Organise models the way you think about them.
- **Uploads that survive big files.** Drag and drop files or folders. Large uploads are
  resumable, and zip files can be extracted while keeping their folders.
- **3D previews and thumbnails.** STL, OBJ and 3MF models get a preview. Images and models are
  shown as cards, and models can be opened in Bambu Studio, OrcaSlicer or PrusaSlicer.
- **Import from public sites.** Paste a model page from Printables, MakerWorld or Thingiverse
  and LiMa reads its name, description, tags, images and files. Pick what to download and it
  becomes a normal project.
- **Import and sync collections.** Paste a public collection URL and LiMa imports the models you
  choose into a new collection. Turn on **Keep in sync** to pick up models added upstream and
  drop the ones removed upstream, on a schedule or with the Sync button.
- **Duplicate detection.** Find projects that contain the same models and merge the one you
  want to keep.
- **Users and roles.** Every request needs a session. Admins add users and give each the role
  `viewer`, `member` or `admin`. See [Signing in](#signing-in) and [Users and roles](#users-and-roles).
- **Trash and backups.** Deleted projects go to a trash folder first. Metadata can be backed up
  and restored from the Sync page.
- **API first.** A typed HTTP API with Swagger UI at `/docs` and the OpenAPI document at
  `/openapi.json`.

LiMa is still early in development. Keep your own backups and do not treat it as the only copy
of anything important.

## Importing from public sites

LiMa can import a single model or a whole collection from:

- **Printables** — `printables.com/model/...` and `printables.com/@user/collections/...`
- **MakerWorld** — `makerworld.com/.../models/...` and `makerworld.com/.../collections/...`
- **Thingiverse** — `thingiverse.com/thing:...` and `thingiverse.com/user/collections/...`

Use **New → Import from URL** and paste the page address. LiMa previews the name, description,
tags, images and files before downloading anything. Imported models become normal projects, and
models already in your library (matched by their source URL) are linked instead of downloaded
twice.

For collections, LiMa creates a collection and imports the models you tick. With **Keep in
sync** on, it checks the collection again later: models added upstream are imported, models
removed upstream go to the trash (or only leave the collection if they were already in your
library), and models you unticked or deleted are never brought back. The check runs every
`LIMA_COLLECTION_SYNC_HOURS` hours (default 12), or right away from **Sync → Sync collections**.

Two integrations need credentials:

- **Thingiverse** needs an app token in `LIMA_THINGIVERSE_TOKEN`. Create one at
  <https://www.thingiverse.com/apps/create>.
- **MakerWorld** downloads may need a Bambu account. Sign in from the import dialog or paste the
  `token` cookie from makerworld.com.

## Run it with Docker

You need Docker with the Compose plugin.

```bash
git clone https://github.com/naxhh/LiMa.git
cd LiMa

mkdir -p data/library data/state
docker compose up -d --build
```

Open <http://localhost:6767>.

The included [`docker-compose.yml`](./docker-compose.yml) mounts two folders:

| Path | What it holds |
|------|---------------|
| `./data/library` | Your model library, one folder per project. LiMa reads and writes here. |
| `./data/state` | Database, thumbnails, staged uploads and metadata backups. |

Put existing model folders under `data/library/` before the first start, or use the UI to upload
new ones. To expose LiMa on another port, change `"6767:6767"` to `"8080:6767"`.

The compose file builds the image from the Dockerfile in this repository. If you already have an
image, replace `build: .` with your `image:` line.

## Configuration

All settings are environment variables. The defaults are fine for a first run.

| Variable | Default | Description |
|----------|---------|-------------|
| `LIMA_SERVER_PORT` | `6767` | Port the server listens on. |
| `LIMA_DATA_DIR` | `data` | Base folder for the library and state. |
| `LIMA_LIBRARY_DIR` | `$LIMA_DATA_DIR/library` | Model library, one folder per project. |
| `LIMA_STATE_DIR` | `$LIMA_DATA_DIR/state` | Database, uploads, thumbnails and backups. |
| `LIMA_DATABASE_URL` | `sqlite:$LIMA_STATE_DIR/lima.db?mode=rwc` | Database location. |
| `LIMA_UI_DIR` | `ui/dist` | Built web UI to serve at `/`. |
| `LIMA_UPLOAD_MAX_BYTES` | `21474836480` (20 GiB) | Largest accepted resumable upload. |
| `LIMA_WATCHER` | `true` | Watch the library and sync changes automatically. Set `false` to disable. |
| `LIMA_BACKUP_DIR` | `$LIMA_STATE_DIR/backups` | Where metadata backups are written. |
| `LIMA_BACKUP_INTERVAL_HOURS` | `24` | Hours between automatic backups. `0` disables them. |
| `LIMA_BACKUP_KEEP` | `7` | Number of backup files to keep. |
| `LIMA_TRASH_DAYS` | `30` | Days deleted projects stay in `<library>/.lima-trash/`. `0` makes deletes final. |
| `LIMA_COLLECTION_SYNC_HOURS` | `12` | Hours between checks of imported collections. `0` only syncs when you press Sync. |
| `LIMA_THINGIVERSE_TOKEN` | empty | Thingiverse app token, needed for Thingiverse imports. |
| `LIMA_ADMIN_PASSWORD` | empty | First password of the `admin` user, at least 10 characters. Read only the first time the password is set, never logged. |

## Signing in

LiMa always asks for a login. The first start creates the `admin` user and prints a random
password **once** in the server log:

```
LiMa created the account "admin".

  password: ...
```

Find it with `docker compose logs lima`. You are asked to choose a new password when you sign
in. To pick the first password yourself, set `LIMA_ADMIN_PASSWORD` (at least 10 characters)
before the first start; it is used only to set that first password, and is ignored once a
password exists. You still change it at first sign in.

Lost a password? Run this next to the running server and sign in with the one it prints:

```bash
docker compose exec lima lima-server reset-password admin
```

It sets a new random password, signs that user out everywhere and asks for another change at
the next sign in. Sessions last 30 days after their last use.

**Behind a reverse proxy**, terminate HTTPS there and send `X-Forwarded-Proto` (so the session
cookie is marked `Secure`) and the original `Host` (or `X-Forwarded-Host`). Requests that
change data must carry an `Origin` that matches that host, which browsers do on their own.
Sign-in attempts are throttled per username and address; behind a proxy the address is the last
`X-Forwarded-For` entry, so make sure the proxy sets it.

## Users and roles

Admins manage people on the **Users** page (`/admin/users`), linked from the Profile page (click your name on Admin > Sync). A new user gets a random
temporary password, shown to the admin once; they choose their own at first sign in. Users are
never deleted, only disabled, which signs them out at once. The last active admin can't be
disabled or demoted, and an admin can't disable or demote themselves.

| | viewer | member | admin |
|---|:---:|:---:|:---:|
| Browse, search, stats, download, preview | yes | yes | yes |
| Favourites | yes | yes | yes |
| Create and edit projects, tags and collections; import from URLs; upload | no | yes | yes |
| Delete a project or file **to the trash**; restore; resolve duplicates | no | yes | yes |
| Empty the trash, delete for good (also any delete while `LIMA_TRASH_DAYS=0`), remove a project from LiMa but keep its files | no | no | yes |
| Merge or delete tags | no | no | yes |
| Sync, ignored folders, collection sync history | no | no | yes |
| Metadata backups and restore, Bambu login | no | no | yes |
| Users, `/docs` and `/openapi.json` | no | no | yes |

Roles are checked on the server for every request, and read from the database each time: a role
change or a disabled account applies to sessions that are already open. The web UI hides what a
role can't do. Imports and syncs started in the UI can only be followed by the user who started
them (and admins).

Collections and favourites are still shared by everyone for now; per-user collections come
later.

## Metadata backup and restore

Files on disk are the source of truth. Names, descriptions, covers, tags, collections and
favourites live only in the database, so LiMa writes a JSON backup to `LIMA_BACKUP_DIR` every
day.

The **Sync → Backups** page can back up now, download an export and restore. To recover after
losing the database: start LiMa, run a sync so the projects exist again, then restore the latest
backup. Projects are matched by folder; a folder renamed since the backup is matched by its
files' hashes.

Put the backup folder on a different disk than the database when possible.

## Development

Building, testing and running the UI and server from source is described in
[CONTRIBUTING.md](./CONTRIBUTING.md).

More documentation lives in [`docs/`](./docs/): the [API summary](./docs/API.md),
[backend brief](./docs/BRIEF.md), [frontend notes](./docs/FRONTEND.md) and
[slicer integration notes](./docs/SLICERS.md).

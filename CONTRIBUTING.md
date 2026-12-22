# Contributing to LiMa

Thanks for taking a look. This file covers running, building and testing LiMa from source.
For what the project is and how to deploy it, see the [README](./README.md).

## What you need

- **Rust** stable (the workspace uses edition 2024)
- **Node.js** 22 or newer
- **pnpm** 10 or newer
- Optional: `cargo-watch` for the dev script, `sqlx-cli` for migrations, Docker for images, `cargo-nextest` for the tests

## Run everything

```bash
./scripts/dev.sh
```

This starts:

- the server with `cargo watch`, rebuilt on change, on <http://localhost:6767>
- the Vite UI with hot reload on <http://localhost:5173> (bound to `0.0.0.0`)

Vite proxies `/api` and `/media` to the server. Running the script again replaces the previous
instance. Open <http://localhost:5173>.

## Run the server only

```bash
cargo run -p lima-server
```

Or with rebuilds:

```bash
cargo watch -x "run -p lima-server"
```

The library defaults to `data/library` and state (database, thumbnails, uploads) to
`data/state`. Missing folders are created on start. See the [README](./README.md#configuration)
for the environment variables that change these paths.

## Run the UI only

```bash
cd ui
pnpm install
pnpm dev
```

The dev server proxies to a server on `localhost:6767`.

## Build

```bash
# server
cargo build --release -p lima-server

# UI
cd ui
pnpm build
```

The built UI is written to `ui/dist` and served by the server at `/`.

## Tests and checks

```bash
cargo install cargo-nextest --locked   # once

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace          # --profile unit or --profile integration for one tier

cd ui
pnpm exec tsc -b
pnpm lint
pnpm test                              # unit and component tests (vitest); pnpm test:watch while you work
pnpm build

cd ../extension
pnpm typecheck
pnpm lint
pnpm lint:firefox
pnpm test
pnpm test:e2e       # Chromium with the extension loaded (playwright install chromium once)
```

CI runs all of this on every pull request, plus the extension, the visual tests and a Docker build.
[docs/TESTING.md](./docs/TESTING.md) has the test tiers, the CI job names and how to add a required
check.

A PR that claims something got faster or lighter should show it: `scripts/bench.sh` compares your
working tree with `origin/main` on this machine (never in CI) and prints a markdown table to paste in
the PR description. See [Benchmarks](./docs/TESTING.md#benchmarks).

## Releasing

Releases are cut by pushing tags: a release candidate (`v0.5.0-rc.1`) runs the whole suite and
publishes the candidate image, and the final tag (`v0.5.0`) on the same commit promotes that very
image. The extension works the same way with `extension-v*` tags. The steps, the manual checklist and
how to dry-run the pipeline are in [docs/RELEASING.md](./docs/RELEASING.md).

## API types and OpenAPI

The server's OpenAPI document is committed as `docs/openapi.json`, and the API types in
`ui/src/gen/openapi.ts` and `extension/src/gen/openapi.ts` are generated from it. After any change to
a route or to an API type, regenerate all three (no running server or login needed):

```bash
UPDATE_OPENAPI=1 cargo test -p lima-server openapi::snapshot_matches_the_server
(cd ui && pnpm gen:api)
(cd extension && pnpm gen:api)
```

Commit the three results. CI fails if the snapshot differs from the server (`backend-integration`) or
if a generated file differs from the snapshot (`contract`).

`pnpm gen:api` reads `docs/openapi.json` by default; set `OPENAPI_JSON` to a file or a URL to read
another document. The document is served at `/openapi.json` for a signed-in admin.

It is browsable at `/docs` (signed in as an admin).

Every API route needs a role. Add a new route to one of the three groups in `crates/server/src/app.rs` (anyone signed in, members, admins) and to the table in `crates/server/src/tests/roles.rs`; the test fails for a route that is missing there.

## Database

Migrations live in `migrations/`.

```bash
sqlx migrate add _name_
sqlx migrate run
```

Useful SQLite commands:

```bash
sqlite3 data/state/lima.db ".tables"
sqlite3 data/state/lima.db ".schema projects"
```

## Docker

```bash
docker compose up -d --build
```

The image is built in three stages: the Vite UI, the Rust server, and a small Debian runtime.
The compose file mounts `./data/library` and `./data/state`.

## Project layout

| Path | What lives there |
|------|------------------|
| `crates/server` | Axum HTTP API, routes, sessions and sign-in, static media. |
| `crates/db` | SQL queries and database models. |
| `crates/indexer` | Filesystem sync, hashing, thumbnails and preview meshes. |
| `crates/domain` | Shared models and configuration. |
| `crates/importers` | Printables, MakerWorld and Thingiverse imports. |
| `crates/mcp` | Read-only MCP server (stdio) that calls the HTTP API with an API token. |
| `ui` | React + TypeScript single-page UI. |
| `extension` | Chrome and Firefox extension that imports the current model page ([README](./extension/README.md)). |
| `migrations` | SQLx migrations. |
| `docs` | API, backend and frontend notes. |

## Notes

- The filesystem is the source of truth. Metadata belongs in the database, not in users' files.
- Do not change files in the library unless the feature is an upload or an explicit delete.
- Keep the API documented in `docs/API.md` and through the OpenAPI annotations.

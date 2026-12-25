# Testing

How LiMa is tested, where each layer runs, and how to run it yourself. A layer that does not exist
yet is marked **planned, phase Pn**.

## Environments

| Environment | When | What it does |
|-------------|------|--------------|
| **Dev** | Your machine | Any tier can be run. Nothing is enforced locally: no hooks, no retries. |
| **CI** | Every pull request and every push to `main` | Runs everything, with no path filters. Every job is a required check. |
| **Release** | A release-candidate tag (`v1.2.3-rc.1`, see [`release.yml`](../.github/workflows/release.yml)) | The widest run: everything CI runs, with more browsers and widths, plus the upgrade test, the full audit and the live canary. Then the very same image is promoted. |

## Tiers by environment

"Optional" in Dev means you can run it but nothing requires it.

| Layer | Dev | CI | Release | Status |
|-------|-----|----|---------|--------|
| Backend static (fmt, clippy) | yes | yes | yes | exists |
| Backend unit | yes | yes | yes | exists |
| Backend integration | yes | yes | yes | exists |
| Backend system (built image as a process) | optional | yes | yes | exists |
| Backend upgrade (old data into the new image) | - | - | yes (`scripts/system/upgrade.sh`) | exists |
| Contract (API vs OpenAPI vs UI types) | yes | yes | yes | exists |
| UI static (tsc, eslint) | yes | yes | yes | exists |
| UI unit and component | yes | yes | yes | exists |
| UI visual | optional | Chromium 1440 + 390 | Chromium + Firefox at 390, 768, 1024, 1440 | exists |
| UI flows against the real image | optional | Chromium | + Firefox and multiple widths | exists |
| Extension static, unit and component | yes | yes | yes | exists |
| Extension Chromium integration | optional | yes | yes | exists |
| Extension visual (popup, options) | optional | Chromium | Chromium | exists |
| Dependency audit | - | PRs that change a lockfile | rc blocks on it | exists (`audit`) |
| Benchmarks (speed, memory) | on demand (`scripts/bench.sh`) | - | - | exists, see [below](#benchmarks) |
| Live canary (real Printables, MakerWorld...) | - | - | rc report-only, manual dispatch | exists, see [below](#dependency-audit-and-live-canary) |

Firefox has no integration test: Playwright cannot load Firefox WebExtensions (it has no supported
way to install one into Firefox). Firefox is covered by `web-ext lint` on the Firefox build in CI,
and a manual Firefox check of the extension is part of the [release checklist](./RELEASING.md#manual-checklist).

Anything that depends on user state (a login or a session on Printables, MakerWorld or Thingiverse)
is **dev-only, never CI**: the extension reads the user's login cookies, and a CI run has none.
Those flows are tried by hand in a real browser, and a PR that changes `extension/**` has to say so
(its description has a checkbox for it). PR CI makes **no network calls to the third-party sites**:
it uses the saved fixtures in `extension/test/fixtures/`.

## Backend tiers

The backend is tested with [cargo-nextest](https://nexte.st). Install it once:

```bash
cargo install cargo-nextest --locked
```

| Tier | What it is | Dev command |
|------|------------|-------------|
| static | `rustfmt` and `clippy` | `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` |
| unit | Every test outside the server's in-process API tests, including the `crates/db/tests/*_upgrade.rs` migration tests | `cargo nextest run --workspace --profile unit` |
| integration | The server's API tests in `crates/server/src/tests/*`: they drive the real router in-process over a temporary database | `cargo nextest run --workspace --profile integration` |

Both tiers together are exactly what `cargo test --workspace` runs; plain `cargo nextest run
--workspace` runs both at once. (nextest does not run doctests; the workspace has none.)

The split lives in [`.config/nextest.toml`](../.config/nextest.toml) as filtersets:

- `integration`: `package(lima-server) & test(/^tests::/)`
- `unit`: `not (package(lima-server) & test(/^tests::/))`

So a new API test goes in `crates/server/src/tests/` and is integration automatically; anything
else is unit.

### Retries and flaky tests

Dev never retries. CI uses the `ci-unit` and `ci-integration` profiles (they inherit `unit` and
`integration`): unit tests get 0 retries, integration tests up to 2. A test that fails and then
passes is **flaky**: it does not turn the PR red, but it is listed under "Flaky tests" in the job
summary of `backend-unit` or `backend-integration`. Treat that list as a to-do: fix the test or
quarantine it. JUnit XML is uploaded as an artifact of each job.

## Contract

`docs/openapi.json` is a committed snapshot of the server's OpenAPI document, and the UI and
extension API types (`src/gen/openapi.ts`) are generated from it. Two checks keep the chain honest
without a running server or a login:

- The `tests::openapi::snapshot_matches_the_server` test (integration tier) fails when the server's
  document differs from the snapshot.
- The `contract` job regenerates both TypeScript files from the snapshot and fails if they changed.

After any API change, regenerate everything with one command:

```bash
UPDATE_OPENAPI=1 cargo test -p lima-server openapi::snapshot_matches_the_server \
  && (cd ui && pnpm gen:api) && (cd extension && pnpm gen:api)
```

## UI and extension

```bash
cd ui
pnpm install
pnpm exec tsc -b
pnpm lint
pnpm test                 # unit and component tests (vitest + jsdom); pnpm test:watch while you work
pnpm test:visual          # optional, runs the visual suite in the CI Playwright image (see ui/README.md)

cd extension
pnpm install
pnpm typecheck
pnpm lint                 # eslint
pnpm lint:firefox         # builds the Firefox output and runs web-ext lint on it
pnpm test                 # unit and component tests
pnpm exec playwright install chromium   # once
pnpm test:e2e             # Chromium integration (builds the extension first)
pnpm test:visual          # popup and options screenshots, in the CI Playwright image
```

## System tier and UI flows

Both run against the real Docker image, as a running process, and need docker or podman.

```bash
docker build -t lima:dev .

scripts/system/run.sh lima:dev          # smoke test, about 30 seconds, throwaway volumes
scripts/system/run.sh lima:dev seed     # or the two halves, on volumes you name (see the script header)
scripts/system/run.sh lima:dev verify

docker run -d --name lima-flows -p 6767:6767 -e LIMA_ADMIN_PASSWORD=flows-first-password lima:dev
cd ui
pnpm exec playwright install chromium   # once
LIMA_URL=http://127.0.0.1:6767 LIMA_ADMIN_PASSWORD=flows-first-password pnpm test:flows
```

**System smoke** (`scripts/system/run.sh <image> [smoke|seed|verify]`, bash and curl). `smoke` starts
the image on empty volumes and checks: `/api/health` and the served UI; signing in as the admin with
`LIMA_ADMIN_PASSWORD` and the forced password change; creating a project and uploading two files with
tus; a collection; a container restart on the same volumes (the server shuts down on SIGTERM with exit code 0 within seconds, not killed; the data and the new password survive,
the files are served byte for byte, the project has a thumbnail); a folder dropped into the library
being picked up by the watcher, and its model getting a rendered thumbnail. `seed` and `verify` are
the first and the middle part of that, with fixed names (documented at the top of the script) so the
release upgrade test can seed an old image with the old release's copy of the script and verify the
new image with the new one.

**UI flows** (`ui/flows`, `ui/playwright.flows.config.ts`) drive the UI of a server that is already
running (`LIMA_URL`, no `webServer`) and assert behaviour, not pixels. They sign in once as the admin
(`LIMA_ADMIN_PASSWORD` is the server's first password; the first run changes it to
`LIMA_ADMIN_NEW_PASSWORD`, `flows-admin-password-2` by default, and later runs use that), seed data
through the API where that is faster, and name everything with a random suffix, so they run in
parallel and against a server that keeps its data. The flows: `01-sign-in` (with the forced password
change), `02-create-project`, `03-upload-files` (tus), `04-viewer` (WebGL canvas is not blank),
`05-tag-and-search`, `06-collection`, `07-delete-restore`, `08-command-palette`, `09-phone`, `10-preferences`. Chromium
runs with software GL (`--use-angle=swiftshader`), so the viewer works without a GPU.
`FLOWS_MODE=release pnpm test:flows` (`pnpm test:flows:release`) also runs Firefox (the viewer flow
skips itself in a Firefox without WebGL) and widths 1440, 1024, 768 and 390.

## UI unit and component tests

[vitest](https://vitest.dev) with jsdom and Testing Library, configured in `ui/vitest.config.ts`.
Tests live next to the code as `ui/src/**/*.test.{ts,tsx}` (the Playwright files under `ui/e2e` are
never picked up). `tsc -b` and `pnpm lint` check them like any other source, and `vite build` does
not ship them.

- Pure logic in `ui/src/lib` is tested directly. Hooks use `renderHook`.
- Components are rendered with `renderApp` from `src/test/render.tsx`, which adds the query cache,
  a router and a signed-in user of the role you pick.
- The network is mocked at `fetch` only, with `mockApi` from `src/test/api.ts`. A request nobody
  routed answers 404, so a test notices a call it did not expect.
- Assert what a user or a caller depends on: what is shown, what request is sent, what a key does.
  No snapshot tests.

### Component blind spots

jsdom has no layout, no WebGL and no real file system. These cannot be tested at component level
and are covered somewhere else:

| Not testable at component level | Covered by |
|---------------------------------|------------|
| The WebGL model viewer (`model-viewer-canvas.tsx`) | Flow `04-viewer`: the canvas is not one flat colour |
| CSS layout, overflow and the responsive nav | `ui/e2e/layout.spec.ts` and flow `09-phone` (bottom nav, no sideways scroll) |
| The virtualised grid (`react-virtual` needs real measurements) | Visual regression and the library flows (`02-create-project`, `05-tag-and-search`, `07-delete-restore`) |
| Real file inputs, the dropzone and tus uploads | Flows `02-create-project` and `03-upload-files` |
| The command palette and shortcuts (focus and key handling in a real browser) | Component test in `search-palette.test.tsx`, plus flow `08-command-palette` |

The rule: a pull request that adds a component with something jsdom cannot test adds a row to this
table and a flow that covers it. Mark a flow that does not exist yet "planned".

## Extension tests

| Layer | What it covers | Where |
|-------|----------------|-------|
| static | `tsc`, eslint (typescript-eslint, react-hooks), `web-ext lint` on the Firefox build (a small allow-list of known harmless warnings, each with its reason, in `scripts/lint-firefox.mjs`) | `pnpm typecheck`, `pnpm lint`, `pnpm lint:firefox` |
| unit | The Lima client, the import logic, per-address API tokens (`src/lib/*.test.ts`, `test/settings.test.ts`) | `pnpm test` |
| component | The popup, the options page and the in-page button in jsdom with Testing Library, against a fake browser and `test/mock-lima.ts`, a stand-in Lima with accounts, API tokens and roles | `pnpm test` (`test/*.test.tsx`) |

The extension does not read the third-party sites: it sends the page address to Lima and Lima reads
the site. So the fixtures (`extension/test/fixtures/<site>/`) are Lima's answers (`lookup.json`,
`preview.json`) for one public model per site, plus a stand-in `page.html`. They are small and
anonymous, and the recorder (manual, never run by CI) rewrites them from a Lima that can reach the
internet:

```bash
cd extension
LIMA_URL=http://localhost:6767 LIMA_TOKEN=lima_… node scripts/record-fixtures.mjs
```

See [extension/README.md](../extension/README.md#tests) for what it records and scrubs.

### Extension integration

Playwright (`extension/playwright.config.ts`, specs in `extension/e2e/`) launches Chromium with the
built extension loaded (a persistent context, `--load-extension`, `channel: 'chromium'` for the
headless mode that runs extensions). `pnpm build:e2e` builds it and makes one change to the manifest
copy it tests: the optional host permissions become granted ones, because the real permission prompt
cannot be clicked by a test. Everything else is the real build.

- The three sites are served from `extension/test/fixtures/<site>/page.html` through `context.route`,
  their images are one local picture, and **any other request is aborted** and fails the test.
- Lima is `test/mock-lima.ts` behind a real local HTTP port (the background service worker's
  requests cannot be routed by Playwright). It has accounts, API tokens and roles, and records what
  the extension sent, typed from `src/gen/openapi.ts`.
- `e2e/import.spec.ts`: the in-page button on each site (import with the saved defaults, the
  Printables and Bambu login headers, a model already in the library, Thingiverse's refusal), the
  API-token states (no token, revoked, a viewer, a Lima without accounts), the popup importing a
  pasted link, and signing in with a token on the options page. Fake login cookies stand in for the
  user's login; the real ones are tried by hand (see above).
- `pnpm test:e2e` runs on the host with your own Chromium. CI runs the whole config in the pinned
  Playwright image, as the `extension-integration` job.

### Extension visual regression

`e2e/visual.spec.ts` takes screenshots of the popup (first run, no token, nothing to import, a model
with and without a login, a model already in the library, a refusal) and of the options page (first
run, signed in, a bad token) against the PNGs in `extension/e2e/__screenshots__/`. It follows the
rules of [ui/e2e/README.md](../ui/e2e/README.md): Lima mocked with fixed data on a fixed port, the
clock frozen, one local picture for every image, the fonts shipped in the extension, baselines made
in the pinned Playwright image (`pnpm test:visual`, which runs `scripts/e2e.sh`), committed, normal
mode only (Chromium, the popup at its own 380px width, the options page at 800px). Update them
with `pnpm test:visual:update` and read the diff. There is no release-mode matrix: the extension has
no responsive layout to cover. They run inside the `extension-integration` job, so a screenshot
change fails that check.

## CI jobs

CI is a handful of workflows. Each row is a job and, once the PR is open, a status check.

| Check name | Workflow | What it runs |
|------------|----------|--------------|
| `backend-static` | `ci.yml` | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` |
| `backend-unit` | `ci.yml` | nextest profile `ci-unit` |
| `backend-integration` | `ci.yml` | nextest profile `ci-integration` |
| `ui-static` | `ci.yml` | `pnpm install --frozen-lockfile`, `pnpm exec tsc -b`, `pnpm lint` in `ui/` |
| `ui-unit` | `ci.yml` | `pnpm test` in `ui/`: unit and component tests |
| `contract` | `ci.yml` | `pnpm gen:api` in `ui/` and `extension/` from `docs/openapi.json`, then `git diff --exit-code` on the two generated files |
| `system` | `ci.yml` | Aggregate of `system-image` (builds the image once; a Dockerfile that stops building fails here, so there is no separate build-only job), `system-smoke` (`scripts/system/run.sh` on that image) and `system-flows` (a container of it plus `pnpm test:flows` in Chromium). The last two run in parallel. Only `system` is a required check; it fails if any of the three did |
| `build` | `extension.yml` | Extension typecheck, eslint, `web-ext lint` on the Firefox build, unit and component tests, and both zips (the job is named `build`, so that is its check name) |
| `extension-integration` | `extension.yml` | Extension Chromium integration and popup/options visual regression, in the pinned Playwright image |
| `extension-pr-checklist` | `extension.yml` | On a PR that changes the extension's code, the description must have the login-flow box ticked; passes on everything else (see below) |
| `visual` | `visual.yml` | Visual regression, Chromium at 1440 and 390 |
| `audit` | `ci.yml` | Dependency audit of the lockfiles the PR changes (see below); passes at once when it changes none |

### Extension PR checklist

[`.github/pull_request_template.md`](../.github/pull_request_template.md) has the line

    - [ ] If this changes `extension/**`: I tried the login-dependent import flows by hand in a real browser.

`extension-pr-checklist` lists the files of the PR through the API and, if any is extension code
(or was moved out of it), requires that exact line to be ticked in the description. Extension code
is the TypeScript and JavaScript under `extension/src/` and `extension/wxt.config.ts` (it writes the
manifest). Tests (`*.test.*`, `*.spec.*`), the generated `src/gen/` types, styles, and everything
outside `src/` (README, scripts, e2e, store listing, lockfile) do not count. It always runs
(no path filter) and passes trivially when no extension code changed and on pushes. The line is matched
whole and must appear exactly once outside code blocks and HTML comments, so other text in the
description cannot satisfy it (`scripts/ci/extension-checklist.py`; its tests are
`python3 -m unittest scripts/ci/test_extension_checklist.py`). The job re-runs when the description
is edited. Ticking the box is a statement that a person did it: CI cannot, since those flows need a
real MakerWorld or Printables login.

`publish-nightly` (in `ci.yml`) is not a check: on a push to `main` it waits for every job above,
including the extension and visual runs on that commit, and only then publishes the image.

`release.yml` and `extension-release.yml` are not checks either: they run on release tags (and as a
dry run on a PR that changes the release files, or by hand), and **call** `ci.yml`, `visual.yml` and
`extension.yml`, so the jobs above are the same ones a release runs. See [RELEASING.md](./RELEASING.md).

## Dependency audit and live canary

**Audit** (`scripts/ci/audit.sh`): `cargo audit` for `Cargo.lock` and `pnpm audit --prod` for `ui/` and
`extension/` (high and critical fail). The `audit` job in `ci.yml` always runs, with no path filter,
and decides inside the job: on a PR it diffs against the base branch and audits only the lockfiles
that changed (nothing changed, nothing to audit, it passes); a release candidate and the
`Dependency audit` workflow (manual) audit everything. An advisory that cannot be fixed yet is
ignored in [`.cargo/audit.toml`](../.cargo/audit.toml), each with its id and the reason; there is no
ignore list for pnpm. Run it yourself with `scripts/ci/audit.sh` (needs `cargo install cargo-audit`).

**Canary** (`canary.yml`, manual or called by the release candidate): imports the models listed in
[`crates/importers/canary-urls.txt`](../crates/importers/canary-urls.txt) from the real sites and checks
the parsed result has a name, an author, images and files. Run it yourself with
`cargo run -p lima-importers --example canary`. Thingiverse needs an app token: set the optional
repository secret `THINGIVERSE_TOKEN` (the example reads `LIMA_THINGIVERSE_TOKEN`); without it that
model is skipped and the summary says so. Inside a release candidate it only reports: a failure
is a warning, never a red run.

## Benchmarks

On-demand speed and memory benchmarks, to show that a change made something faster or lighter (or
did not make it slower or heavier). They run **only on your machine**, through `scripts/bench.sh`:
there is no workflow for them, not even a manual one, and CI and releases never run them. The
`crates/bench` crate holds only `harness = false` bench targets, so `cargo test`, nextest and the
tiers above neither build nor run them. `cargo clippy --all-targets` (the `backend-static` job)
does compile them, so they cannot rot.

```bash
scripts/bench.sh                      # your working tree vs origin/main, 3 rounds
scripts/bench.sh --quick              # 1 round: faster, and the speed verdicts are only indicative
scripts/bench.sh --base v0.4.0        # compare against another ref
scripts/bench.sh indexer/mesh         # only the cases whose id matches this regex
scripts/bench.sh --quick 'indexer/(hash|archive)'
```

It prints markdown tables (speed, then memory) and saves them to `target/bench-results/report.md`.
**A PR that claims a speed or memory change pastes the table in its description.** That is a
convention; nothing in CI checks it.

### Cases

A case id is `<crate>/<area>/<case>`, the same for speed and memory, for example
`indexer/thumbnail/jpeg-24mp-progressive` or `indexer/mesh/3mf-4m-tris`. The filter is a regex
matched anywhere in the id. Today the cases cover:

- the indexer, in `common/indexer.rs`: thumbnails (progressive and baseline JPEG, PNG), model meshes
  and previews (STL, dense 3MF at 1M and 4M triangles, OBJ), the preview mesh build and encode,
  hashing, and zip listing and extraction;
- the library scan, in `common/scan.rs` (`indexer/scan/...`): the first scan of a library of 1,000
  projects with 5 small files each, into an empty database, and a rescan of it with nothing changed.
  The models are STEP files, which have no preview to render, so the scan is not dominated by what
  the `indexer/preview` cases already measure. Each run copies an empty migrated database and opens
  it, which is part of what is measured. `indexer/scan/library-8x2m-tri-3mf` scans 8 projects that
  each hold a dense 3MF (2M triangles), so the previews of many big models are rendered at once: it
  is the one that shows how much memory a scan needs;
- the library queries, in `common/db.rs` (`db/query/...`), over a database of 10,000 projects with
  tags and collections: `list_projects` (a plain page, filtered by a tag and a collection, and one
  page per sort: created, name, modified, size, files), `search_projects` (a text search), the
  library totals, the duplicates report, the "is this already in the library" check of an import
  and the metadata export. The last three use a copy of the database with every file hashed and
  1,000 pairs of duplicate projects. The setup opens a copy and warms the connection, so a run is
  just the query.

**Fixtures** are generated the first time they are needed, deterministically (fixed seed), into
`target/bench-fixtures/` (about 400 MB) and reused afterwards. A fixture is a file, or a folder (the
library). Nothing large is committed. Delete the folder to regenerate; bump `VERSION` in
`crates/bench/benches/common/fixtures.rs` when a generator changes, or when a migration changes the
tables the database fixture fills (its schema is the one that was current when it was generated).

**Real files**: `LIMA_BENCH_CORPUS=/path/to/folder scripts/bench.sh` also benchmarks every image,
model, zip and file found under that folder, as `indexer/<area>/corpus:<relative path>`
(`indexer/thumbnail/corpus:photos/a.jpg`). Files that fail are skipped. Unset, nothing changes.

**Adding a case**: in `crates/bench/benches/common/`, register a `Fixture` (a name and a function
that writes the file or folder) and a case with `case("<crate>/<area>/<case>", &FIXTURE, setup)`, in the
`cases()` of a module listed in `all()` (`common/mod.rs`). The setup returns the closure to measure;
anything not worth measuring (loading an input) goes in the setup. Both targets pick it up.

### How the comparison works

- The base ref is built in a temporary git worktree under `target/`, which shares the cargo target
  dir with your working tree (so dependencies are compiled once). Your working tree's
  `crates/bench` is copied over the base, and added to its workspace if needed, so both sides run
  the very same benchmarks even when the base predates them. The base keeps its own `Cargo.lock`.
  The benchmarks call only public functions: if your change adds one that a benchmark needs, the
  base will not build. The worktree is removed when the script ends. Cargo would treat a crate built
  for one tree as built for the other, so the script cleans the release build of the workspace's own
  crates before each side is built (dependencies stay shared) and builds your working tree last.
- **Speed**: criterion (10 samples per case), base and head running alternately for 3 rounds (the
  order flips every other round, so neither side always goes first). "faster" or "slower" is
  reported only when the change is **at least 5% in every round**, all in the **same direction**. Anything else is "no significant change". With `--quick` there is one round, so
  the verdict is indicative: repeat without `--quick` before claiming it.
- **Memory**: each case runs once in its own process with a counting allocator, which records the
  **peak live heap** of the run itself (heap that exists when it starts, such as an already loaded
  mesh, is not counted) and the **number of allocations**. Both are deterministic, so one run per
  side is enough. "more" or "less" is reported when either moved by **at least 2%** *and* by at
  least **64 KiB** of peak heap or **100 allocations** (the floor stops tiny numbers from flagging);
  if the two move in opposite directions the verdict is "mixed". Peak RSS (`/usr/bin/time -v`) is
  shown for information and never decides anything.

Speed is noisy, memory is not. For a speed claim: close other heavy programs (browsers, builds,
Docker), keep a laptop plugged in and out of power saving, and do not touch the machine while it
runs. If a verdict looks surprising, run the case again with a filter. The summary script has its own tests:
`python3 -m unittest scripts/bench/test_summary.py` (they run in the `backend-static` job).

## Image tags

| Tag | Published when |
|-----|----------------|
| `nightly` | Every push to `main`, after the whole CI run on that commit is green |
| `sha-<short>` | Same as `nightly`, and for release candidates |
| `1.2.3-rc.1` | A release candidate tag (`v1.2.3-rc.1`) whose full release run is green |
| `1.2.3`, `1.2` | The final tag (`v1.2.3`) on the same commit: the release candidate's image gets these tags, **no rebuild** (the digest is the same) |
| `latest` | Same, only when `1.2.3` is the newest stable release. It means "the latest stable release" |

`release.yml` is the only workflow that publishes release images. Pull requests build the image but
never push it.


## Adding a required check

A new CI job is not required until branch protection says so, and a required check that is missing
from the run blocks every PR. When a phase adds a job:

1. Add the job to a workflow with a stable name. Give it **no `paths` filter**: a path-skipped job
   never reports and a required check that never reports stays pending forever.
2. Let one run of the job finish on `main` so GitHub knows the name.
3. Add the name to the required checks (the list below stays in sync with it):

   ```bash
   gh api repos/naxhh/LiMa/branches/main/protection/required_status_checks/contexts \
     -X POST -f 'contexts[]=<job-name>'
   ```

4. Add the job to the table above.

Renaming a job is the same as removing one and adding another: update branch protection in the
same change.

## Required checks on `main`

Branch protection on `main` requires a pull request (no approval count), applies to admins, needs
the branch to be up to date, and forbids force pushes and deletions. The required checks are:

`backend-static`, `backend-unit`, `backend-integration`, `contract`, `ui-static`, `ui-unit`,
`system`, `build` (the extension), `extension-integration`,
`extension-pr-checklist`, `visual` and `audit`.

`publish-nightly` is deliberately not required: it only runs on `main`.

## Release checklist

Moved to [RELEASING.md](./RELEASING.md#manual-checklist), together with how a release is cut.

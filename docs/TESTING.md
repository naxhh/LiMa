# Testing

How LiMa is tested, where each layer runs, and how to run it yourself. A layer that does not exist
yet is marked **planned, phase Pn**.

## Environments

| Environment | When | What it does |
|-------------|------|--------------|
| **Dev** | Your machine | Any tier can be run. Nothing is enforced locally: no hooks, no retries. |
| **CI** | Every pull request and every push to `main` | Runs everything, with no path filters. Every job is a required check. |
| **Release** | A release-candidate tag (planned, phase P6) | The widest run: more browsers and widths, upgrade and audit checks. |

## Tiers by environment

"Optional" in Dev means you can run it but nothing requires it.

| Layer | Dev | CI | Release | Status |
|-------|-----|----|---------|--------|
| Backend static (fmt, clippy) | yes | yes | yes | exists |
| Backend unit | yes | yes | yes | exists |
| Backend integration | yes | yes | yes | exists |
| Backend system (built image as a process) | optional | yes | yes | planned, phase P4 |
| Backend upgrade (old data into the new image) | - | - | yes | planned, phase P6 |
| Contract (API vs OpenAPI vs UI types) | yes | yes | yes | planned, phase P2 |
| UI static (tsc, eslint) | yes | yes | yes | exists |
| UI unit and component | yes | yes | yes | planned, phase P3 |
| UI visual | optional | Chromium 1440 + 390 | Chromium + Firefox at 390, 768, 1024, 1440 | exists |
| UI flows against the real image | optional | Chromium | + Firefox and multiple widths | planned, phase P4 |
| Extension static, unit and component | yes | yes | yes | exists (static, unit) |
| Extension Chromium integration | optional | yes | yes | planned, phase P5 |
| Dependency audit | - | PRs that change a lockfile | rc blocks on it | planned, phase P6 |
| Live canary (real Printables, MakerWorld...) | - | - | rc report-only, manual dispatch | planned, phase P6 |

Firefox has no integration test: Playwright cannot load Firefox WebExtensions. The extension is
built for Firefox in CI, and a manual Firefox check is part of the release checklist.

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

## UI and extension

```bash
cd ui
pnpm install
pnpm exec tsc -b
pnpm lint
pnpm test:visual          # optional, runs the visual suite in the CI Playwright image (see ui/README.md)

cd extension
pnpm install
pnpm typecheck
pnpm test
```

## CI jobs

CI is a handful of workflows. Each row is a job and, once the PR is open, a status check.

| Check name | Workflow | What it runs |
|------------|----------|--------------|
| `backend-static` | `ci.yml` | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` |
| `backend-unit` | `ci.yml` | nextest profile `ci-unit` |
| `backend-integration` | `ci.yml` | nextest profile `ci-integration` |
| `ui-static` | `ci.yml` | `pnpm install --frozen-lockfile`, `pnpm exec tsc -b`, `pnpm lint` in `ui/` |
| `docker-build` | `ci.yml` | Builds the image without pushing |
| `build` | `extension.yml` | Extension typecheck, tests and both zips (the job is named `build`, so that is its check name) |
| `visual` | `visual.yml` | Visual regression, Chromium at 1440 and 390 |

`publish-nightly` (in `ci.yml`) is not a check: on a push to `main` it waits for every job above,
including the extension and visual runs on that commit, and only then publishes the image.

## Image tags

| Tag | Published when |
|-----|----------------|
| `nightly` | Every push to `main`, after the whole CI run on that commit is green |
| `sha-<short>` | Same as `nightly` (and on release tags) |
| `latest` | A stable release tag (`v1.2.3`, no `-` suffix). It means "the latest stable release" |
| `1.2.3`, `1.2` | A release tag (`1.2` is skipped for a prerelease such as `v1.2.3-rc.1`) |

Pull requests build the image but never push it.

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

`backend-static`, `backend-unit`, `backend-integration`, `ui-static`, `docker-build`, `build` (the
extension) and `visual`.

`publish-nightly` is deliberately not required: it only runs on `main`.

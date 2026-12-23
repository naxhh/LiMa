# Releasing

How to cut a release of the server (the Docker image) and of the browser extension. Both work the
same way: **everything is tested once, on a release candidate tag, and the final tag only promotes
what was tested.** Nothing is rebuilt between the two.

| You push | Workflow | It produces |
|----------|----------|-------------|
| `v0.5.0-rc.1` (any `v*` tag with a `-`) | [`release.yml`](../.github/workflows/release.yml) | The whole test suite, then the image `0.5.0-rc.1` and `sha-<short>` on `ghcr.io/naxhh/lima`, and a GitHub **pre-release** with generated notes |
| `v0.5.0` on the **same commit** | `release.yml` | The rc's image (same digest, no rebuild) tagged `0.5.0`, `0.5` and `latest`; the GitHub release, marked latest |
| `extension-v0.3.1-rc.1` | [`extension-release.yml`](../.github/workflows/extension-release.yml) | The whole extension suite, then a GitHub **pre-release** with the Chrome, Firefox and sources zips. **Never** submits to addons.mozilla.org |
| `extension-v0.3.1` on the **same commit** | `extension-release.yml` | The rc's zips (the tested bytes) submitted to addons.mozilla.org and the Chrome Web Store, and the GitHub release (never the repository's `latest`) |

`latest` always means the newest stable server release: a patch for an older line (`v0.3.5` after
`v0.4.0`) gets its `0.3.5` and `0.3` tags but leaves `latest` alone.

## Releasing the server

1. **Bump the version in a PR.** `version` in `crates/server/Cargo.toml` (no `-rc` suffix: the
   candidate tags are `-rc.N` of that version), then regenerate what carries it and commit the result:

   ```bash
   cargo build -p lima-server                  # Cargo.lock
   UPDATE_OPENAPI=1 cargo test -p lima-server openapi::snapshot_matches_the_server   # docs/openapi.json
   (cd ui && pnpm gen:api) && (cd extension && pnpm gen:api)
   ```

   Merge it. Wait for CI and `publish-nightly` on the merge commit to be green.
2. **Tag the release candidate on that merge commit** and push it (explicit tag, never `--tags`):

   ```bash
   git fetch origin && git tag v0.5.0-rc.1 origin/main && git push origin v0.5.0-rc.1
   ```

   The tag version has to match the one in `crates/server/Cargo.toml`, or the run stops in its first job.
3. **Watch the `Release` run** (Actions, "Release"). See [What the release candidate runs](#what-the-release-candidate-runs).
   While it runs, do the [manual checklist](#manual-checklist) against the images and builds it has
   produced so far.
4. **If it fails:** fix it on `main` through a normal PR, then tag `v0.5.0-rc.2` on the new
   merge commit. Never move or delete a tag that was pushed, and never retag an old commit with
   a new candidate: the final tag must sit on a commit whose candidate run was green.
5. **If it is green and the checklist is ticked, approve it:** tag the **same commit** with the final
   version and push it:

   ```bash
   git tag v0.5.0 v0.5.0-rc.1^{commit} && git push origin v0.5.0
   ```

   The run refuses unless a release candidate tag points at that exact commit **and** its `Release`
   run succeeded (`scripts/ci/release.py green-rc`). The refusal says which of the two is missing.
   When it passes it retags the digest of the rc image and creates the release. Check that
   `docker buildx imagetools inspect ghcr.io/naxhh/lima:0.5.0` and `:0.5.0-rc.1` print the same digest.

### What the release candidate runs

`release.yml` calls the same workflows every pull request runs, so a job is never defined twice, and
adds the release-only ones:

| Stage (job in the run) | What it is |
|------------------------|------------|
| `ci` | Every CI check (`ci.yml`) with the wide settings: the system smoke and the UI flows in **release mode** (Chromium and Firefox at 1440, 1024, 768 and 390; the 3D viewer flow skips itself in a Firefox without WebGL), and the dependency audit over **all** lockfiles (blocks) |
| `visual` | The visual regression in **release mode**: Chromium and Firefox at 390, 768, 1024 and 1440 |
| `extension` | The extension checks (`extension.yml`): typecheck, eslint, `web-ext lint`, unit, Chromium integration and popup/options visual |
| `upgrade` | The upgrade test: the previous stable image (the highest `v*` tag without a `-` below this one, `ghcr.io/naxhh/lima:0.4.0` today) is seeded with `scripts/system/run.sh` on named volumes, stopped, and the **new** image is started on the same volumes and verified ([`scripts/system/upgrade.sh`](../scripts/system/upgrade.sh)). It uses the previous tag's own copy of `scripts/system` when that tag has one, else the current script, and prints which. A previous release older than 0.4.0 cannot be seeded: the test is skipped with a loud warning, not failed |
| `canary` | Imports a few real public models from Printables, MakerWorld and Thingiverse and checks the parsed result. **Never blocks**: a failure is a warning |
| `publish-rc` | Only when everything above (not the canary) passed: pushes the image tags and creates the pre-release |
| `summary` | A table of the results of all of these |

**Reading the summary.** Open the run: the `summary` table at the bottom lists each stage as
`success`, `failure` or `skipped` (a stage that does not apply to that tag). The canary's own table
(pass, fail or skipped per site, with the reason) is in the run's summary too, and a failure shows as
a yellow warning annotation, not a red cross. A skipped Thingiverse line means the optional
`THINGIVERSE_TOKEN` repository secret is not set. A failed canary means a site changed: look at it,
open an issue, decide if it blocks the release; it does not by itself.

## Releasing the extension

**Order: server first, then the extension** (see [extension/README.md](../extension/README.md)): an
extension that sends an API token to an older Lima is harmless, an old extension against a Lima with
accounts is not.

1. Bump `version` in `extension/package.json` in a PR and merge it.
2. Tag the candidate on the merge commit: `git tag extension-v0.3.1-rc.1 origin/main && git push origin extension-v0.3.1-rc.1`.
   It runs the extension suite and creates the pre-release with the zips. Nothing is sent to
   addons.mozilla.org.
3. Do the extension items of the [manual checklist](#manual-checklist) with the zips of the pre-release.
4. If it fails: fix on `main`, tag `extension-v0.3.1-rc.2`.
5. Tag the same commit: `git tag extension-v0.3.1 extension-v0.3.1-rc.1^{commit} && git push origin extension-v0.3.1`.
   It refuses without a green candidate run on that commit, takes the zips from the candidate's
   pre-release, submits the Firefox build and the `-sources.zip` to addons.mozilla.org exactly as before
   (`AMO_JWT_ISSUER` and `AMO_JWT_SECRET`; without them it only says so and skips that step), uploads
   the Chrome zip to the Chrome Web Store and sends it for review (the four `CWS_*` secrets; same
   skip without them), and publishes the GitHub release without marking it the repository's latest.
   Mozilla and Google then review it; both browsers update themselves once it is approved.

## Manual checklist

Things no automated test does. Tick them on the candidate, before the final tag.

- [ ] Manual Firefox check of the extension (load the Firefox build, open a model page on each
  site, import once): Playwright cannot automate Firefox WebExtensions.
- [ ] The login-dependent imports (MakerWorld and Printables downloads) once, by hand, in a real
  browser: CI has no logins.
- [ ] Pull the candidate (`docker pull ghcr.io/naxhh/lima:0.5.0-rc.1`), run it on a **copy** of your own
  library and state folders, and look around: the library loads, the 3D viewer opens a model, one import works.
- [ ] Anything else you want to eyeball for this release (new screens, the things the release changes).

## Dry runs

Both release workflows have a dry run that executes every test and build step and only **prints** what
each publishing step would do (image push, releases, AMO submission, retagging):

- **Actions, Release (or Extension release), Run workflow**, `dry_run` on (it cannot be turned off from
  there: real releases come from pushing a tag). Optionally give a `tag` to pretend to release; by
  default it pretends to release the next release candidate. A tag that does not match the declared
  version, or a final tag with no green candidate, shows as a warning or notice saying a real tag
  would be refused.
- Pull requests that change the release files (`release.yml`, `extension-release.yml`, the scripts they
  use) run it automatically.

What a dry run cannot prove: the **first real publish** (logging in to ghcr.io, pushing, the retag,
creating the releases, the AMO submission). The first real release candidate is the first live run of
those steps; watch it, and expect to fix a detail.

The scripts have their own tests: `python3 -m unittest scripts/ci/test_release.py` (tag parsing,
previous-stable selection, the "green candidate exists" gate, the retag script against a stub
`docker`).

## Secrets and settings

| Name | Used by | Required |
|------|---------|----------|
| `AMO_JWT_ISSUER`, `AMO_JWT_SECRET` | `extension-release.yml`, final tag | To submit to addons.mozilla.org |
| `CWS_CLIENT_ID`, `CWS_CLIENT_SECRET`, `CWS_REFRESH_TOKEN`, `CWS_PUBLISHER_ID` | `extension-release.yml`, final tag | To submit to the Chrome Web Store. The OAuth client lives in a Google Cloud project with the Chrome Web Store API enabled and the consent screen **In production** (in Testing the refresh token expires after 7 days); the refresh token is for the `chromewebstore` scope |
| `THINGIVERSE_TOKEN` | `canary.yml` (as `LIMA_THINGIVERSE_TOKEN`) | Optional; without it the Thingiverse canary is skipped |
| `GITHUB_TOKEN` | Everything else | Provided. Images need the repository's package write access |

Branch protection on `main` does not apply to tags, so the tag gate is the workflow's own: the final
run refuses when there is no green candidate for the commit.

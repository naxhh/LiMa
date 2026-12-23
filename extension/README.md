# Lima browser extension

Sends the model page you're looking at on Printables, MakerWorld or Thingiverse to your Lima
library. One codebase builds for Chrome and Firefox (Manifest V3, [WXT](https://wxt.dev), React).

It talks to Lima's import API (`/api/imports/*`) and needs a Lima that reports the
`bambu_token_header`, `import_lookup` and `printables_token_header` features in `/health`.

## Signing in (Lima 0.4.0 and newer)

A Lima with accounts answers every request with `401` until it knows who is asking, and the
extension has no password to give. It uses an **API token** instead:

1. In Lima open **Profile**, choose **New token**, name it (for example "Browser extension") and copy
   the token: it is shown once.
2. In the extension's options paste it in **API token**, press **Save**, then **Test connection**. It
   reports the account it signed in as, for example `signed in as ana (member)`.

The extension sends it as `Authorization: Bearer <token>` with every request to that address. It is kept
in the extension's own storage, per Lima address (it is never sent to a different address), and no
password is stored. A token acts as its user: importing needs the **member** role, so a viewer's token
shows "Your account can't do this". Revoke the token on the Profile page to cut the extension off.

What each state looks like:

| State | Popup / button |
|-------|----------------|
| Lima has accounts, no token saved | "Add your API token" (button: "Lima: add your API token") |
| Token revoked, expired, wrong, or the account is disabled (`401 invalid_token`) | "Your API token isn't valid" |
| The account may not import (`403 insufficient_role`) | "Your account can't do this" |
| The account still has a temporary password (`403 password_change_required`) | "Choose a new password first" |

A Lima without accounts (older than 0.4.0) needs no token: the extension tells them apart by the
`auth_required` feature in `/api/health`, and calls it as before. `X-Bambu-Token` and
`X-Printables-Token` are sent beside the bearer token as always.

## How it works

- **Popup.** On a model page it asks Lima to look the link up (`POST /imports/lookup`) and preview it
  (`POST /imports/preview`), then shows the files and images to pick. Import starts
  `POST /imports` and follows the job (`GET /imports/{id}`). A model the library already has offers
  "Update existing project", "Open in Lima" or "Import anyway".
- **Collections.** On a collection page the popup lists its models (those already in the library are
  linked, not downloaded), with an optional "Keep in sync", and follows the import. A collection
  already imported opens in Lima instead.
- **In-page button.** On model pages a small "Send to Lima" button floats in the corner. One click
  imports with the defaults from the options page (models and images unless you change it); if the
  library already has the model it reads "In Lima · Open". The toolbar icon shows a check on such pages.
- **Right-click menu.** "Send link to Lima" on any link or page does the same, so it works from
  listings and search results.
- **Notifications.** The background follows every import it starts and says when it ends (turn
  off in the options). Imports keep running on your Lima server either way.
- **MakerWorld.** Downloads need a Bambu login. The extension reads the `token` cookie of
  makerworld.com from the browser and sends it in the `X-Bambu-Token` header with the import.
  It is never stored.
- **Printables.** Printables only gives files to signed-in users. The extension reads the
  `auth.access_token` cookie of printables.com and sends it in the `X-Printables-Token` header. Without
  a login the popup says so and won't import files (images alone still import); the in-page button
  and the right-click menu refuse in the same way.
- **Collections that fail.** If every model of a new collection fails, Lima deletes the empty
  collection and the popup says nothing was imported.
- **Access.** Lima's address is whatever you enter in the options page. The extension asks the
  browser for permission to that one address (optional host permission) and nothing else, besides
  makerworld.com and printables.com for the login cookies. Lima has no CORS headers on purpose: the extension's own
  permission is what lets it call the API.

## Develop

```bash
cd extension
pnpm install
pnpm dev            # Chrome, with hot reload
pnpm dev:firefox
pnpm typecheck
pnpm lint           # eslint
pnpm lint:firefox   # builds the Firefox output and runs web-ext lint on it
pnpm test           # unit and component tests (vitest, jsdom, Testing Library)
```

### Tests

- **Unit and component** (`pnpm test`): `src/lib/*.test.ts` test the client and the import logic;
  `test/*.test.tsx` render the popup and options pages (and the in-page button) against a fake
  browser and [`test/mock-lima.ts`](./test/mock-lima.ts), a stand-in Lima that answers like the
  real one (accounts, API tokens, roles). They assert what the extension sends (URLs, bearer
  token, login headers) and what the user sees.
- **Fixtures** (`test/fixtures/<site>/`): the extension does not read Printables, MakerWorld or
  Thingiverse pages. It sends the page address to Lima and Lima reads the site. So the fixtures are
  Lima's answers for one public model per site (`lookup.json`, `preview.json`, each as
  `{ "status", "body" }`, a refusal included), plus a stand-in `page.html` that only has to exist at
  the model's address. They are trimmed (a few files and images, no description, the author
  replaced) and the recorder refuses to write anything that looks like a credential. CI never
  calls the sites.
- **Recorder** (manual): `test/fixtures/models.json` lists the models. With a Lima that can reach
  the internet and an API token of a member:

  ```bash
  LIMA_URL=http://localhost:6767 LIMA_TOKEN=lima_… node scripts/record-fixtures.mjs
  git diff test/fixtures   # read it before committing
  ```

  The sites sit behind bot protection, so Lima has to be the one that fetches them. Thingiverse
  needs a Thingiverse token on the Profile page of the user whose API token you record with; without
  it the recorded preview is the refusal, which the popup test accepts as well (re-recording with a
  token turns it into a normal preview).
- **Chromium integration** (`pnpm test:e2e`, `e2e/`): Playwright loads the built extension in Chromium,
  serves the three sites from the fixtures and talks to the mock Lima over a local port. Run
  `pnpm exec playwright install chromium` once. See [docs/TESTING.md](../docs/TESTING.md#extension-integration).
  Firefox has no integration test (Playwright cannot load Firefox WebExtensions).
- **Visual regression** (`pnpm test:visual`): screenshots of the popup and options page, made in the
  CI Playwright image through `scripts/e2e.sh` (needs docker or podman). `pnpm test:visual:update`
  rewrites the baselines in `e2e/__screenshots__/`; read the diff before committing.
- **Anything that needs a login** on a third-party site (the MakerWorld and Printables download
  flows) is tried by hand in a real browser, never in CI. A PR that changes `extension/**` ticks
  that box in its description.

`./scripts/e2e-real-server.sh` (after `cargo build -p lima-server`) also
runs the extension's own client against a real server it starts on a throwaway library: it creates users and
API tokens and checks the 401 and 403 states, an extension origin, revoking and the server log, with no mocks.

`pnpm gen:api` regenerates `src/gen/openapi.ts` from the committed `docs/openapi.json` (see
CONTRIBUTING.md, "API types and OpenAPI"). Set `OPENAPI_JSON` to a file or URL to read another document.

## Build and install

```bash
pnpm build          # .output/chrome-mv3
pnpm build:firefox  # .output/firefox-mv3
pnpm zip            # and zip:firefox: store-ready archives in .output
```

- **Chrome:** `chrome://extensions`, enable developer mode, **Load unpacked**, pick `.output/chrome-mv3`.
- **Firefox:** `about:debugging#/runtime/this-firefox`, **Load Temporary Add-on**, pick
  `.output/firefox-mv3/manifest.json`. A permanent install needs the build signed by Mozilla: take
  the `.xpi` from a [release](https://github.com/naxhh/LiMa/releases?q=%22Lima+extension%22&expanded=true).

On first install the options page opens: enter your Lima address (for example
`http://lima.local:6767`) and press **Save**.

## Release

**Order: server first, then the extension.** Lima 0.4.0 turned accounts on, which breaks every
extension older than 0.3.0 (it sends no credentials), and an extension that sends a token to a Lima
older than 0.4.0 is harmless. So when a release depends on a server change, release the server (the
`v*` tags and the Docker image) first, so people who update the extension find a Lima that supports it.

A release has two tags, both on the same commit. The step-by-step version, with the manual checklist,
is in [docs/RELEASING.md](../docs/RELEASING.md).

1. Bump `version` in `package.json` in a PR and merge it.
2. Push `extension-v<version>-rc.1` on the merge commit. The
   [release workflow](../.github/workflows/extension-release.yml) runs the whole extension suite
   (typecheck, ESLint, `web-ext lint`, unit tests, the Chromium integration tests and the popup and
   options screenshots) and publishes a GitHub **pre-release** with the Chrome, Firefox and sources
   zips. It never sends anything to addons.mozilla.org.
3. If it fails, fix `main` and push `-rc.2`. If it passes, try the zips by hand (the checklist in
   RELEASING.md), then push `extension-v<version>` on the **same commit**.
4. The final tag is refused unless that commit has a green release candidate. It submits the
   release candidate's zips (the bytes that were tested) to addons.mozilla.org and publishes the
   GitHub release, which is never the repository's `latest` (that is the server's). The tag must
   match `version` in `package.json`.

Every PR touching `extension/` also uploads the zips as a build artifact.

- **Chrome:** load the unzipped Chrome build as an unpacked extension (no store needed), or upload
  the zip to the Chrome Web Store.
- **Firefox:** release builds of Firefox only keep add-ons that Mozilla has signed, so the extension is
  published on addons.mozilla.org. When the repository has the `AMO_JWT_ISSUER` and `AMO_JWT_SECRET`
  secrets (API keys from <https://addons.mozilla.org/developers/addon/api/key/>), the final tag's
  workflow submits the build and the `-sources.zip` as a new version of the listed add-on, using
  [`store/amo-metadata.json`](./store/amo-metadata.json). Mozilla reviews it; once approved, Firefox
  updates itself. The listing's screenshots and the Chrome listing text live in [`store/`](./store).

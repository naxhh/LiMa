# Lima browser extension

Sends the model page you're looking at on Printables, MakerWorld or Thingiverse to your Lima
library. One codebase builds for Chrome and Firefox (Manifest V3, [WXT](https://wxt.dev), React).

It talks to Lima's existing import API (`/api/imports/*`) and needs a Lima that reports the
`bambu_token_header`, `import_lookup` and `printables_token_header` features in `/health`.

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
pnpm test
```

`pnpm gen:api` regenerates `src/gen/openapi.ts` from a running Lima (`LIMA_URL`, default
`http://localhost:6767`).

## Build and install

```bash
pnpm build          # .output/chrome-mv3
pnpm build:firefox  # .output/firefox-mv3
pnpm zip            # and zip:firefox: store-ready archives in .output
```

- **Chrome:** `chrome://extensions`, enable developer mode, **Load unpacked**, pick `.output/chrome-mv3`.
- **Firefox:** `about:debugging#/runtime/this-firefox`, **Load Temporary Add-on**, pick
  `.output/firefox-mv3/manifest.json`. A permanent install needs the build signed by Mozilla: take
  the `.xpi` from a [release](https://github.com/naxhh/LiMa/releases?q=extension-v&expanded=true).

On first install the options page opens: enter your Lima address (for example
`http://lima.local:6767`) and press **Save**.

## Release

Bump `version` in `package.json`, merge, then push a tag `extension-v<version>`. The
[release workflow](../.github/workflows/extension-release.yml) builds both zips and attaches them to a
GitHub release (it fails if the tag and the version differ). Every PR touching `extension/` also
uploads the zips as a build artifact.

- **Chrome:** load the unzipped Chrome build as an unpacked extension (no store needed), or upload
  the zip to the Chrome Web Store.
- **Firefox:** release builds of Firefox only keep add-ons that Mozilla has signed. The workflow
  signs the build as an *unlisted* add-on (no store page, no review) when the repository has the
  `AMO_JWT_ISSUER` and `AMO_JWT_SECRET` secrets (API keys from
  <https://addons.mozilla.org/developers/addon/api/key/>), and attaches `lima-extension-<version>-firefox.xpi`
  to the release. Open that file in Firefox to install it. Firefox then finds new versions on its own
  through `updates.json`, which the workflow keeps on the `extension-updates` release (the
  `update_url` in the manifest points there; do not delete that release). The `-sources.zip` is what
  Mozilla's reviewers ask for with a built add-on.

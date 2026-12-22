# Visual regression tests

Route-level screenshots, compared pixel by pixel against the committed PNGs in
`e2e/__screenshots__/`. No AI, no hosted service: Playwright renders the real
production build, diffs the image, and writes `expected` / `actual` / `diff`
PNGs on failure.

```bash
pnpm test:visual                   # normal: Chromium, 1440 + 390
pnpm test:visual:update            # rewrite the normal baselines
pnpm test:visual:release           # release: Chromium + Firefox, 390/768/1024/1440
pnpm test:visual:release:update    # rewrite the release baselines
pnpm test:visual:local             # quick loop on this host, not authoritative
```

## Two modes

| Mode | When it runs | Engines | Widths | Tests | Baselines |
|---|---|---|---|---|---|
| `normal` (default) | every PR and push to `main` | Chromium | 1440, 390 | 43 | 37 |
| `release` | tags `v*`, or manual dispatch | Chromium, Firefox | 1440, 1024, 768, 390 | 142 | 130 |

`VISUAL_MODE=release` switches [playwright.config.ts](../playwright.config.ts);
the workflow sets it from the tag. Release baselines are committed, so the extra
cost is paid at release time (about 30s of test runtime) and in repo size
(~15 MB for all 130 PNGs).

Both modes share the same project names (`chromium-1440`, `firefox-768`, …), so a
normal run compares the same files a release run will.

**The release matrix is only as fresh as its last update.** If a PR changes
layout, updating only the `normal` baselines leaves the other 93 stale, and the
release job fails after the tag is pushed. Before tagging:

```bash
pnpm test:visual:release        # what CI will do
# intended diff? then:
pnpm test:visual:release:update
```

## Layout invariants (no images)

`e2e/layout.spec.ts` covers the widths we don't keep PNGs for (320, 640, 1320,
1920) in code: no horizontal overflow on the library and project detail, and the
nav swapping at the `md` breakpoint. This is what caught the `sr-only` span that
used to widen the project page by 185px on phones.

## Why the container

A screenshot is a function of the browser build, the system fonts and the OS.
Running the tests on a different host than the one that made the baselines
produces sub-pixel text differences — on this machine, a right-aligned mono
string such as "50% of library" rasterises differently and only one snapshot
fails, while the rest match. That is exactly the noise a pixel diff flags, and
exactly why the baselines are made where CI runs them.

`scripts/visual.sh` and `.github/workflows/visual.yml` both use
`mcr.microsoft.com/playwright:v1.65.2-noble`, so local and CI renders match.
Keep that version in sync with `@playwright/test` in `package.json`.

## Layout

```
e2e/
  fixtures.ts        # the data every page renders (fixed dates, ids, sizes)
  mocks.ts           # /api/** → fixtures (signed in as `me`; `signedOut` shows the login screen), /media/** → cover.svg, anything else 404s
  helpers.ts         # clock freeze, navigation, settle, screenshot
  pages.spec.ts      # every route, the user menu, the Users and profile pages (with and without API tokens), the shared/private collections and a viewer's library (runs at every width)
  desktop.spec.ts    # dark mode, header region, login and forced password change, dialogs (new user, temporary password, disable user, collection visibility, new / created / revoke API token) (1440 only)
  layout.spec.ts     # overflow and nav invariants at 8 widths (no baselines)
  __screenshots__/<project>/*.png
```

There is no backend in the loop: every request is answered from `fixtures.ts`,
so the suite runs without the Rust server or a library on disk, and an endpoint
that isn't mocked fails loudly with a 404 instead of silently rendering an error
state.

## Keeping it green (and meaningful)

- **Freeze the clock.** `visit()` calls `page.clock.setFixedTime`, so "2 days
  ago" and `toLocaleDateString()` never drift. Timers keep running, so React
  Query and animations behave normally.
- **Mock the network.** No external requests, no real images. `cover.svg` is a
  flat gradient so it compresses well and diffs cleanly.
- **Wait for paint, not for time.** `settle()` waits for fonts, scrolls once to
  trigger `loading="lazy"` images, and waits for every `<img>` to finish.
- **Mask the 3D canvas.** WebGL output is not reproducible; `expectScreenshots`
  masks `canvas` and the project-detail fixture only contains image assets.
- **One renderer per baseline.** Never compare a Firefox baseline with Chromium.
  Playwright already namespaces them by project (`firefox-390/…`).
- **Tolerance.** `maxDiffPixelRatio: 0.001` ignores sub-pixel antialiasing but
  still fails a 1px layout shift or a colour change.
- **Phones are viewport-sized.** The fixed bottom nav would paint mid-image in a
  full-page capture; below 768px the shot is the visible viewport.

## Adding a snapshot

```ts
test("collection detail: dark", async ({ page }) => {
  await visit(page, "/collections/col-garden", {
    theme: "dark",
    ready: "text=Aeroponic tower",
  });
  await expectScreenshots(page, "collection-detail-dark.png");
});
```

`ready` is a selector that only exists once the page's data rendered — it is
what stops the test from screenshotting a skeleton. Prefer a full-page shot for
route layout and a `region` (`expectScreenshots(page, name, { region: "header" })`)
when you want a narrow failure signal.

A new file needs to be added to `testMatchFor` in the config if it should only
run at 1440 (like `desktop.spec.ts`) rather than at every width.

## Updating baselines

Snapshots are code. Change them deliberately:

1. Run the update command for the right mode, inside the container.
2. Open the PNG diffs in the PR and confirm every change is the one you meant.
3. Commit the `__screenshots__` files with the code change.

A reviewer who only reads the source cannot see that a button moved 12 px; the
image diff is the review.

## CI

`.github/workflows/visual.yml` runs `normal` on PRs and pushes, `release` on
`v*` tags, and uploads `ui/test-results` when it fails. A manual dispatch can run
either mode.

It is not wired into the Docker release, so a red visual job does not block the
image push yet. If you want it to, make the release workflow depend on this one
(or call it with `workflow_call`) before the image step.

## What this does not catch

- Logic and state bugs (a wrong file count, a broken filter). Those need
  component/unit tests.
- Accessibility (add `@axe-core/playwright` separately).
- Screens you forgot to snapshot, and states that cannot be reached by
  navigating (that is where Storybook would earn its cost).
- Text overflow with unusual content: add an explicit fixture with a long name
  or description if that is a concern.

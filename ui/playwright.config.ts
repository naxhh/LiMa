import { defineConfig, devices } from "@playwright/test";

/**
 * Visual regression tests: route-level screenshots compared pixel by pixel
 * against the committed baselines in `e2e/__screenshots__/`.
 *
 * Two modes, chosen with VISUAL_MODE:
 *   normal  (default)  Chromium at 1440 and 390. Every PR.
 *   release            Chromium + Firefox at 390, 768, 1024 and 1440.
 *                      Tags only, because it needs baselines for all 8 combos.
 *
 * Baselines are renderer- and font-stack-specific. `scripts/visual.sh` and the
 * workflow both run the official Playwright image so the pixels match.
 */

const RELEASE = process.env.VISUAL_MODE === "release";

type SizeName = "1440" | "1024" | "768" | "390";
type Size = { name: SizeName; width: number; height: number };

const NORMAL_SIZES: Size[] = [
  { name: "1440", width: 1440, height: 900 },
  { name: "390", width: 390, height: 844 },
];

const RELEASE_SIZES: Size[] = [
  { name: "1440", width: 1440, height: 900 },
  { name: "1024", width: 1024, height: 900 },
  { name: "768", width: 768, height: 900 },
  { name: "390", width: 390, height: 844 },
];

const sizes = RELEASE ? RELEASE_SIZES : NORMAL_SIZES;

/** Route snapshots at every size; overlays and invariants only at 1440. */
const testMatchFor = (size: SizeName) =>
  size === "1440" ? /(pages|desktop|layout)\.spec\.ts/ : /pages\.spec\.ts/;

function chromium(size: Size) {
  // Pixel 7 for the phone width: touch and `hover: none` change what the cards
  // show (quick actions are revealed on hover, always visible on touch).
  return size.width < 500
    ? { ...devices["Pixel 7"], viewport: { width: size.width, height: size.height }, deviceScaleFactor: 1 }
    : { ...devices["Desktop Chrome"], viewport: { width: size.width, height: size.height } };
}

function firefox(size: Size) {
  // Firefox has no mobile emulation in Playwright: 390 is a narrow viewport,
  // not a phone. Its baselines are its own.
  return { ...devices["Desktop Firefox"], viewport: { width: size.width, height: size.height } };
}

export default defineConfig({
  testDir: "e2e",
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  snapshotPathTemplate: "e2e/__screenshots__/{projectName}/{arg}{ext}",

  expect: {
    toHaveScreenshot: {
      // Ignore sub-pixel antialiasing, still fail on a 1px layout or colour change.
      maxDiffPixelRatio: 0.001,
      threshold: 0.2,
      animations: "disabled",
      caret: "hide",
    },
  },

  use: {
    baseURL: "http://127.0.0.1:4173",
    deviceScaleFactor: 1,
    locale: "en-US",
    timezoneId: "UTC",
    reducedMotion: "reduce",
    trace: "retain-on-failure",
  },

  projects: [
    ...sizes.map((size) => ({
      name: `chromium-${size.name}`,
      testMatch: testMatchFor(size.name),
      use: chromium(size),
    })),
    ...(RELEASE
      ? sizes.map((size) => ({
          name: `firefox-${size.name}`,
          testMatch: testMatchFor(size.name),
          use: firefox(size),
        }))
      : []),
  ],

  webServer: {
    // Test the production build: the CSS and asset pipeline is part of the app.
    // Bind explicitly to IPv4: `vite preview` defaults to `localhost`, which can
    // resolve to ::1 in a container while Playwright polls 127.0.0.1.
    command: "pnpm preview --host 127.0.0.1 --port 4173 --strictPort",
    url: "http://127.0.0.1:4173",
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
  },
});

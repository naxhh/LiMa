import { defineConfig, devices } from "@playwright/test";

/**
 * Functional flows against a REAL running LiMa server (the Docker image), asserting behaviour,
 * not pixels. Not the visual suite: that one mocks the API and runs in a pinned container.
 *
 *   LIMA_URL=http://127.0.0.1:6767 LIMA_ADMIN_PASSWORD=... pnpm test:flows
 *
 * FLOWS_MODE:
 *   normal   (default)  Chromium at 1440. Every PR.
 *   release             Chromium + Firefox at 1440, 1024, 768 and 390 (release candidates).
 *
 * There is no `webServer`: start the server yourself (see docs/TESTING.md).
 */

const RELEASE = process.env.FLOWS_MODE === "release";

const WIDTHS = RELEASE ? [1440, 1024, 768, 390] : [1440];
const HEIGHT = 900;

/** Headless Chromium has no GPU: render WebGL (the 3D viewer) in software. */
const SOFTWARE_GL = ["--use-angle=swiftshader", "--use-gl=angle", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"];

export default defineConfig({
  testDir: "flows",
  globalSetup: "./flows/global-setup.ts",
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["list"], ["html", { open: "never", outputFolder: "playwright-report-flows" }]] : "list",
  outputDir: "test-results-flows",
  timeout: 60_000,
  expect: { timeout: 15_000 },

  use: {
    baseURL: process.env.LIMA_URL ?? "http://127.0.0.1:6767",
    storageState: "flows/.auth/admin.json",
    locale: "en-US",
    trace: "retain-on-failure",
  },

  projects: [
    ...WIDTHS.map((width) => ({
      name: `chromium-${width}`,
      use: {
        ...devices["Desktop Chrome"],
        viewport: { width, height: HEIGHT },
        launchOptions: { args: SOFTWARE_GL },
      },
    })),
    ...(RELEASE
      ? WIDTHS.map((width) => ({
          name: `firefox-${width}`,
          // Firefox has no mobile emulation in Playwright: 390 is a narrow window, not a phone.
          use: {
            ...devices["Desktop Firefox"],
            viewport: { width, height: HEIGHT },
            launchOptions: { firefoxUserPrefs: { "webgl.force-enabled": true } },
          },
        }))
      : []),
  ],
});

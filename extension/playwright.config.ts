import { defineConfig } from '@playwright/test';

/**
 * Extension tests in Chromium with the built extension loaded (Playwright cannot load Firefox
 * WebExtensions, so there is no Firefox project: see docs/TESTING.md).
 *
 *   integration  the flows: the in-page button, the popup, the options page, API-token sign-in
 *   visual       screenshots of the popup and the options page against committed baselines
 *
 * Build first with `pnpm build:e2e` (the scripts do). The visual baselines are renderer- and
 * font-specific: `scripts/e2e.sh` and the workflow run both projects in the pinned Playwright
 * image, like `ui/e2e`.
 */
export default defineConfig({
  testDir: 'e2e',
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 2 : undefined,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  snapshotPathTemplate: 'e2e/__screenshots__/{arg}{ext}',
  expect: {
    toHaveScreenshot: { maxDiffPixelRatio: 0.001, threshold: 0.2, animations: 'disabled', caret: 'hide' },
  },
  use: { trace: 'retain-on-failure' },
  projects: [
    { name: 'integration', testIgnore: /visual\.spec\.ts/ },
    { name: 'visual', testMatch: /visual\.spec\.ts/ },
  ],
});

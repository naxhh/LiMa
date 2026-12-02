/**
 * Shared setup for the visual tests.
 *
 * The three rules that keep screenshots stable:
 *   1. the clock is frozen (relative dates never drift),
 *   2. every request is mocked (no server, no network),
 *   3. the page is fully painted before the shot (fonts, lazy images, scrolling).
 */
import { expect, type Page } from "@playwright/test";

import { FROZEN_TIME } from "./fixtures";
import { mockApi, type MockOptions } from "./mocks";

export type Theme = "light" | "dark";

export type VisitOptions = {
  theme?: Theme;
  mock?: MockOptions;
  /** A selector that only appears once the page's data has rendered. */
  ready?: string;
};

/** Freezes `Date` (keeping timers alive) so "4 days ago" is always the same. */
export async function freezeClock(page: Page) {
  await page.clock.setFixedTime(new Date(FROZEN_TIME));
}

/** Scrolls the page once so lazy images below the fold start loading. */
async function loadLazyImages(page: Page) {
  await page.evaluate(async () => {
    const step = Math.max(200, Math.floor(window.innerHeight / 2));
    for (let y = 0; y < document.documentElement.scrollHeight; y += step) {
      window.scrollTo(0, y);
      await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    }
    window.scrollTo(0, 0);
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
  });
}

/** Waits until fonts and images are done, so the first paint is the last one. */
export async function settle(page: Page) {
  await page.waitForLoadState("networkidle");
  await page.evaluate(() => document.fonts.ready);
  await loadLazyImages(page);
  await page.waitForFunction(() => Array.from(document.images).every((img) => img.complete));
}

/** Mocks, navigates and settles in one go. Must run before any interaction. */
export async function visit(page: Page, path: string, opts: VisitOptions = {}) {
  await freezeClock(page);
  await mockApi(page, opts.mock);
  if (opts.theme) {
    await page.addInitScript((theme) => localStorage.setItem("theme", theme), opts.theme);
  }
  await page.goto(path);
  if (opts.theme) await page.waitForSelector(`html[data-theme="${opts.theme}"]`, { state: "attached" });
  if (opts.ready) await page.locator(opts.ready).first().waitFor();
  await settle(page);
}

/**
 * Compares the page (or a region) with its baseline. The model viewer's WebGL
 * canvas is masked: GPU output is not reproducible between runs.
 *
 * Phones keep the fixed bottom nav pinned to the viewport, so a full-page shot
 * would paint it in the middle of the image and move it whenever the page grows.
 * Below 768px the capture is viewport-sized instead.
 */
export async function expectScreenshots(
  page: Page,
  name: string,
  opts: { fullPage?: boolean; region?: string } = {},
) {
  const fullPage = opts.fullPage ?? (page.viewportSize()?.width ?? 1440) >= 768;
  const options = {
    fullPage,
    animations: "disabled" as const,
    caret: "hide" as const,
    mask: [page.locator("canvas")],
  };
  if (opts.region) {
    await expect(page.locator(opts.region)).toHaveScreenshot(name, options);
  } else {
    await expect(page).toHaveScreenshot(name, options);
  }
}

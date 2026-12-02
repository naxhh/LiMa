import { expect, test } from "@playwright/test";

import { visit } from "./helpers";

/**
 * Layout invariants instead of images: these cover the widths we don't keep a
 * baseline for (320, 640, 1320, 1920) in plain code, with no PNG to maintain.
 */

const WIDTHS = [320, 390, 640, 768, 1024, 1320, 1440, 1920];
const libraryReady = 'a[href^="/projects/"]';

test("library: no horizontal overflow at any breakpoint", async ({ page }) => {
  await visit(page, "/", { theme: "light", ready: libraryReady });

  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 900 });
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow, `horizontal overflow at ${width}px`).toBeLessThanOrEqual(0);
  }
});

test("project detail: no horizontal overflow at any breakpoint", async ({ page }) => {
  await visit(page, "/projects/p-aeroponic", { theme: "light", ready: "text=Aeroponic tower" });

  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 900 });
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow, `horizontal overflow at ${width}px`).toBeLessThanOrEqual(0);
  }
});

test("nav swaps at the md breakpoint", async ({ page }) => {
  await visit(page, "/", { theme: "light", ready: libraryReady });

  for (const width of [390, 767, 768, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    const desktop = await page.locator('header nav[aria-label="Main"]').isVisible();
    const mobile = await page.locator('nav[aria-label="Main"]').last().isVisible();
    expect(desktop, `desktop nav at ${width}px`).toBe(width >= 768);
    expect(mobile, `mobile nav at ${width}px`).toBe(width < 768);
  }
});

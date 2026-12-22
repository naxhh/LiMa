import { expect, test } from "@playwright/test";

import { me } from "./fixtures";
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

test("users and profile: no horizontal overflow at any breakpoint", async ({ page }) => {
  await visit(page, "/admin/users", { theme: "light", ready: "text=marta" });
  for (const path of ["/admin/users", "/profile"]) {
    await page.goto(path);
    await page.getByRole("heading", { level: 1 }).waitFor();
    for (const width of WIDTHS) {
      await page.setViewportSize({ width, height: 900 });
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
      expect(overflow, `horizontal overflow on ${path} at ${width}px`).toBeLessThanOrEqual(0);
    }
  }
});

test("each role sees its own nav and the account menu", async ({ page }) => {
  const admin = { ...me };
  const member = { ...me, id: "user-ana", username: "ana", role: "member" as const };
  const viewer = { ...me, id: "user-luis", username: "luis", role: "viewer" as const };
  const accountMenu = page.getByRole("button", { name: /Account menu/ });
  const mainNav = page.locator('header nav[aria-label="Main"]');

  await visit(page, "/", { theme: "light", mock: { me: admin }, ready: libraryReady });
  await expect(mainNav.getByRole("link", { name: "Admin" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Create" })).toBeVisible();
  await accountMenu.click();
  await expect(page.getByRole("menuitem", { name: "Profile" })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Users" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.goto("/admin/sync");
  await expect(page.getByRole("navigation", { name: "Admin" }).getByRole("link", { name: "Users" })).toBeVisible();

  await visit(page, "/", { theme: "light", mock: { me: member }, ready: libraryReady });
  await expect(mainNav.getByRole("link", { name: "Tools" })).toBeVisible();
  await expect(mainNav.getByRole("link", { name: "Admin" })).toHaveCount(0);
  await accountMenu.click();
  await expect(page.getByRole("menuitem", { name: "Profile" })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Users" })).toHaveCount(0);
  await page.keyboard.press("Escape");
  await page.goto("/admin");
  await expect(page).toHaveURL(/\/admin\/trash$/);
  await expect(page.getByRole("navigation", { name: "Admin" }).getByRole("link")).toHaveCount(2);

  await visit(page, "/", { theme: "light", mock: { me: viewer }, ready: libraryReady });
  await expect(mainNav.getByRole("link", { name: "Tools" })).toHaveCount(0);
  await expect(mainNav.getByRole("link", { name: "Admin" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Create" })).toHaveCount(0);
  await expect(accountMenu).toBeVisible();
  await page.goto("/admin");
  await expect(page).toHaveURL(/\/$/);
});

import { test, type Page } from "@playwright/test";

import { collectionsWithOwners, me, stats } from "./fixtures";
import { expectScreenshots, visit } from "./helpers";

/**
 * Route-level snapshots. These run at every viewport in every mode: a layout
 * break is as likely at 768 as at 1440, only the release matrix is wider.
 */

const libraryReady = 'a[href^="/projects/"]';

test("library: populated", async ({ page }) => {
  await visit(page, "/", { theme: "light", ready: libraryReady });
  await expectScreenshots(page, "library.png");
});

test("library: empty", async ({ page }) => {
  await visit(page, "/", {
    theme: "light",
    mock: { projects: [], stats: { ...stats, projects: 0 } },
    ready: "text=The bay is empty",
  });
  await expectScreenshots(page, "library-empty.png");
});

test("tags", async ({ page }) => {
  await visit(page, "/tags", { theme: "light", ready: "text=functional" });
  await expectScreenshots(page, "tags.png");
});

test("collections", async ({ page }) => {
  await visit(page, "/collections", { theme: "light", ready: "text=Garden" });
  await expectScreenshots(page, "collections.png");
});

test("collection detail", async ({ page }) => {
  await visit(page, "/collections/col-garden", { theme: "light", ready: "text=Aeroponic tower" });
  await expectScreenshots(page, "collection-detail.png");
});

test("project detail", async ({ page }) => {
  await visit(page, "/projects/p-aeroponic", { theme: "light", ready: "text=Aeroponic tower" });
  await expectScreenshots(page, "project-detail.png");
});

test("admin: trash", async ({ page }) => {
  await visit(page, "/admin/trash", { theme: "light", ready: "text=Spool holder v1" });
  await expectScreenshots(page, "admin-trash.png");
});

test("admin: duplicates", async ({ page }) => {
  await visit(page, "/admin/duplicates", { theme: "light", ready: "text=Bambu spool holder" });
  await expectScreenshots(page, "admin-duplicates.png");
});

test("admin: users", async ({ page }) => {
  await visit(page, "/admin/users", { theme: "light", ready: "text=marta" });
  await expectScreenshots(page, "admin-users.png");
});

test("profile", async ({ page }) => {
  await visit(page, "/profile", { theme: "light", ready: "text=Change password" });
  await expectScreenshots(page, "profile.png");
});

/** On a phone the capture is one screen tall, so the tokens card is scrolled to the top of it. */
async function showApiTokens(page: Page) {
  // Wider pages are captured whole: scrolling them would only move the sticky header.
  if ((page.viewportSize()?.width ?? 1440) >= 768) return;
  await page.getByRole("heading", { name: "API tokens" }).evaluate((el) => el.scrollIntoView({ block: "start" }));
  await page.evaluate(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
}

test("profile: api tokens", async ({ page }) => {
  await visit(page, "/profile", { theme: "light", ready: "text=Browser extension" });
  await showApiTokens(page);
  await expectScreenshots(page, "profile-api-tokens.png");
});

test("profile: no api tokens", async ({ page }) => {
  await visit(page, "/profile", { theme: "dark", mock: { tokens: { items: [] } }, ready: "text=No API tokens yet" });
  await showApiTokens(page);
  await expectScreenshots(page, "profile-no-tokens.png");
});

test("user menu: admin", async ({ page }) => {
  await visit(page, "/", { theme: "light", ready: libraryReady });
  await page.getByRole("button", { name: /Account menu/ }).click();
  await page.getByRole("menu").waitFor();
  await expectScreenshots(page, "user-menu.png", { fullPage: false });
});

test("member: tools", async ({ page }) => {
  await visit(page, "/admin/trash", { theme: "dark", mock: { me: { ...me, id: "user-ana", username: "ana", role: "member" } }, ready: "text=Spool holder v1" });
  await expectScreenshots(page, "member-tools.png");
});

const ana = { ...me, id: "user-ana", username: "ana", role: "member" as const };

test("collections: shared by others and private", async ({ page }) => {
  await visit(page, "/collections", { theme: "light", mock: { me: ana, collections: collectionsWithOwners }, ready: "text=Printer upgrades" });
  await expectScreenshots(page, "collections-shared-private.png");
});

test("viewer: library", async ({ page }) => {
  await visit(page, "/", { theme: "light", mock: { me: { ...me, id: "user-luis", username: "luis", role: "viewer" } }, ready: libraryReady });
  await expectScreenshots(page, "viewer-library.png");
});

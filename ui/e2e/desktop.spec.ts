import { expect, test } from "@playwright/test";

import { collectionsWithOwners, me, privateCollectionDetail, users } from "./fixtures";
import { expectScreenshots, visit } from "./helpers";

/**
 * Desktop-only shots: overlays and regions that don't add signal at a narrow
 * width. They run in each engine's 1440 project (two in release mode).
 */

const libraryReady = 'a[href^="/projects/"]';

test("library: dark", async ({ page }) => {
  await visit(page, "/", { theme: "dark", ready: libraryReady });
  await expectScreenshots(page, "library-dark.png");
});

test("header region", async ({ page }) => {
  await visit(page, "/", { theme: "light", ready: libraryReady });
  await expectScreenshots(page, "header-light.png", { region: "header" });
});

test("dialog: create project", async ({ page }) => {
  await visit(page, "/", { theme: "light", ready: libraryReady });
  await page.getByRole("button", { name: "Create" }).click();
  await page.getByRole("menuitem", { name: "New project" }).click();
  await page.getByRole("dialog").waitFor();
  await expectScreenshots(page, "dialog-create-project.png", { fullPage: false });
});

test("login screen", async ({ page }) => {
  await visit(page, "/", { theme: "light", mock: { signedOut: true }, ready: "text=Sign in" });
  await expectScreenshots(page, "login.png", { fullPage: false });
});

test("password change screen", async ({ page }) => {
  await visit(page, "/", {
    theme: "light",
    mock: { me: { ...me, id: "user-marta", username: "marta", role: "member", must_change_password: true } },
    ready: "text=Choose a new password",
  });
  await expectScreenshots(page, "password-change.png", { fullPage: false });
});

test("dialog: new user", async ({ page }) => {
  await visit(page, "/admin/users", { theme: "light", ready: "text=marta" });
  await page.getByRole("button", { name: "New user" }).click();
  await page.getByRole("dialog", { name: "New user" }).waitFor();
  await expectScreenshots(page, "dialog-new-user.png", { fullPage: false });
});

test("dialog: temporary password", async ({ page }) => {
  await visit(page, "/admin/users", { theme: "light", ready: "text=marta" });
  await page.getByRole("button", { name: "New user" }).click();
  await page.getByLabel("Username").fill("newbie");
  await page.getByRole("button", { name: "Create user" }).click();
  const dialog = page.getByRole("dialog", { name: "newbie can sign in" });
  await expect(dialog.getByLabel("Temporary password")).toHaveValue("tmp-pass-for-newbie");
  await expect(page.locator("[data-slot=dialog-overlay]")).toHaveCount(1);
  await expectScreenshots(page, "dialog-temporary-password.png", { fullPage: false });
});

test("dialog: new api token", async ({ page }) => {
  await visit(page, "/profile", { theme: "light", ready: "text=Browser extension" });
  await page.getByRole("button", { name: "New token" }).click();
  await page.getByRole("dialog", { name: "New API token" }).waitFor();
  await expectScreenshots(page, "dialog-new-token.png", { fullPage: false });
});

test("dialog: api token created", async ({ page }) => {
  await visit(page, "/profile", { theme: "dark", ready: "text=Browser extension" });
  await page.getByRole("button", { name: "New token" }).click();
  await page.getByLabel("Name").fill("Laptop extension");
  await page.getByRole("button", { name: "Create token" }).click();
  const dialog = page.getByRole("dialog", { name: "Token “Laptop extension” created" });
  await expect(dialog.getByLabel("API token")).toHaveValue(/^lima_FAKE/);
  await expect(page.locator("[data-slot=dialog-overlay]")).toHaveCount(1);
  await expectScreenshots(page, "dialog-token-created.png", { fullPage: false });
});

test("dialog: revoke api token", async ({ page }) => {
  await visit(page, "/profile", { theme: "light", ready: "text=Browser extension" });
  await page.getByRole("button", { name: "Revoke Browser extension" }).click();
  await page.getByRole("dialog", { name: "Revoke “Browser extension”?" }).waitFor();
  await expectScreenshots(page, "dialog-revoke-token.png", { fullPage: false });
});

test("api tokens: the one-time token dialog is readable and can't be dismissed by accident", async ({ page }) => {
  await visit(page, "/profile", { theme: "dark", ready: "text=Browser extension" });
  // The suite runs with reduced motion; the real dialog animates, and that is the path users hit.
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.getByRole("button", { name: "New token" }).click();
  await page.getByLabel("Name").fill("Laptop extension");
  // Record the most overlays ever mounted at once, frame by frame, through the whole swap.
  await page.evaluate(() => {
    const w = window as unknown as { __maxOverlays: number };
    w.__maxOverlays = 0;
    const tick = () => {
      w.__maxOverlays = Math.max(w.__maxOverlays, document.querySelectorAll("[data-slot=dialog-overlay]").length);
      requestAnimationFrame(tick);
    };
    tick();
  });
  // The expiry is sent with the request.
  const request = page.waitForRequest((r) => r.method() === "POST" && new URL(r.url()).pathname === "/api/tokens");
  await page.getByRole("radio", { name: "90 days" }).check();
  await page.getByRole("button", { name: "Create token" }).click();
  expect((await request).postDataJSON()).toEqual({ name: "Laptop extension", expires_in_days: 90 });

  const dialog = page.getByRole("dialog", { name: "Token “Laptop extension” created" });
  const value = dialog.getByLabel("API token");
  await expect(value).toHaveValue(/^lima_FAKE/);
  await expect(page.locator("[data-slot=dialog-content]")).toHaveCount(1);
  expect(await page.evaluate(() => (window as unknown as { __maxOverlays: number }).__maxOverlays)).toBe(1);
  const onTop = () =>
    value.evaluate((el) => {
      const r = el.getBoundingClientRect();
      return document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === el;
    });
  expect(await onTop()).toBe(true);
  await page.waitForTimeout(600);
  await expect(page.locator("[data-slot=dialog-overlay]")).toHaveCount(1);
  expect(await onTop()).toBe(true);

  // The token survives Escape and a click outside: it is shown once.
  await page.keyboard.press("Escape");
  await page.mouse.click(5, 5);
  await expect(dialog).toBeVisible();
  await expect(value).toHaveValue(/^lima_FAKE/);
  await expect(dialog.getByRole("button", { name: "Close" })).toHaveCount(0);

  await dialog.getByRole("button", { name: "I’ve saved it" }).click();
  await expect(page.locator("[data-slot=dialog-overlay]")).toHaveCount(0);
  // And the token isn't left anywhere on the page.
  await expect(page.locator("body")).not.toContainText("lima_FAKE");
});

test("api tokens: revoking asks first and calls the API", async ({ page }) => {
  await visit(page, "/profile", { theme: "light", ready: "text=Browser extension" });
  await page.getByRole("button", { name: "Revoke Backup script" }).click();
  const dialog = page.getByRole("dialog", { name: "Revoke “Backup script”?" });
  const cancelled: string[] = [];
  page.on("request", (r) => r.method() === "DELETE" && cancelled.push(r.url()));
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect(cancelled).toEqual([]);
  await page.getByRole("button", { name: "Revoke Backup script" }).click();
  const request = page.waitForRequest((r) => r.method() === "DELETE");
  await dialog.getByRole("button", { name: "Revoke", exact: true }).click();
  expect(new URL((await request).url()).pathname).toBe("/api/tokens/tok-script");
});

test("dialog: disable user", async ({ page }) => {
  await visit(page, "/admin/users", { theme: "light", ready: "text=marta" });
  await page.getByRole("button", { name: "Actions for ana" }).click();
  await page.getByRole("menuitem", { name: "Disable" }).click();
  await page.getByRole("dialog", { name: "Disable ana?" }).waitFor();
  await expectScreenshots(page, "dialog-disable-user.png", { fullPage: false });
});

test("dialog: collection visibility", async ({ page }) => {
  const ana = { ...me, id: "user-ana", username: "ana", role: "member" as const };
  await visit(page, "/collections/col-desk", {
    theme: "light",
    mock: { me: ana, collections: collectionsWithOwners, collectionDetail: privateCollectionDetail },
    ready: "text=Desk toys",
  });
  await page.getByRole("button", { name: "Edit" }).click();
  const dialog = page.getByRole("dialog", { name: "Edit collection" });
  await dialog.waitFor();
  await expect(dialog.getByRole("radio", { name: /Private/ })).toBeChecked();
  await expectScreenshots(page, "dialog-collection-visibility.png", { fullPage: false });
});

test("users: the temporary password dialog is readable and can't be dismissed by accident", async ({ page }) => {
  await visit(page, "/admin/users", { theme: "dark", ready: "text=marta" });
  // The suite runs with reduced motion; the real dialog animates, and that is the path users hit.
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.route("**/api/users", (route) =>
    route.request().method() === "POST"
      ? route.fulfill({
          status: 201,
          contentType: "application/json",
          body: JSON.stringify({ user: { ...users[3], id: "user-new", username: "newbie" }, temporary_password: "tmp-pass-for-newbie" }),
        })
      : route.fallback(),
  );

  await page.getByRole("button", { name: "New user" }).click();
  await page.getByLabel("Username").fill("newbie");
  // Record the most overlays ever mounted at once, frame by frame, through the whole swap.
  await page.evaluate(() => {
    const w = window as unknown as { __maxOverlays: number };
    w.__maxOverlays = 0;
    const tick = () => {
      w.__maxOverlays = Math.max(w.__maxOverlays, document.querySelectorAll("[data-slot=dialog-overlay]").length);
      requestAnimationFrame(tick);
    };
    tick();
  });
  await page.getByRole("button", { name: "Create user" }).click();

  const dialog = page.getByRole("dialog", { name: "newbie can sign in" });
  const password = dialog.getByLabel("Temporary password");
  await expect(password).toHaveValue("tmp-pass-for-newbie");
  // One dialog, one overlay, at every moment: a second blurred overlay would sit over the password.
  await expect(page.locator("[data-slot=dialog-content]")).toHaveCount(1);
  expect(await page.evaluate(() => (window as unknown as { __maxOverlays: number }).__maxOverlays)).toBe(1);
  // Nothing is painted above the password field.
  const onTop = () =>
    password.evaluate((el) => {
      const r = el.getBoundingClientRect();
      return document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === el;
    });
  expect(await onTop()).toBe(true);
  await page.waitForTimeout(600);
  await expect(page.locator("[data-slot=dialog-overlay]")).toHaveCount(1);
  expect(await onTop()).toBe(true);

  // The one-time password survives Escape and a click outside.
  await page.keyboard.press("Escape");
  await page.mouse.click(5, 5);
  await expect(dialog).toBeVisible();
  await expect(password).toHaveValue("tmp-pass-for-newbie");
  await expect(dialog.getByRole("button", { name: "Close" })).toHaveCount(0);

  await dialog.getByRole("button", { name: "I’ve saved it" }).click();
  await expect(page.locator("[data-slot=dialog-overlay]")).toHaveCount(0);
});

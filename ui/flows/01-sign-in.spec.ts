import { expect, test } from "@playwright/test";

import { adminApi, uid } from "./helpers";

// A new account has a temporary password and must choose its own before anything else works.
test.use({ storageState: { cookies: [], origins: [] } });

test("signing in, including the forced password change", async ({ page }, testInfo) => {
  const api = await adminApi(testInfo);
  const user = await api.user(`flow-${uid()}`);
  await api.dispose();
  const next = `a-new-password-${uid()}`;

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();

  // A wrong password is refused and says so.
  await page.getByLabel("Username").fill(user.username);
  await page.getByLabel("Password").fill("not-the-password");
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("alert")).toContainText("Wrong username or password");

  await page.getByLabel("Password").fill(user.password);
  await page.getByRole("button", { name: "Sign in" }).click();

  // The temporary password only gets as far as the change-password screen.
  await expect(page.getByRole("heading", { name: "Choose a new password" })).toBeVisible();
  await page.getByLabel("Current password").fill(user.password);
  await page.getByLabel("New password", { exact: true }).fill(next);
  await page.getByLabel("Repeat the new password").fill(next);
  await page.getByRole("button", { name: "Change password" }).click();
  await expect(page.getByRole("heading", { name: "Your print bay" })).toBeVisible();

  // The session survives a reload; signing out and back in works with the new password.
  await page.reload();
  await expect(page.getByRole("heading", { name: "Your print bay" })).toBeVisible();
  await page.getByRole("button", { name: /^Account menu/ }).click();
  await page.getByRole("menuitem", { name: "Sign out" }).click();
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await page.getByLabel("Username").fill(user.username);
  await page.getByLabel("Password").fill(next);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { name: "Your print bay" })).toBeVisible();
});

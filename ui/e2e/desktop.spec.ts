import { test } from "@playwright/test";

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
